//! Исполнение одного шага сценария: `Cmd` → действие над [`Host`] → заметка для отчёта.
//! Одна функция — одна команда; общий вход — [`execute_step`].
use crate::dsl::{evaluate, Verdict};
use crate::host::{Host, SceneId, SURFACE, TICK};
use crate::runner::{bodies_table, cond_text};
use crate::sandbox::run_sandbox;
use crate::scenario::{Cmd, Cond, Step};
use kdgame::level::scene::GameScene;
use kdgame::shell::scenes::MenuScene;
use std::path::{Path, PathBuf};

/// Провал шага: человеческое объяснение для отчёта.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct StepFailure(pub String);

/// Результат шага: `Ok` — заметка о пройденном шаге, `Err` — причина провала.
pub type StepResult = Result<String, StepFailure>;

/// Занять игровую сцену изменяемо; без неё — провал «`what`, сцена …».
pub(crate) fn game_mut_or<'a>(
    host: &'a mut Host,
    what: &str,
) -> Result<&'a mut GameScene, StepFailure> {
    let scene = host.scene_id();
    host.game_mut()
        .ok_or_else(|| StepFailure(format!("{what}, сцена {scene:?}")))
}

/// То же, что [`game_mut_or`], но только для чтения.
fn game_or<'a>(host: &'a Host, what: &str) -> Result<&'a GameScene, StepFailure> {
    host.game()
        .ok_or_else(|| StepFailure(format!("{what}, сцена {:?}", host.scene_id())))
}

/// Выполнить один шаг. `(пройден, заметка)`.
///
/// `sample_every` — период семплирования условий ожиданий в тиках (`set_speed <n>`):
/// как часто (каждый `n`-й тик) пересчитывать условие `wait screen`/`wait until`.
pub(crate) fn execute_step(
    host: &mut Host,
    step: &Step,
    out_dir: &Path,
    sample_every: &mut u32,
) -> (bool, String) {
    match run_command(host, &step.cmd, out_dir, sample_every) {
        Ok(note) => (true, note),
        Err(StepFailure(note)) => (false, note),
    }
}

fn run_command(host: &mut Host, cmd: &Cmd, out_dir: &Path, sample_every: &mut u32) -> StepResult {
    match cmd {
        Cmd::Launch(_) => Ok("игра запущена (boot без окна)".to_owned()),
        Cmd::SetSpeed(n) => {
            *sample_every = (*n).max(1);
            Ok(format!(
                "условия ожиданий проверяются раз в {} тиков (игровое время не меняется)",
                (*n).max(1)
            ))
        }
        Cmd::ClickUi(name) => click_ui(host, name),
        Cmd::HoverWorld(hex) => hover_world(host, *hex),
        Cmd::HoverBody(name) => hover_body(host, name),
        Cmd::ClickWorld(hex) => click_world(host, *hex),
        Cmd::ClickBody { name, alt } => click_body(host, name, *alt),
        Cmd::ClickObject(name) => click_object(host, name),
        Cmd::ClickShelf(what) => click_shelf(host, what),
        Cmd::ClickIcon(index) => click_icon(host, *index),
        Cmd::ClickScreen(x, y) => {
            host.click_left((f64::from(*x), f64::from(*y)));
            host.tick_frame();
            Ok(format!("сырой клик в ({x}, {y})"))
        }
        Cmd::Press(key) => {
            host.press_key(*key);
            host.tick_frame();
            Ok(format!("клавиша {key:?} нажата и отпущена"))
        }
        Cmd::KeyHold { code, pressed } => Ok(key_hold(host, *code, *pressed)),
        Cmd::Wheel(units) => {
            host.wheel(*units);
            host.tick_frame();
            Ok(format!("колесо на {units}"))
        }
        Cmd::WaitTicks(n) => {
            host.tick_n(*n);
            Ok(format!(
                "промотано {n} тиков (≈{:.1} с игрового времени, всего {})",
                f64::from(*n) * TICK.as_secs_f64(),
                host.ticks()
            ))
        }
        Cmd::WaitScreen { name, timeout } => wait_screen(host, name, *timeout, *sample_every),
        Cmd::WaitUntil { cond, timeout } => wait_until(host, cond, *timeout, *sample_every),
        Cmd::Expect(cond) => match evaluate(host, cond) {
            Verdict::Pass => Ok(format!("`{}` — истина", cond_text(cond))),
            Verdict::Fail(note) => {
                Err(StepFailure(format!("`{}` — ложь: {note}", cond_text(cond))))
            }
        },
        Cmd::Sandbox(cmd) => run_sandbox(host, cmd),
        Cmd::EndTurn => end_turn(host),
        Cmd::DumpBodies => dump_bodies(host),
        Cmd::DumpObjects => dump_objects(host),
        Cmd::DumpCursor => dump_cursor(host),
        Cmd::DumpTrade => dump_trade(host),
        Cmd::DumpTrace(n) => Ok(dump_trace(host, *n)),
        Cmd::DumpExits => dump_exits(host),
        // п.4 аудита 28.09: слои тактических меток текущего кадра (path/front/joint/land).
        Cmd::DumpLayers => dump_layers(host),
        Cmd::Screenshot(path) => {
            let path = resolve_path(out_dir, path);
            match host.screenshot(&path) {
                Ok(()) => Ok(format!("снимок: {}", path.display())),
                Err(error) => Err(StepFailure(error.to_string())),
            }
        }
        Cmd::SkipFilm => {
            if host.skip_film() {
                Ok(format!(
                    "ролик промотан, сцена теперь {:?}",
                    host.scene_id()
                ))
            } else {
                Err(StepFailure(format!(
                    "ролика нет — сцена {:?}",
                    host.scene_id()
                )))
            }
        }
    }
}

/// Точка экрана под гексом: проекция + проверка, что она в кадре.
fn world_point(host: &Host, hex: u32) -> Result<(f64, f64), StepFailure> {
    let Some(point) = host.world_hex_to_screen(hex) else {
        return Err(StepFailure(format!(
            "гекс {hex} не проецируется на экран (сцена {:?})",
            host.scene_id()
        )));
    };
    if point.0 < 0.0
        || point.1 < 0.0
        || point.0 >= f64::from(SURFACE.0)
        || point.1 >= f64::from(SURFACE.1)
    {
        return Err(StepFailure(format!(
            "гекс {hex} вне кадра ({point:?}) -- камера смотрит в другое место карты"
        )));
    }
    Ok(point)
}

fn hover_world(host: &mut Host, hex: u32) -> StepResult {
    let point = world_point(host, hex)?;
    host.move_mouse(point);
    host.tick_frame();
    Ok(format!("курсор наведён на гекс {hex} -> ({point:?})"))
}

/// Высота наведения `hover body` над ногами: середина корпуса человека.
const BODY_AIM_HEIGHT: f32 = 1.0;

fn hover_body(host: &mut Host, name: &str) -> StepResult {
    let Some(number) = host.body_name_number(name) else {
        return Err(StepFailure(format!(
            "тело под `{name}` не найдено среди живых"
        )));
    };
    // Тело вне кадра — камера над его гексом (как `sandbox camera_to`), затем снова проекция.
    let on_screen = |point: (f64, f64)| {
        point.0 >= 0.0
            && point.1 >= 0.0
            && point.0 < f64::from(SURFACE.0)
            && point.1 < f64::from(SURFACE.1)
    };
    if !host
        .body_to_screen_at(number, BODY_AIM_HEIGHT)
        .is_some_and(on_screen)
    {
        let hex = host
            .game()
            .and_then(|game| game.try_body(number))
            .map(|placement| placement.hex);
        if let (Some(hex), Some(game)) = (hex, host.game_mut()) {
            game.debug_camera_to(hex);
        }
        host.tick_frame();
    }
    let Some(point) = host
        .body_to_screen_at(number, BODY_AIM_HEIGHT)
        .filter(|point| on_screen(*point))
    else {
        return Err(StepFailure(format!(
            "тело #{number} не проецируется на экран"
        )));
    };
    host.move_mouse(point);
    host.tick_frame();
    Ok(format!(
        "курсор наведён на тело #{number} `{name}` -> ({point:?})"
    ))
}

fn click_world(host: &mut Host, hex: u32) -> StepResult {
    let point = world_point(host, hex)?;
    host.click_left(point);
    host.tick_frame();
    Ok(format!("клик по миру: гекс {hex} -> ({point:?})"))
}

fn click_object(host: &mut Host, name: &str) -> StepResult {
    let game = game_mut_or(host, "объект кликается в игре")?;
    let level = game.debug_level_name().to_owned();
    if !game.debug_click_object(name) {
        return Err(StepFailure(format!(
            "объект {name:?} на уровне {level:?} не найден"
        )));
    }
    host.tick_frame();
    Ok(format!(
        "клик по объекту {name:?} (курсор на гексе размещения, менеджер по кадровой цепочке)"
    ))
}

fn click_shelf(host: &mut Host, what: &str) -> StepResult {
    let game = game_mut_or(host, "полка живёт в игре")?;
    if !game.debug_click_ground_item(what) {
        return Err(StepFailure(format!(
            "на нижней полке листа персонажа нет предмета {what:?} (лист не открыт?)"
        )));
    }
    host.tick_frame();
    Ok(format!("щелчок по предмету полки {what:?}"))
}

fn click_icon(host: &mut Host, index: u32) -> StepResult {
    let game = game_mut_or(host, "значки ищутся в игре")?;
    let rect = game.debug_enemy_icon_rect(index as usize, SURFACE.0 as i32, SURFACE.1 as i32);
    let Some([left, top, right, bottom]) = rect else {
        return Err(StepFailure(format!("значка #{index} в этом кадре нет")));
    };
    let center = (f64::from(left + right) / 2.0, f64::from(top + bottom) / 2.0);
    host.click_left(center);
    // Увести курсор с кромки ДО кадра. Значки висят у краёв экрана (ряд техники — по верху,
    // колонка врагов — у правого края), и краевой скролл первого же кадра отменил бы полёт
    // камеры двойного клика (`Camera::update` гасит полёт любым вводом).
    host.move_mouse((f64::from(SURFACE.0) / 2.0, f64::from(SURFACE.1) / 2.0));
    host.tick_frame();
    Ok(format!("клик по значку #{index} в {center:?}"))
}

fn key_hold(host: &mut Host, code: winit::keyboard::KeyCode, pressed: bool) -> String {
    host.key(
        code,
        if pressed {
            winit::event::ElementState::Pressed
        } else {
            winit::event::ElementState::Released
        },
    );
    host.tick_frame();
    format!(
        "клавиша {code:?} {}",
        if pressed {
            "зажата"
        } else {
            "отпущена"
        }
    )
}

/// `wait screen`: тикать, пока сцена/экран не станет `имя`.
fn wait_screen(host: &mut Host, name: &str, timeout: u32, sample_every: u32) -> StepResult {
    let mut used = 0u32;
    loop {
        // Проверка условия — раз в `sample_every` тиков; на границе таймаута
        // пересчитываем обязательно, чтобы не пропустить исполнение.
        if used.is_multiple_of(sample_every) || used >= timeout {
            let cond = Cond::Screen {
                name: name.to_owned(),
                present: true,
            };
            if let Verdict::Pass = evaluate(host, &cond) {
                let waited = if used == 0 {
                    format!("экран `{name}` уже открыт")
                } else {
                    format!("дождались экрана `{name}` за {used} тиков")
                };
                return Ok(format!("{waited} (тик {})", host.ticks()));
            }
        }
        if used >= timeout || host.finished() {
            return Err(StepFailure(format!(
                "экрана `{name}` не дождались за {timeout} тиков; сейчас {:?}",
                host.scene_id()
            )));
        }
        host.tick_frame();
        used += 1;
    }
}

/// `wait until`: тикать, пока условие не станет истиной.
fn wait_until(host: &mut Host, cond: &Cond, timeout: u32, sample_every: u32) -> StepResult {
    let mut used = 0u32;
    loop {
        if used.is_multiple_of(sample_every) || used >= timeout {
            if let Verdict::Pass = evaluate(host, cond) {
                let waited = if used == 0 {
                    format!("условие `{}` уже исполнено", cond_text(cond))
                } else {
                    format!("условие `{}` исполнилось за {used} тиков", cond_text(cond))
                };
                return Ok(format!("{waited} (тик {})", host.ticks()));
            }
        }
        if used >= timeout || host.finished() {
            let why = match evaluate(host, cond) {
                Verdict::Fail(note) => note,
                Verdict::Pass => String::new(),
            };
            return Err(StepFailure(format!(
                "условие `{}` не исполнилось за {timeout} тиков: {why}",
                cond_text(cond)
            )));
        }
        host.tick_frame();
        used += 1;
    }
}

fn end_turn(host: &mut Host) -> StepResult {
    let game = game_mut_or(host, "ход сдаётся в игре")?;
    game.debug_end_turn();
    host.tick_frame();
    Ok("ход передан (debug_end_turn)".to_owned())
}

fn dump_bodies(host: &Host) -> StepResult {
    let game = game_or(host, "тела печатаются в игре")?;
    let snapshot = game.debug_snapshot();
    eprintln!("{}", bodies_table(&snapshot));
    Ok(format!(
        "тел в снимке: {} (напечатано в stderr)",
        snapshot.bodies.len()
    ))
}

fn dump_objects(host: &Host) -> StepResult {
    let game = game_or(host, "объекты печатаются в игре")?;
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
    Ok(format!("напечатано {} объектов", rows.len()))
}

fn dump_cursor(host: &mut Host) -> StepResult {
    let game = game_mut_or(host, "курсор живёт в игре")?;
    let note = game.debug_cursor_pick_note(SURFACE.0 as i32, SURFACE.1 as i32);
    Ok(format!("пик под курсором: {note}"))
}

fn dump_trade(host: &Host) -> StepResult {
    let game = game_or(host, "торговля живёт в игре")?;
    let overview = game.debug_trade_overview();
    let messages: Vec<String> = game
        .debug_messages()
        .iter()
        .rev()
        .take(5)
        .map(ToString::to_string)
        .collect();
    let tab = game.debug_trade_tab_stock();
    let selected = game.debug_trade_selected_description();
    eprintln!(
        "торговля (партнёр, прилавок, кошелёк): {overview:?}; товар вкладки: {tab:?}; \
         выделенный товар: {selected:?}; сообщения экрана: {messages:?}"
    );
    Ok(format!("{overview:?} вкладка={tab:?} товар={selected:?}"))
}

fn dump_trace(host: &Host, n: usize) -> String {
    let trace = host.trace();
    let tail: Vec<String> = trace
        .iter()
        .rev()
        .take(n)
        .map(|event| {
            format!(
                "tick={} {} actor={:?} target={:?} {}",
                event.tick, event.kind, event.actor, event.target, event.data
            )
        })
        .collect();
    eprintln!("последние {} событий трассы:\n{}", n, tail.join("\n"));
    format!("событий в трассе: {}", trace.len())
}

fn dump_exits(host: &Host) -> StepResult {
    let game = game_or(host, "зоны выхода живут в игре")?;
    let exits = game.debug_exit_hexes();
    if exits.is_empty() {
        eprintln!(
            "зон выхода на карте {:?} нет (нет ни одной `Joint`-маски)",
            game.debug_level_name()
        );
        return Err(StepFailure("на карте нет зон выхода".to_owned()));
    }
    for (slot, hexes) in &exits {
        eprintln!(
            "зона выхода {slot}: {} гексов, первые: {:?}",
            hexes.len(),
            &hexes[..hexes.len().min(8)]
        );
    }
    Ok(format!(
        "зон выхода: {} ({})",
        exits.len(),
        exits
            .iter()
            .map(|(slot, hexes)| format!("слот {slot} -> {} гексов", hexes.len()))
            .collect::<Vec<_>>()
            .join("; ")
    ))
}

fn dump_layers(host: &mut Host) -> StepResult {
    let game = game_mut_or(host, "слои живут в игре")?;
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
    Ok(format!(
        "path={path} front={front} joint={joint} land={land}{gpu}"
    ))
}

fn click_ui(host: &mut Host, name: &str) -> StepResult {
    match host.scene_id() {
        SceneId::Game => click_game_widget(host, name),
        SceneId::Menu(_) => click_menu_button(host, name),
        other => Err(StepFailure(format!(
            "меню или игра ждались, а сцена {other:?}"
        ))),
    }
}

/// Клик по виджету HUD или открытого экрана игры.
fn click_game_widget(host: &mut Host, name: &str) -> StepResult {
    let rect = host.game_mut().and_then(|game| {
        game.debug_interface_widget_rect(name, SURFACE.0 as i32, SURFACE.1 as i32)
    });
    let Some([left, top, right, bottom]) = rect else {
        return Err(StepFailure(format!(
            "виджета `{name}` нет ни в HUD, ни на открытом экране"
        )));
    };
    let center = (f64::from(left + right) / 2.0, f64::from(top + bottom) / 2.0);
    host.click_left(center);
    host.tick_frame();
    Ok(format!("клик по `{name}` в {center:?}"))
}

/// Клик по кнопке формы меню.
fn click_menu_button(host: &mut Host, name: &str) -> StepResult {
    let buttons = host.menu_mut().map(MenuScene::buttons);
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
        return Err(StepFailure(format!(
            "кнопки `{name}` нет; живые кнопки формы: {names:?}"
        )));
    };
    let center = host.logical_to_physical(((rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2));
    host.click_left(center);
    host.tick_frame();
    Ok(format!("клик по кнопке `{name}` в {center:?}"))
}

fn click_body(host: &mut Host, name: &str, alt: bool) -> StepResult {
    let Some(number) = host.body_name_number(name) else {
        return Err(StepFailure(format!(
            "тело под `{name}` не найдено среди живых"
        )));
    };
    let Some(point) = host.body_to_screen(number) else {
        return Err(StepFailure(format!(
            "тело #{number} не проецируется на экран"
        )));
    };
    if point.0 < 0.0
        || point.1 < 0.0
        || point.0 >= f64::from(SURFACE.0)
        || point.1 >= f64::from(SURFACE.1)
    {
        return Err(StepFailure(format!(
            "тело #{number} вне кадра ({point:?}) -- сфокусируй камеру: `sandbox select {name}` + `press Space`"
        )));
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
    Ok(format!(
        "клик по телу #{number} (`{name}`) в {point:?}{}",
        if alt { " с Alt" } else { "" }
    ))
}

fn resolve_path(out_dir: &Path, path: &str) -> PathBuf {
    let candidate = PathBuf::from(path);
    if candidate.is_absolute() {
        candidate
    } else {
        out_dir.join(candidate)
    }
}
