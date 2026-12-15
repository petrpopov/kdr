//! Исполнение сценария шаг за шагом и отчёт прогона.
//!
//! Отчёты: `report.json` (шаги pass/fail, время, итог), `report.html` (то же по-человечески,
//! с контекстом провала) и `trace.jsonl` (вся трасса игры) — всегда; PNG только по команде
//! `screenshot`. Итог печатается в stdout по-русски.
use crate::error::HarnessError;
use crate::host::{Host, LogicCapture, SURFACE, TICK};
use crate::html;
use crate::json;
use crate::scenario::{Cmd, Cond, HeldWant, ParseError, Scenario, Step};
use crate::step::execute_step;
use kdgame::core::cli::LaunchOptions;
use kdgame::level::scene::{GameScene, TraceEvent, WorldSnapshot};
use std::collections::BTreeMap;
use std::fmt::Write as _;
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
    let mut perf = std::env::var("KDR_HARNESS_PERF_MAP")
        .ok()
        .map(LogicCapture::new);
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
            write_perf(out_dir, &outcome, perf.as_ref(), None, false);
            return outcome;
        }
    };
    let rng_seed = rng_seed_of(&scenario);
    let boot_started = perf.as_ref().map(|_| Instant::now());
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
                fatal: Some(error.to_string()),
                event_counts: BTreeMap::new(),
            };
            write_reports(out_dir, &outcome, &[], rng_seed);
            write_perf(out_dir, &outcome, perf.as_ref(), None, false);
            return outcome;
        }
    };
    if let (Some(mut capture), Some(boot_started)) = (perf.take(), boot_started) {
        capture.boot = boot_started.elapsed();
        host.perf = Some(capture);
    }
    let mut ok = true;
    let mut incomplete_wait_ticks = false;
    // Скорость семплирования ожиданий (`set_speed <n>`): проверять условия раз в n тиков.
    let mut sample_every = 1u32;
    for step in &scenario.steps {
        let step_started = Instant::now();
        let wait_started = match step.cmd {
            Cmd::WaitTicks(count) if host.perf.is_some() => Some((host.ticks(), count)),
            _ => None,
        };
        let (step_ok, note) = execute_step(&mut host, step, out_dir, &mut sample_every);
        if let Some((started, count)) = wait_started {
            incomplete_wait_ticks |= perf_wait_was_short(started, host.ticks(), count);
        }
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
    if host.perf.is_some() {
        write_perf(
            out_dir,
            &outcome,
            host.perf.as_ref(),
            host.game(),
            incomplete_wait_ticks,
        );
    }
    outcome
}

fn perf_wait_was_short(before: u64, after: u64, requested: u32) -> bool {
    after - before < u64::from(requested)
}

/// Отдельный машинный артефакт; не часть обычного вердикта сценария.
fn write_perf(
    out_dir: &Path,
    run: &RunOutcome,
    capture: Option<&LogicCapture>,
    game: Option<&GameScene>,
    incomplete_wait_ticks: bool,
) {
    if let Some(capture) = capture {
        if let Err(error) = std::fs::write(
            out_dir.join("perf-logic.json"),
            perf_report(run, capture, game, incomplete_wait_ticks),
        ) {
            eprintln!("kdrport harness: perf-logic.json: {error}");
        }
    }
}

fn perf_report(
    run: &RunOutcome,
    capture: &LogicCapture,
    game: Option<&GameScene>,
    incomplete_wait_ticks: bool,
) -> String {
    let optional_ns =
        |value: Option<Duration>| value.map_or_else(json::null, |d| d.as_nanos().to_string());
    let seed = kdgame::logic::rng::pinned_seed();
    let (rng, snapshot) = game.map_or_else(
        || (json::null(), json::null()),
        |game| {
            let (integer, real) = game.debug_perf_rng();
            (
                format!("[{integer}, {real}]"),
                json::string(&format!("{:?}", game.debug_snapshot())),
            )
        },
    );
    let mut samples = String::with_capacity(capture.samples.len() * 60 + 2);
    samples.push('[');
    for (index, (tick, elapsed_ns)) in capture.samples.iter().enumerate() {
        if index != 0 {
            samples.push(',');
        }
        let _ = write!(
            samples,
            r#"{{"tick":{tick},"phase":"logic","elapsed_ns":{elapsed_ns}}}"#
        );
    }
    samples.push(']');
    let dropped = capture.map_ticks - capture.samples.len() as u64;
    // Quit по-прежнему может завершить обычный сценарий успешно, но такой
    // прогон несравним, если до части заданной нагрузки он не дошёл.
    let all_steps_ran = run.steps_planned == Some(run.steps.len());
    let valid =
        run.ok && all_steps_ran && !incomplete_wait_ticks && capture.map_ticks > 0 && dropped == 0;
    json::object(&[
        ("valid", json::boolean(valid)),
        (
            "incomplete_wait_ticks",
            json::boolean(incomplete_wait_ticks),
        ),
        ("scenario", json::string(&run.name)),
        ("mode", json::string("headless_logic")),
        ("map", json::string(&capture.level)),
        ("dt_ns", TICK.as_nanos().to_string()),
        ("viewport_px", format!("[{}, {}]", SURFACE.0, SURFACE.1)),
        ("arch", json::string(std::env::consts::ARCH)),
        ("os", json::string(std::env::consts::OS)),
        (
            "rayon_num_threads_override",
            std::env::var("RAYON_NUM_THREADS")
                .ok()
                .map_or_else(json::null, |value| json::string(&value)),
        ),
        (
            "seed",
            seed.map_or_else(json::null, |seed| seed.to_string()),
        ),
        ("boot_ns", capture.boot.as_nanos().to_string()),
        ("map_enter_ns", optional_ns(capture.entered)),
        (
            "first_controllable_logic_tick_ns",
            optional_ns(capture.controllable),
        ),
        ("actual_ticks", run.ticks.to_string()),
        ("map_ticks", capture.map_ticks.to_string()),
        ("dropped_samples", dropped.to_string()),
        (
            "final_map",
            game.map_or_else(json::null, |game| json::string(game.debug_level_name())),
        ),
        ("final_rng", rng),
        ("final_world_debug", snapshot),
        ("samples", samples),
    ])
}

#[cfg(test)]
mod perf_tests {
    use super::*;

    #[test]
    fn perf_rejects_empty_series() {
        let run = RunOutcome {
            name: "no map ticks".to_owned(),
            ok: true,
            ticks: 1,
            elapsed: Duration::ZERO,
            steps: vec![],
            steps_planned: Some(0),
            fatal: None,
            event_counts: BTreeMap::new(),
        };
        let report = perf_report(
            &run,
            &LogicCapture::new("missing_map".to_owned()),
            None,
            false,
        );
        assert!(report.contains(r#""map_ticks": 0"#));
        assert!(report.contains(r#""valid": false"#), "{report}");
    }

    #[test]
    fn perf_rejects_an_early_exit_with_remaining_steps() {
        let run = RunOutcome {
            name: "quit before workload".to_owned(),
            ok: true,
            ticks: 2,
            elapsed: Duration::ZERO,
            steps: vec![StepOutcome {
                line_no: 1,
                line: "wait 2 ticks".to_owned(),
                ok: true,
                note: String::new(),
                millis: 0,
                context: None,
            }],
            steps_planned: Some(2),
            fatal: None,
            event_counts: BTreeMap::new(),
        };
        let mut capture = LogicCapture::new("china_town".to_owned());
        capture.samples.push((1, 200));
        capture.map_ticks = 1;
        let report = perf_report(&run, &capture, None, false);
        assert!(report.contains(r#""valid": false"#), "{report}");
    }

    #[test]
    fn perf_rejects_an_early_exit_inside_the_last_wait() {
        let run = RunOutcome {
            name: "quit inside wait".to_owned(),
            ok: true,
            ticks: 15,
            elapsed: Duration::ZERO,
            steps: vec![StepOutcome {
                line_no: 1,
                line: "wait 1000 ticks".to_owned(),
                ok: true,
                note: String::new(),
                millis: 0,
                context: None,
            }],
            steps_planned: Some(1),
            fatal: None,
            event_counts: BTreeMap::new(),
        };
        let mut capture = LogicCapture::new("china_town".to_owned());
        capture.samples.push((11, 200));
        capture.map_ticks = 1;
        let short_wait = perf_wait_was_short(10, run.ticks, 1000);
        assert!(short_wait);
        assert!(!perf_wait_was_short(10, 1010, 1000));
        let report = perf_report(&run, &capture, None, short_wait);
        assert!(
            report.contains(r#""incomplete_wait_ticks": true"#),
            "{report}"
        );
        assert!(report.contains(r#""valid": false"#), "{report}");
    }

    #[test]
    fn perf_accepts_only_complete_series() {
        let run = RunOutcome {
            name: "map ticks".to_owned(),
            ok: true,
            ticks: 2,
            elapsed: Duration::ZERO,
            steps: vec![],
            steps_planned: Some(0),
            fatal: None,
            event_counts: BTreeMap::new(),
        };
        let mut capture = LogicCapture::new("china_town".to_owned());
        capture.samples.push((1, 200));
        capture.map_ticks = 1;
        assert!(perf_report(&run, &capture, None, false).contains(r#""valid": true"#));
        capture.map_ticks += 1;
        let report = perf_report(&run, &capture, None, false);
        assert!(report.contains(r#""dropped_samples": 1"#));
        assert!(report.contains(r#""valid": false"#));
    }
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

fn boot_host(scenario: &Scenario) -> Result<Host, HarnessError> {
    // `KDR_GAME_DIR` (явный выбор), иначе `KDR_REMASTER_DIR` — его кладут в `[env]` cargo, где
    // сам `KDR_GAME_DIR` задавать нельзя (перебил бы выбор игры в окне настроек при `cargo run`).
    let env_path = |name: &str| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let game_dir = match env_path("KDR_GAME_DIR") {
        Some(dir) => dir,
        None => {
            let dir = env_path("KDR_REMASTER_DIR").ok_or(HarnessError::GameDirNotSet)?;
            // Движок (журнал, снимки) ищет корень игры по `KDR_GAME_DIR`: процесс прогонщика
            // один на игру, выставляем его здесь, а не через cargo.
            std::env::set_var("KDR_GAME_DIR", &dir);
            dir
        }
    };
    if !game_dir.is_dir() {
        return Err(HarnessError::GameDirMissing(game_dir));
    }
    // `launch` обязана быть первым шагом — она и есть запуск игры.
    let options = match scenario.steps.first().map(|step| &step.cmd) {
        Some(Cmd::Launch(flags)) => {
            let mut tokens = flags.clone();
            // `-helper` — флаг прогонщика, не игры: окна «Помощника» живут, как в запущенной
            // оболочке (`shell::app::run` зовёт `shell_started`). Без него подсказки молчат, чтобы
            // окна КДР 1.8 не перехватывали ввод чужих сценариев.
            if let Some(index) = tokens.iter().position(|flag| flag == "-helper") {
                tokens.remove(index);
                kdgame::logic::helper::shell_started();
            }
            tokens.push("-headless".to_owned());
            LaunchOptions::from_args(tokens)
        }
        _ => LaunchOptions::default(),
    };
    // Детерминизм: сценарий с `-rngseed` повторим тик в тик; без него остаётся
    // закреплённое зерно библиотеки (НЕ часы, как в оконном запуске).
    if let Some(seed) = options.rng_seed {
        kdgame::logic::rng::pin_seed(Some(seed));
    }
    Ok(Host::boot(&options, game_dir))
}

/// Контекст провала шага — для раскрытого блока HTML-отчёта: последние события трейса
/// по-человечески, состояние мира (экран/ход/тела), подсказка по виду команды.
fn fail_context(host: &Host, step: &Step) -> StepContext {
    let snapshot = host.game().map(GameScene::debug_snapshot);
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

pub(crate) fn cond_text(cond: &Cond) -> String {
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
        Cond::Helper(name) => format!("helper {name}"),
        Cond::CameraAt(hex) => format!("camera at {hex}"),
        Cond::CameraPivot(hex) => format!("camera pivot {hex}"),
        Cond::CameraFliesTo { name } => match name {
            Some(name) => format!("camera flying to body {name}"),
            None => "camera flying".to_owned(),
        },
        Cond::CameraAtBody { name } => format!("camera at body {name}"),
        Cond::CameraSpline(true) => "camera spline".to_owned(),
        Cond::CameraSpline(false) => "camera spline no".to_owned(),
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
        Cond::CursorHint(sub) => format!("cursor hint~{sub}"),
        Cond::CursorKind(kind) => format!("cursor kind {kind}"),
        Cond::CursorNoHint => "cursor nohint".to_owned(),
        Cond::Turn(side) => format!("turn {side}"),
        Cond::Level(name) => format!("level {name}"),
        Cond::Door {
            name,
            open,
            moving,
            phase,
        } => {
            if let Some((cmp, value)) = phase {
                format!("door {name} phase{}{value}", cmp.symbol())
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
        Cond::ScriptHolds { raised: false } => "script_holds no".to_owned(),
        Cond::ScriptHolds { raised: true } => "script_holds".to_owned(),
        Cond::BringQuestion { raised: false } => "bring_question no".to_owned(),
        Cond::BringQuestion { raised: true } => "bring_question".to_owned(),
        Cond::RecruitQuestion { raised: false } => "recruit_question no".to_owned(),
        Cond::RecruitQuestion { raised: true } => "recruit_question".to_owned(),
        Cond::Quest { name, state } => format!("quest {name} {state}"),
        Cond::Money { cmp, value } => format!("money {}{value}", cmp.symbol()),
        Cond::Icons { cmp, value } => format!("icons {}{value}", cmp.symbol()),
        Cond::Rank { name, cmp, value } => format!("rank {name} {}{value}", cmp.symbol()),
        Cond::Counter { name, cmp, value } => format!("counter {name} {}{value}", cmp.symbol()),
        Cond::Stat { name, cmp, value } => format!("stat {name} {}{value}", cmp.symbol()),
        Cond::Widget {
            screen,
            widget,
            substring,
        } => format!("widget {screen} {widget} {substring}"),
        Cond::Consistent => "consistent".to_owned(),
        Cond::Rounds { name, .. } => format!("rounds {name} …"),
        Cond::Grid(on) => format!("grid {}", if *on { "on" } else { "off" }),
        Cond::Held(HeldWant::Empty) => "held no".to_owned(),
        Cond::Held(HeldWant::Something) => "held".to_owned(),
        Cond::Held(HeldWant::Contains(substring)) => format!("held {substring}"),
        Cond::Ground { substring, .. } => format!("ground {substring} …"),
        Cond::Box { substring, .. } => format!("box {substring} …"),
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
