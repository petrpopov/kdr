//! Тесты сцены: YOLO «отмена хода» (E4) -- Ctrl+Z возвращает бойца и очки, пока не случилось необратимое. Весь путь настоящий: клик -> менеджер хода -> ходьба -> клавиша.

use super::*;
use crate::core::config::YOLO_UNDO_MOVE_KEY;

struct Rig {
    body: usize,
    start: usize,
    far: usize,
    near: usize,
    mp_per_hex: i32,
}

fn rig(scene: &mut GameScene) -> Rig {
    quiet_after_load();
    let body = squad_body(scene);
    let sealed = scene.world.sealed_grid.clone().expect("сетка");
    let start = scene.body(body).hex;
    let field = crate::logic::path::PassField::compute(&sealed, start, |_| None);
    let at = |steps: u32| {
        (0..sealed.hexes.len())
            .filter(|&hex| field.distance(hex) == Some(steps))
            .min()
            .unwrap_or_else(|| panic!("на h_house нет гекса в {steps} шагах от бойца"))
    };
    let mp_per_hex = scene
        .body(body)
        .movement
        .as_ref()
        .expect("у бойца есть снимок движения")
        .mp_per_hex;
    Rig {
        body,
        start,
        far: at(12),
        near: at(3),
        mp_per_hex,
    }
}

/// Бой, очки ровно на `hexes` гексов, боец выбран.
fn give_budget(scene: &mut GameScene, rig: &Rig, hexes: i32) {
    scene.debug_pin_combat_mode(Some(true));
    scene.set_possess_any(true);
    assert!(scene.debug_select(rig.body));
    scene.body_mut(rig.body).current_mp = Some(hexes * rig.mp_per_hex);
    scene.refresh_movement_of(rig.body);
}

fn click_walk(scene: &mut GameScene, hex: usize) {
    scene.debug_set_cursor_hex(Some(hex));
    scene.debug_start_move();
}

fn run_walk_out(scene: &mut GameScene) {
    for _ in 0..20_000 {
        if !scene.is_moving() {
            return;
        }
        scene.debug_advance_movement(Duration::from_millis(16));
    }
    panic!("ходьба не кончилась за 20000 кадров");
}

fn press(scene: &mut GameScene, code: KeyCode) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    scene.on_event(key_event(code, true), &mut ctx);
    scene.on_event(key_event(code, false), &mut ctx);
}

/// Ctrl+Z: «отменить ход».
fn press_undo(scene: &mut GameScene) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    scene.on_event(key_event(KeyCode::ControlLeft, true), &mut ctx);
    scene.on_event(key_event(KeyCode::KeyZ, true), &mut ctx);
    scene.on_event(key_event(KeyCode::KeyZ, false), &mut ctx);
    scene.on_event(key_event(KeyCode::ControlLeft, false), &mut ctx);
}

/// Что видит игрок: гекс, место, очки.
fn state_of(scene: &GameScene, body: usize) -> (usize, [f32; 3], Option<i32>) {
    let placement = scene.body(body);
    (placement.hex, placement.position, placement.current_mp)
}

fn option_on() {
    set_test_flag(YOLO_UNDO_MOVE_KEY, Some(true));
}

/// Опция выключена -- клавиша мертва, а ходьба идёт ровно так же, как при включённой: запоминание ничего не меняет вперёд.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn with_the_option_off_backspace_does_nothing_and_walking_is_unchanged() {
    set_test_flag(YOLO_UNDO_MOVE_KEY, Some(false));
    let mut off = real_h_house();
    let rig_off = rig(&mut off);
    give_budget(&mut off, &rig_off, 6);
    click_walk(&mut off, rig_off.near);
    run_walk_out(&mut off);
    let walked_off = state_of(&off, rig_off.body);
    assert!(
        off.turn.move_undo.is_empty(),
        "выключено -- ничего не помнится"
    );
    press_undo(&mut off);
    assert_eq!(state_of(&off, rig_off.body), walked_off, "клавиша мертва");

    option_on();
    let mut on = real_h_house();
    let rig_on = rig(&mut on);
    give_budget(&mut on, &rig_on, 6);
    click_walk(&mut on, rig_on.near);
    run_walk_out(&mut on);
    assert_eq!(
        state_of(&on, rig_on.body),
        walked_off,
        "включённая опция ходьбу вперёд не меняет"
    );
    set_test_flag(YOLO_UNDO_MOVE_KEY, None);
}

/// Дошёл -- Ctrl+Z возвращает на место и отдаёт очки до копейки.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn backspace_after_a_finished_walk_returns_the_body_and_the_points() {
    option_on();
    let mut scene = real_h_house();
    let rig = rig(&mut scene);
    give_budget(&mut scene, &rig, 6);
    let before = state_of(&scene, rig.body);
    click_walk(&mut scene, rig.near);
    run_walk_out(&mut scene);
    let after = state_of(&scene, rig.body);
    assert_eq!(after.0, rig.near);
    assert!(after.2 < before.2, "очки потрачены");

    press_undo(&mut scene);
    assert_eq!(
        state_of(&scene, rig.body),
        before,
        "место и очки как до приказа"
    );
    assert_eq!(scene.body(rig.body).hex, rig.start);
    assert!(!scene.is_moving());
    // Повторное нажатие -- стопка пуста.
    press_undo(&mut scene);
    assert_eq!(state_of(&scene, rig.body), before);
    set_test_flag(YOLO_UNDO_MOVE_KEY, None);
}

/// Cmd+Z на macOS — та же отмена хода.
#[cfg(target_os = "macos")]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn cmd_z_undoes_the_move_on_macos() {
    option_on();
    let mut scene = real_h_house();
    let rig = rig(&mut scene);
    give_budget(&mut scene, &rig, 6);
    let before = state_of(&scene, rig.body);
    click_walk(&mut scene, rig.near);
    run_walk_out(&mut scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    scene.on_event(key_event(KeyCode::SuperLeft, true), &mut ctx);
    scene.on_event(key_event(KeyCode::KeyZ, true), &mut ctx);
    scene.on_event(key_event(KeyCode::KeyZ, false), &mut ctx);
    scene.on_event(key_event(KeyCode::SuperLeft, false), &mut ctx);
    assert_eq!(state_of(&scene, rig.body), before, "Cmd+Z вернул бойца");
    set_test_flag(YOLO_UNDO_MOVE_KEY, None);
}

/// Посреди ходьбы Ctrl+Z обрывает её и возвращает бойца на старт.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn backspace_in_the_middle_of_a_walk_cancels_it() {
    option_on();
    let mut scene = real_h_house();
    let rig = rig(&mut scene);
    give_budget(&mut scene, &rig, 14);
    let before = state_of(&scene, rig.body);
    click_walk(&mut scene, rig.far);
    assert!(scene.is_moving(), "ходьба пошла");
    // Крутим кадры, пока очки не начали таять (первый гекс пройден), но путь ещё далеко не весь.
    for _ in 0..400 {
        scene.debug_advance_movement(Duration::from_millis(16));
        if scene.body(rig.body).current_mp != before.2 {
            break;
        }
    }
    assert!(scene.is_moving(), "она ещё идёт");
    assert_ne!(
        scene.body(rig.body).current_mp,
        before.2,
        "очки уже тают по ходу"
    );
    // Живая поза идёт на самой ходьбе: placement.hex до прибытия прежний.
    let live = scene.movement.active[0].body.position().to_array();
    assert_ne!(live, before.1, "боец уже сошёл с места");

    press_undo(&mut scene);
    assert!(!scene.is_moving(), "ходьба снята");
    assert_eq!(state_of(&scene, rig.body), before);
    // Прошедшие кадры ничего не воскрешают.
    scene.debug_advance_movement(Duration::from_millis(16));
    assert_eq!(state_of(&scene, rig.body), before);
    set_test_flag(YOLO_UNDO_MOVE_KEY, None);
}

/// Недошедший: отмена стирает запись, которую оставил недоход, а отмена довода возвращает прежнюю.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn undo_erases_a_fresh_walker_entry_and_restores_the_old_one_after_a_bring_on() {
    option_on();
    let mut scene = real_h_house();
    let rig = rig(&mut scene);
    give_budget(&mut scene, &rig, 4);
    let origin = state_of(&scene, rig.body);
    click_walk(&mut scene, rig.far);
    run_walk_out(&mut scene);
    assert_eq!(scene.turn.walkers.target_of(rig.body), Some(rig.far));
    press_undo(&mut scene);
    assert!(
        scene.turn.walkers.target_of(rig.body).is_none(),
        "записи нет"
    );
    assert_eq!(state_of(&scene, rig.body), origin);

    // Снова недоход, потом довод клавишей C и его отмена.
    give_budget(&mut scene, &rig, 4);
    click_walk(&mut scene, rig.far);
    run_walk_out(&mut scene);
    let stopped = state_of(&scene, rig.body);
    assert_eq!(scene.turn.walkers.target_of(rig.body), Some(rig.far));
    give_budget(&mut scene, &rig, 4);
    let with_points = scene.body(rig.body).current_mp;
    press(&mut scene, KeyCode::KeyC);
    run_walk_out(&mut scene);
    assert_ne!(scene.body(rig.body).hex, stopped.0, "довод продвинул бойца");
    press_undo(&mut scene);
    assert_eq!(scene.body(rig.body).hex, stopped.0);
    assert_eq!(scene.body(rig.body).current_mp, with_points);
    assert_eq!(
        scene.turn.walkers.target_of(rig.body),
        Some(rig.far),
        "довод стёр запись, отмена вернула её"
    );
    set_test_flag(YOLO_UNDO_MOVE_KEY, None);
}

/// Смена стойки после хода -- необратимое: отмена отказывает, боец остаётся где стоит.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_stance_change_after_the_walk_seals_the_undo() {
    option_on();
    let mut scene = real_h_house();
    let rig = rig(&mut scene);
    give_budget(&mut scene, &rig, 8);
    click_walk(&mut scene, rig.near);
    run_walk_out(&mut scene);
    press(&mut scene, KeyCode::KeyS);
    let sat = state_of(&scene, rig.body);
    assert_eq!(sat.0, rig.near);
    press_undo(&mut scene);
    assert_eq!(state_of(&scene, rig.body), sat, "отмена отказала");
    assert!(scene.turn.move_undo.is_empty(), "стопка сброшена");
    set_test_flag(YOLO_UNDO_MOVE_KEY, None);
}

/// Необратимое событие трассы (дверь, выстрел, замеченный враг и т.п.) запечатывает отмену.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_irreversible_trace_event_seals_the_undo_but_walk_and_camera_events_do_not() {
    option_on();
    let mut scene = real_h_house();
    let rig = rig(&mut scene);
    give_budget(&mut scene, &rig, 8);
    click_walk(&mut scene, rig.near);
    run_walk_out(&mut scene);
    let walked = state_of(&scene, rig.body);
    // Обратимые события отмены не трогают.
    scene.note_trace("camera_focus", None, None, String::new());
    scene.note_trace("walk_end", Some(rig.body), None, String::new());
    assert_eq!(
        scene.turn.move_undo.get(&rig.body).map(Vec::len),
        Some(1),
        "стопка цела"
    );
    scene.note_trace("enemy_spotted", Some(rig.body), None, String::new());
    press_undo(&mut scene);
    assert_eq!(state_of(&scene, rig.body), walked);
    assert!(scene.turn.move_undo.is_empty());
    set_test_flag(YOLO_UNDO_MOVE_KEY, None);
}

/// Передача хода запечатывает отмену: очки нового хода залиты заново.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn ending_the_turn_seals_the_undo() {
    option_on();
    let mut scene = real_h_house();
    let rig = rig(&mut scene);
    give_budget(&mut scene, &rig, 8);
    click_walk(&mut scene, rig.near);
    run_walk_out(&mut scene);
    let counter = scene.turn.counter;
    press(&mut scene, KeyCode::Enter);
    for _ in 0..600 {
        scene.pump_turn_ring();
        scene.debug_advance_movement(Duration::from_millis(16));
        if scene.turn.counter != counter && scene.player_side_has_the_turn() {
            break;
        }
    }
    assert_ne!(scene.turn.counter, counter, "ход сменился");
    let now = state_of(&scene, rig.body);
    press_undo(&mut scene);
    assert_eq!(
        state_of(&scene, rig.body),
        now,
        "после смены хода отмены нет"
    );
    set_test_flag(YOLO_UNDO_MOVE_KEY, None);
}

/// Прежнее место занято другим телом: отмена отказывает, но стопка цела -- освободят клетку, отмена пойдёт.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_taken_origin_refuses_the_undo_until_it_is_free_again() {
    option_on();
    let mut scene = real_h_house();
    let rig = rig(&mut scene);
    give_budget(&mut scene, &rig, 8);
    let before = state_of(&scene, rig.body);
    click_walk(&mut scene, rig.near);
    run_walk_out(&mut scene);
    let other = scene
        .bodies()
        .map(|(number, _)| number)
        .find(|&number| number != rig.body)
        .expect("на h_house есть другие тела");
    let other_hex = scene.body(other).hex;
    assert!(scene.debug_teleport_body(other, rig.start));
    let walked = state_of(&scene, rig.body);
    press_undo(&mut scene);
    assert_eq!(state_of(&scene, rig.body), walked, "место занято -- отказ");
    assert_eq!(
        scene.turn.move_undo.get(&rig.body).map(Vec::len),
        Some(1),
        "стопка цела"
    );
    assert!(scene.debug_teleport_body(other, other_hex));
    press_undo(&mut scene);
    assert_eq!(
        state_of(&scene, rig.body),
        before,
        "клетку освободили -- отмена пошла"
    );
    set_test_flag(YOLO_UNDO_MOVE_KEY, None);
}
