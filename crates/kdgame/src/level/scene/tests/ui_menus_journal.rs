//! Тесты сцены: внутриигровое меню, журнал, клики по экранам.

use super::*;

/// Выдвижная лента. Три ступени `GameScreen::MessageWindow`:
/// конструктор `sub_463200` оставляет окно утопленным (`f24 = f22`), первый же пост
/// `sub_56E350` поднимает его на пол-окна (7 строк), правый столбик и `Num ±` ходят
/// полушагами с клампами (`sub_464BA0`/`sub_4647A0`), а стрелки самого листа крутят текст
/// ПОСТРОЧНО (`sub_465BD0`: `+220`, шаг 1). Новая строка прижимает читателя к свежим
/// (`sub_464590`: `+220` с кодом 3) — сценарий владельца: после катсцены строка
/// «Синдикат - Игрок - враги» вытеснялась из окна, стрелки листают её обратно.
#[test]
fn the_message_pane_draws_out_walks_two_steps_and_scrolls_by_line() {
    let Some(mut scene) = real_level("h_sandbox") else {
        return;
    };
    scene.debug_clear_messages();
    use crate::level::hud::HudAction;
    let window = |scene: &GameScene| -> Vec<String> { scene.debug_message_window().to_vec() };

    // Утопленная лента показывает ничего — и первый же пост поднимает её на пол-окна.
    assert_eq!(scene.debug_message_extent(), "hidden");
    assert!(window(&scene).is_empty());
    for i in 0..20 {
        scene.post_message(format!("строка {i}"));
    }
    assert_eq!(scene.debug_message_extent(), "half");
    // Полёт `sub_467620`: 132 px / 144.96 px/s ≈ 0.91 c. Кадр прогона — 50 мс
    // (7.248 px/кадр): первый кадр — начало пути (лист ещё почти утоплен), после 19
    // кадров — полная пол-лента.
    assert_eq!(scene.debug_message_extent_px(), 0, "лёт ещё не начался");
    kdr112_run_frames(&mut scene, 1);
    assert!(
        (1..132).contains(&scene.debug_message_extent_px()),
        "первый шаг полёта, а не мгновенная ступень"
    );
    kdr112_run_frames(&mut scene, 18);
    assert_eq!(scene.debug_message_extent_px(), 132, "пол-окна доплыло");
    assert_eq!(
        window(&scene),
        (13..20).map(|i| format!("строка {i}")).collect::<Vec<_>>(),
        "пол-окна = 7 строк, прижато к свежим"
    );

    // Верхняя зона правого столбика / `Num +`: полшага к развёрнутому — все 16 строк.
    scene.run_hud_action(HudAction::ExpandMessages);
    assert_eq!(scene.debug_message_extent(), "open");
    assert_eq!(
        window(&scene),
        (4..20).map(|i| format!("строка {i}")).collect::<Vec<_>>()
    );
    scene.run_hud_action(HudAction::ExpandMessages);
    assert_eq!(
        scene.debug_message_extent(),
        "open",
        "кламп f21: выше развёрнутого ступени нет"
    );

    // Нижняя зона / `Num −`: полшага вниз — снова пол-окна, ещё полшага — утоплена.
    scene.run_hud_action(HudAction::CollapseMessages);
    assert_eq!(scene.debug_message_extent(), "half");
    assert_eq!(
        window(&scene),
        (13..20).map(|i| format!("строка {i}")).collect::<Vec<_>>()
    );
    scene.run_hud_action(HudAction::CollapseMessages);
    assert_eq!(scene.debug_message_extent(), "hidden");
    assert!(window(&scene).is_empty(), "утопленная лента пуста");
    scene.run_hud_action(HudAction::CollapseMessages);
    assert_eq!(
        scene.debug_message_extent(),
        "hidden",
        "кламп f22: ниже утопленного ступени нет"
    );

    // Обратно вверх из утопленной — снова рабочая пол-лента.
    scene.run_hud_action(HudAction::ExpandMessages);
    assert_eq!(scene.debug_message_extent(), "half");

    // Построчный скролл: 20 − 7 = 13 строк до самых старых, кламп за потолком.
    for _ in 0..13 {
        scene.run_hud_action(HudAction::ScrollMessagesUp);
    }
    assert_eq!(
        window(&scene),
        (0..7).map(|i| format!("строка {i}")).collect::<Vec<_>>()
    );
    scene.run_hud_action(HudAction::ScrollMessagesUp);
    assert_eq!(
        window(&scene).first().map(String::as_str),
        Some("строка 0"),
        "кламп: за самые старые не уйти"
    );

    // Новая строка ПРИЖИМАЕТ читателя к свежим (`sub_464590`), откуда бы он ни листал.
    scene.post_message("строка 20");
    assert_eq!(
        window(&scene).last().map(String::as_str),
        Some("строка 20"),
        "scroll сброшен — окно на самых свежих"
    );
    // Вниз — снова по строке, до упора в свежие.
    for _ in 0..10 {
        scene.run_hud_action(HudAction::ScrollMessagesDown);
    }
    assert_eq!(
        window(&scene),
        (14..21).map(|i| format!("строка {i}")).collect::<Vec<_>>(),
        "кламп: ниже свежих не уйти"
    );
}

/// Точка, где HUD отвечает `HudHit::Monitor(panel)` — тот же «сначала разложи, потом скан»,
/// что и [`Self::find_widget_point`].
fn find_monitor_point(hud: &crate::level::hud::Hud, panel: usize) -> Option<(i32, i32)> {
    let mut point = None;
    'scan: for y in (0..600).step_by(4) {
        for x in (0..800).step_by(4) {
            if matches!(hud.hit_test(x, y), Some(crate::level::hud::HudHit::Monitor(index)) if index == panel)
            {
                point = Some((x, y));
                break 'scan;
            }
        }
    }
    point
}

/// `sub_4654D0` код 2 (отпускание ПКМ, `0x70DA64`) → `sub_56E0A0` case 2 → `sub_550850`:
/// отпущенная над ПАНЕЛЬЮ БОЙЦА правая кнопка открывает инвентарь ЭТОГО бойца. Выделение
/// порт меняет сам (инвентарь порта привязан к выделенному) — см. док
/// [`GameScene::handle_hud_right_click`].
#[test]
fn a_right_button_released_over_a_squad_panel_opens_that_fighters_inventory() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let rows = scene.hud_state().monitors;
    assert!(
        !rows.is_empty(),
        "h_house must put a body in the squad stack"
    );
    let target = rows[0].body;
    // Снять выделение Esc-каскадом: панель обязана открыть инвентарь ИМЕННО своего бойца,
    // а не того, кто был выделен до клика (его просто нет).
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert_eq!(scene.selected(), None, "Esc clears the selection");

    lay_out_hud_for_clicks(&mut scene);
    let (x, y) = find_monitor_point(scene.hud.as_ref().expect("h_house builds a HUD"), 0)
        .expect("panel 0 must be hit-testable at 800x600");
    scene.frame_size = (800, 600);
    scene.cursor_screen = Some((x as f32, y as f32));
    scene.on_event(right_mouse_event(true), &mut ctx);
    scene.on_event(right_mouse_event(false), &mut ctx);

    assert_eq!(
        scene.selected(),
        Some(target),
        "ПКМ по панели выделяет бойца этой панели"
    );
    assert_eq!(
        scene.screens.current(),
        crate::logic::screens::GameScreenState::Inventory,
        "и открывает его инвентарь (sub_56E0A0 case 2 -> sub_550850)"
    );
}

/// The screen rectangles of the mode-1 buttons, straight out of `OptionsScreen.txt` plus the
/// dialog's own `((800-471)/2, (600-420)/2) = (164, 90)` offset. Written out rather than asked
/// of the dialog, so a change to either the table or the centring shows up here as a failure
/// instead of being followed silently.
const BACK_BUTTON: (i32, i32) = (164 + 163, 90 + 397);

const EXIT_BUTTON: (i32, i32) = (164 + 311, 90 + 397);

/// ⛔ B3 review fix: a camera key held when the menu opens must not stick.
///
/// The overlay swallows both edges of every key (`Self::pump_ingame_menu`), so the `Released`
/// edge of a key that was already down when `M` was pressed never reached `PressedKeys::set` --
/// and [`GameScene::drive_camera_input`] runs ABOVE the pause in [`GpuScene::tick`]. The camera
/// therefore drove for as long as the menu was up and went on driving after it closed, until
/// the player pressed and released that same key again. [`GameScene::open_ingame_menu`] now
/// drops the held set, which is what the original gets for free from DirectInput's own live
/// `byte_70DC88`.
///
/// Both sides are measured: the very same key sequence without a menu really does move the
/// camera, so a green test here cannot mean "the camera never moves at all".
#[test]
fn a_camera_key_released_under_the_open_menu_does_not_stay_stuck() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);
    // Dead centre: the edge scroll is a second, independent way for the camera to move
    // (`camera_input::camera_commands` step 3) and it must not be what this test measures.
    scene.cursor_screen = Some((400.0, 300.0));
    let frame = Duration::from_millis(16);

    // The opening camera move (`squad_introduced`) is a FLIGHT (`Cameraman::MoveTo`, 0.2 s), so
    // it takes more than one frame to land.
    //
    // D2: it is no longer the only thing moving this camera. `h_house` is the map the shipped
    // campaign opens on, and `__sys.act:45`'s `first_scene_act` really drives the view now — two
    // `camfocus` flights of 0.5 s each and a `camfollow`, spread over ~2.5 s of scripted time.
    // "Idle" therefore means "the act queue has run dry AND nothing is in the air", not "40
    // frames have passed"; waiting a fixed number of frames instead would make this test a
    // stopwatch race against the campaign.
    //
    // D1 raised the bound from 1200 to 4000, and the number is MEASURED, not guessed: with
    // `run`/`runz` finally walking bodies instead of finishing instantly, the opening scene
    // settles after 1610 frames (16 ms each, so ~26 s of scripted time -- three runs plus
    // `wait(1) + wait(1) + wait(3)`). 1200 cut it off mid-walk. The bound stays finite on
    // purpose: it is what turns "the scene hangs" into a failure instead of a hang.
    //
    // E1 добавила сюда нажатие: сцена теперь ГОВОРИТ, и каждая реплика ждёт игрока
    // (`PoL::SayAct` не возвращается из своего `update`, пока открыто окно). Без этого цикл
    // упирался бы в первую же реплику — что и есть доказательство, что окно работает.
    for _ in 0..4000 {
        scene.tick(frame, &mut ctx);
        if scene.say_line().is_some() {
            scene.on_event(key_event(KeyCode::Space, true), &mut ctx);
        }
        let quiet = crate::logic::pol::runtime::peek(|campaign| campaign.queue().is_empty())
            .unwrap_or(true);
        if quiet && !scene.camera.is_flying() {
            break;
        }
    }
    assert!(
        crate::logic::pol::runtime::peek(|campaign| campaign.queue().is_empty()).unwrap_or(true),
        "the opening scene never finished -- the measurement below would race it"
    );
    let idle = scene.camera.pose();
    scene.tick(frame, &mut ctx);
    assert_eq!(
        scene.camera.pose(),
        idle,
        "an idle level must not move its own camera -- otherwise nothing below measures keys"
    );

    // Side one: with no menu in the way the key drives the camera, and releasing it stops.
    scene.on_event(key_event(KeyCode::ArrowUp, true), &mut ctx);
    scene.tick(frame, &mut ctx);
    let driven = scene.camera.pose();
    assert_ne!(driven, idle, "`ArrowUp` must pan the camera");
    scene.on_event(key_event(KeyCode::ArrowUp, false), &mut ctx);
    scene.tick(frame, &mut ctx);
    assert_eq!(scene.camera.pose(), driven, "the release must stop the pan");

    // Side two: the same key, held across the menu opening.
    scene.on_event(key_event(KeyCode::ArrowUp, true), &mut ctx);
    scene.on_event(key_event(KeyCode::KeyM, true), &mut ctx);
    assert!(scene.options.is_some(), "`M` opens the menu");
    let under_menu = scene.camera.pose();
    scene.tick(frame, &mut ctx);
    scene.tick(frame, &mut ctx);
    assert_eq!(
        scene.camera.pose(),
        under_menu,
        "the camera must not drive while the menu is up"
    );

    // The release lands on the overlay and is swallowed -- exactly what used to leave the key
    // latched. Then `Esc` closes the menu and the level is live again.
    scene.on_event(key_event(KeyCode::ArrowUp, false), &mut ctx);
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(scene.options.is_none(), "`Esc` closes the menu");
    let after_close = scene.camera.pose();
    scene.tick(frame, &mut ctx);
    scene.tick(frame, &mut ctx);
    assert_eq!(
        scene.camera.pose(),
        after_close,
        "...and must not drive after it closes either"
    );
    // ...and the level is not simply frozen: a fresh press still works.
    scene.on_event(key_event(KeyCode::ArrowUp, true), &mut ctx);
    scene.tick(frame, &mut ctx);
    assert_ne!(
        scene.camera.pose(),
        after_close,
        "a key pressed after the menu closed must still drive the camera"
    );
}

/// **The pause**, measured on two independent counters and on both sides.
///
/// * [`GameScene::clock_seconds`] ≙ `dword_70D960`, the accumulator every animation, effect and
///   halo samples;
/// * [`GameScene::turn_counter`], bumped once per `TurnEvent::Started`, i.e. once per turn the
///   ring hands on. With `autoturn` the player's turn is returned every frame, so a running
///   level cycles turns as fast as it ticks — and a paused one cannot cycle at all. That is
///   literally what `FormMgr::pump` reports upward as `*out = 0`, «ход не завершён».
#[test]
fn the_open_menu_freezes_the_clock_and_the_turn_ring_but_not_the_frame() {
    // Пауза меню меряется на пустой очереди — иначе после закрытия меню гейт
    // хода держал бы кольцо до конца вступительной сцены ([`install_triggerless_campaign`]).
    install_triggerless_campaign();
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.set_clock_seconds(0.0);
    // ⚠️ Opened BEFORE `autoturn` is switched on, on purpose: `autoturn` hands the player's turn
    // straight to a computer side, and a computer turn raises the hidden-movement curtain --
    // over which `open_ingame_menu` deliberately refuses to open at all.
    scene.open_ingame_menu();
    assert!(scene.options.is_some());
    scene.autoturn = true;
    let frozen_turns = scene.turn_counter;

    // Paused: neither counter moves, however many frames go by -- and the scene still asks to
    // be drawn, because the world around the 471×420 frame keeps rendering.
    for _ in 0..4 {
        assert!(matches!(
            scene.tick(Duration::from_millis(250), &mut ctx),
            SceneCmd::Redraw
        ));
    }
    assert_eq!(scene.clock_seconds, 0.0);
    assert_ne!(scene.clock_seconds, 1.0, "four 250 ms frames went nowhere");
    assert_eq!(scene.turn_counter, frozen_turns);

    // ...and closing it starts both again, from exactly where they stopped.
    scene.close_ingame_menu();
    assert!(matches!(
        scene.tick(Duration::from_millis(250), &mut ctx),
        SceneCmd::Redraw
    ));
    assert_eq!(scene.clock_seconds, 0.25);
    assert!(
        scene.turn_counter > frozen_turns,
        "a running level with `autoturn` hands the turn on every frame"
    );
}

// Конец игры: гейт хода (sub_510260) и модальное окно поражения (режим 2).

/// Прямоугольники кнопок режима 2 — та же таблица `OptionsScreen.txt` и тот же оффсет
/// `(164, 90)`, что у [`BACK_BUTTON`]/[`EXIT_BUTTON`]: `ok` и `back` делят один регион
/// `118,378,209,416`, `cancel` и `exit` — `265,378,357,416`. Выписаны отдельно, чтобы правка
/// таблицы или оффсета вспыхнула здесь, а не молча увела клик.
const MODE2_OK_BUTTON: (i32, i32) = (164 + 163, 90 + 397);

/// `ok` режима 2 («загрузись или уходи») — это «грузить выбранный
/// слот» ([`OptionsOutcome::LoadSlot`]): с выбранным слотом уровень СНОСИТСЯ и строится
/// заново из сейва — смена сцены приходит ПРЯМО из отпускания кнопки (тот же приём, что
/// у «да» в вопросе выхода). Без выбора — отказ на панели, уровень жив.
#[test]
fn the_mode_2_ok_loads_the_selected_slot_and_tears_the_level_down() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    crate::logic::pol::world::ScriptWorld::end_game(&mut scene, false);
    scene.set_clock_seconds(0.0);

    // Без выбора: `ok` отказывает (≙ `sub_47E850` «пустое имя»), сцены не сменилось.
    let command = click_interface(&mut scene, &mut ctx, MODE2_OK_BUTTON.0, MODE2_OK_BUTTON.1);
    assert!(
        !matches!(command, SceneCmd::Switch(_)),
        "`ok` без выбранного слота обязан отказать, а не сносить уровень"
    );
    let error = scene
        .options
        .as_ref()
        .and_then(crate::shell::options_screen::OptionsScreenView::saveload_error)
        .expect("отказ обязан остаться на панели");
    assert_eq!(error, "Слот не выбран.");

    // С выбранным слотом: минимальный (волна-1-стиль, куски сцен — `None`) сейв
    // `h_house` в save0 → сцена сносится лоадом. Кампания — без триггеров, чтобы
    // свежая сборка не тащила длинную вступительную сцену.
    install_triggerless_campaign();
    let data = crate::logic::saves::SaveData {
        header: crate::logic::saves::SaveHeader {
            magic: crate::logic::saves::SAVE_MAGIC,
            format_version: crate::logic::saves::SAVE_FORMAT_VERSION,
            level: String::from("h_house"),
            episode: 0,
            phase: 0,
            unix_time: 0,
        },
        campaign: None,
        pol: None,
        purse: None,
        handbook: None,
        levels_visited: None,
        entities: None,
        kills: None,
        doors: None,
        camera: None,
        depot: None,
        turn_current: None,
        squad: None,
        rng: None,
        ground: None,
        hacked_vehicles: None,
        door_phases: None,
    };
    let dir = std::env::temp_dir().join(format!("kdr-mode2-ok-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("saves")).expect("saves dir");
    scene.debug_set_saves_dir(dir.clone());
    crate::logic::saves::save_to_file(
        crate::logic::saves::slot_path(&dir, crate::logic::saves::SaveSlot::Zero),
        &data,
    )
    .expect("write save0");
    if let Some(view) = scene.options.as_mut() {
        let rows = crate::logic::saves::slot_rows(&dir, &scene.assets);
        view.refresh_save_slots(rows.to_vec());
        let [l, t, r, b] = view.slot_row_rect(0, 800, 600).expect("строка save0");
        click_interface(&mut scene, &mut ctx, (l + r) / 2, (t + b) / 2);
    }
    let command = click_interface(&mut scene, &mut ctx, MODE2_OK_BUTTON.0, MODE2_OK_BUTTON.1);
    assert!(
        matches!(command, SceneCmd::Switch(_)),
        "`ok` режима 2 с выбранным слотом обязан снести уровень лоадом"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `Esc` ПОД окном режима 2 — тот же снос уровня уходом в главное меню
/// (разведка: «`Esc` → снос `GameScreen` → главное меню»), а не «закрыть и вернуться» —
/// возвращаться некуда, игра кончена. В режиме 1 `Esc` по-прежнему просто закрывает окно.
#[test]
fn the_mode_2_escape_tears_the_level_down_while_mode_1_escape_still_closes() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);

    // Режим 1: `Esc` закрывает меню, уровень живёт (прежнее поведение, не тронуто).
    scene.open_ingame_menu();
    let command = scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(
        scene.options.is_none(),
        "режим 1: `Esc` просто закрывает окно"
    );

    // Режим 2: `Esc` сносит уровень.
    crate::logic::pol::world::ScriptWorld::end_game(&mut scene, false);
    let command = scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(
        matches!(command, SceneCmd::Switch(_)),
        "режим 2: `Esc` обязан увести в главное меню"
    );
}

/// `back` (`+120`) is `controller->slot1()` and nothing else: the level comes back, unchanged.
#[test]
fn the_back_button_closes_the_menu_and_returns_to_the_level() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.open_ingame_menu();
    assert!(scene.options.is_some());

    let command = click_interface(&mut scene, &mut ctx, BACK_BUTTON.0, BACK_BUTTON.1);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(!matches!(command, SceneCmd::Switch(_)));
    assert!(scene.options.is_none(), "`back` closes the menu");
    assert_eq!(scene.level_name, "h_house", "and stays on the level");
}

/// ⛔ **P0**: the same `back`, driven the way a HAND drives it — the cursor moves between the
/// press and the release.
///
/// [`click_interface`] above pokes `cursor_screen` and sends the two button edges with nothing
/// in between, which is a gesture no player can make: a real mouse always reports a
/// `CursorPosition` or two while the button is down. That path used to hand the dialog a
/// hard-coded "button up" (`OptionsScreenView::on_mouse_move(x, y)`), which dropped the pressed
/// button back to `Hover` — and `Hotspot::on_release` fires out of `Pressed` alone. Result: in
/// the shipped build NOTHING in this menu could be clicked, while every test here stayed green.
#[test]
fn the_ingame_menu_back_button_survives_a_pixel_of_tremor() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.open_ingame_menu();
    scene.frame_size = (800, 600);
    let (x, y) = BACK_BUTTON;
    let at = |x: i32, y: i32| UiEvent::CursorPosition {
        physical: (x as f64, y as f64),
    };

    scene.on_event(at(x, y), &mut ctx);
    scene.on_event(mouse_event(true), &mut ctx);
    assert!(
        scene.held_mouse_buttons.0,
        "the press has to be latched before the overlay is fed"
    );
    assert!(
        scene
            .options
            .as_ref()
            .expect("the menu is up")
            .any_button_held(),
        "the press reached the dialog"
    );
    // The tremor: one physical pixel, button still down.
    scene.on_event(at(x + 1, y), &mut ctx);
    assert!(
        scene
            .options
            .as_ref()
            .expect("the menu is up")
            .any_button_held(),
        "a move with the button HELD must not un-press it"
    );
    let command = scene.on_event(mouse_event(false), &mut ctx);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(!matches!(command, SceneCmd::Switch(_)));
    assert!(
        scene.options.is_none(),
        "`back` closes the menu after a tremor"
    );
    assert_eq!(scene.level_name, "h_house", "and stays on the level");
}

/// B3/1b: `M` → drag a slider → `back` → `M` again shows the slider WHERE IT WAS DRAGGED.
///
/// `sub_465160` builds the child dialog once ("create if needed") and `back` is
/// `controller->slot1()`, which sets `active := false` and does nothing else — no `Apply`, no
/// `Revert`, `dirtyNew` still standing. The port used
/// to drop the whole object on close, so every unapplied edit, the open tab and the chosen tip
/// of the day died with it.
#[test]
fn the_ingame_settings_dialog_is_built_once_and_parked_not_rebuilt() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    scene.open_ingame_menu();
    // `marks` (record 0) is a checkbox on the tab the dialog opens on; flip it without `ok`.
    let rect = scene
        .options
        .as_ref()
        .expect("the menu is up")
        .control_rect(0)
        .expect("the `marks` checkbox");
    let (x, y) = ((rect.l + rect.r) / 2, (rect.t + rect.b) / 2);
    {
        let mut config = crate::core::config::registry()
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let view = scene.options.as_mut().expect("the menu is up");
        view.on_mouse_move(x, y, false, &config);
        view.on_mouse_down(x, y, &mut config);
        view.on_mouse_up(x, y, &mut config);
    }
    let staged = scene
        .options
        .as_ref()
        .expect("the menu is up")
        .staged_value(0);

    scene.close_ingame_menu();
    assert!(scene.options.is_none(), "the dialog is down...");
    assert!(scene.parked_options.is_some(), "...but not destroyed");

    scene.open_ingame_menu();
    assert_eq!(
        scene
            .options
            .as_ref()
            .expect("the menu is up again")
            .staged_value(0),
        staged,
        "⛔ the staged edit survives `back`: a rebuilt dialog would read the registry again"
    );
    assert!(
        scene.parked_options.is_none(),
        "the parked object was taken, not cloned -- there is exactly ONE dialog"
    );
}

/// The other side of the same rule: a press dragged OFF `back` and released elsewhere closes
/// nothing. The fix must not turn "the mouse left the button" into a click.
#[test]
fn a_press_dragged_off_the_back_button_closes_nothing() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.open_ingame_menu();
    scene.frame_size = (800, 600);
    let at = |x: i32, y: i32| UiEvent::CursorPosition {
        physical: (x as f64, y as f64),
    };
    scene.on_event(at(BACK_BUTTON.0, BACK_BUTTON.1), &mut ctx);
    scene.on_event(mouse_event(true), &mut ctx);
    // The dialog's own top-left corner: inside the frame, on no button at all.
    scene.on_event(at(170, 96), &mut ctx);
    scene.on_event(mouse_event(false), &mut ctx);
    let menu_state = if scene.options.is_some() {
        "open"
    } else {
        "closed"
    };
    assert_ne!(
        menu_state, "closed",
        "a release off the button must not act"
    );
}

/// Alt-Tab with the button held, over both overlays: nothing is left pressed, and the release
/// that arrives with the focus acts on nothing.
#[test]
fn losing_the_focus_cancels_a_press_on_both_overlays() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.open_ingame_menu();
    scene.frame_size = (800, 600);
    let at = |x: i32, y: i32| UiEvent::CursorPosition {
        physical: (x as f64, y as f64),
    };

    // 1. The settings dialog.
    scene.on_event(at(BACK_BUTTON.0, BACK_BUTTON.1), &mut ctx);
    scene.on_event(mouse_event(true), &mut ctx);
    assert!(scene.options.as_ref().expect("up").any_button_held());
    scene.on_event(UiEvent::Focused(false), &mut ctx);
    assert!(!scene.held_mouse_buttons.0);
    assert!(
        !scene.options.as_ref().expect("up").any_button_held(),
        "the button must leave its pressed picture"
    );
    scene.on_event(mouse_event(false), &mut ctx);
    assert!(
        scene.options.is_some(),
        "a press cancelled by Alt-Tab must not close the menu"
    );

    // 2. The question box, whose press is a widget NAME rather than a hotspot.
    scene.on_event(at(EXIT_BUTTON.0, EXIT_BUTTON.1), &mut ctx);
    scene.on_event(mouse_event(true), &mut ctx);
    scene.on_event(mouse_event(false), &mut ctx);
    assert!(scene.question.is_some(), "`exit` asks first");
    scene.on_event(at(YES_BUTTON.0, YES_BUTTON.1), &mut ctx);
    scene.on_event(mouse_event(true), &mut ctx);
    scene.on_event(UiEvent::Focused(false), &mut ctx);
    let command = scene.on_event(mouse_event(false), &mut ctx);
    assert!(
        !matches!(command, SceneCmd::Switch(_)),
        "a «да» cancelled by Alt-Tab must not tear the level down"
    );
    assert_eq!(scene.level_name, "h_house");
}

/// The question box reached through the level, with the same tremor: «нет» still answers.
#[test]
fn the_exit_question_answers_no_after_a_pixel_of_tremor() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.open_ingame_menu();
    scene.frame_size = (800, 600);
    let at = |x: i32, y: i32| UiEvent::CursorPosition {
        physical: (x as f64, y as f64),
    };

    let command = click_interface(&mut scene, &mut ctx, EXIT_BUTTON.0, EXIT_BUTTON.1);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(scene.question.is_some());

    scene.on_event(at(NO_BUTTON.0, NO_BUTTON.1), &mut ctx);
    scene.on_event(mouse_event(true), &mut ctx);
    scene.on_event(at(NO_BUTTON.0 + 1, NO_BUTTON.1), &mut ctx);
    let command = scene.on_event(mouse_event(false), &mut ctx);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(scene.question.is_none(), "«нет» dismisses the question");
    assert!(scene.options.is_some(), "...and leaves the menu open");
    assert_eq!(scene.level_name, "h_house");
}

/// `exit` (`+116`) asks first. Three separate checks: the question appears, `no` puts the
/// player back in the menu with the level intact, `yes` leaves.
#[test]
fn the_exit_button_asks_before_it_leaves_the_level() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.open_ingame_menu();

    // 1. `exit` raises the question and leaves everything else where it was.
    let command = click_interface(&mut scene, &mut ctx, EXIT_BUTTON.0, EXIT_BUTTON.1);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(scene.question.is_some(), "`exit` asks mm_exitfromgame");
    assert!(scene.options.is_some(), "the menu is still underneath");
    assert_eq!(scene.level_name, "h_house");

    // 2. `no` dismisses the question and hands the mouse back to the menu.
    let command = click_interface(&mut scene, &mut ctx, NO_BUTTON.0, NO_BUTTON.1);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(scene.question.is_none(), "`no` dismisses the question");
    assert!(scene.options.is_some(), "...and leaves the menu open");
    assert_eq!(scene.level_name, "h_house", "the level was not left");

    // 3. `yes` is the only thing in the whole level that leaves it.
    click_interface(&mut scene, &mut ctx, EXIT_BUTTON.0, EXIT_BUTTON.1);
    assert!(scene.question.is_some());
    let command = click_interface(&mut scene, &mut ctx, YES_BUTTON.0, YES_BUTTON.1);
    assert!(
        matches!(command, SceneCmd::Switch(SceneNode::Canvas(_))),
        "`yes` ≙ OptionsScreen+160 := 1 -> GameScreen slot 12 -> tear the level down"
    );
    assert!(scene.options.is_none());
    assert!(scene.question.is_none());
}

/// ⌨️ Второе место подъёма того же вопроса — подтверждение выхода из игры — обязано слушать
/// `Y`/`N` ровно так же, как переход на уровень. **[ДИЗ]** `sub_477370`, слот 37 vtable
/// `0x687C24`: `Y` (DIK `0x15`) пишет `+0x60 = 1`, `N` (DIK `0x31`) — `+0x60 = 0`, и только
/// затем форма просит закрыться (`0x4773A7 cmp [esi+0x60], -1`).
#[test]
fn the_menu_question_answers_to_y_and_n() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.open_ingame_menu();

    // 1. `N` -- вопрос снят, меню под ним осталось, уровень цел.
    click_interface(&mut scene, &mut ctx, EXIT_BUTTON.0, EXIT_BUTTON.1);
    assert!(scene.question.is_some(), "`exit` asks mm_exitfromgame");
    // ⛔ Тот же сторож, что и у вопроса о переходе: два `cmp byte ptr` -- две клавиши.
    // `Esc` в этой точке особенно важен: без вопроса он ЗАКРЫВАЕТ меню, а под вопросом обязан
    // не делать ничего.
    for code in [
        KeyCode::Enter,
        KeyCode::Escape,
        KeyCode::Space,
        KeyCode::KeyL,
    ] {
        let command = scene.on_event(key_event(code, true), &mut ctx);
        assert!(
            matches!(command, SceneCmd::Continue),
            "{code:?} must be swallowed"
        );
        assert!(scene.question.is_some(), "{code:?} must not answer");
        assert!(scene.options.is_some(), "{code:?} must not close the menu");
    }
    let command = scene.on_event(key_event(KeyCode::KeyN, true), &mut ctx);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(scene.question.is_none(), "`N` ≙ `+0x60 := 0`");
    assert!(scene.options.is_some(), "...и меню осталось открытым");
    assert_eq!(scene.level_name, "h_house");

    // 2. `Y` -- ровно то же, что клик по `yes`: `OptionsScreen+160 := 1`, уровень снесён.
    click_interface(&mut scene, &mut ctx, EXIT_BUTTON.0, EXIT_BUTTON.1);
    assert!(scene.question.is_some());
    let command = scene.on_event(key_event(KeyCode::KeyY, true), &mut ctx);
    assert!(
        matches!(command, SceneCmd::Switch(SceneNode::Canvas(_))),
        "`Y` ≙ `+0x60 := 1` -> GameScreen slot 12 -> tear the level down"
    );
    assert!(scene.options.is_none());
    assert!(scene.question.is_none());
}

/// ≙ `sub_466610(gameScreen, 8, 1)` on open and `(…, 8, 0)` on close. Index 8 is
/// [`crate::level::hud::MENU_BUTTON`], and [`crate::level::hud::BUTTONS`]`[8]` really is the
/// `menu`/`menu_hot` pair.
#[test]
fn the_huds_menu_button_lights_while_the_menu_is_open() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    assert_eq!(
        crate::level::hud::BUTTONS[crate::level::hud::MENU_BUTTON].0,
        "menu"
    );
    let lit = |scene: &GameScene| {
        scene
            .hud
            .as_ref()
            .expect("h_house loads a HUD")
            .toggle(crate::level::hud::MENU_BUTTON)
    };
    assert_eq!(lit(&scene), 0);

    scene.open_ingame_menu();
    assert_eq!(lit(&scene), 1, "the menu button lights on open");
    // ...and survives a whole frame of `Hud::sync`, whose deselect path drives toggle 8 down.
    let _ = scene.interface_overlay(800, 600);
    assert_eq!(lit(&scene), 1, "`sync` must not put the light out");

    scene.close_ingame_menu();
    assert_eq!(lit(&scene), 0, "and goes out on close");
    let _ = scene.interface_overlay(800, 600);
    assert_eq!(lit(&scene), 0);
}

/// The `TipOfTheDay` panel: mode 1 opens on it, its text comes from the shipped `Tips.txt`,
/// and it really reaches the frame as glyph quads inside its own region.
#[test]
fn the_tip_panel_draws_a_shipped_hint_inside_its_own_region() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    scene.open_ingame_menu();
    let frame = scene.interface_overlay(800, 600);

    // `TipOfTheDay.txt`'s `tip` widget is `65,78,407,366`; plus the dialog's `(164, 90)` that
    // is `229,168 .. 571,456`.
    let region = [229, 168, 571, 456];
    let glyphs: Vec<&crate::level::ui::UiQuad> = frame
        .quads
        .iter()
        .filter(|quad| quad.blend == crate::level::ui::UiBlend::Glyph)
        .filter(|quad| {
            quad.dst[0] >= region[0]
                && quad.dst[1] >= region[1]
                && quad.dst[2] <= region[2]
                && quad.dst[3] <= region[3]
        })
        .collect();
    assert!(
        glyphs.len() > 100,
        "the first shipped tip is 219 characters -- got {} glyph quads in the tip box",
        glyphs.len()
    );
    // ⛔ The count above is also what proves `mila_s` was loaded at all: a face `UiResources`
    // does not have makes `UiBuilder::styled_text` record it in `missing` and emit NOTHING, so
    // an unloaded font shows up here as zero glyphs rather than as wrong-looking text.
    // Green, `65280` -> `(0, 1, 0)`.
    assert_eq!(glyphs[0].color, [0.0, 1.0, 0.0, 1.0]);
    // ...and the text really is the shipped file's first record, not a placeholder.
    let tips = crate::logic::tips::Tips::load(&scene.assets).expect("Tips.txt");
    assert_eq!(tips.len(), 22);
    assert!(tips
        .get(0)
        .expect("22 tips")
        .starts_with("Если ваш персонаж"));
    assert_ne!(tips.get(0), Some("tip of the day"));

    // The other side: with the menu closed nothing of the dialog is on the frame at all.
    scene.close_ingame_menu();
    let bare = scene.interface_overlay(800, 600);
    let in_box = bare
        .quads
        .iter()
        .filter(|quad| quad.blend == crate::level::ui::UiBlend::Glyph)
        .filter(|quad| {
            quad.dst[0] >= region[0]
                && quad.dst[1] >= region[1]
                && quad.dst[2] <= region[2]
                && quad.dst[3] <= region[3]
        })
        .count();
    assert_eq!(in_box, 0, "nothing of the dialog survives closing it");
}

/// То же окно, но у ВТОРОГО модального слоя — внутриигрового меню
/// ([`GameScene::pump_ingame_menu`]). Один дефект, два входа: без этого теста починка одного
/// из них выглядела бы достаточной.
#[test]
fn a_shift_release_under_the_ingame_menu_does_not_stick() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);

    // `M` (DIK `0x32`) -- меню поверх уровня.
    scene.on_event(key_event(KeyCode::KeyM, true), &mut ctx);
    assert!(scene.options.is_some(), "`M` opens the in-game menu");

    scene.on_event(key_event(KeyCode::ShiftLeft, true), &mut ctx);
    assert!(
        scene.pressed.shift,
        "a press under the menu latches too -- the device array does not care about forms"
    );
    scene.on_event(key_event(KeyCode::ShiftLeft, false), &mut ctx);
    assert!(!scene.pressed.shift, "...and so does the release");
    assert!(!scene.held_keys.shift);
}

// Журнал по кнопке J. Спека:
// docs/superpowers/specs/2026-09-05-kdr82-journal-screen.md.

/// Текст текстового виджета загруженного экрана — то, что [`Self::sync_in_game_screens`]
/// положил в последний кадр.
fn screen_text(scene: &GameScene, screen: &str, widget: &str) -> String {
    use crate::logic::interface::Body;
    let body = &scene
        .in_game_screens
        .get(screen)
        .unwrap_or_else(|| panic!("экран {screen} не загружен"))
        .widget(widget)
        .unwrap_or_else(|| panic!("виджет {screen}/{widget} не найден"))
        .body;
    match body {
        Body::Text(style) => style.text.clone(),
        Body::TextBox(box_) => box_.style.text.clone(),
        other => panic!("виджет {screen}/{widget} не текстовый: {other:?}"),
    }
}

/// Квестовый лог кампании и тексты его тем — то же чтение через `peek`, что делает экран.
fn quest_log_snapshot() -> (usize, Vec<(String, String)>) {
    crate::logic::pol::runtime::peek(|runtime| {
        let diary = runtime.journal().diary();
        let texts: Vec<(String, String)> = diary
            .themes()
            .map(|theme| {
                let entry = diary
                    .entries_of(theme.id)
                    .next()
                    .map_or(String::new(), |entry| entry.text.clone());
                (theme.text.clone(), entry)
            })
            .collect();
        (texts.len(), texts)
    })
    .unwrap_or((0, Vec::new()))
}

#[test]
fn key_j_opens_the_journal_and_escape_returns_to_the_tactical_layer() {
    use crate::logic::screens::GameScreenState;
    let Some(mut scene) = real_h_house() else {
        return;
    };
    assert!(
        scene.in_game_screens.contains_key("JournalScreen"),
        "JournalScreen.txt must load, or `open_screen` refuses and this measures nothing"
    );
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);

    scene.on_event(key_event(KeyCode::KeyJ, true), &mut ctx);
    assert_eq!(scene.screens.current(), GameScreenState::Journal);

    // Закрытие кнопкой `power` — тот же `open_screen(None)` ([`Self::handle_screen_widget`]):
    // `power` — «выход из журнала» у оригинала, общий список кнопок закрытия экранов.
    scene.handle_screen_widget("JournalScreen", "power");
    assert_eq!(scene.screens.current(), GameScreenState::None);

    // ...и Esc — первый шаг каскада отмен, закрытие открытого экрана.
    scene.on_event(key_event(KeyCode::KeyJ, true), &mut ctx);
    assert_eq!(scene.screens.current(), GameScreenState::Journal);
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert_eq!(scene.screens.current(), GameScreenState::None);
}

#[test]
fn the_journal_tab_shows_the_quest_log_and_navigates_it() {
    use crate::logic::screens::GameScreenState;
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    // Прокачать кампанию: `strigger start_game` (`__sys.act`, контекст `h_house`) кладёт
    // свои `addrec(...)` в журнал в первый же тик — по одному пумпу за кадр.
    let frame = Duration::from_millis(16);
    for _ in 0..60 {
        scene.tick(frame, &mut ctx);
    }
    let (theme_count, themes) = quest_log_snapshot();
    assert!(
        theme_count >= 2,
        "start_game обязан наполнить журнал (3 addrec в __sys.act), а в нём {theme_count}"
    );

    scene.on_event(key_event(KeyCode::KeyJ, true), &mut ctx);
    assert_eq!(scene.screens.current(), GameScreenState::Journal);
    // Вкладка `journal`: клик по кнопке-вкладке — как у игрока (J сам открывает новости,
    // KDR-147 J1/591A70, поэтому вкладку выбирает клик).
    scene.handle_screen_widget("JournalScreen", "journal");
    scene.frame_size = (800, 600);
    let _frame = scene.interface_overlay(800, 600);

    // Восстановлено (живой прогон владельца 2026-09-21, своп волны J1
    // снят): заголовок ТЕМЫ — в полосу `theme_name`, ТЕЛО записи — в широкое окно
    // `content`; счётчик тем — в `theme_number`, счётчик записей в теме — в
    // `entry_number`.
    assert_eq!(
        screen_text(&scene, "JournalSheet", "theme_number"),
        format!("01/{theme_count:02}")
    );
    assert_eq!(screen_text(&scene, "JournalSheet", "entry_number"), "01/01");
    assert_eq!(
        screen_text(&scene, "JournalSheet", "theme_name"),
        themes[0].0
    );
    assert_eq!(screen_text(&scene, "JournalSheet", "content"), themes[0].1);

    // `up` — следующая ТЕМА, запись сбрасывается на первую (`sub_5910A0`).
    scene.handle_screen_widget("JournalScreen", "up");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_text(&scene, "JournalSheet", "theme_number"),
        format!("02/{theme_count:02}")
    );
    assert_eq!(screen_text(&scene, "JournalSheet", "content"), themes[1].1);

    // `down` — назад; `left`/`right` (записи) на единственной записи темы
    // стоят на месте (модуль группы 1: любое смещение по кругу -- та же запись).
    scene.handle_screen_widget("JournalScreen", "down");
    scene.handle_screen_widget("JournalScreen", "left");
    scene.handle_screen_widget("JournalScreen", "right");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_text(&scene, "JournalSheet", "theme_number"),
        format!("01/{theme_count:02}")
    );
    assert_eq!(screen_text(&scene, "JournalSheet", "entry_number"), "01/01");

    // Граница тем: up до конца, и ещё раз -- ЗАЦИКЛИВАНИЕ на первую
    // (оригинал: seek к началу группы, sub_58CD00; кламп снят по ревью).
    for _ in 0..theme_count - 1 {
        scene.handle_screen_widget("JournalScreen", "up");
    }
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_text(&scene, "JournalSheet", "theme_number"),
        format!("{theme_count:02}/{theme_count:02}")
    );
    assert_eq!(
        screen_text(&scene, "JournalSheet", "content"),
        themes[theme_count - 1].1
    );
    scene.handle_screen_widget("JournalScreen", "up");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_text(&scene, "JournalSheet", "theme_number"),
        format!("01/{theme_count:02}"),
        "next за концом -- возврат на первую тему (цикл), не кламп"
    );

    // Выбор переживает закрытие и повторное открытие: поля сериализуются с листом
    // у оригинала (`sub_58E3C0`), `open_screen`'s сброс их не трогает; J, впрочем,
    // открывает ЛИСТ НОВОСТЕЙ (591A70 код 4 безусловно), поэтому снова выбираем
    // вкладку journal кликом.
    scene.handle_screen_widget("JournalScreen", "down");
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert_eq!(scene.screens.current(), GameScreenState::None);
    scene.on_event(key_event(KeyCode::KeyJ, true), &mut ctx);
    scene.handle_screen_widget("JournalScreen", "journal");
    let _frame = scene.interface_overlay(800, 600);
    // После цикла стоим на ПЕРВОЙ теме; `down` перед началом -- проход до
    // КОНЦА группы (sub_58CD80): последняя тема.
    assert_eq!(
        screen_text(&scene, "JournalSheet", "theme_number"),
        format!("{theme_count:02}/{theme_count:02}"),
        "prev перед началом -- последняя тема (цикл), не кламп"
    );
}

#[test]
fn an_empty_journal_shows_the_originals_blank_placeholders() {
    // Пустой квестовый лог — кампания без триггеров (`install_triggerless_campaign`),
    // поэтому `addrec`-ов нет и журнал обязан показать заглушки оригинала:
    // пустые тексты и литерал `00/00` (хвост `sub_591CE0`).
    install_triggerless_campaign();
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    assert_eq!(
        quest_log_snapshot().0,
        0,
        "журнал пуст по договорённости шва"
    );

    scene.on_event(key_event(KeyCode::KeyJ, true), &mut ctx);
    scene.handle_screen_widget("JournalScreen", "journal");
    scene.frame_size = (800, 600);
    let _frame = scene.interface_overlay(800, 600);

    assert_eq!(screen_text(&scene, "JournalSheet", "theme_name"), "");
    assert_eq!(screen_text(&scene, "JournalSheet", "content"), "");
    assert_eq!(screen_text(&scene, "JournalSheet", "theme_number"), "00/00");
    assert_eq!(screen_text(&scene, "JournalSheet", "entry_number"), "00/00");
}

/// (K-1, разведдок 2026-09-19 §4): конструктор `sub_46F210` прячет виджеты
/// редактора (`theme_edit`/`content_edit`/`ok`/`cancel` — хвост 0046F210_sub:148-152,
/// SetVisible(0) слотом 17), поэтому hit_test НЕ отдаёт их. До правки `content_edit`
/// (тот же регион, что у `content`, позже по таблице) крал ВСЕ клики по тексту квеста
/// — проба `docs/audit/probes/2026-09-19-journal-probe.rs` мерила это на живом
/// JournalSheet; здесь тот же замер на загруженной сцене.
#[test]
fn the_editor_widgets_are_hidden_and_do_not_steal_clicks() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sheet = scene
        .in_game_screens
        .get("JournalSheet")
        .expect("JournalSheet загружен");
    for name in ["theme_edit", "content_edit", "ok", "cancel"] {
        let widget = sheet.widget(name).expect("виджет редактора в таблице");
        assert!(
            !widget.visible,
            "{name} скрыт конструктором (sub_46F210), а он visible"
        );
    }
    // Центр `content` (113,134,599,422) в АВТОРСКИХ координатах листа — `Screen::hit_test`
    // вычитает origin сам. hit_test обязан вернуть сам `content`, а не `content_edit`.
    let hit = sheet.hit_test(356, 278).expect("клик по тексту");
    assert_eq!(hit.name, "content", "клик берёт content, не content_edit");
    // И по полосе заголовка: `theme_name` (133,83,426,98), а не накрывающий её `theme_edit`.
    let hit = sheet.hit_test(279, 90).expect("клик по полосе");
    assert_eq!(
        hit.name, "theme_name",
        "клик берёт theme_name, не theme_edit"
    );
}

// ───────── Полный журнал: реестр знаний и вкладка database ─────────

/// Состояние ститика-кнопки (0 норма / 1 зажата / 2 погашена) — то, чем подсвечиваются
/// под-вкладки листа DatabaseSheet (`sub_471260` = SetState 1 активной, 0 остальным;
/// `sub_470E40` гасит пустую — SetState 2).
fn screen_static_state(scene: &GameScene, screen: &str, widget: &str) -> usize {
    use crate::logic::interface::Body;
    let body = &scene
        .in_game_screens
        .get(screen)
        .unwrap_or_else(|| panic!("экран {screen} не загружен"))
        .widget(widget)
        .unwrap_or_else(|| panic!("виджет {screen}/{widget} не найден"))
        .body;
    match body {
        Body::Static(art) => art.state,
        other => panic!("виджет {screen}/{widget} не статик: {other:?}"),
    }
}

/// Сколько предметов несёт тело (все группы) — для проверки «info не трогает инвентарь».
fn item_count(scene: &GameScene, index: usize) -> usize {
    scene.body(index).inventory.iter_items().count()
}

/// `give(database_organization)` кладёт ДЕВЯТЬ организаций в реестр знаний (архив сил,
/// `0x70F5C4`) — и НИ ОДНОГО предмета в инвентарь: `info(...)` вещи не создаёт
/// (`[ДИЗ 0x53C890 case 11 → 0x53D3F0]`). Повторный give — дубль, реестр не растёт
/// (`sub_56E5C0`: `Find` найден -> `jne` мимо вставки). Все записи приходят
/// непрочитанными (бит 0 флагов = 1), свежая — в голове списка.
#[test]
fn give_with_a_database_set_files_the_knowledge_registry() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let backpack_before = squad_body(&scene);
    let items_before = item_count(&scene, backpack_before);

    scene.give("database_organization", None);
    let forces = scene.handbook.archive(crate::logic::handbook::Side::Forces);
    assert_eq!(
        forces.len(),
        9,
        "database_organization = 9 info(organization, ...)"
    );
    let names: Vec<&str> = forces.iter(0, 0).map(|n| n.sys_name.as_str()).collect();
    assert_eq!(
        names,
        [
            "securityservice",
            "crusaders",
            "army",
            "red_eye",
            "wild_cat",
            "htpd",
            "trade_coalition",
            "freehunters",
            "syndicate",
        ],
        "push-FRONT: итератор идёт от свежих к старым"
    );
    assert!(
        forces.iter(0, 0).all(|node| !node.is_read()),
        "все записи непрочитаны (флаги = 1)"
    );

    scene.give("database_organization", None);
    assert_eq!(
        scene
            .handbook
            .archive(crate::logic::handbook::Side::Forces)
            .len(),
        9,
        "дубль = no-op: ни новых записей, ни перетасовки"
    );
    let items_after = item_count(&scene, backpack_before);
    assert_eq!(
        items_before, items_after,
        "info(...) не создаёт инвентарных предметов"
    );
}

/// Вкладка database по J: архив сил непуст -> зажата под-вкладка forces (первая непустая
/// юнит-вкладка, `sub_5913A0` при активации), карточка первой записи темы «Частные» —
/// Бар «Красный глаз» (свежая запись в голове), показ гасит «непрочитано», стрелки
/// листают темы (left/right) и записи (up/down) с зацикливанием, пустые под-вкладки
/// погашены и не отвечают на клик.
#[test]
fn the_database_tab_lists_the_collected_records_and_navigates_them() {
    use crate::logic::screens::GameScreenState;
    let Some(mut scene) = real_h_house() else {
        return;
    };
    scene.give("database_organization", None);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);

    scene.on_event(key_event(KeyCode::KeyJ, true), &mut ctx);
    assert_eq!(scene.screens.current(), GameScreenState::Journal);
    // J открывает лист НОВОСТЕЙ (591A70 код 4 безусловно); database —
    // кликом вкладки, как у игрока.
    scene.handle_screen_widget("JournalScreen", "database");
    scene.frame_size = (800, 600);
    let _frame = scene.interface_overlay(800, 600);
    // Первая НЕПУСТАЯ юнит-вкладка — forces (индекс 2); остальные погашены
    // (state 2 = SetState от sub_470E40 при disable), forces зажата (state 1 = sub_471260).
    assert_eq!(
        screen_static_state(&scene, "DatabaseSheet", "forces"),
        1,
        "активная под-вкладка зажата"
    );
    assert_eq!(
        screen_static_state(&scene, "DatabaseSheet", "outfit"),
        2,
        "пустой архив — кнопка погашена"
    );
    assert!(
        !scene
            .in_game_screens
            .get("DatabaseSheet")
            .and_then(|sheet| sheet.widget("outfit"))
            .expect("outfit есть на листе")
            .enabled,
        "пустой архив — кнопка не отвечает"
    );
    assert!(
        scene
            .in_game_screens
            .get("DatabaseSheet")
            .and_then(|sheet| sheet.widget("forces"))
            .expect("forces есть на листе")
            .enabled
    );

    // Карточка первой записи первой темы: Частные -> свежая (red_eye).
    assert_eq!(
        screen_text(&scene, "DatabaseSheet", "name"),
        "Бар \"Красный глаз\"",
        "имя из locale2 (forces.red_eye.name)"
    );
    assert!(
        screen_text(&scene, "DatabaseSheet", "text")
            .starts_with("Бар фактически контролируется Синдикатом"),
        "описание из locale2 (forces.red_eye.description)"
    );
    assert_eq!(
        screen_text(&scene, "DatabaseSheet", "left"),
        "",
        "у сил карточка без статов (sub_592060 кладёт пустые left/right)"
    );
    assert_eq!(screen_text(&scene, "DatabaseSheet", "section"), "");
    let banner = "pictures/interface/Banners/Forces/red_eye.tga";
    assert!(
        scene.ui_resources.picture(banner).is_some(),
        "баннер карточки подгружен: {banner}"
    );
    let forces = crate::logic::handbook::Side::Forces;
    assert!(
        scene
            .handbook
            .archive(forces)
            .find(0, "red_eye")
            .expect("red_eye в реестре")
            .is_read(),
        "показ записи гасит «непрочитано» (sub_590DB0)"
    );

    // (восстановлено живым прогоном 2026-09-21): `up` — следующая тема
    // «Правительственные», первая запись СБС (свежая в теме).
    scene.handle_screen_widget("JournalScreen", "up");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_text(&scene, "DatabaseSheet", "name"),
        "Служба Безопасности Системы (СБС)",
        "имя из locale2 (forces.securityservice.name), не колонка forces.txt"
    );
    // `right` — следующая запись темы: crusaders (архивный порядок) — «Крестоносцы».
    scene.handle_screen_widget("JournalScreen", "right");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(screen_text(&scene, "DatabaseSheet", "name"), "Крестоносцы");
    // `left` — назад по записям темы, к СБС.
    scene.handle_screen_widget("JournalScreen", "left");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_text(&scene, "DatabaseSheet", "name"),
        "Служба Безопасности Системы (СБС)"
    );
    // `down` — назад к «Частным» (позиция записи сбрасывается на первую).
    scene.handle_screen_widget("JournalScreen", "down");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_text(&scene, "DatabaseSheet", "name"),
        "Бар \"Красный глаз\""
    );
    // Цикл: down перед первой темой — последняя.
    scene.handle_screen_widget("JournalScreen", "down");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_text(&scene, "DatabaseSheet", "name"),
        "Служба Безопасности Системы (СБС)"
    );
    // Пустая под-вкладка не отвечает на клик: активной остаётся forces.
    scene.handle_screen_widget("JournalScreen", "outfit");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_static_state(&scene, "DatabaseSheet", "forces"),
        1,
        "клик по погашенной под-вкладке не переключает"
    );
}

/// Стрелки работают на АКТИВНЫЙ лист: пока открыта вкладка database, они листают реестр
/// знаний и НЕ двигают выбор квестового лога (до этой правки порт всегда слал их в
/// квестовый лог — расхождение, заметное сразу: вкладка database открывается первой).
#[test]
fn the_arrows_navigate_the_active_tab_only() {
    use crate::logic::screens::GameScreenState;
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // Квестовый лог наполняется триггером start_game (__sys.act), реестр — give'ом.
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let frame = Duration::from_millis(16);
    for _ in 0..60 {
        scene.tick(frame, &mut ctx);
    }
    let (theme_count, _) = quest_log_snapshot();
    assert!(
        theme_count >= 2,
        "start_game обязан наполнить квестовый лог"
    );
    scene.give("database_organization", None);

    scene.on_event(key_event(KeyCode::KeyJ, true), &mut ctx);
    assert_eq!(scene.screens.current(), GameScreenState::Journal);
    scene.frame_size = (800, 600);
    // J открывает НОВОСТИ, поэтому right/right уходят в news_navigate;
    // вкладка database не выбрана — ни одна стрелка не двигала квестовый лог.
    scene.handle_screen_widget("JournalScreen", "right");
    scene.handle_screen_widget("JournalScreen", "right");
    let _frame = scene.interface_overlay(800, 600);
    scene.handle_screen_widget("JournalScreen", "journal");
    let _frame = scene.interface_overlay(800, 600);
    assert_eq!(
        screen_text(&scene, "JournalSheet", "theme_number"),
        format!("01/{theme_count:02}"),
        "листание новостей не двигало выбор квестового лога"
    );
    assert_eq!(
        screen_text(&scene, "JournalSheet", "entry_number"),
        "01/01",
        "первая запись первой темы (theme_number — счётчик тем, KDR-82)"
    );
}

/// Инвентарная половина не тронута: give с обычным набором (weapon/ammo) кладёт предметы
/// в рюкзак и НЕ пишет ничего в реестр знаний.
#[test]
fn a_thing_give_writes_nothing_into_the_knowledge_registry() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    scene.give("mac15c_normal", None);
    assert!(scene
        .handbook
        .archive(crate::logic::handbook::Side::Forces)
        .is_empty());
    assert!(scene
        .handbook
        .archive(crate::logic::handbook::Side::Things)
        .is_empty());
    assert!(scene
        .handbook
        .archive(crate::logic::handbook::Side::Entities)
        .is_empty());
}
