//! Тесты сцены: YOLO «группа отряда» (`port.yolo.squad_group`) на h_house. Клавиши — настоящими событиями окна.

use super::*;
use crate::core::config::YOLO_SQUAD_GROUP_KEY;

#[expect(dead_code, reason = "кадр ходьбы — для тестов приказа, задача 6")]
const FRAME: Duration = Duration::from_millis(16);

/// Отряд из трёх на h_house: свой герой, Бартоломью и ещё один житель, переведённые в отряд. Вне боя, очки с запасом.
fn trio(option: bool) -> (GameScene, Vec<usize>) {
    set_test_flag(YOLO_SQUAD_GROUP_KEY, Some(option));
    let mut scene = real_h_house();
    quiet_after_load();
    let hero = squad_body(&scene);
    let mut extra: Vec<usize> = scene
        .bodies()
        .filter(|(number, placement)| {
            *number != hero
                && !placement.is_vehicle
                && placement.health.is_some_and(|h| h.current > 0)
        })
        .map(|(number, _)| number)
        .collect();
    // Бартоломью первым, остальные — по номеру.
    extra.sort_by_key(|&n| (scene.body(n).sys_name != "bartolomiu", n));
    for &body in extra.iter().take(2) {
        assert!(scene.debug_set_body_team(body, registry::TEAM_PLAYER_SQUAD));
    }
    scene.debug_pin_combat_mode(Some(false));
    scene.debug_cheat_squad_mp(999);
    scene.debug_set_frame_size(1280, 720);
    let members = scene.squad_panel_order();
    assert_eq!(members.len(), 3, "в отряде трое");
    assert!(scene.debug_select(members[0]));
    (scene, members)
}

fn done() {
    set_test_flag(YOLO_SQUAD_GROUP_KEY, None);
}

fn chord(scene: &mut GameScene, modifier: KeyCode, code: KeyCode) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (1280, 720);
    scene.on_event(key_event(modifier, true), &mut ctx);
    scene.on_event(key_event(code, true), &mut ctx);
    scene.on_event(key_event(code, false), &mut ctx);
    scene.on_event(key_event(modifier, false), &mut ctx);
}

fn tap(scene: &mut GameScene, code: KeyCode) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (1280, 720);
    scene.on_event(key_event(code, true), &mut ctx);
    scene.on_event(key_event(code, false), &mut ctx);
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn ctrl_a_selects_the_whole_squad_and_empties_the_lower_panel() {
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    assert_eq!(scene.world.group, members, "в группе все, порядком панели");
    assert_eq!(scene.world.selected, None, "одиночного выбора нет");
    let hud = scene.hud_state();
    assert!(hud.selected.is_none(), "нижняя панель пуста");
    assert!(
        hud.monitors
            .iter()
            .all(|row| row.portrait == crate::level::hud::PortraitState::Normal),
        "все аватарки подсвечены"
    );
    assert_eq!(
        scene.messages.lines.last().map(String::as_str),
        Some("Выделено бойцов: 3")
    );
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn without_the_option_ctrl_a_does_nothing() {
    let (mut scene, members) = trio(false);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    assert!(scene.world.group.is_empty());
    assert_eq!(scene.world.selected, Some(members[0]));
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn shift_digit_builds_the_group_and_toggles_a_member_out() {
    let (mut scene, members) = trio(true);
    // Выбран первый; Shift+3 — группа {1, 3}.
    chord(&mut scene, KeyCode::ShiftLeft, KeyCode::Digit3);
    assert_eq!(scene.world.group, vec![members[0], members[2]]);
    assert_eq!(scene.world.selected, None);
    // Shift+2 — добавить второго; порядок — порядок панели.
    chord(&mut scene, KeyCode::ShiftLeft, KeyCode::Digit2);
    assert_eq!(scene.world.group, members);
    // Shift+3 повторно — третий выходит.
    chord(&mut scene, KeyCode::ShiftLeft, KeyCode::Digit3);
    assert_eq!(scene.world.group, vec![members[0], members[1]]);
    // Shift+2 — остался один: он становится обычным выбранным.
    chord(&mut scene, KeyCode::ShiftLeft, KeyCode::Digit2);
    assert!(scene.world.group.is_empty());
    assert_eq!(scene.world.selected, Some(members[0]));
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn shift_digit_with_nothing_selected_selects_that_member() {
    let (mut scene, members) = trio(true);
    scene.deselect();
    chord(&mut scene, KeyCode::ShiftLeft, KeyCode::Digit2);
    assert!(scene.world.group.is_empty());
    assert_eq!(scene.world.selected, Some(members[1]));
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_plain_digit_or_escape_drops_the_group() {
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    tap(&mut scene, KeyCode::Digit2);
    assert!(scene.world.group.is_empty());
    assert_eq!(scene.world.selected, Some(members[1]));
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    tap(&mut scene, KeyCode::Escape);
    assert!(scene.world.group.is_empty());
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_dead_member_leaves_the_group_and_the_last_one_becomes_selected() {
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    assert_eq!(scene.world.group, members, "до гибели в группе все трое");
    assert_eq!(scene.world.selected, None);
    for &body in &members[1..] {
        scene
            .body_mut(body)
            .health
            .as_mut()
            .expect("здоровье")
            .current = 0;
    }
    scene.prune_squad_group();
    assert!(scene.world.group.is_empty());
    assert_eq!(scene.world.selected, Some(members[0]));
    done();
}

/// На macOS Cmd+буква = Ctrl+буква для Ctrl-действий: Cmd+A выделяет отряд.
#[cfg(target_os = "macos")]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn cmd_a_selects_the_whole_squad_on_macos() {
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::SuperLeft, KeyCode::KeyA);
    assert_eq!(scene.world.group, members);
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn every_group_member_gets_a_selection_ring() {
    let (mut scene, members) = trio(true);
    let one = scene.selection_ring_sprites().len();
    assert!(one > 0, "у одиночного выбора кольцо есть");
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    assert_eq!(scene.selection_ring_sprites().len(), one * members.len());
    done();
}
