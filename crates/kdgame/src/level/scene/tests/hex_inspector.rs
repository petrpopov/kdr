//! Режим разработчика и инспектор гекса ([`crate::core::dev_mode`], `debug/hex_inspector.rs`).
use super::*;

fn ctrl_x(scene: &mut GameScene, ctx: &mut SceneCtx<'_>) {
    scene.on_event(key_event(KeyCode::ControlLeft, true), ctx);
    scene.on_event(key_event(KeyCode::KeyX, true), ctx);
    scene.on_event(key_event(KeyCode::KeyX, false), ctx);
    scene.on_event(key_event(KeyCode::ControlLeft, false), ctx);
}

#[test]
fn hex_steps_counts_edges_on_the_odd_row_layout() {
    use crate::level::scene::debug::hex_steps as steps;
    assert_eq!(steps((5, 4), (5, 4)), 0);
    // Соседи по ряду и по диагонали.
    assert_eq!(steps((5, 4), (6, 4)), 1);
    assert_eq!(steps((5, 4), (5, 5)), 1);
    assert_eq!(steps((5, 4), (4, 5)), 1);
    assert_eq!(steps((5, 4), (5, 3)), 1);
    // Через два ряда по вертикали — два шага; вдоль ряда — разность x.
    assert_eq!(steps((5, 4), (5, 6)), 2);
    assert_eq!(steps((0, 0), (9, 0)), 9);
    // Симметрия.
    assert_eq!(steps((2, 7), (8, 1)), steps((8, 1), (2, 7)));
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_debug_keys_do_nothing_outside_developer_mode() {
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    crate::core::dev_mode::set_thread_override(Some(false));
    let god_before = scene.debug.god_teams.contains(squad::PLAYER_TEAM);
    scene.on_event(key_event(KeyCode::KeyQ, true), &mut ctx);
    assert_eq!(
        scene.debug.god_teams.contains(squad::PLAYER_TEAM),
        god_before,
        "Q без режима разработчика ничего не включает"
    );
    ctrl_x(&mut scene, &mut ctx);
    assert!(!crate::core::dev_mode::inspector_on());
    crate::core::dev_mode::set_thread_override(Some(true));
    scene.on_event(key_event(KeyCode::KeyQ, true), &mut ctx);
    assert_ne!(
        scene.debug.god_teams.contains(squad::PLAYER_TEAM),
        god_before,
        "в режиме разработчика Q переключает неуязвимость"
    );
    crate::core::dev_mode::set_thread_override(None);
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn ctrl_x_toggles_the_inspector_and_the_report_names_the_hex_and_its_body() {
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    crate::core::dev_mode::set_thread_override(Some(true));
    assert!(!crate::core::dev_mode::inspector_on());
    scene.on_event(key_event(KeyCode::KeyX, true), &mut ctx);
    scene.on_event(key_event(KeyCode::KeyX, false), &mut ctx);
    assert!(
        !crate::core::dev_mode::inspector_on(),
        "X без Ctrl инспектор не трогает"
    );
    ctrl_x(&mut scene, &mut ctx);
    assert!(crate::core::dev_mode::inspector_on(), "Ctrl+X включает");
    ctrl_x(&mut scene, &mut ctx);
    assert!(!crate::core::dev_mode::inspector_on(), "Ctrl+X выключает");

    let fighter = squad_body(&scene);
    scene.select(fighter);
    let hex = scene.body(fighter).hex;
    let lines = scene.hex_report(hex);
    assert!(
        lines[0].starts_with(&format!("hex {hex} ")),
        "первая строка называет гекс: {lines:?}"
    );
    let name = scene.body(fighter).sys_name.clone();
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("тела:") && line.contains(&name)),
        "на гексе назван стоящий боец: {lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("до выбранного: 0")),
        "до выбранного бойца — 0 шагов: {lines:?}"
    );
    crate::core::dev_mode::set_thread_override(None);
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_inspector_draws_quads_only_while_on() {
    let mut scene = real_level("h_sandbox");
    crate::core::dev_mode::set_thread_override(Some(true));
    let fighter = squad_body(&scene);
    scene.select(fighter);
    let hex = scene.body(fighter).hex;
    let center = scene
        .world
        .sealed_grid
        .as_ref()
        .expect("уровень с сеткой")
        .hexes[hex]
        .center;
    scene.cursor.pick = Some(Pick::Hex {
        hex,
        point: center,
        distance: 1.0,
    });
    scene.input.cursor_screen = Some((400.0, 300.0));
    let clip = [0, 0, 1600, 1200];
    let count = |scene: &GameScene| {
        let mut builder = crate::level::ui::UiBuilder::new(&scene.ui.resources);
        scene.draw_hex_inspector(&mut builder, 1600, 1200, clip);
        builder.finish().counts().0
    };
    assert_eq!(count(&scene), 0, "выключенный не рисует ничего");
    scene.toggle_hex_inspector();
    assert!(crate::core::dev_mode::inspector_on());
    assert!(count(&scene) > 10, "включённый рисует фон и строки текста");
    scene.toggle_hex_inspector();
    assert_eq!(count(&scene), 0);
    crate::core::dev_mode::set_thread_override(None);
}
