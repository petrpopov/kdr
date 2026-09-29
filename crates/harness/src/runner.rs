//! Исполнение сценария шаг за шагом и отчёт прогона.
//!
//! Отчёты: `report.json` (шаги pass/fail, время, итог), `report.html` (то же по-человечески,
//! с контекстом провала) и `trace.jsonl` (вся трасса игры) — всегда; PNG только по команде
//! `screenshot`. Итог печатается в stdout по-русски.
use crate::dsl::{evaluate, Verdict};
use crate::host::{Host, SceneId, SURFACE, TICK};
use crate::html;
use crate::json;
use crate::scenario::{Cmd, Cond, HeldWant, ParseError, SandboxCmd, Scenario, Step};
use kdgame::core::cli::LaunchOptions;
use kdgame::level::scene::{TraceEvent, WorldSnapshot};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Исход одного шага.
#[derive(Debug)]
pub struct StepOutcome {
    pub line_no: usize,
    pub line: String,
    pub ok: bool,
    pub note: String,
    pub millis: u128,
    /// Контекст провала: последние события трейса, состояние мира — для HTML-отчёта.
    pub context: Option<StepContext>,
}

/// Что было в мире, когда шаг провалился, — человекочитаемо, для раскрытого блока отчёта.
#[derive(Debug)]
pub struct StepContext {
    /// Последние события трейса по-человечески (тик, что случилось, кто).
    pub trace_tail: Vec<String>,
    /// Экран, ход, тела — таблица как у `dump bodies`.
    pub world: Option<String>,
    /// Исходная строка шага — подсказка подбирается по виду команды.
    pub step_line: String,
}

/// Исход прогона сценария.
#[derive(Debug)]
pub struct RunOutcome {
    pub name: String,
    pub ok: bool,
    pub ticks: u64,
    pub elapsed: Duration,
    pub steps: Vec<StepOutcome>,
    /// Сколько шагов в сценарии всего — когда прогон остановился раньше (провал шага).
    pub steps_planned: Option<usize>,
    /// Необработанная ошибка (не найден корень игры, файл не читается) — шагов могло не быть.
    pub fatal: Option<String>,
    /// Сводка событий трейса по видам (`shot_start` → 4) — хвост HTML-отчёта.
    pub event_counts: BTreeMap<String, usize>,
}

impl RunOutcome {
    /// Человеческий итог по-русски — им пользуется владелец.
    #[must_use]
    pub fn summary(&self) -> String {
        let mut lines = Vec::new();
        let verdict = if self.ok {
            "ПРОЙДЕН ✔"
        } else {
            "ПРОВАЛЕН ✘"
        };
        lines.push(format!(
            "Сценарий {}: {verdict} (тиков {}, {:.1?})",
            self.name, self.ticks, self.elapsed
        ));
        for step in &self.steps {
            let mark = if step.ok { "ok" } else { "FAIL" };
            lines.push(format!(
                "  [{mark:>4}] строка {:>3}: {} -- {} ({:.1} мс)",
                step.line_no, step.line, step.note, step.millis,
            ));
        }
        if let Some(fatal) = &self.fatal {
            lines.push(format!("  ФАТАЛЬНО: {fatal}"));
        }
        lines.join("\n")
    }

    /// Первый провалившийся шаг — им бин подсказывает владельцу, где сломалось.
    #[must_use]
    pub fn first_failure(&self) -> Option<&StepOutcome> {
        self.steps.iter().find(|step| !step.ok)
    }
}

/// Запустить сценарий: boot игры, шаги, отчёты в `out_dir`.
pub fn run(text: &str, name: &str, out_dir: &Path) -> RunOutcome {
    let started = Instant::now();
    let mut steps_out = Vec::new();
    let scenario = match crate::scenario::parse(text) {
        Ok(scenario) => scenario,
        Err(error) => {
            let outcome = RunOutcome {
                name: name.to_owned(),
                ok: false,
                ticks: 0,
                elapsed: started.elapsed(),
                steps: Vec::new(),
                steps_planned: None,
                fatal: Some(error.to_string()),
                event_counts: BTreeMap::new(),
            };
            write_reports(out_dir, &outcome, &[], None);
            return outcome;
        }
    };
    let rng_seed = rng_seed_of(&scenario);
    let mut host = match boot_host(&scenario) {
        Ok(host) => host,
        Err(error) => {
            let outcome = RunOutcome {
                name: name.to_owned(),
                ok: false,
                ticks: 0,
                elapsed: started.elapsed(),
                steps: Vec::new(),
                steps_planned: Some(scenario.steps.len()),
                fatal: Some(error),
                event_counts: BTreeMap::new(),
            };
            write_reports(out_dir, &outcome, &[], rng_seed);
            return outcome;
        }
    };
    let mut ok = true;
    // Скорость семплирования ожиданий (`set_speed <n>`): проверять условия раз в n тиков.
    // 1 = каждый тик, как и раньше; проверка условия — чистое чтение, мир не меняет.
    let mut sample_every = 1u32;
    for step in &scenario.steps {
        let step_started = Instant::now();
        let (step_ok, note) = execute_step(&mut host, step, out_dir, &mut sample_every);
        let context = if step_ok {
            None
        } else {
            Some(fail_context(&host, step))
        };
        steps_out.push(StepOutcome {
            line_no: step.line_no,
            line: step.line.clone(),
            ok: step_ok,
            note,
            millis: step_started.elapsed().as_millis(),
            context,
        });
        if !step_ok {
            ok = false;
            // Playwright-семантика: первый провал останавливает прогон.
            break;
        }
        if host.finished() {
            break;
        }
    }
    let ticks = host.ticks();
    let trace = host.trace().to_vec();
    let mut event_counts: BTreeMap<String, usize> = BTreeMap::new();
    for event in &trace {
        *event_counts.entry(event.kind.clone()).or_default() += 1;
    }
    let outcome = RunOutcome {
        name: name.to_owned(),
        ok,
        ticks,
        elapsed: started.elapsed(),
        steps: steps_out,
        steps_planned: Some(scenario.steps.len()),
        fatal: None,
        event_counts,
    };
    write_reports(out_dir, &outcome, &trace, rng_seed);
    outcome
}

/// Зерно RNG из флагов `launch` — для шапки отчёта (`-rngseed 7` → 7).
fn rng_seed_of(scenario: &Scenario) -> Option<i64> {
    let flags = scenario.steps.first().map(|step| &step.cmd)?;
    let Cmd::Launch(flags) = flags else {
        return None;
    };
    let index = flags.iter().position(|flag| flag == "-rngseed")?;
    flags.get(index + 1)?.parse::<i64>().ok()
}

/// Записать все три отчёта прогона. Отчёты дёшевы, пишутся всегда.
fn write_reports(
    out_dir: &Path,
    outcome: &RunOutcome,
    trace: &[TraceEvent],
    rng_seed: Option<i64>,
) {
    let _ = std::fs::create_dir_all(out_dir);
    let _ = std::fs::write(out_dir.join("report.json"), report_json(outcome));
    let _ = std::fs::write(
        out_dir.join("report.html"),
        html::report(outcome, rng_seed, &html::now_utc_string()),
    );
    let _ = std::fs::write(out_dir.join("trace.jsonl"), trace_to_jsonl(trace));
}

fn report_json(outcome: &RunOutcome) -> String {
    let steps_json: Vec<String> = outcome
        .steps
        .iter()
        .map(|step| {
            json::object(&[
                ("line", json::number(step.line_no as i64)),
                ("command", json::string(&step.line)),
                ("ok", json::boolean(step.ok)),
                ("note", json::string(&step.note)),
                ("millis", json::number(step.millis as i64)),
            ])
        })
        .collect();
    json::object(&[
        ("scenario", json::string(&outcome.name)),
        ("ok", json::boolean(outcome.ok)),
        ("ticks", json::number(outcome.ticks as i64)),
        ("millis", json::number(outcome.elapsed.as_millis() as i64)),
        ("tick_millis", json::number(TICK.as_millis() as i64)),
        // Число шагов сценария — индексному прогонщику: он собирает сводку из отчётов
        // дочерних процессов и показывает «шаги X/Y» при ранней остановке.
        (
            "planned",
            json::optional(
                outcome
                    .steps_planned
                    .map(|planned| json::number(planned as i64)),
            ),
        ),
        (
            "fatal",
            json::optional(outcome.fatal.as_deref().map(json::string)),
        ),
        ("steps", json::array(&steps_json)),
    ])
}

fn boot_host(scenario: &Scenario) -> Result<Host, String> {
    let game_dir = std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"));
    if !game_dir.is_dir() {
        return Err(format!(
            "корень игры не найден: {} -- прогон сценариев требует KDR_GAME_DIR с реальными данными",
            game_dir.display()
        ));
    }
    // `launch` обязана быть первым шагом — она и есть запуск игры.
    let options = match scenario.steps.first().map(|step| &step.cmd) {
        Some(Cmd::Launch(flags)) => {
            let mut tokens = flags.clone();
            tokens.push("-headless".to_owned());
            LaunchOptions::from_args(tokens)
        }
        _ => LaunchOptions::default(),
    };
    // ⭐ Детерминизм: сценарий с `-rngseed` повторим тик в тик; без него остаётся
    // закреплённое зерно библиотеки (НЕ часы, как в оконном запуске).
    if let Some(seed) = options.rng_seed {
        kdgame::logic::rng::pin_seed(Some(seed));
    }
    Host::boot(&options, game_dir)
}

/// Выполнить один шаг. `(пройден, заметка)`.
///
/// `sample_every` — период семплирования условий ожиданий в тиках (`set_speed <n>`):
/// как часто (каждый `n`-й тик) пересчитывать условие `wait screen`/`wait until`.
fn execute_step(
    host: &mut Host,
    step: &Step,
    out_dir: &Path,
    sample_every: &mut u32,
) -> (bool, String) {
    match &step.cmd {
        Cmd::Launch(_) => (true, "игра запущена (boot без окна)".to_owned()),
        Cmd::SetSpeed(n) => {
            *sample_every = (*n).max(1);
            (
                true,
                format!(
                    "условия ожиданий проверяются раз в {} тиков (игровое время не меняется)",
                    (*n).max(1)
                ),
            )
        }
        Cmd::ClickUi(name) => click_ui(host, name),
        Cmd::HoverWorld(hex) => {
            let Some(point) = host.world_hex_to_screen(*hex) else {
                return (
                    false,
                    format!(
                        "гекс {hex} не проецируется на экран (сцена {:?})",
                        host.scene_id()
                    ),
                );
            };
            if point.0 < 0.0
                || point.1 < 0.0
                || point.0 >= f64::from(SURFACE.0)
                || point.1 >= f64::from(SURFACE.1)
            {
                return (
                    false,
                    format!(
                        "гекс {hex} вне кадра ({point:?}) -- камера смотрит в другое место карты"
                    ),
                );
            }
            host.move_mouse(point);
            host.tick_frame();
            (true, format!("курсор наведён на гекс {hex} -> ({point:?})"))
        }
        Cmd::ClickWorld(hex) => {
            let Some(point) = host.world_hex_to_screen(*hex) else {
                return (
                    false,
                    format!(
                        "гекс {hex} не проецируется на экран (сцена {:?})",
                        host.scene_id()
                    ),
                );
            };
            if point.0 < 0.0
                || point.1 < 0.0
                || point.0 >= f64::from(SURFACE.0)
                || point.1 >= f64::from(SURFACE.1)
            {
                return (
                    false,
                    format!(
                        "гекс {hex} вне кадра ({point:?}) -- камера смотрит в другое место карты"
                    ),
                );
            }
            host.click_left(point);
            host.tick_frame();
            (true, format!("клик по миру: гекс {hex} -> ({point:?})"))
        }
        Cmd::ClickBody { name, alt } => click_body(host, name, *alt),
        Cmd::ClickObject(name) => {
            let Some(game) = host.game_mut() else {
                return (
                    false,
                    format!("объект кликается в игре, сцена {:?}", host.scene_id()),
                );
            };
            let level = game.debug_level_name().to_owned();
            if !game.debug_click_object(name) {
                return (
                    false,
                    format!("объект {name:?} на уровне {level:?} не найден"),
                );
            }
            host.tick_frame();
            (
                true,
                format!(
                    "клик по объекту {name:?} (курсор на гексе размещения, менеджер по кадровой цепочке)"
                ),
            )
        }
        Cmd::ClickIcon(index) => {
            let Some(game) = host.game_mut() else {
                return (
                    false,
                    format!("значки ищутся в игре, сцена {:?}", host.scene_id()),
                );
            };
            let rect =
                game.debug_enemy_icon_rect(*index as usize, SURFACE.0 as i32, SURFACE.1 as i32);
            let Some([left, top, right, bottom]) = rect else {
                return (false, format!("значка #{index} в этом кадре нет"));
            };
            let center = (f64::from(left + right) / 2.0, f64::from(top + bottom) / 2.0);
            host.click_left(center);
            // ⭐ KDR-68: увести курсор с кромки ДО кадра. Значки висят у краёв экрана (ряд
            // техники — по верху, колонка врагов — у правого края), и краевой скролл первого же
            // кадра отменил бы полёт камеры двойного клика (`Camera::update` гасит полёт любым
            // вводом). Живой игрок увёл бы мышь так же: клик по значку не обязывает держать
            // курсор у кромки.
            host.move_mouse((f64::from(SURFACE.0) / 2.0, f64::from(SURFACE.1) / 2.0));
            host.tick_frame();
            (true, format!("клик по значку #{index} в {center:?}"))
        }
        Cmd::ClickScreen(x, y) => {
            host.click_left((f64::from(*x), f64::from(*y)));
            host.tick_frame();
            (true, format!("сырой клик в ({x}, {y})"))
        }
        Cmd::Press(key) => {
            host.press_key(*key);
            host.tick_frame();
            (true, format!("клавиша {key:?} нажата и отпущена"))
        }
        Cmd::KeyHold { code, pressed } => {
            host.key(
                *code,
                if *pressed {
                    winit::event::ElementState::Pressed
                } else {
                    winit::event::ElementState::Released
                },
            );
            host.tick_frame();
            (
                true,
                format!(
                    "клавиша {code:?} {}",
                    if *pressed {
                        "зажата"
                    } else {
                        "отпущена"
                    }
                ),
            )
        }
        Cmd::Wheel(units) => {
            host.wheel(*units);
            host.tick_frame();
            (true, format!("колесо на {units}"))
        }
        Cmd::WaitTicks(n) => {
            host.tick_n(*n);
            (
                true,
                format!(
                    "промотано {n} тиков (≈{:.1} с игрового времени, всего {})",
                    f64::from(*n) * TICK.as_secs_f64(),
                    host.ticks()
                ),
            )
        }
        Cmd::WaitScreen { name, timeout } => {
            let mut used = 0u32;
            loop {
                // Проверка условия — раз в `sample_every` тиков; на границе таймаута
                // пересчитываем обязательно, чтобы не пропустить исполнение.
                if used.is_multiple_of(*sample_every) || used >= *timeout {
                    if let Verdict::Pass = evaluate(
                        host,
                        &Cond::Screen {
                            name: name.clone(),
                            present: true,
                        },
                    ) {
                        let waited = if used == 0 {
                            format!("экран `{name}` уже открыт")
                        } else {
                            format!("дождались экрана `{name}` за {used} тиков")
                        };
                        return (true, format!("{waited} (тик {})", host.ticks()));
                    }
                }
                if used >= *timeout || host.finished() {
                    return (
                        false,
                        format!(
                            "экрана `{name}` не дождались за {timeout} тиков; сейчас {:?}",
                            host.scene_id()
                        ),
                    );
                }
                host.tick_frame();
                used += 1;
            }
        }
        Cmd::WaitUntil { cond, timeout } => {
            let mut used = 0u32;
            loop {
                if used.is_multiple_of(*sample_every) || used >= *timeout {
                    if let Verdict::Pass = evaluate(host, cond) {
                        let waited = if used == 0 {
                            format!("условие `{}` уже исполнено", cond_text(cond))
                        } else {
                            format!("условие `{}` исполнилось за {used} тиков", cond_text(cond))
                        };
                        return (true, format!("{waited} (тик {})", host.ticks()));
                    }
                }
                if used >= *timeout || host.finished() {
                    let why = match evaluate(host, cond) {
                        Verdict::Fail(note) => note,
                        Verdict::Pass => String::new(),
                    };
                    return (
                        false,
                        format!(
                            "условие `{}` не исполнилось за {timeout} тиков: {why}",
                            cond_text(cond)
                        ),
                    );
                }
                host.tick_frame();
                used += 1;
            }
        }
        Cmd::Expect(cond) => match evaluate(host, cond) {
            Verdict::Pass => (true, format!("`{}` — истина", cond_text(cond))),
            Verdict::Fail(note) => (false, format!("`{}` — ложь: {note}", cond_text(cond))),
        },
        Cmd::Sandbox(cmd) => sandbox(host, cmd),
        Cmd::EndTurn => {
            let Some(game) = host.game_mut() else {
                return (
                    false,
                    format!("ход сдаётся в игре, сцена {:?}", host.scene_id()),
                );
            };
            game.debug_end_turn();
            host.tick_frame();
            (true, "ход передан (debug_end_turn)".to_owned())
        }
        Cmd::DumpBodies => {
            let Some(game) = host.game() else {
                return (
                    false,
                    format!("тела печатаются в игре, сцена {:?}", host.scene_id()),
                );
            };
            let snapshot = game.debug_snapshot();
            eprintln!("{}", bodies_table(&snapshot));
            (
                true,
                format!(
                    "тел в снимке: {} (напечатано в stderr)",
                    snapshot.bodies.len()
                ),
            )
        }
        Cmd::DumpObjects => {
            let Some(game) = host.game() else {
                return (
                    false,
                    format!("объекты печатаются в игре, сцена {:?}", host.scene_id()),
                );
            };
            let rows = game.debug_destructibles();
            eprintln!(
                "разрушаемые объекты ({}, разрушено {}):",
                rows.len(),
                rows.iter().filter(|r| r.4).count()
            );
            for (name, crush, hp, hex, destroyed) in &rows {
                eprintln!(
                    "  {name:<24} {crush:<6} hp {hp:<4} hex {hex}{}",
                    if *destroyed {
                        "  [РАЗРУШЕН]"
                    } else {
                        ""
                    }
                );
            }
            (true, format!("напечатано {} объектов", rows.len()))
        }
        Cmd::DumpCursor => {
            let Some(game) = host.game_mut() else {
                return (
                    false,
                    format!("курсор живёт в игре, сцена {:?}", host.scene_id()),
                );
            };
            let note = game.debug_cursor_pick_note(SURFACE.0 as i32, SURFACE.1 as i32);
            (true, format!("пик под курсором: {note}"))
        }
        Cmd::DumpTrade => {
            let Some(game) = host.game() else {
                return (
                    false,
                    format!("торговля живёт в игре, сцена {:?}", host.scene_id()),
                );
            };
            let overview = game.debug_trade_overview();
            let messages: Vec<String> = game
                .debug_messages()
                .iter()
                .rev()
                .take(5)
                .map(|m| m.to_string())
                .collect();
            let tab = game.debug_trade_tab_stock();
            let selected = game.debug_trade_selected_description();
            eprintln!(
                "торговля (партнёр, прилавок, кошелёк): {overview:?}; товар вкладки: {tab:?}; \
                 выделенный товар: {selected:?}; сообщения экрана: {messages:?}"
            );
            (
                true,
                format!("{overview:?} вкладка={tab:?} товар={selected:?}"),
            )
        }
        Cmd::DumpTrace(n) => {
            let trace = host.trace();
            let tail: Vec<String> = trace
                .iter()
                .rev()
                .take(*n)
                .map(|event| {
                    format!(
                        "tick={} {} actor={:?} target={:?} {}",
                        event.tick, event.kind, event.actor, event.target, event.data
                    )
                })
                .collect();
            eprintln!("последние {} событий трассы:\n{}", n, tail.join("\n"));
            (true, format!("событий в трассе: {}", trace.len()))
        }
        Cmd::DumpExits => {
            let Some(game) = host.game() else {
                return (
                    false,
                    format!("зоны выхода живут в игре, сцена {:?}", host.scene_id()),
                );
            };
            let exits = game.debug_exit_hexes();
            if exits.is_empty() {
                eprintln!(
                    "зон выхода на карте {:?} нет (нет ни одной `Joint`-маски)",
                    game.debug_level_name()
                );
                return (false, "на карте нет зон выхода".to_owned());
            }
            for (slot, hexes) in &exits {
                eprintln!(
                    "зона выхода {slot}: {} гексов, первые: {:?}",
                    hexes.len(),
                    &hexes[..hexes.len().min(8)]
                );
            }
            (
                true,
                format!(
                    "зон выхода: {} ({})",
                    exits.len(),
                    exits
                        .iter()
                        .map(|(slot, hexes)| format!("слот {slot} -> {} гексов", hexes.len()))
                        .collect::<Vec<_>>()
                        .join("; ")
                ),
            )
        }
        // ⭐ п.4 аудита 28.09: слои тактических меток текущего кадра (path/front/joint/land).
        Cmd::DumpLayers => {
            let Some(game) = host.game_mut() else {
                return (
                    false,
                    format!("слои живут в игре, сцена {:?}", host.scene_id()),
                );
            };
            let [path, front, joint, land] = game.debug_grid_layer_counts();
            let gpu = match game.debug_gpu_grid_stats() {
                Some([gpath, gfront, gjoint, gland]) => {
                    format!(" gpu=[{gpath},{gfront},{gjoint},{gland}]")
                }
                None => " gpu=нет(кадра не было)".to_owned(),
            };
            eprintln!(
                "слои меток: path={path} front={front} joint={joint} land={land}{gpu} \
                 (combat_mode={})",
                game.combat_mode()
            );
            (
                true,
                format!("path={path} front={front} joint={joint} land={land}{gpu}"),
            )
        }
        Cmd::Screenshot(path) => {
            let path = resolve_path(out_dir, path);
            match host.screenshot(&path) {
                Ok(()) => (true, format!("снимок: {}", path.display())),
                Err(error) => (false, error),
            }
        }
        Cmd::SkipFilm => {
            if host.skip_film() {
                (
                    true,
                    format!("ролик промотан, сцена теперь {:?}", host.scene_id()),
                )
            } else {
                (false, format!("ролика нет — сцена {:?}", host.scene_id()))
            }
        }
    }
}

fn click_ui(host: &mut Host, name: &str) -> (bool, String) {
    match host.scene_id() {
        SceneId::Game => {
            let rect = host.game_mut().and_then(|game| {
                game.debug_interface_widget_rect(name, SURFACE.0 as i32, SURFACE.1 as i32)
            });
            let Some([left, top, right, bottom]) = rect else {
                return (
                    false,
                    format!("виджета `{name}` нет ни в HUD, ни на открытом экране"),
                );
            };
            let center = (f64::from(left + right) / 2.0, f64::from(top + bottom) / 2.0);
            host.click_left(center);
            host.tick_frame();
            (true, format!("клик по `{name}` в {center:?}"))
        }
        SceneId::Menu(_) => {
            let buttons = host.menu_mut().map(|menu| menu.buttons());
            let Some(Some(rect)) = buttons.as_deref().map(|buttons| {
                buttons
                    .iter()
                    .find(|(button, _)| button.eq_ignore_ascii_case(name))
                    .map(|(_, rect)| *rect)
            }) else {
                let names: Vec<String> = buttons
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(button, _)| button)
                    .collect();
                return (
                    false,
                    format!("кнопки `{name}` нет; живые кнопки формы: {names:?}"),
                );
            };
            let center =
                host.logical_to_physical(((rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2));
            host.click_left(center);
            host.tick_frame();
            (true, format!("клик по кнопке `{name}` в {center:?}"))
        }
        other => (false, format!("меню или игра ждались, а сцена {other:?}")),
    }
}

fn click_body(host: &mut Host, name: &str, alt: bool) -> (bool, String) {
    let Some(number) = host.body_name_number(name) else {
        return (false, format!("тело под `{name}` не найдено среди живых"));
    };
    let Some(point) = host.body_to_screen(number) else {
        return (false, format!("тело #{number} не проецируется на экран"));
    };
    if point.0 < 0.0
        || point.1 < 0.0
        || point.0 >= f64::from(SURFACE.0)
        || point.1 >= f64::from(SURFACE.1)
    {
        return (
            false,
            format!(
                "тело #{number} вне кадра ({point:?}) -- сфокусируй камеру: `sandbox select {name}` + `press Space`"
            ),
        );
    }
    if alt {
        host.key(
            winit::keyboard::KeyCode::AltLeft,
            winit::event::ElementState::Pressed,
        );
    }
    host.click_left(point);
    host.tick_frame();
    if alt {
        host.key(
            winit::keyboard::KeyCode::AltLeft,
            winit::event::ElementState::Released,
        );
    }
    (
        true,
        format!(
            "клик по телу #{number} (`{name}`) в {point:?}{}",
            if alt { " с Alt" } else { "" }
        ),
    )
}

fn sandbox(host: &mut Host, cmd: &SandboxCmd) -> (bool, String) {
    // ⭐ Диагностика п.2 аудита 28.09: смотритель ОЗ/занавеса живёт в ХОСТЕ (не в сцене),
    // поэтому его ветка стоит ДО займа `game` — и работает даже без активной игровой сцены.
    if let SandboxCmd::Watch { names } = cmd {
        host.arm_watch(names);
        return if names.is_empty() {
            (true, "смотритель снят".to_owned())
        } else {
            (
                true,
                format!(
                    "смотритель вооружён: ОЗ {} + занавес очереди актов, события \
                     hp_watch/script_hold",
                    names.join(", ")
                ),
            )
        };
    }
    let Some(game) = host.game_mut() else {
        return (
            false,
            format!("sandbox живёт в игре, сцена {:?}", host.scene_id()),
        );
    };
    match cmd {
        SandboxCmd::God { who, on } => {
            // Имя может быть командой (team) или телом: пробуем команду, потом тело.
            let is_team = game.bodies().any(|(_, placement)| placement.team == *who)
                || matches!(who.as_str(), "player" | "enemy" | "civilian");
            if is_team {
                game.debug_god_mode(Some(who), None, *on);
            } else {
                let Some(number) = host_snapshot_number(game, who) else {
                    return (false, format!("`{who}` не команда и не тело"));
                };
                game.debug_god_mode(None, Some(number), *on);
            }
            (true, format!("бог для `{who}`: {}", on_off(*on)))
        }
        SandboxCmd::Teleport { name, hex } => {
            let Some(number) = host_snapshot_number(game, name) else {
                return (false, format!("тело под `{name}` не найдено"));
            };
            if game.debug_teleport_body(number, *hex as usize) {
                (
                    true,
                    format!("тело #{number} (`{name}`) телепортировано на гекс {hex}"),
                )
            } else {
                (false, format!("гекса {hex} нет в сетке"))
            }
        }
        SandboxCmd::TeleportNear { name, other } => {
            let Some(number) = host_snapshot_number(game, name) else {
                return (false, format!("тело под `{name}` не найдено"));
            };
            let Some(other_number) = host_snapshot_number(game, other) else {
                return (false, format!("тело под `{other}` не найдено"));
            };
            if number == other_number {
                return (
                    false,
                    "телепортировать тело рядом с самим собой нельзя".to_owned(),
                );
            }
            if game.debug_teleport_body_beside(number, other_number) {
                (
                    true,
                    format!(
                        "тело #{number} (`{name}`) поставлено вплотную к #{other_number} (`{other}`)"
                    ),
                )
            } else {
                (false, "позиция соседнего тела не прочитана".to_owned())
            }
        }
        SandboxCmd::Spawn { sys, hex } => {
            let number = game.debug_spawn_at(sys, *hex as usize);
            if number == 0 {
                (false, format!("спавн `{sys}` не дал тел (см. stderr)"))
            } else {
                (
                    true,
                    format!("спавн `{sys}` -> тело #{number} на гексе {hex}"),
                )
            }
        }
        SandboxCmd::Face { name, toward } => {
            // ⭐ KDR-113: оба имени — к номерам живых тел, затем шов сцены.
            let Some(actor) = host_snapshot_number(game, name) else {
                return (false, format!("тело под `{name}` не найдено среди живых"));
            };
            let Some(target) = host_snapshot_number(game, toward) else {
                return (false, format!("тело под `{toward}` не найдено среди живых"));
            };
            if game.debug_face_toward(actor, target) {
                host.tick_frame();
                (
                    true,
                    format!("тело #{actor} (`{name}`) развёрнуто лицом к #{target} (`{toward}`)"),
                )
            } else {
                (
                    false,
                    format!("не удалось развернуть `{name}` к `{toward}`"),
                )
            }
        }
        SandboxCmd::Relation { a, b, relation } => {
            let parsed = match relation.as_str() {
                "friend" => kdgame::logic::alignment::Relation::Friend,
                "enemy" => kdgame::logic::alignment::Relation::Enemy,
                "neutral" => kdgame::logic::alignment::Relation::Neutral,
                other => return (false, format!("`{other}` — жду friend|enemy|neutral")),
            };
            game.debug_set_relation(a, b, parsed);
            (true, format!("отношение {a}--{b} = {relation}"))
        }
        SandboxCmd::Mp { mp, name } => {
            if let Some(name) = name {
                // Конкретному телу -- независимо от его строки команды: слово и строка
                // команды у порта -- два хозяина (см. `KNOWN_DIVERGENCES`).
                let Some(number) = host_snapshot_number(game, name) else {
                    return (false, format!("тело под `{name}` не найдено"));
                };
                if game
                    .try_body(number)
                    .is_some_and(|placement| placement.current_mp.is_some())
                {
                    game.debug_set_current_mp(number, *mp);
                    (
                        true,
                        format!("ОД = {mp} выставлено телу #{number} (`{name}`)"),
                    )
                } else {
                    (false, format!("у тела #{number} (`{name}`) нет баланса ОД"))
                }
            } else {
                let mut touched = 0usize;
                let numbers: Vec<usize> = game
                    .bodies()
                    .filter(|(_, placement)| {
                        placement.team == kdgame::logic::squad::PLAYER_TEAM && !placement.is_gone()
                    })
                    .map(|(number, _)| number)
                    .collect();
                for number in numbers {
                    if game
                        .try_body(number)
                        .is_some_and(|placement| placement.current_mp.is_some())
                    {
                        game.debug_set_current_mp(number, *mp);
                        touched += 1;
                    }
                }
                (
                    true,
                    format!("ОД = {mp} выставлено {touched} бойцу(ам) отряда"),
                )
            }
        }
        SandboxCmd::FreezeAi(on) => {
            game.debug_freeze_ai(*on);
            (true, format!("ИИ заморожен: {}", on_off(*on)))
        }
        SandboxCmd::SeamClick(x, y) => {
            let Some(game) = host.game_mut() else {
                return (false, "seam_click живёт в игре".to_owned());
            };
            game.debug_screen_click(*x, *y, SURFACE.0 as i32, SURFACE.1 as i32);
            game.debug_screen_release(*x, *y, SURFACE.0 as i32, SURFACE.1 as i32);
            host.tick_frame();
            (true, format!("seam-клик в ({x}, {y}) выполнен"))
        }
        SandboxCmd::PickGround(name) => {
            // ⭐ KDR-100: клавиша `Z` названного бойца — поднять ПЕРВЫЙ предмет СВОЕГО гекса
            // (`debug_pick_up_from_ground`). Приёмка уносит модель из кадра тем же жестом,
            // каким чистится реестр дропа.
            let Some(number) = host_snapshot_number(game, name) else {
                return (false, format!("тело под `{name}` не найдено"));
            };
            let taken = game.debug_pick_up_from_ground(number);
            host.tick_frame();
            (
                true,
                format!("`{name}` поднял предмет с пола гекса: {taken:?}"),
            )
        }
        SandboxCmd::OpenTradeWith(name) => {
            let Some(number) = host_snapshot_number(game, name) else {
                return (false, format!("тело под `{name}` не найдено"));
            };
            game.debug_open_trade_with(number);
            host.tick_frame();
            (
                true,
                format!("торговля с телом #{number} (`{name}`) открыта"),
            )
        }
        SandboxCmd::OpenTrade => {
            game.debug_open_screen(kdgame::logic::screens::GameScreenState::Trade);
            host.tick_frame();
            (
                true,
                "debug_open_screen(Trade) выполнен (capture-шов)".to_owned(),
            )
        }
        SandboxCmd::UseBody(name) => {
            let Some(number) = host_snapshot_number(game, name) else {
                return (false, format!("тело под `{name}` не найдено"));
            };
            let eaten = game.debug_use_body(number);
            host.tick_frame();
            (
                true,
                format!("debug_use_body(#{number} `{name}`) -> клик съеден: {eaten}"),
            )
        }
        SandboxCmd::Select(name) => {
            let Some(number) = host_snapshot_number(game, name) else {
                return (false, format!("тело под `{name}` не найдено"));
            };
            if game.debug_select(number) {
                (true, format!("выделено тело #{number} (`{name}`)"))
            } else {
                (
                    false,
                    format!("выделить тело #{number} (`{name}`) отказалось"),
                )
            }
        }
        SandboxCmd::Arm { name, grenade } => {
            let Some(number) = host_snapshot_number(game, name) else {
                return (false, format!("тело под `{name}` не найдено"));
            };
            if game.debug_arm_grenade(number, grenade) {
                (
                    true,
                    format!("граната {grenade} в руке #{number} (`{name}`)"),
                )
            } else {
                (
                    false,
                    format!("руку #{number} (`{name}`) занять гранатой {grenade} не удалось"),
                )
            }
        }
        SandboxCmd::CameraTo(hex) => {
            if game.debug_camera_to(*hex as usize) {
                host.tick_frame();
                (true, format!("камера над гексом {hex}"))
            } else {
                (false, format!("гекс {hex} не найден в сетке уровня"))
            }
        }
        SandboxCmd::Board { passenger, carrier } => {
            let Some(passenger_no) = host_snapshot_number(game, passenger) else {
                return (false, format!("пассажир под `{passenger}` не найден"));
            };
            let Some(carrier_no) = host_snapshot_number(game, carrier) else {
                return (false, format!("носитель под `{carrier}` не найден"));
            };
            // Шов задачи `N2`: порядок аргументов (carrier, passenger).
            if game.debug_board_carrier(carrier_no, passenger_no) {
                host.tick_frame();
                (
                    true,
                    format!("#{passenger_no} (`{passenger}`) сел в #{carrier_no} (`{carrier}`)"),
                )
            } else {
                (
                    false,
                    "посадка отказала (слот 3: вместимость/сторона/уже сидит -- см. stderr)"
                        .to_owned(),
                )
            }
        }
        SandboxCmd::Unboard { passenger } => {
            let Some(number) = host_snapshot_number(game, passenger) else {
                return (false, format!("тело под `{passenger}` не найдено"));
            };
            if game.debug_leave_carrier(number) {
                host.tick_frame();
                (
                    true,
                    format!("#{number} (`{passenger}`) высажен со своего носителя"),
                )
            } else {
                (
                    false,
                    format!("#{number} (`{passenger}`) и не сидел ни в ком"),
                )
            }
        }
        SandboxCmd::TeleportExit { name, slot } => {
            let Some(number) = host_snapshot_number(game, name) else {
                return (false, format!("тело под `{name}` не найдено"));
            };
            let exits = game.debug_exit_hexes();
            let target = match slot {
                Some(want) => exits.iter().find(|(s, _)| *s as u32 == *want),
                None => exits.first(),
            };
            let Some((_, hexes)) = target else {
                return (
                    false,
                    format!(
                        "зоны выхода {slot:?} нет; есть {:?}",
                        exits.iter().map(|(s, _)| *s).collect::<Vec<_>>()
                    ),
                );
            };
            let Some(&hex) = hexes.first() else {
                return (false, "зона выхода пуста".to_owned());
            };
            if game.debug_teleport_body(number, hex) {
                host.tick_frame();
                (
                    true,
                    format!(
                        "#{number} (`{name}`) поставлен на гекс {hex} зоны выхода {:?}",
                        target.map(|(s, _)| *s)
                    ),
                )
            } else {
                (false, format!("гекса {hex} нет в сетке"))
            }
        }
        SandboxCmd::Team { name, team } => {
            let code = match team.as_str() {
                "created" => kdgame::logic::registry::TEAM_CREATED,
                "enemy" => kdgame::logic::registry::TEAM_ENEMY,
                "player" => kdgame::logic::registry::TEAM_PLAYER_SQUAD,
                "civilian" => kdgame::logic::registry::TEAM_CIVILIAN,
                other => {
                    return (
                        false,
                        format!("`{other}` — жду created|player|enemy|civilian"),
                    );
                }
            };
            let Some(number) = host_snapshot_number(game, name) else {
                return (false, format!("тело под `{name}` не найдено"));
            };
            if game.debug_set_body_team(number, code) {
                (
                    true,
                    format!("тело #{number} (`{name}`) переведено в команду `{team}`"),
                )
            } else {
                (false, format!("тела #{number} нет в реестре"))
            }
        }
        SandboxCmd::Wisdom { name, value } => {
            let Some(number) = host_snapshot_number(game, name) else {
                return (false, format!("тело под `{name}` не найдено"));
            };
            if game.debug_set_wisdom(number, *value) {
                (
                    true,
                    format!("мудрость тела #{number} (`{name}`) = {value}"),
                )
            } else {
                (false, format!("тела #{number} (`{name}`) нет в реестре"))
            }
        }
        SandboxCmd::UseObject(name) => {
            // Актёр — кто выделен (`debug_use_object` читает выделение), тот же порядок,
            // что у `sandbox hack`.
            if game.selected().is_none() {
                return (
                    false,
                    "никто не выделен -- перед `sandbox use_object` нужен `sandbox select <имя>`"
                        .to_owned(),
                );
            }
            let eaten = game.debug_use_object(name);
            host.tick_frame();
            if eaten {
                (
                    true,
                    format!("использование объекта `{name}` исполнено выделенным бойцом"),
                )
            } else {
                (
                    false,
                    format!(
                        "использование `{name}` не состоялось (нет объекта на гексе / гейт -- \
                         см. stderr)"
                    ),
                )
            }
        }
        SandboxCmd::TakeFromBox(name) => {
            // ⭐ KDR-86: подъём первого предмета полки окна-хранилища. Актёр — названное
            // тело (не обязательно выделенное): рюкзак, куда падает вещь, и есть смысл
            // параметра.
            let Some(number) = host_snapshot_number(game, name) else {
                return (false, format!("тело под `{name}` не найдено"));
            };
            let taken = game.debug_take_from_box(number);
            host.tick_frame();
            if taken {
                (
                    true,
                    format!("`{name}` забрал первый предмет полки окна-хранилища"),
                )
            } else {
                (
                    false,
                    "подъём не состоялся: полка пуста, окна нет, телу некуда класть или \
                     ввод заперт -- см. stderr"
                        .to_owned(),
                )
            }
        }
        SandboxCmd::TakeShelf { name, what } => {
            // ⭐ KDR-117: «забрать» с полки трупа предмет по подстроке описания. Актёр —
            // названное тело: его чтение полки и есть вход шва, деньги же пополняют
            // общий кошелёк отряда.
            let Some(number) = host_snapshot_number(game, name) else {
                return (false, format!("тело под `{name}` не найдено"));
            };
            let taken = game.debug_take_from_corpse_shelf(number, what);
            host.tick_frame();
            if taken {
                (
                    true,
                    format!("`{name}` забрал с полки трупа предмет «{what}»"),
                )
            } else {
                (
                    false,
                    "взятие не состоялось: полки трупа нет, предмета с таким описанием \
                     на ней нет или ввод заперт -- см. stderr"
                        .to_owned(),
                )
            }
        }
        SandboxCmd::Hack { target } => {
            let Some(number) = host_snapshot_number(game, target) else {
                return (false, format!("тело под `{target}` не найдено"));
            };
            // Актёр — кто выделен (`debug_hack` читает выделение). Кладём его вплотную по ГЕКСАМ
            // (`debug_stand_beside`, волна sub_56DA70): позиция из `teleport_near` гейт близости
            // не проходит, а ходьба человека в headless не продвигается.
            let Some(actor) = game.selected() else {
                return (
                    false,
                    "никто не выделен -- перед `sandbox hack` нужен `sandbox select <имя>`"
                        .to_owned(),
                );
            };
            if !game.debug_stand_beside(actor, number) {
                return (
                    false,
                    format!("не вышло поставить #{actor} вплотную к #{number} (волна не дошла)"),
                );
            }
            let eaten = game.debug_hack(number);
            host.tick_frame();
            if eaten {
                (
                    true,
                    format!("взлом #{number} (`{target}`) исполнен телом #{actor} вплотную"),
                )
            } else {
                (
                    false,
                    format!(
                        "взлом #{number} (`{target}`) не состоялся (гейты/бросок — см. stderr)"
                    ),
                )
            }
        }
        SandboxCmd::Hp { name, hp } => {
            let Some(number) = host_snapshot_number(game, name) else {
                return (false, format!("тело под `{name}` не найдено"));
            };
            if game.debug_set_body_health(number, *hp) {
                (true, format!("живое HP тела #{number} (`{name}`) = {hp}"))
            } else {
                (
                    false,
                    format!("у тела #{number} (`{name}`) нет пула здоровья (техника/торговец?)"),
                )
            }
        }
        SandboxCmd::Rounds { name, value } => {
            let Some(number) = host_snapshot_number(game, name) else {
                return (false, format!("тело под `{name}` не найдено"));
            };
            if game.debug_set_rounds(number, *value) {
                (
                    true,
                    format!("магазин ствола тела #{number} (`{name}`) = {value}"),
                )
            } else {
                (
                    false,
                    format!(
                        "у тела #{number} (`{name}`) активный предмет — не ствол, или ствол \
                         без магазина (шов счётчик не заводит)"
                    ),
                )
            }
        }
        SandboxCmd::PutBackpack { name, money } => {
            // ⭐ KDR-117: деньги В РЮКЗАК названного тела (порт-онли выдача): жертва
            // уносит их с собой, и смерть рассыпает их на землю рядом с трупом.
            let Some(number) = host_snapshot_number(game, name) else {
                return (false, format!("тело под `{name}` не найдено"));
            };
            let put = game.debug_put_in_backpack(
                number,
                kdgame::logic::carried::Carried::Money(Some(*money)),
            );
            host.tick_frame();
            if put {
                (true, format!("`{name}`: деньги({money}) в рюкзаке"))
            } else {
                (
                    false,
                    "рюкзак полон или тела нет -- деньги не положены".to_owned(),
                )
            }
        }
        SandboxCmd::GiveSet { name, to } => {
            let recipient = match to {
                Some(who) => match host_snapshot_number(game, who) {
                    Some(number) => {
                        let sys = game.body(number).sys_name.clone();
                        Some(sys)
                    }
                    None => return (false, format!("адресат `{who}` не найден")),
                },
                None => None,
            };
            let given = game.debug_give_set_to(name, recipient.as_deref());
            host.tick_frame();
            if given {
                (
                    true,
                    format!(
                        "набор `{name}` выдан ({})",
                        match recipient.as_deref() {
                            Some(who) => format!("рюкзак/кошелёк адресата `{who}`"),
                            None => "телу игрока / кошельку".to_owned(),
                        }
                    ),
                )
            } else {
                (
                    false,
                    format!(
                        "набор `{name}` не выдан: имя не разрешилось в item_sets.txt или адресату некуда положить (см. stderr)"
                    ),
                )
            }
        }
        SandboxCmd::Kill { victim, killer } => {
            let Some(victim_number) = host_snapshot_number(game, victim) else {
                return (false, format!("жертва под `{victim}` не найдена"));
            };
            let killer_number = match killer.as_deref() {
                None => None,
                Some(name) => match host_snapshot_number(game, name) {
                    Some(number) => Some(number),
                    None => return (false, format!("убийца под `{name}` не найден")),
                },
            };
            game.debug_kill_body(victim_number, killer_number);
            (
                true,
                format!(
                    "тело #{victim_number} (`{victim}`) убито{}",
                    killer_number
                        .map(|number| format!(" телом #{number}"))
                        .unwrap_or_default()
                ),
            )
        }
        // Смотритель обрабатывается ДО займа `game` (см. голову `sandbox`); сюда ветка
        // доходит только мёртвой — непокрытой её оставить нельзя (исчерпывающий match).
        SandboxCmd::Watch { .. } => (true, "смотритель уже вооружён/снят выше".to_owned()),
    }
}

/// Номер тела по имени через снимок (только чтение, работает при живом `&mut`).
fn host_snapshot_number(game: &kdgame::level::scene::GameScene, name: &str) -> Option<usize> {
    let snapshot = game.debug_snapshot();
    snapshot
        .bodies
        .iter()
        .find(|placement| {
            !placement.is_gone
                && (placement.sys_name.contains(name)
                    || placement.display_name.contains(name)
                    || placement.team == name
                    || placement.number.to_string() == name)
        })
        .map(|placement| placement.number)
}

/// Контекст провала шага — для раскрытого блока HTML-отчёта: последние события трейса
/// по-человечески, состояние мира (экран/ход/тела), подсказка по виду команды.
fn fail_context(host: &Host, step: &Step) -> StepContext {
    let snapshot = host.game().map(|game| game.debug_snapshot());
    let snapshot_ref = snapshot.as_ref();
    let trace_tail: Vec<String> = host
        .trace()
        .iter()
        .rev()
        .take(12)
        .rev()
        .map(|event| html::describe_event(event, snapshot_ref))
        .collect();
    let world = snapshot_ref.map(|snapshot| {
        html::world_state_text(
            snapshot,
            &format!("{:?}", host.scene_id()),
            snapshot.turn_side,
        )
    });
    StepContext {
        trace_tail,
        world,
        step_line: step.line.clone(),
    }
}

fn cond_text(cond: &Cond) -> String {
    match cond {
        Cond::Screen {
            name,
            present: false,
        } => format!("screen {name} no"),
        Cond::Screen {
            name,
            present: true,
        } => format!("screen {name}"),
        Cond::Bodies { .. } => "bodies …".to_owned(),
        Cond::TraceHas { kind, .. } => format!("trace has {kind} …"),
        Cond::Hp { .. } => "hp …".to_owned(),
        Cond::CameraAt(hex) => format!("camera at {hex}"),
        Cond::CameraPivot(hex) => format!("camera pivot {hex}"),
        Cond::CameraFliesTo { name } => match name {
            Some(name) => format!("camera flying to body {name}"),
            None => "camera flying".to_owned(),
        },
        Cond::CameraAtBody { name } => format!("camera at body {name}"),
        Cond::Selected { name } => format!("selected {name}"),
        Cond::Trade { partner } => match partner {
            None => "trade".to_owned(),
            Some(want) => format!("trade partner~{want}"),
        },
        Cond::Say { line } => match line {
            None => "say".to_owned(),
            Some(prefix) => format!("say line~{prefix}"),
        },
        Cond::Message(sub) => format!("message {sub}"),
        Cond::Turn(side) => format!("turn {side}"),
        Cond::Level(name) => format!("level {name}"),
        Cond::Door {
            name,
            open,
            moving,
            phase,
        } => {
            if let Some((cmp, value)) = phase {
                format!(
                    "door {name} phase{}{value}",
                    match cmp {
                        crate::scenario::Cmp::Lt => "<",
                        crate::scenario::Cmp::Le => "<=",
                        crate::scenario::Cmp::Gt => ">",
                        crate::scenario::Cmp::Ge => ">=",
                        crate::scenario::Cmp::Eq => "==",
                        crate::scenario::Cmp::Ne => "!=",
                    }
                )
            } else {
                let state = if let Some(want) = open {
                    if *want {
                        "open"
                    } else {
                        "shut"
                    }
                } else if let Some(want) = moving {
                    if *want {
                        "moving"
                    } else {
                        "moving no"
                    }
                } else {
                    unreachable!("условие door обязано нести open/shut, moving или phase");
                };
                format!("door {name} {state}")
            }
        }
        Cond::ExitQuestion { raised: false } => "exit_question no".to_owned(),
        Cond::ExitQuestion { raised: true } => "exit_question".to_owned(),
        Cond::BringQuestion { raised: false } => "bring_question no".to_owned(),
        Cond::BringQuestion { raised: true } => "bring_question".to_owned(),
        Cond::RecruitQuestion { raised: false } => "recruit_question no".to_owned(),
        Cond::RecruitQuestion { raised: true } => "recruit_question".to_owned(),
        Cond::Quest { name, state } => format!("quest {name} {state}"),
        Cond::Money { cmp, value } => format!(
            "money {}{value}",
            match cmp {
                crate::scenario::Cmp::Lt => "<",
                crate::scenario::Cmp::Le => "<=",
                crate::scenario::Cmp::Gt => ">",
                crate::scenario::Cmp::Ge => ">=",
                crate::scenario::Cmp::Eq => "==",
                crate::scenario::Cmp::Ne => "!=",
            }
        ),
        Cond::Icons { cmp, value } => format!(
            "icons {}{value}",
            match cmp {
                crate::scenario::Cmp::Lt => "<",
                crate::scenario::Cmp::Le => "<=",
                crate::scenario::Cmp::Gt => ">",
                crate::scenario::Cmp::Ge => ">=",
                crate::scenario::Cmp::Eq => "==",
                crate::scenario::Cmp::Ne => "!=",
            }
        ),
        Cond::Consistent => "consistent".to_owned(),
        Cond::Rounds { name, .. } => format!("rounds {name} …"),
        Cond::Grid(on) => format!("grid {}", if *on { "on" } else { "off" }),
        Cond::Held(HeldWant::Empty) => "held no".to_owned(),
        Cond::Held(HeldWant::Something) => "held".to_owned(),
        Cond::Held(HeldWant::Contains(substring)) => format!("held {substring}"),
        Cond::Ground { substring, .. } => format!("ground {substring} …"),
        Cond::Box { substring, .. } => format!("box {substring} …"),
        Cond::CorpseShelf { substring, .. } => format!("shelf {substring} …"),
        Cond::Picture { substring, .. } => format!("picture {substring} …"),
        Cond::Scatter { substring, .. } => format!("scatter {substring} …"),
        Cond::GameEnded { raised: false, .. } => "game_ended no".to_owned(),
        Cond::GameEnded {
            raised: true,
            win: None,
        } => "game_ended".to_owned(),
        Cond::GameEnded {
            raised: true,
            win: Some(true),
        } => "game_ended win".to_owned(),
        Cond::GameEnded {
            raised: true,
            win: Some(false),
        } => "game_ended lose".to_owned(),
    }
}

fn on_off(value: bool) -> &'static str {
    if value {
        "on"
    } else {
        "off"
    }
}

/// Таблица тел для `dump bodies` — то, чем сценарист выбирает имена и гексы.
#[must_use]
pub fn bodies_table(snapshot: &WorldSnapshot) -> String {
    let mut lines = vec![format!(
        "камера: pos={:?} hex={:?} ход={:?} экран={:?}\n{:>4} {:<22} {:<12} {:>6} {:<10} {:<10} {:>4} {:>4} {:>6} {:>7} {:>8} {:>5}",
        snapshot.camera_position,
        snapshot.camera_hex,
        snapshot.turn_side,
        snapshot.screen,
        "#",
        "sys_name",
        "display",
        "hex",
        "team",
        "subteam",
        "hp",
        "max",
        "mp",
        "gone",
        "target",
        "spd"
    )];
    for body in &snapshot.bodies {
        lines.push(format!(
            "{:>4} {:<22} {:<12} {:>6} {:<10} {:<10} {:>4} {:>4} {:>6} {:>7} {:>8} {:>5}",
            body.number,
            body.sys_name,
            body.display_name,
            body.hex,
            body.team,
            body.subteam,
            body.hp.map_or(-1, |hp| hp),
            body.max_hp.map_or(-1, |hp| hp),
            body.mp.map_or(-1, |mp| mp),
            body.is_gone,
            body.target.map_or(-1, |target| target as i64),
            body.walk_speed
                .map_or(-1.0, |speed| (speed * 10.0).round() / 10.0),
        ));
    }
    lines.join("\n")
}

fn resolve_path(out_dir: &Path, path: &str) -> PathBuf {
    let candidate = PathBuf::from(path);
    if candidate.is_absolute() {
        candidate
    } else {
        out_dir.join(candidate)
    }
}

fn trace_to_jsonl(trace: &[TraceEvent]) -> String {
    let mut out = String::new();
    for event in trace {
        let line = json::object(&[
            ("tick", json::number(event.tick as i64)),
            ("seconds", json::float(event.seconds)),
            ("kind", json::string(&event.kind)),
            (
                "actor",
                json::optional(event.actor.map(|a| json::number(a as i64))),
            ),
            (
                "target",
                json::optional(event.target.map(|t| json::number(t as i64))),
            ),
            ("data", json::string(&event.data)),
        ]);
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// Проверка парсера, попавшая сюда ради отчёта: ошибки разбора прогонщик печатает сам.
#[must_use]
pub fn parse_error_text(error: &ParseError) -> String {
    error.to_string()
}
