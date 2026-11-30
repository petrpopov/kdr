//! Тесты сцены: YOLO «группа отряда» (`port.yolo.squad_group`) на h_house. Клавиши — настоящими событиями окна.

use super::*;
use crate::core::config::{YOLO_CONCURRENT_ORDERS_KEY, YOLO_SQUAD_GROUP_KEY};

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
    let mut ctx = crate::testkit::ctx();
    scene.input.frame_size = (1280, 720);
    scene.on_event(key_event(modifier, true), &mut ctx);
    scene.on_event(key_event(code, true), &mut ctx);
    scene.on_event(key_event(code, false), &mut ctx);
    scene.on_event(key_event(modifier, false), &mut ctx);
}

fn tap(scene: &mut GameScene, code: KeyCode) {
    let mut ctx = crate::testkit::ctx();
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
    let count = members.len().to_string();
    assert!(
        scene
            .messages
            .lines
            .last()
            .is_some_and(|line| line.contains(&count)),
        "лента называет число выделенных: {:?}",
        scene.messages.lines.last()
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

/// Наводит курсор на клетку `hex`, прогоняет кадровую цепочку курсора и щёлкает, как мышь. Возвращает менеджер кадра.
fn click_hex(scene: &mut GameScene, hex: usize) -> CursorManager {
    scene.debug_set_cursor_hex(Some(hex));
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    scene.debug_tactical_click();
    manager
}

/// Враги, враждебные отряду (и герою, и отряду в целом — гейт врага на ходу спрашивает второе), сняты с карты: тесты приказа меряют раздачу клеток и ОД, а не остановку по новому врагу (её — свой тест).
fn without_enemies(scene: &mut GameScene, members: &[usize]) {
    let hostile: Vec<usize> = scene
        .bodies_on_map()
        .map(|(number, _)| number)
        .filter(|number| !members.contains(number))
        .filter(|&number| {
            scene.debug_hostile_between(members[0], number) || scene.is_hostile_to_player(number)
        })
        .collect();
    for number in hostile {
        scene.debug_disappear_body(number);
    }
}

/// Кадры ходьбы, пока все не встанут.
fn run_out(scene: &mut GameScene) {
    for _ in 0..40_000 {
        if !scene.is_moving() {
            return;
        }
        scene.debug_advance_movement(FRAME);
    }
    panic!("ходьбы не кончились");
}

/// Свободная клетка в 8..=12 шагах от клетки `from`.
fn far_target(scene: &GameScene, from: usize) -> usize {
    let sealed = scene.world.sealed_grid.as_ref().expect("сетка");
    let occupancy = scene.occupancy_by_hex();
    let field = PassField::compute(sealed, from, occupant_lookup(&occupancy));
    (0..sealed.hexes.len())
        .find(|&hex| {
            occupancy.get(hex).copied().flatten().is_none()
                && field
                    .distance(hex)
                    .is_some_and(|hops| (8..=12).contains(&hops))
        })
        .expect("есть клетка в 8..12 шагах")
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_group_order_sends_everyone_and_each_ends_on_his_own_cell() {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let target = far_target(&scene, scene.body(members[0]).hex);
    // Точка — тому, чей путь до неё короче (при равенстве — первому по панели).
    let nearest = *members
        .iter()
        .min_by_key(|&&body| {
            scene
                .player_route_ignoring(body, target, &members)
                .map_or(usize::MAX, |route| route.len())
        })
        .expect("члены");
    assert_eq!(click_hex(&mut scene, target), CursorManager::Move);
    assert_eq!(
        scene.movement.group_walkers, members,
        "пошли все, порядком панели"
    );
    run_out(&mut scene);
    let ends: Vec<usize> = members.iter().map(|&body| scene.body(body).hex).collect();
    assert_eq!(scene.body(nearest).hex, target, "ближний — в точку");
    let mut unique = ends.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), ends.len(), "клетки разные: {ends:?}");
    assert!(
        scene.movement.group_walkers.is_empty(),
        "групповой приказ закрыт"
    );
    assert_eq!(scene.world.group, members, "группа осталась выделенной");
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_click_on_an_open_exit_places_the_group_on_red_cells_before_nearer_floor() {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let target = far_target(&scene, scene.body(members[0]).hex);
    let occupancy = scene.occupancy_by_hex();
    let field = PassField::compute(
        scene.world.sealed_grid.as_ref().unwrap(),
        target,
        occupant_lookup(&occupancy),
    );
    let mut red = vec![target];
    red.extend(
        (0..occupancy.len())
            .filter(|&at| {
                occupancy[at].is_none()
                    && field
                        .distance(at)
                        .is_some_and(|hops| (3..=5).contains(&hops))
            })
            .take(2),
    );
    assert_eq!(red.len(), 3);
    for grid in [
        scene.world.grid.as_mut().unwrap(),
        scene
            .world
            .sealed_grid
            .as_mut()
            .unwrap()
            .crossing_joints_mut(),
    ] {
        // Контрольная зона: прочие клетки рядом с целью не красные.
        for property in &mut grid.properties {
            property.joint = 0;
        }
        let property = grid.properties.len();
        grid.properties.push(crate::logic::grid::HexProperty {
            joint: 1,
            ..Default::default()
        });
        for &at in &red {
            grid.hexes[at].property = Some(property);
        }
    }
    let assigned: BTreeSet<_> = scene
        .plan_group_cells_to(target)
        .into_iter()
        .flatten()
        .collect();
    assert_eq!(assigned, red.into_iter().collect());
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_cell_held_by_a_stranger_is_not_handed_out() {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    // Точка — клетка, где стоит чужое живое тело на карте (не из отряда, не техника), в той же части карты, что отряд (по геометрии, без тел).
    let occupancy = scene.occupancy_by_hex();
    let sealed = scene.world.sealed_grid.as_ref().expect("сетка");
    let empty = vec![None; occupancy.len()];
    let from_first =
        PassField::compute(sealed, scene.body(members[0]).hex, occupant_lookup(&empty));
    let stranger_hex = scene
        .bodies_on_map()
        .filter(|(number, placement)| {
            !members.contains(number)
                && !placement.is_vehicle
                && placement.health.is_some_and(|h| h.current > 0)
                && occupancy.get(placement.hex).copied().flatten() == u32::try_from(*number).ok()
        })
        .map(|(_, placement)| placement.hex)
        .find(|&hex| from_first.distance(hex).is_some())
        .expect("на h_house есть чужие в той же части карты");
    scene.debug_set_cursor_hex(Some(stranger_hex));
    assert!(scene.order_group_to_hex(stranger_hex), "группа пошла");
    run_out(&mut scene);
    for &body in &members {
        assert_ne!(
            scene.body(body).hex,
            stranger_hex,
            "в занятую клетку не встали"
        );
    }
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn in_combat_a_member_short_of_points_stops_on_the_way() {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    scene.debug_pin_combat_mode(Some(true));
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let poor = members[2];
    let per_hex = scene
        .body(poor)
        .movement
        .as_ref()
        .expect("снимок")
        .mp_per_hex;
    scene.body_mut(poor).current_mp = Some(3 * per_hex);
    scene.refresh_movement_of(poor);
    let start = scene.body(poor).hex;
    // Точка — далеко от бедного: его клетка у точки дальше трёх шагов.
    let target = far_target(&scene, start);
    assert!(scene.order_group_to_hex(target), "группа пошла");
    assert!(
        scene.movement.group_walkers.contains(&poor),
        "бедный пошёл со всеми"
    );
    run_out(&mut scene);
    assert_ne!(scene.body(poor).hex, start, "дошёл, сколько хватило");
    assert_eq!(
        scene.body(poor).current_mp,
        Some(0),
        "очки кончились в пути"
    );
    assert!(
        scene.turn.walkers.target_of(poor).is_some(),
        "записан в недошедшие"
    );
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn clicking_one_member_while_grouped_selects_only_him() {
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    scene.debug_click_body(members[1]);
    assert!(scene.world.group.is_empty());
    assert_eq!(scene.world.selected, Some(members[1]));
    done();
}

/// Заметил врага один — встают все ходоки группового приказа, сообщение одно.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn when_one_spots_an_enemy_the_whole_group_stops() {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let target = far_target(&scene, scene.body(members[0]).hex);
    assert!(scene.order_group_to_hex(target));
    for _ in 0..10 {
        scene.debug_advance_movement(FRAME);
    }
    assert_eq!(scene.movement.active.len(), members.len(), "идут все");
    // `interrupt_walk_at_hex` враждебность не проверяет (её проверяет `interrupt_walk_on_new_enemy`): «врагом» годится любое чужое тело на карте.
    let enemy = scene
        .bodies_on_map()
        .find(|(number, placement)| !members.contains(number) && !placement.is_vehicle)
        .map(|(number, _)| number)
        .expect("чужой");
    let spotter = members[1];
    let hex = scene
        .movement
        .active
        .iter()
        .find(|active| active.index == spotter)
        .and_then(|active| active.body.reached_hex())
        .unwrap_or_else(|| scene.body(spotter).hex);
    let lines = scene.messages.lines.len();
    scene.interrupt_walk_at_hex(spotter, enemy, hex);
    scene.debug_advance_movement(FRAME);
    assert!(!scene.is_moving(), "встали все");
    assert_eq!(scene.messages.lines.len(), lines + 1, "сообщение одно");
    for &body in &members {
        assert_ne!(scene.body(body).hex, target, "до точки никто не дошёл");
    }
    assert!(
        scene.movement.group_walkers.is_empty() && !scene.movement.group_halt,
        "групповой приказ закрыт"
    );
    done();
}

/// Двойной щелчок посреди группового приказа — вся группа доходит за кадр.
fn double_click_finishes_the_group(concurrent: bool) {
    set_test_flag(YOLO_CONCURRENT_ORDERS_KEY, Some(concurrent));
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let target = far_target(&scene, scene.body(members[0]).hex);
    assert!(scene.order_group_to_hex(target));
    scene.activity_input_press(true);
    scene.debug_advance_movement(FRAME);
    assert!(!scene.is_moving(), "все дошли за кадр");
    assert!(
        members.iter().any(|&body| scene.body(body).hex == target),
        "кто-то в точке"
    );
    set_test_flag(YOLO_CONCURRENT_ORDERS_KEY, None);
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_double_click_finishes_the_whole_group_walk_at_once() {
    double_click_finishes_the_group(false);
}

/// То же при включённых «приказах нескольким бойцам»: там щелчок трогает только ходьбу выбранного, а при группе выбранного нет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_double_click_finishes_the_whole_group_walk_with_concurrent_orders_on() {
    double_click_finishes_the_group(true);
}

/// Групповая остановка застаёт ходока `members[0]` на клетке стоящего члена группы (`members[2]` поставлен на его пути без ходьбы): ходок не встаёт на неё, а идёт до свободной. `spotter_walks_on` — заметил врага сам этот ходок (иначе — `members[1]`).
fn group_halt_on_a_mate_cell(spotter_walks_on: bool) {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let target = far_target(&scene, scene.body(members[0]).hex);
    assert!(scene.order_group_to_hex(target));
    let (walker, parked) = (members[0], members[2]);
    let path: Vec<usize> = scene
        .movement
        .active
        .iter()
        .find(|active| active.index == walker)
        .map(|active| active.body.path().to_vec())
        .expect("ходок идёт");
    assert!(path.len() > 4, "путь длинный: {path:?}");
    let blocked = path[2];
    // Третий ходьбы лишён (стоящий).
    scene
        .movement
        .active
        .retain(|active| active.index != parked);
    let reached = |scene: &GameScene| {
        scene
            .movement
            .active
            .iter()
            .find(|active| active.index == walker)
            .and_then(|active| active.body.reached_hex())
    };
    for _ in 0..2_000 {
        if reached(&scene) == Some(blocked) {
            break;
        }
        scene.debug_advance_movement(FRAME);
    }
    assert_eq!(reached(&scene), Some(blocked), "ходок вошёл в клетку");
    // Стоящий — на клетке, где ходок уже стоит. Живая ходьба в клетку стоящего не входит ([`GameScene::group_step_gate`]), но мгновенный доход и страховка с чужой конечной клетки — входят: правило остановки проверяется на таком положении, поставленном вручную.
    scene.body_mut(parked).hex = blocked;
    let spotter = if spotter_walks_on { walker } else { members[1] };
    let hex = scene
        .movement
        .active
        .iter()
        .find(|active| active.index == spotter)
        .and_then(|active| active.body.reached_hex())
        .unwrap_or_else(|| scene.body(spotter).hex);
    let enemy = scene
        .bodies_on_map()
        .find(|(number, placement)| !members.contains(number) && !placement.is_vehicle)
        .map(|(number, _)| number)
        .expect("чужой");
    let lines = scene.messages.lines.len();
    scene.interrupt_walk_at_hex(spotter, enemy, hex);
    run_out(&mut scene);
    let ends: Vec<usize> = members.iter().map(|&body| scene.body(body).hex).collect();
    let mut unique = ends.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), ends.len(), "клетки разные: {ends:?}");
    assert_ne!(
        scene.body(walker).hex,
        blocked,
        "на клетке стоящего не встал"
    );
    assert_eq!(scene.messages.lines.len(), lines + 1, "сообщение одно");
    assert!(
        scene.movement.group_walkers.is_empty() && !scene.movement.group_halt,
        "групповой приказ закрыт"
    );
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_halted_mate_does_not_stop_on_a_standing_mates_cell() {
    group_halt_on_a_mate_cell(false);
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_spotter_does_not_stop_on_a_standing_mates_cell() {
    group_halt_on_a_mate_cell(true);
}

/// Бой: у бойца нет очков — он стоит, и его клетку никто из группы не получает, даже если щёлкнули прямо в неё.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn in_combat_a_member_without_points_keeps_his_cell() {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    scene.debug_pin_combat_mode(Some(true));
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let still = members[2];
    // Идущим очков с запасом на любой путь: проверяется раздача, а не нехватка.
    for &body in &members[..2] {
        scene.body_mut(body).current_mp = Some(9_999);
        scene.refresh_movement_of(body);
    }
    scene.body_mut(still).current_mp = Some(0);
    scene.refresh_movement_of(still);
    let held = scene.body(still).hex;
    let plan = scene.plan_group_orders_to(held);
    assert_eq!(plan[2], None, "стоящему приказа нет");
    assert!(
        !plan.contains(&Some(held)),
        "его клетку не раздали: {plan:?}"
    );
    assert!(scene.order_group_to_hex(held), "группа пошла");
    assert!(
        !scene.movement.group_walkers.contains(&still),
        "без очков не пошёл"
    );
    run_out(&mut scene);
    assert_eq!(scene.body(still).hex, held, "стоит на своей");
    for (&body, cell) in members.iter().zip(&plan) {
        if let Some(cell) = cell {
            assert_eq!(scene.body(body).hex, *cell, "#{body} дошёл до своей клетки");
        }
    }
    let ends: Vec<usize> = members.iter().map(|&body| scene.body(body).hex).collect();
    let mut unique = ends.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), ends.len(), "клетки разные: {ends:?}");
    done();
}

/// Бой: на пути насквозь стоит товарищ без очков, обход есть, но длиннее, а очков у бойца ровно до клетки стоящего. Сквозь стоящего не ходят ({ВЫВ решение порта}, решение владельца): боец идёт в обход и встаёт там, где кончились очки; в клетку стоящего не входит ни разу, клетки всех разные. Не дошёл по запасу — в «недошедших», как одиночный.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn in_combat_a_member_short_of_points_detours_a_standing_mate() {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    scene.debug_pin_combat_mode(Some(true));
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let (short, still) = (members[0], members[2]);
    for &body in &members {
        set_mp(&mut scene, body, 9_999);
    }
    set_mp(&mut scene, still, 0);
    let (target, held, cell, through) =
        park_mate_on_walkers_route(&mut scene, &members, short, still);
    let at = through
        .iter()
        .position(|&hex| hex == held)
        .expect("на пути");
    let per_hex = scene
        .body(short)
        .movement
        .as_ref()
        .expect("снимок")
        .mp_per_hex;
    let hexes = i32::try_from(at + 1).expect("малое");
    set_mp(&mut scene, short, hexes * per_hex);
    assert!(scene.order_group_to_hex(target), "группа пошла");
    let route = walk_path(&scene, short);
    assert!(
        !route.contains(&held),
        "путь обходит стоящего: {route:?} (насквозь {through:?})"
    );
    assert_eq!(route.last(), Some(&cell), "идёт к своей клетке в обход");
    let mut frames = 0;
    while scene.is_moving() {
        assert!(frames < 40_000, "ходьбы не кончились");
        assert_ne!(
            live_hex(&scene, short),
            held,
            "кадр {frames}: вошёл к стоящему"
        );
        scene.debug_advance_movement(FRAME);
        frames += 1;
    }
    assert_eq!(scene.body(still).hex, held, "стоящий стоит");
    assert_ne!(scene.body(short).hex, held, "не на клетке стоящего");
    assert!(
        route.contains(&scene.body(short).hex),
        "встал на своём пути"
    );
    assert!(
        scene.turn.walkers.target_of(short).is_some(),
        "не дошёл по запасу — в «недошедших»"
    );
    let ends: Vec<usize> = members.iter().map(|&body| scene.body(body).hex).collect();
    let mut unique = ends.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), ends.len(), "клетки разные: {ends:?}");
    done();
}

/// Бой: стоящий товарищ без очков перекрыл проход шириной в клетку, обхода нет вовсе. Боец идёт по пути насквозь только до последней свободной клетки ПЕРЕД стоящим и встаёт там ({ВЫВ решение порта}, решение владельца «нет прохода — остановиться»); в клетку стоящего не входит ни разу, в «недошедшие» не попадает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_standing_mate_in_a_one_cell_passage_stops_the_walker_before_him() {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    scene.debug_pin_combat_mode(Some(true));
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let (walker, still) = (members[0], members[2]);
    for &body in &members {
        set_mp(&mut scene, body, 9_999);
    }
    set_mp(&mut scene, still, 0);
    let (target, held, through) = park_mate_in_a_passage(&mut scene, &members, walker, still)
        .expect("на h_house нет прохода шириной в клетку");
    let at = through
        .iter()
        .position(|&hex| hex == held)
        .expect("на пути");
    assert!(at >= 1, "перед стоящим есть клетка пути");
    assert!(scene.order_group_to_hex(target), "группа пошла");
    let route = walk_path(&scene, walker);
    assert!(
        route.len() <= at && route == through[..route.len()],
        "путь — начало пути насквозь до стоящего: {route:?} (насквозь {through:?})"
    );
    let mut frames = 0;
    while scene.is_moving() {
        assert!(frames < 40_000, "ходьбы не кончились");
        assert_ne!(
            live_hex(&scene, walker),
            held,
            "кадр {frames}: вошёл к стоящему"
        );
        scene.debug_advance_movement(FRAME);
        frames += 1;
    }
    assert_eq!(scene.body(still).hex, held, "стоящий стоит");
    assert_eq!(
        Some(&scene.body(walker).hex),
        route.last(),
        "встал в конце укороченного пути"
    );
    assert!(
        scene.turn.walkers.target_of(walker).is_none(),
        "вставший перед стоящим не в недошедших"
    );
    let ends: Vec<usize> = members.iter().map(|&body| scene.body(body).hex).collect();
    let mut unique = ends.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), ends.len(), "клетки разные: {ends:?}");
    done();
}

/// Постановка «стоящий товарищ `mate` в проходе шириной в клетку на пути ходока `walker`»: клетка пути, без которой до клетки ходока не дойти вовсе. Сначала ищется такая клетка на пути к точке (дёшево, без раздачи), потом раздача с товарищем на ней. Ответ — (точка, клетка товарища, путь насквозь к клетке ходока).
fn park_mate_in_a_passage(
    scene: &mut GameScene,
    members: &[usize],
    walker: usize,
    mate: usize,
) -> Option<(usize, usize, Vec<usize>)> {
    let walker_rank = members.iter().position(|&b| b == walker).expect("в группе");
    let home = scene.body(mate).hex;
    let start = scene.body(walker).hex;
    let sealed = scene.world.sealed_grid.as_ref().expect("сетка");
    let occupancy = scene.occupancy_by_hex();
    let field = PassField::compute(sealed, start, occupant_lookup(&occupancy));
    let mut targets: Vec<usize> = (0..sealed.hexes.len())
        .filter(|&hex| {
            occupancy.get(hex).copied().flatten().is_none()
                && field.distance(hex).is_some_and(|hops| hops >= 3)
        })
        .collect();
    targets.sort_by_key(|&hex| field.distance(hex));
    for target in targets {
        park_on(scene, mate, home);
        let Some(path) = scene.player_route_ignoring(walker, target, members) else {
            continue;
        };
        for &hex in path.iter().take(path.len().saturating_sub(1)).skip(1) {
            if scene
                .player_route_avoiding(walker, target, members, &[hex])
                .is_some()
            {
                continue;
            }
            park_on(scene, mate, hex);
            let cells = scene.plan_group_cells_to(target);
            let Some(cell) = cells[walker_rank] else {
                park_on(scene, mate, home);
                continue;
            };
            let through = scene.player_route_ignoring(walker, cell, members);
            let around = scene.player_route_avoiding(walker, cell, members, &[hex]);
            if let (Some(through), None) = (through, around) {
                if through.contains(&hex) {
                    return Some((target, hex, through));
                }
            }
            park_on(scene, mate, home);
        }
    }
    park_on(scene, mate, home);
    None
}

/// Бой: путь насквозь идёт через клетку СТОЯЩЕГО товарища (без очков), а обход длиннее — на пару клеток или больше чем на три. Сквозь стоящего не ходят ({ВЫВ решение порта}): боец идёт в обход, какой бы длины он ни был, и доходит; стоящий стоит.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_member_walks_around_a_standing_mate() {
    for long in [false, true] {
        let (mut scene, members) = trio(true);
        without_enemies(&mut scene, &members);
        scene.debug_pin_combat_mode(Some(true));
        chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
        let (walker, mate) = (members[0], members[2]);
        for &body in &members {
            set_mp(&mut scene, body, 9_999);
        }
        set_mp(&mut scene, mate, 0);
        let (target, parked, cell, through) =
            find_parked_mate(&mut scene, &members, walker, mate, |through, around| {
                around.is_some_and(|around| {
                    let extra = around.len().saturating_sub(through.len());
                    if long {
                        extra > 3
                    } else {
                        (1..=3).contains(&extra)
                    }
                })
            })
            .unwrap_or_else(|| {
                panic!("на h_house нет постановки «обход длиннее» (длинный: {long})")
            });
        assert!(scene.order_group_to_hex(target), "группа пошла");
        assert!(
            !scene.movement.group_walkers.contains(&mate),
            "товарищ стоит"
        );
        let route = walk_path(&scene, walker);
        assert_eq!(route.last(), Some(&cell), "идёт к своей клетке");
        assert!(
            !route.contains(&parked),
            "путь обходит стоящего: {route:?} (насквозь {through:?})"
        );
        if !long {
            assert!(
                route.len() <= through.len() + 3,
                "короткий обход берётся коротким: {} против {}",
                route.len(),
                through.len()
            );
        }
        run_out(&mut scene);
        assert_eq!(scene.body(walker).hex, cell, "дошёл (длинный: {long})");
        assert_eq!(scene.body(mate).hex, parked, "стоящий стоит");
        done();
    }
}

/// Свободные клетки в 8..=12 шагах от `from` (все, по номеру).
fn far_targets(scene: &GameScene, from: usize) -> Vec<usize> {
    let sealed = scene.world.sealed_grid.as_ref().expect("сетка");
    let occupancy = scene.occupancy_by_hex();
    let field = PassField::compute(sealed, from, occupant_lookup(&occupancy));
    (0..sealed.hexes.len())
        .filter(|&hex| {
            occupancy.get(hex).copied().flatten().is_none()
                && field
                    .distance(hex)
                    .is_some_and(|hops| (8..=12).contains(&hops))
        })
        .collect()
}

/// Постановка «товарищ `mate` на пути насквозь ходока `walker`, обход которого на 1..=3 клетки длиннее» (обход есть, но не бесплатный). Ответ — (точка, клетка товарища, клетка ходока, путь насквозь).
fn park_mate_on_walkers_route(
    scene: &mut GameScene,
    members: &[usize],
    walker: usize,
    mate: usize,
) -> (usize, usize, usize, Vec<usize>) {
    find_parked_mate(scene, members, walker, mate, |through, around| {
        around.is_some_and(|around| (1..=3).contains(&around.len().saturating_sub(through.len())))
    })
    .expect("на h_house нет постановки «обход длиннее»")
}

/// Перебор точек приказа и клеток пути: товарищ `mate` ставится на клетку пути насквозь ходока `walker` к клетке, которую ему раздали ([`GameScene::plan_group_cells_to`]: раздача не зависит от выбора пути), и постановка берётся, если `fits(путь насквозь, путь в обход клетки товарища)`. Ответ — (точка, клетка товарища, клетка ходока, путь насквозь).
fn find_parked_mate(
    scene: &mut GameScene,
    members: &[usize],
    walker: usize,
    mate: usize,
    fits: impl Fn(&[usize], Option<&[usize]>) -> bool,
) -> Option<(usize, usize, usize, Vec<usize>)> {
    let walker_rank = members.iter().position(|&b| b == walker).expect("в группе");
    let home = scene.body(mate).hex;
    for target in far_targets(scene, scene.body(walker).hex) {
        park_on(scene, mate, home);
        let cells = scene.plan_group_cells_to(target);
        let Some(cell) = cells[walker_rank] else {
            continue;
        };
        let Some(first_path) = scene.player_route_ignoring(walker, cell, members) else {
            continue;
        };
        for &hex in first_path
            .iter()
            .take(first_path.len().saturating_sub(1))
            .skip(1)
        {
            park_on(scene, mate, hex);
            let cells = scene.plan_group_cells_to(target);
            let Some(cell) = cells[walker_rank] else {
                continue;
            };
            let Some(through) = scene.player_route_ignoring(walker, cell, members) else {
                continue;
            };
            let around = scene.player_route_avoiding(walker, cell, members, &[hex]);
            if through.contains(&hex) && fits(&through, around.as_deref()) {
                return Some((target, hex, cell, through));
            }
        }
    }
    park_on(scene, mate, home);
    None
}

/// Задать очки бойцу (бой).
fn set_mp(scene: &mut GameScene, body: usize, mp: i32) {
    scene.body_mut(body).current_mp = Some(mp);
    scene.refresh_movement_of(body);
}

/// Бой: очков ровно на путь насквозь, а на нём клетка старта ИДУЩЕГО товарища. Обход длиннее и запаса на него нет — боец идёт насквозь (товарища разводит ожидание) и доходит до своей клетки.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn in_combat_a_walking_mates_start_is_not_detoured_at_the_cost_of_points() {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    scene.debug_pin_combat_mode(Some(true));
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    for &body in &members {
        set_mp(&mut scene, body, 9_999);
    }
    let (walker, mate) = (members[0], members[2]);
    let (target, _, cell, through) = park_mate_on_walkers_route(&mut scene, &members, walker, mate);
    let per_hex = scene
        .body(walker)
        .movement
        .as_ref()
        .expect("снимок")
        .mp_per_hex;
    let hexes = i32::try_from(through.len()).expect("малое");
    set_mp(&mut scene, walker, hexes * per_hex);
    assert_eq!(
        scene.walk_budget_hexes(walker),
        hexes.unsigned_abs(),
        "очков ровно на путь"
    );
    assert!(scene.order_group_to_hex(target), "группа пошла");
    assert!(scene.movement.group_walkers.contains(&mate), "товарищ идёт");
    run_out(&mut scene);
    assert_eq!(scene.body(walker).hex, cell, "дошёл до своей клетки");
    done();
}

/// Щелчок в клетку бойца группы: точка — ему (путь ноль), он стоит на ней без приказа, остальные встают вокруг на разные клетки.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_member_already_on_his_cell_stays_put() {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let still = members[1];
    let own = scene.body(still).hex;
    let plan = scene.plan_group_orders_to(own);
    assert_eq!(plan[1], Some(own), "ему его же клетка: {plan:?}");
    assert!(scene.order_group_to_hex(own), "остальные пошли");
    assert!(!scene.movement.group_walkers.contains(&still), "он не идёт");
    run_out(&mut scene);
    assert_eq!(scene.body(still).hex, own, "стоит на своей");
    let ends: Vec<usize> = members.iter().map(|&body| scene.body(body).hex).collect();
    let mut unique = ends.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), ends.len(), "клетки разные: {ends:?}");
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn end_turn_during_a_group_walk_waits_for_everyone() {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let target = far_target(&scene, scene.body(members[0]).hex);
    assert!(scene.order_group_to_hex(target));
    scene.press_end_turn();
    assert!(scene.turn.end_turn_deferred, "конец хода отложен");
    run_out(&mut scene);
    scene.pump_deferred_end_turn();
    assert!(
        !scene.turn.end_turn_deferred,
        "отложенный конец хода сработал"
    );
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn undo_rolls_the_whole_group_order_back() {
    set_test_flag(crate::core::config::YOLO_UNDO_MOVE_KEY, Some(true));
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let before: Vec<usize> = members.iter().map(|&b| scene.body(b).hex).collect();
    let target = far_target(&scene, scene.body(members[0]).hex);
    assert!(scene.order_group_to_hex(target));
    run_out(&mut scene);
    let walked: Vec<usize> = members.iter().map(|&b| scene.body(b).hex).collect();
    assert_ne!(walked, before, "группа ушла");
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyZ);
    let after: Vec<usize> = members.iter().map(|&b| scene.body(b).hex).collect();
    assert_eq!(after, before, "все вернулись одним нажатием");
    set_test_flag(crate::core::config::YOLO_UNDO_MOVE_KEY, None);
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_sealed_member_refuses_the_group_undo_for_everyone() {
    set_test_flag(crate::core::config::YOLO_UNDO_MOVE_KEY, Some(true));
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let target = far_target(&scene, scene.body(members[0]).hex);
    assert!(scene.order_group_to_hex(target));
    run_out(&mut scene);
    let walked: Vec<usize> = members.iter().map(|&b| scene.body(b).hex).collect();
    // Стойка одного сменилась после приказа (правило 4) — отмена запечатана для всей группы.
    let placement = scene.try_body_mut(members[2]).expect("тело");
    placement.stance = match placement.stance {
        movepoints::Stance::Crouch => movepoints::Stance::SimpleStand,
        _ => movepoints::Stance::Crouch,
    };
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyZ);
    let after: Vec<usize> = members.iter().map(|&b| scene.body(b).hex).collect();
    assert_eq!(after, walked, "никто не вернулся");
    assert!(
        members
            .iter()
            .all(|body| scene.turn.move_undo.get(body).is_none_or(Vec::is_empty)),
        "стопки группового приказа сброшены"
    );
    set_test_flag(crate::core::config::YOLO_UNDO_MOVE_KEY, None);
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn stance_keys_change_everyone_in_the_group() {
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    tap(&mut scene, KeyCode::KeyS);
    assert!(
        members.iter().all(|&b| scene.body(b).stance.is_crouching()),
        "S — сели все"
    );
    tap(&mut scene, KeyCode::KeyS);
    assert!(
        members
            .iter()
            .all(|&b| !scene.body(b).stance.is_crouching()),
        "S ещё раз — встали все"
    );
    tap(&mut scene, KeyCode::KeyR);
    assert!(
        members
            .iter()
            .all(|&b| !scene.body(b).can_run || scene.body(b).gait == movepoints::Gait::Run),
        "R — бегут все, кто умеет"
    );
    tap(&mut scene, KeyCode::KeyS);
    tap(&mut scene, KeyCode::KeyW);
    assert!(
        members
            .iter()
            .all(|&b| !scene.body(b).stance.is_crouching()),
        "W — встали все"
    );
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn in_combat_a_member_without_points_keeps_his_stance() {
    let (mut scene, members) = trio(true);
    scene.debug_pin_combat_mode(Some(true));
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    // Закрепление боя возвращает очки к началу хода — обнуляем после него. Цена перемены стойки 7 (`mps_for_pose_change`), с нулём гейт отказывает.
    scene.body_mut(members[2]).current_mp = Some(0);
    tap(&mut scene, KeyCode::KeyS);
    assert!(scene.body(members[0]).stance.is_crouching());
    assert!(
        !scene.body(members[2]).stance.is_crouching(),
        "без очков не сел"
    );
    done();
}

/// Путь ходока `walker` из идущих ходьб.
fn walk_path(scene: &GameScene, walker: usize) -> Vec<usize> {
    scene
        .movement
        .active
        .iter()
        .find(|active| active.index == walker)
        .map(|active| active.body.path().to_vec())
        .expect("ходок идёт")
}

/// Клетка, в которую ходок `walker` уже вошёл (до первого шага — его клетка).
fn reached(scene: &GameScene, walker: usize) -> Option<usize> {
    scene
        .movement
        .active
        .iter()
        .find(|active| active.index == walker)
        .and_then(|active| active.body.reached_hex())
}

/// Поставить тело `body` на клетку `hex` (место — центр клетки).
fn park_on(scene: &mut GameScene, body: usize, hex: usize) {
    let center = scene.world.sealed_grid.as_ref().expect("сетка").hexes[hex].center;
    scene.body_mut(body).hex = hex;
    scene.body_mut(body).position = center;
}

/// Чужое тело на карте — «враг» для прямого `interrupt_walk_at_hex` (враждебность он не проверяет).
fn any_stranger(scene: &GameScene, members: &[usize]) -> usize {
    scene
        .bodies_on_map()
        .find(|(number, placement)| !members.contains(number) && !placement.is_vehicle)
        .map(|(number, _)| number)
        .expect("чужой")
}

/// Ходить кадрами, пока ходок `walker` не войдёт в клетку `hex`.
fn walk_until_reached(scene: &mut GameScene, walker: usize, hex: usize) {
    for _ in 0..2_000 {
        if reached(scene, walker) == Some(hex) {
            return;
        }
        scene.debug_advance_movement(FRAME);
    }
    panic!("ходок #{walker} не вошёл в клетку {hex}");
}

/// Бой: стоящий без очков член группы держит клетку на пути ходока, а выделение группы снято посреди ходьбы (Esc). Групповая остановка всё равно не ставит ходока на его клетку: состав приказа помнится с момента приказа, а не берётся из выделения.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_halt_keeps_off_a_standing_members_cell_after_the_group_was_dropped() {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    scene.debug_pin_combat_mode(Some(true));
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let (walker, still) = (members[0], members[2]);
    for &body in &members[..2] {
        scene.body_mut(body).current_mp = Some(9_999);
        scene.refresh_movement_of(body);
    }
    scene.body_mut(still).current_mp = Some(0);
    scene.refresh_movement_of(still);
    let target = far_target(&scene, scene.body(walker).hex);
    assert!(scene.order_group_to_hex(target), "группа пошла");
    assert!(
        !scene.movement.group_walkers.contains(&still),
        "без очков не пошёл"
    );
    let path = walk_path(&scene, walker);
    assert!(path.len() > 4, "путь длинный: {path:?}");
    let blocked = path[2];
    // Выделение снято посреди ходьбы — приказ идёт дальше.
    scene.deselect();
    assert!(scene.world.group.is_empty());
    walk_until_reached(&mut scene, walker, blocked);
    // Стоящий — на клетке, где ходок уже стоит (живая ходьба к стоящему не входит, положение поставлено вручную, как в [`group_halt_on_a_mate_cell`]).
    park_on(&mut scene, still, blocked);
    let spotter = members[1];
    let hex = reached(&scene, spotter).unwrap_or_else(|| scene.body(spotter).hex);
    let enemy = any_stranger(&scene, &members);
    scene.interrupt_walk_at_hex(spotter, enemy, hex);
    run_out(&mut scene);
    assert_eq!(scene.body(still).hex, blocked, "стоящий на месте");
    assert_ne!(
        scene.body(walker).hex,
        blocked,
        "на клетке стоящего не встал"
    );
    let ends: Vec<usize> = members.iter().map(|&body| scene.body(body).hex).collect();
    let mut unique = ends.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), ends.len(), "клетки разные: {ends:?}");
    done();
}

/// Обе опции («группа» и «приказы нескольким бойцам»): камера после группового приказа следит за ведущим, а не теряет всех.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn with_concurrent_orders_the_camera_follows_the_group_leader() {
    set_test_flag(YOLO_CONCURRENT_ORDERS_KEY, Some(true));
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    // Слежение за своими ходьбами строится маской показа (на ходу игрока она пуста, поэтому — маска со всеми битами ходов); группа видна камере вся.
    scene.turn.camera_mask = hidden_movement::CameraMask::for_computer_turn(0x3FF00);
    assert!(members.iter().all(|&body| scene.shows_move_of(body)));
    let target = far_target(&scene, scene.body(members[0]).hex);
    assert!(scene.order_group_to_hex(target));
    let leader = scene.movement.group_walkers[0];
    let owners: Vec<usize> = scene.rig.takes.iter().map(|take| take.owner()).collect();
    assert_eq!(owners, vec![leader], "камера только за ведущим");
    set_test_flag(YOLO_CONCURRENT_ORDERS_KEY, None);
    done();
}

/// Обе опции: бой начался посреди групповой ходьбы — встаёт вся группа по правилам группы (на клетку стоящего своего никто не встаёт), а не каждый на той клетке, где его застало.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn with_concurrent_orders_combat_halts_the_group_by_group_rules() {
    set_test_flag(YOLO_CONCURRENT_ORDERS_KEY, Some(true));
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let target = far_target(&scene, scene.body(members[0]).hex);
    assert!(scene.order_group_to_hex(target));
    let (walker, parked) = (members[0], members[2]);
    let path = walk_path(&scene, walker);
    assert!(path.len() > 4, "путь длинный: {path:?}");
    let blocked = path[2];
    // Третий стоит на пути первого: ходьба снята, клетка — на пути.
    scene
        .movement
        .active
        .retain(|active| active.index != parked);
    park_on(&mut scene, parked, blocked);
    // Бой — на клетке перед стоящим: стоп по бою спрашивается на следующей вошедшей, то есть на клетке стоящего.
    walk_until_reached(&mut scene, walker, path[1]);
    scene.debug_pin_combat_mode(Some(true));
    for _ in 0..2_000 {
        if !scene.is_moving() {
            break;
        }
        scene.debug_advance_movement(FRAME);
    }
    assert!(!scene.is_moving(), "встали все");
    assert_ne!(
        scene.body(walker).hex,
        blocked,
        "на клетке стоящего не встал"
    );
    assert_ne!(scene.body(walker).hex, target, "до точки не дошёл");
    let ends: Vec<usize> = members.iter().map(|&body| scene.body(body).hex).collect();
    let mut unique = ends.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), ends.len(), "клетки разные: {ends:?}");
    set_test_flag(YOLO_CONCURRENT_ORDERS_KEY, None);
    done();
}

/// Стоит ли тело `body` в центре своей клетки (по плоскости, с допуском).
fn on_cell_centre(scene: &GameScene, body: usize) -> bool {
    let placement = scene.body(body);
    let center = scene.world.sealed_grid.as_ref().expect("сетка").hexes[placement.hex].center;
    let dx = placement.position[0] - center[0];
    let dy = placement.position[1] - center[1];
    (dx * dx + dy * dy).sqrt() < 1e-3
}

/// Групповая остановка застаёт товарищей заметившего посреди шага: каждый встаёт, войдя в клетку, — в её центре, а не между клетками. `instant` — после остановки двойной щелчок (мгновенный доход): остановка действует и там.
fn mates_halt_on_cell_centres(instant: bool) {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let target = far_target(&scene, scene.body(members[0]).hex);
    assert!(scene.order_group_to_hex(target));
    // Кадры, пока все не уйдут со старта и не окажутся посреди шага.
    for _ in 0..25 {
        scene.debug_advance_movement(FRAME);
    }
    assert_eq!(scene.movement.active.len(), members.len(), "идут все");
    let spotter = members[1];
    let hex = reached(&scene, spotter).unwrap_or_else(|| scene.body(spotter).hex);
    let enemy = any_stranger(&scene, &members);
    scene.interrupt_walk_at_hex(spotter, enemy, hex);
    if instant {
        scene.activity_input_press(true);
    }
    run_out(&mut scene);
    for &body in &members {
        assert_ne!(scene.body(body).hex, target, "до точки никто не дошёл");
        if body != spotter {
            assert!(
                on_cell_centre(&scene, body),
                "#{body} встал между клетками: {:?} на клетке {}",
                scene.body(body).position,
                scene.body(body).hex
            );
        }
    }
    done();
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_group_halt_stands_every_mate_on_a_cell_centre() {
    mates_halt_on_cell_centres(false);
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_group_halt_holds_through_a_double_click() {
    mates_halt_on_cell_centres(true);
}

/// Отмена группового приказа — всё или ничего: один из группы после приказа ходил отдельно (его верхний снимок новее) — отмена группового хода отказывает и никого не двигает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_group_undo_is_refused_when_a_member_moved_alone_after_it() {
    set_test_flag(crate::core::config::YOLO_UNDO_MOVE_KEY, Some(true));
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    let before: Vec<usize> = members.iter().map(|&b| scene.body(b).hex).collect();
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let target = far_target(&scene, scene.body(members[0]).hex);
    assert!(scene.order_group_to_hex(target));
    run_out(&mut scene);
    let after_group: Vec<usize> = members.iter().map(|&b| scene.body(b).hex).collect();
    // Второй отдельно идёт дальше.
    assert!(scene.debug_select(members[1]));
    let alone = far_target(&scene, scene.body(members[1]).hex);
    assert!(
        scene.order_player_move(members[1], alone),
        "второй пошёл один"
    );
    run_out(&mut scene);
    let walked: Vec<usize> = members.iter().map(|&b| scene.body(b).hex).collect();
    // Отмена от первого: его верхний снимок — групповой.
    assert!(scene.debug_select(members[0]));
    let lines = scene.messages.lines.len();
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyZ);
    let after: Vec<usize> = members.iter().map(|&b| scene.body(b).hex).collect();
    assert_eq!(after, walked, "никто не вернулся");
    assert_eq!(scene.messages.lines.len(), lines + 1, "отказ сообщается");
    // При повторном выделении группы выбирается НОВЫЙ одиночный приказ,
    // а не старый групповой, даже когда отпечатки необратимых событий равны.
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let modifier = if cfg!(target_os = "macos") {
        KeyCode::SuperLeft
    } else {
        KeyCode::ControlLeft
    };
    chord(&mut scene, modifier, KeyCode::KeyZ);
    assert_eq!(
        members
            .iter()
            .map(|&b| scene.body(b).hex)
            .collect::<Vec<_>>(),
        after_group
    );
    chord(&mut scene, modifier, KeyCode::KeyZ);
    let after: Vec<usize> = members.iter().map(|&b| scene.body(b).hex).collect();
    assert_eq!(after, before, "групповой ход откатился весь");
    set_test_flag(crate::core::config::YOLO_UNDO_MOVE_KEY, None);
    done();
}

/// С параллельными приказами: член группы, вставший раньше других, получает свой одиночный приказ посреди групповой ходьбы — он больше не ходок группы: групповая остановка его не снимает, и он доходит до своей цели.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_member_ordered_alone_mid_group_walk_leaves_the_group_order() {
    set_test_flag(YOLO_CONCURRENT_ORDERS_KEY, Some(true));
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let target = far_target(&scene, scene.body(members[0]).hex);
    assert!(scene.order_group_to_hex(target));
    // Третий встал раньше (его ходьба снята), кадр прошёл.
    let early = members[2];
    scene.movement.active.retain(|active| active.index != early);
    scene.debug_advance_movement(FRAME);
    assert!(
        !scene.movement.group_walkers.contains(&early),
        "вставший — уже не ходок группы"
    );
    scene.debug_click_body(early);
    assert_eq!(scene.world.selected, Some(early));
    let sealed = scene.world.sealed_grid.as_ref().expect("сетка");
    let occupancy = scene.occupancy_by_hex();
    let field = PassField::compute(sealed, scene.body(early).hex, occupant_lookup(&occupancy));
    let own = (0..sealed.hexes.len())
        .find(|&hex| {
            occupancy.get(hex).copied().flatten().is_none()
                && field
                    .distance(hex)
                    .is_some_and(|hops| (4..=6).contains(&hops))
        })
        .expect("клетка в 4..6 шагах");
    assert!(scene.order_player_move(early, own), "пошёл один");
    assert!(!scene.movement.group_walkers.contains(&early));
    // Группа встаёт, одиночный приказ идёт дальше.
    let spotter = members[1];
    let hex = reached(&scene, spotter).unwrap_or_else(|| scene.body(spotter).hex);
    let enemy = any_stranger(&scene, &members);
    scene.interrupt_walk_at_hex(spotter, enemy, hex);
    run_out(&mut scene);
    assert_eq!(scene.body(early).hex, own, "одиночный приказ доведён");
    set_test_flag(YOLO_CONCURRENT_ORDERS_KEY, None);
    done();
}

/// Курсор при группе: ход — только над голой клеткой; над дверью и чужим телом — ничего (групповых действий и стрельбы нет); над своим — выбор.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_group_cursor_offers_a_walk_only_over_bare_floor() {
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let manager_over_hex = |scene: &mut GameScene, hex: usize| {
        scene.debug_set_cursor_hex(Some(hex));
        scene.debug_cursor_over_pick(1280, 720).0
    };
    let manager_over_body = |scene: &mut GameScene, body: usize| {
        scene.debug_set_cursor_body(Some(body));
        scene.debug_cursor_over_pick(1280, 720).0
    };
    let hexes = scene.world.sealed_grid.as_ref().expect("сетка").hexes.len();
    let door = (0..hexes)
        .find(|&hex| {
            scene
                .usable_object_on_hex(hex)
                .is_some_and(|name| !scene.objects.lifts.contains_key(&name.to_ascii_lowercase()))
        })
        .expect("на h_house есть дверь или шкаф");
    assert_eq!(
        manager_over_hex(&mut scene, door),
        CursorManager::Null,
        "над дверью — ничего"
    );
    let stranger = scene
        .bodies_on_map()
        .map(|(number, _)| number)
        .find(|number| !members.contains(number))
        .expect("чужой");
    assert_eq!(
        manager_over_body(&mut scene, stranger),
        CursorManager::Null,
        "над чужим — ничего"
    );
    assert_eq!(
        manager_over_body(&mut scene, members[1]),
        CursorManager::Select,
        "над своим — выбор"
    );
    let floor = far_target(&scene, scene.body(members[0]).hex);
    assert_eq!(
        manager_over_hex(&mut scene, floor),
        CursorManager::Move,
        "над полом — ход"
    );
    done();
}

/// С параллельными приказами посреди групповой ходьбы второй групповой приказ не принимается — и курсор над полом не обещает хода.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_group_cursor_is_plain_while_the_group_order_is_locked() {
    set_test_flag(YOLO_CONCURRENT_ORDERS_KEY, Some(true));
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let target = far_target(&scene, scene.body(members[0]).hex);
    assert!(scene.order_group_to_hex(target));
    scene.debug_advance_movement(FRAME);
    assert!(scene.group_order_locked(), "групповой приказ заперт");
    let floor = far_target(&scene, scene.body(members[1]).hex);
    scene.debug_set_cursor_hex(Some(floor));
    scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(
        scene.cursor_kind(),
        crate::logic::cursors::CursorKind::Normal,
        "курсор не обещает хода"
    );
    set_test_flag(YOLO_CONCURRENT_ORDERS_KEY, None);
    done();
}

/// Опцию выключили, пока группа выделена: щелчок по полу группового приказа не отдаёт, а кадр снимает группу.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn switching_the_option_off_drops_the_group() {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    assert_eq!(scene.world.group, members);
    set_test_flag(YOLO_SQUAD_GROUP_KEY, Some(false));
    let target = far_target(&scene, scene.body(members[0]).hex);
    click_hex(&mut scene, target);
    assert!(
        scene.movement.group_walkers.is_empty() && !scene.is_moving(),
        "группового приказа нет"
    );
    scene.prune_squad_group();
    assert!(scene.world.group.is_empty(), "группа снята");
    done();
}

/// Без опции Shift+цифра — обычная цифра: выбор бойца слота, группы нет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn without_the_option_shift_digit_is_a_plain_digit() {
    let (mut scene, members) = trio(false);
    chord(&mut scene, KeyCode::ShiftLeft, KeyCode::Digit2);
    assert!(scene.world.group.is_empty(), "группы нет");
    assert_eq!(scene.world.selected, Some(members[1]), "выбран боец слота");
    done();
}

/// Настоящий путь гейта врага (насос шага → `interrupt_walk_on_new_enemy`): на h_house враг отряда, которого при приказе не видит никто (`controller_w`), открывается одному из группы посреди ходьбы к дальней точке. Встают все, сообщение `enemy_spotted` ровно одно, никто не делает двух шагов за кадр, товарищи заметившего стоят в центрах своих клеток.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_new_enemy_on_the_real_walk_gate_stops_the_whole_group_once() {
    let (mut scene, members) = trio(true);
    let enemy = scene
        .bodies_on_map()
        .map(|(number, _)| number)
        .filter(|number| !members.contains(number))
        .find(|&number| scene.is_hostile_to_player(number) && !scene.body(number).is_vehicle)
        .expect("на h_house есть враг-человек");
    // Остальные враги отряда сняты, этот — «забыт»: в начале приказа он не известен (проверено ниже).
    let others: Vec<usize> = scene
        .bodies_on_map()
        .map(|(number, _)| number)
        .filter(|&number| number != enemy && !members.contains(&number))
        .filter(|&number| scene.is_hostile_to_player(number))
        .collect();
    for number in others {
        scene.debug_disappear_body(number);
    }
    scene.sighting.ever_seen.remove(&enemy);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let leader = members[0];
    let target = far_target(&scene, scene.body(leader).hex);
    assert!(scene.order_group_to_hex(target));
    assert!(
        scene
            .movement
            .active
            .iter()
            .all(|active| !active.known_hostiles.contains(&enemy)),
        "в начале приказа враг не известен"
    );
    let lines = scene.messages.lines.len();
    let mut frames = 0;
    while scene.is_moving() {
        let before: Vec<(usize, u32)> = scene
            .movement
            .active
            .iter()
            .map(|active| (active.index, active.body.hexes_traveled()))
            .collect();
        scene.debug_advance_movement(FRAME);
        for active in &scene.movement.active {
            if let Some(&(_, was)) = before.iter().find(|(index, _)| *index == active.index) {
                assert!(
                    active.body.hexes_traveled() <= was + 1,
                    "#{} сделал два шага за кадр",
                    active.index
                );
            }
        }
        frames += 1;
        assert!(frames < 5_000, "ходьбы не кончились");
    }
    assert!(
        scene.sighting.ever_seen.contains(&enemy),
        "враг замечен на ходу"
    );
    assert_eq!(scene.messages.lines.len(), lines + 1, "сообщение одно");
    let spotted: Vec<Option<usize>> = scene
        .bus
        .trace
        .iter()
        .filter(|event| event.kind == "enemy_spotted")
        .map(|event| event.actor)
        .collect();
    assert_eq!(spotted.len(), 1, "замечание одно: {spotted:?}");
    let spotter = spotted[0];
    for &body in &members {
        assert_ne!(scene.body(body).hex, target, "до точки никто не дошёл");
        if Some(body) != spotter {
            assert!(
                on_cell_centre(&scene, body),
                "#{body} встал между клетками: {:?}",
                scene.body(body).position
            );
        }
    }
    let ends: Vec<usize> = members.iter().map(|&body| scene.body(body).hex).collect();
    let mut unique = ends.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), ends.len(), "клетки разные: {ends:?}");
    done();
}

/// Линия клеток для ручной постановки ходьбы двоих: клетка старта первого и его путь к дальней клетке.
fn group_line(scene: &GameScene, members: &[usize]) -> Vec<usize> {
    let start = scene.body(members[0]).hex;
    let target = far_target(scene, start);
    let mut line = vec![start];
    line.extend(
        scene
            .player_route_ignoring(members[0], target, members)
            .expect("путь"),
    );
    assert!(line.len() >= 8, "линия длинная: {line:?}");
    line
}

/// Ручной групповой приказ двоим `pair` по готовым путям (раздача и обход не участвуют: проверяется только ожидание на ходу).
fn walk_pair(scene: &mut GameScene, pair: [usize; 2], routes: [&[usize]; 2]) {
    scene.movement.group_members = pair.to_vec();
    scene.movement.group_walkers = pair.to_vec();
    scene.movement.group_halt = false;
    for (body, route) in pair.into_iter().zip(routes) {
        let end = *route.last().expect("путь не пуст");
        assert!(
            scene.order_player_move_on_route(body, end, route),
            "#{body} пошёл"
        );
    }
}

/// Где ходок сейчас: вошедшая клетка, до первого шага — клетка старта.
fn live_hex(scene: &GameScene, body: usize) -> usize {
    reached(scene, body).unwrap_or_else(|| scene.body(body).hex)
}

/// Идёт ли ходок насквозь после долгого ожидания.
fn passing(scene: &GameScene, body: usize) -> bool {
    scene
        .movement
        .active
        .iter()
        .any(|active| active.index == body && active.group_wait.pass_until.is_some())
}

/// Постановка «догоняющий за ведущим на одной линии»: догоняющий в начале линии (бежит), ведущий двумя клетками дальше, третий в стороне; оба пошли. Ответ — (ведущий, догоняющий, линия).
fn runner_behind_walker(scene: &mut GameScene, members: &[usize]) -> (usize, usize, Vec<usize>) {
    let (leader, runner) = (members[0], members[1]);
    let line = group_line(scene, members);
    park_on(scene, runner, line[0]);
    park_on(scene, leader, line[2]);
    let aside = far_target(scene, line[line.len() - 1]);
    park_on(scene, members[2], aside);
    let _ = scene.switch_to_run(runner);
    let last = line.len() - 1;
    walk_pair(scene, [leader, runner], [&line[3..=last], &line[1..last]]);
    (leader, runner, line)
}

/// Ждёт ли ходок товарища в этом кадре.
fn is_waiting(scene: &GameScene, body: usize) -> bool {
    scene
        .movement
        .active
        .iter()
        .any(|active| active.index == body && active.group_wait.waiting)
}

/// Бой: пока догоняющий ждёт ведущего, очки у него не тратятся.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn in_combat_waiting_costs_no_points() {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    scene.debug_pin_combat_mode(Some(true));
    for &body in &members {
        set_mp(&mut scene, body, 9_999);
    }
    let (_, runner, _) = runner_behind_walker(&mut scene, &members);
    let mut waited_frames = 0;
    for _ in 0..4_000 {
        if !scene.is_moving() {
            break;
        }
        let before = scene.body(runner).current_mp;
        let was_waiting = is_waiting(&scene, runner);
        scene.debug_advance_movement(FRAME);
        if was_waiting && is_waiting(&scene, runner) {
            waited_frames += 1;
            assert_eq!(
                scene.body(runner).current_mp,
                before,
                "ожидание без списания"
            );
        }
    }
    assert!(waited_frames > 0, "догоняющий ждал");
    done();
}

/// Группа встаёт, пока догоняющий ждёт: он стоит в центре клетки, клетки у всех разные.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_group_halt_while_waiting_stands_the_waiter_on_a_cell_centre() {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    let (leader, runner, _) = runner_behind_walker(&mut scene, &members);
    let mut caught = false;
    for _ in 0..4_000 {
        scene.debug_advance_movement(FRAME);
        if is_waiting(&scene, runner) && reached(&scene, runner).is_some() {
            caught = true;
            break;
        }
    }
    assert!(caught, "догоняющий ждёт, уже тронувшись");
    let enemy = any_stranger(&scene, &members);
    let hex = live_hex(&scene, leader);
    scene.interrupt_walk_at_hex(leader, enemy, hex);
    run_out(&mut scene);
    assert!(
        on_cell_centre(&scene, runner),
        "ждавший стоит в центре клетки"
    );
    let ends: Vec<usize> = members.iter().map(|&body| scene.body(body).hex).collect();
    let mut unique = ends.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), ends.len(), "клетки разные: {ends:?}");
    done();
}

/// Догоняющий (бежит) идёт за ведущим по той же линии: ни в одном кадре они не в одной клетке, догоняющий ждёт, оба доходят; страховка не понадобилась.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_runner_behind_a_walker_waits_instead_of_walking_through_him() {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    let (leader, runner) = (members[0], members[1]);
    let line = group_line(&scene, &members);
    // Догоняющий в начале линии, ведущий двумя клетками дальше; конечные — последняя и предпоследняя.
    park_on(&mut scene, runner, line[0]);
    park_on(&mut scene, leader, line[2]);
    // Третий — в стороне от линии, никому не мешает.
    let aside = far_target(&scene, line[line.len() - 1]);
    park_on(&mut scene, members[2], aside);
    let _ = scene.switch_to_run(runner);
    let last = line.len() - 1;
    walk_pair(
        &mut scene,
        [leader, runner],
        [&line[3..=last], &line[1..last]],
    );
    let mut waited = false;
    for frame in 0..4_000 {
        if !scene.is_moving() {
            break;
        }
        assert!(
            !passing(&scene, leader) && !passing(&scene, runner),
            "страховка не нужна (кадр {frame})"
        );
        assert_ne!(
            live_hex(&scene, leader),
            live_hex(&scene, runner),
            "кадр {frame}: двое в одной клетке"
        );
        let waiting = scene
            .movement
            .active
            .iter()
            .any(|active| active.index == runner && active.group_wait.waiting);
        if waiting {
            assert!(
                scene
                    .active_movement_actions()
                    .contains(&(runner, crate::model::species::Action::Stay)),
                "ждущий стоит, а не шагает на месте"
            );
        }
        waited |= waiting;
        scene.debug_advance_movement(FRAME);
    }
    assert!(!scene.is_moving(), "оба дошли");
    assert!(waited, "догоняющий ждал");
    assert_eq!(scene.body(leader).hex, line[last], "ведущий дошёл");
    assert_eq!(scene.body(runner).hex, line[last - 1], "догоняющий дошёл");
    done();
}

/// Встречные на одной линии ждут друг друга, страховка разводит их насквозь за ограниченное число кадров: оба доходят.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_head_on_swap_resolves_through_the_wait_limit() {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    let (east, west) = (members[0], members[1]);
    let line = group_line(&scene, &members);
    let aside = far_target(&scene, line[line.len() - 1]);
    park_on(&mut scene, members[2], aside);
    park_on(&mut scene, east, line[1]);
    park_on(&mut scene, west, line[4]);
    let back: Vec<usize> = line[..4].iter().rev().copied().collect();
    walk_pair(&mut scene, [east, west], [&line[2..=6], &back]);
    let mut passed = false;
    let mut frames = 0;
    while scene.is_moving() {
        assert!(frames < 1_000, "встречные не разошлись");
        passed |= passing(&scene, east) || passing(&scene, west);
        scene.debug_advance_movement(FRAME);
        frames += 1;
    }
    assert!(passed, "разошлись страховкой");
    assert_eq!(scene.body(east).hex, line[6]);
    assert_eq!(scene.body(west).hex, line[0]);
    done();
}

/// Ходок группы в этом кадре встаёт перед стоящим: не входит в `held`, страховкой насквозь не идёт. Кадры до конца всех ходьб; ответ — сколько кадров шли.
fn walk_out_never_entering(scene: &mut GameScene, walker: usize, held: usize) -> usize {
    let mut frames = 0;
    while scene.is_moving() {
        assert!(frames < 4_000, "ходьбы не кончились");
        assert_ne!(
            live_hex(scene, walker),
            held,
            "кадр {frames}: вошёл к стоящему"
        );
        assert!(
            !passing(scene, walker),
            "кадр {frames}: пошёл насквозь страховкой"
        );
        scene.debug_advance_movement(FRAME);
        frames += 1;
    }
    frames
}

/// Ведущий доходит раньше и встаёт на своей клетке, а она — на пути догоняющего (бежит). Догоняющий не ждёт 1,5 с и не идёт насквозь: встаёт в центре клетки перед стоящим ({ВЫВ решение порта}, решение владельца «нет прохода — остановиться»).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_mate_who_arrived_on_the_path_stops_the_walker_before_him() {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    let (leader, runner) = (members[0], members[1]);
    let line = group_line(&scene, &members);
    park_on(&mut scene, runner, line[0]);
    park_on(&mut scene, leader, line[3]);
    let aside = far_target(&scene, line[line.len() - 1]);
    park_on(&mut scene, members[2], aside);
    let _ = scene.switch_to_run(runner);
    let last = line.len() - 1;
    // Ведущему — одна клетка вперёд, догоняющему — вся линия сквозь неё.
    walk_pair(
        &mut scene,
        [leader, runner],
        [&line[4..=4], &line[1..=last]],
    );
    walk_out_never_entering(&mut scene, runner, line[4]);
    assert_eq!(scene.body(leader).hex, line[4], "ведущий дошёл");
    assert_eq!(
        scene.body(runner).hex,
        line[3],
        "догоняющий встал перед ним"
    );
    assert!(on_cell_centre(&scene, runner), "в центре клетки");
    done();
}

/// Стоящий товарищ (без ходьбы) на пути ходока группы: ходок встаёт в центре клетки перед ним сразу, без 1,5 с ожидания и без прохода насквозь.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_standing_mate_on_the_path_stops_the_walker_at_once() {
    let (mut scene, members) = trio(true);
    without_enemies(&mut scene, &members);
    let (walker, still) = (members[0], members[2]);
    let line = group_line(&scene, &members);
    park_on(&mut scene, still, line[4]);
    let aside = far_target(&scene, line[line.len() - 1]);
    park_on(&mut scene, members[1], aside);
    scene.movement.group_members = vec![walker, still];
    scene.movement.group_walkers = vec![walker];
    scene.movement.group_halt = false;
    let last = line.len() - 1;
    assert!(
        scene.order_player_move_on_route(walker, line[last], &line[1..=last]),
        "пошёл"
    );
    let frames = walk_out_never_entering(&mut scene, walker, line[4]);
    assert_eq!(scene.body(walker).hex, line[3], "встал перед стоящим");
    assert!(on_cell_centre(&scene, walker), "в центре клетки");
    // Три клетки ходьбы, а не три клетки и 1,5 с ожидания.
    let walked = frames as f32 * FRAME.as_secs_f32();
    assert!(walked < 6.0, "встал без долгого ожидания: {walked:.1} с");
    done();
}

// Shift+щелчок по телу и по аватарке: живые события окна (наведение, нажатие, дрожь, отпускание).

/// Зажать или отпустить Shift событием окна.
fn hold_shift(scene: &mut GameScene, ctx: &mut SceneCtx<'_>, held: bool) {
    scene.on_event(key_event(KeyCode::ShiftLeft, held), ctx);
}

/// Точка экрана, под которой пик — тело `body` (проверено живым наведением): проекция груди и точки вокруг неё; не нашлась — камера наводится на бойца, и поиск повторяется.
fn body_point(scene: &mut GameScene, ctx: &mut SceneCtx<'_>, body: usize) -> (i32, i32) {
    for attempt in 0..2 {
        if attempt == 1 {
            let position = scene.body(body).position;
            scene.center_camera_on_body(position);
        }
        let feet = Vec3::from_array(scene.body(body).position);
        for height in [1.2, 1.0, 1.4, 0.8, 1.6] {
            let (cx, cy) = screen_of(scene, feet + Vec3::Z * height);
            for (dx, dy) in [(0, 0), (-4, 0), (4, 0), (0, -4), (0, 4)] {
                let (x, y) = (cx + dx, cy + dy);
                live_move(scene, ctx, x, y);
                if matches!(scene.cursor.pick, Some(Pick::Body { id, .. }) if id as usize == body) {
                    return (x, y);
                }
            }
        }
    }
    panic!("тело #{body} не находится под курсором");
}

/// Часы уровня — на секунду вперёд: следующий щелчок в ту же точку не станет вторым щелчком пары (детектор пары считает по часам уровня).
fn let_the_pair_expire(scene: &mut GameScene) {
    scene.world.clock_seconds += 1.0;
}

/// Shift+щелчок по телу своего бойца на карте: при одиночном выбранном — группа {выбранный, он}; повторный — выходит, остался один — обычный выбор.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn shift_click_on_a_body_adds_him_to_the_group_and_again_removes_him() {
    let (mut scene, members) = trio(true);
    let mut ctx = crate::testkit::ctx();
    let (x, y) = body_point(&mut scene, &mut ctx, members[1]);
    hold_shift(&mut scene, &mut ctx, true);
    live_click(&mut scene, &mut ctx, x, y);
    let_the_pair_expire(&mut scene);
    assert_eq!(scene.world.group, vec![members[0], members[1]], "добавлен");
    assert_eq!(scene.world.selected, None);
    let (x, y) = body_point(&mut scene, &mut ctx, members[1]);
    live_click(&mut scene, &mut ctx, x, y);
    let_the_pair_expire(&mut scene);
    assert!(
        scene.world.group.is_empty(),
        "убран, остался один — группы нет"
    );
    assert_eq!(scene.world.selected, Some(members[0]), "он выбран");
    // Из группы всего отряда щелчок убирает одного.
    hold_shift(&mut scene, &mut ctx, false);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    assert_eq!(scene.world.group, members);
    hold_shift(&mut scene, &mut ctx, true);
    let (x, y) = body_point(&mut scene, &mut ctx, members[1]);
    live_click(&mut scene, &mut ctx, x, y);
    let_the_pair_expire(&mut scene);
    assert_eq!(
        scene.world.group,
        vec![members[0], members[2]],
        "щелчок по члену группы убирает его"
    );
    live_click(&mut scene, &mut ctx, x, y);
    hold_shift(&mut scene, &mut ctx, false);
    assert_eq!(scene.world.group, members, "и возвращает");
    done();
}

/// Shift+щелчок по телу, когда никто не выбран, — обычный выбор этого бойца.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn shift_click_on_a_body_with_nothing_selected_selects_him() {
    let (mut scene, members) = trio(true);
    scene.deselect();
    let mut ctx = crate::testkit::ctx();
    let (x, y) = body_point(&mut scene, &mut ctx, members[1]);
    hold_shift(&mut scene, &mut ctx, true);
    live_click(&mut scene, &mut ctx, x, y);
    let_the_pair_expire(&mut scene);
    hold_shift(&mut scene, &mut ctx, false);
    assert!(scene.world.group.is_empty());
    assert_eq!(scene.world.selected, Some(members[1]));
    done();
}

/// Shift+щелчок по аватарке (левая панель отряда) — то же, что по телу.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn shift_click_on_an_avatar_adds_him_to_the_group_and_again_removes_him() {
    let (mut scene, members) = trio(true);
    let mut ctx = crate::testkit::ctx();
    hold_shift(&mut scene, &mut ctx, true);
    let (x, y) = monitor_point_of(&mut scene, members[2]);
    live_click(&mut scene, &mut ctx, x, y);
    let_the_pair_expire(&mut scene);
    assert_eq!(scene.world.group, vec![members[0], members[2]], "добавлен");
    let (x, y) = monitor_point_of(&mut scene, members[2]);
    live_click(&mut scene, &mut ctx, x, y);
    let_the_pair_expire(&mut scene);
    hold_shift(&mut scene, &mut ctx, false);
    assert!(scene.world.group.is_empty(), "убран, остался один");
    assert_eq!(scene.world.selected, Some(members[0]));
    done();
}

/// Курсор с Shift над своим бойцом при одиночном выбранном: выбор с именем бойца, как без Shift (а не поворот). Над полом Shift — по-прежнему поворот.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn shift_over_an_own_body_shows_the_selection_cursor_with_his_name() {
    let (mut scene, members) = trio(true);
    let mut ctx = crate::testkit::ctx();
    let (x, y) = body_point(&mut scene, &mut ctx, members[1]);
    let plain_hint = scene.debug_cursor_hint_lines()[0].clone();
    assert!(plain_hint.is_some(), "без Shift есть имя");
    hold_shift(&mut scene, &mut ctx, true);
    live_move(&mut scene, &mut ctx, x, y);
    assert_eq!(scene.cursor.manager, CursorManager::Select, "курсор выбора");
    assert_eq!(
        scene.debug_drawn_cursor_kind(1280, 720),
        crate::logic::cursors::CursorKind::Select,
        "картинка выбора"
    );
    assert_eq!(
        scene.debug_cursor_hint_lines()[0],
        plain_hint,
        "подсказка — имя бойца"
    );
    // Над голой клеткой Shift остаётся поворотом.
    let floor = far_target(&scene, scene.body(members[0]).hex);
    scene.debug_set_cursor_hex(Some(floor));
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(manager, CursorManager::Rotate, "над полом — поворот");
    hold_shift(&mut scene, &mut ctx, false);
    done();
}

/// Без опции Shift над своим бойцом — как в оригинале: поворот, щелчок поворачивает, группы нет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn without_the_option_shift_over_a_body_stays_the_original_rotate() {
    let (mut scene, members) = trio(false);
    let mut ctx = crate::testkit::ctx();
    let (x, y) = body_point(&mut scene, &mut ctx, members[1]);
    hold_shift(&mut scene, &mut ctx, true);
    live_move(&mut scene, &mut ctx, x, y);
    assert_eq!(scene.cursor.manager, CursorManager::Rotate, "поворот");
    live_click(&mut scene, &mut ctx, x, y);
    let_the_pair_expire(&mut scene);
    hold_shift(&mut scene, &mut ctx, false);
    assert!(scene.world.group.is_empty());
    assert_eq!(scene.world.selected, Some(members[0]));
    done();
}

// Кнопки «бег» и «сидя» нижней левой панели при группе.

fn group_looks(scene: &GameScene) -> crate::level::hud::GroupStances {
    scene
        .hud_state()
        .group
        .expect("при группе кнопки стоек живы")
}

/// Вид кнопок по членам группы: все — включена, никто — выключена, часть — половинная; обе включены.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_group_run_and_sit_buttons_show_how_many_members_have_the_stance() {
    use crate::level::hud::ToggleLook;
    let (mut scene, members) = trio(true);
    assert!(
        scene.hud_state().group.is_none(),
        "одиночный выбор — не группа"
    );
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let looks = group_looks(&scene);
    assert!(looks.can_run && looks.can_crouch, "обе кнопки включены");
    assert_eq!(looks.running, ToggleLook::Off, "никто не бежит");
    assert_eq!(looks.crouching, ToggleLook::Off, "никто не сидит");
    for &body in &members {
        let _ = scene.switch_to_run(body);
    }
    assert_eq!(group_looks(&scene).running, ToggleLook::On, "бегут все");
    let _ = scene.switch_to_sit(members[1]);
    assert_eq!(
        group_looks(&scene).crouching,
        ToggleLook::Half,
        "сидит один из трёх"
    );
    assert!(
        scene.hud_state().selected.is_none(),
        "прочее нижнее левое пусто"
    );
    done();
}

/// Точка экрана над виджетом HUD `name` (`HudHit::Widget`).
fn hud_widget_point(scene: &mut GameScene, name: &str) -> (i32, i32) {
    let (width, height) = scene.input.frame_size;
    let (width, height) = (width as i32, height as i32);
    let state = scene.hud_state();
    let hud = scene.ui.hud.as_mut().expect("HUD h_house");
    hud.layout(width, height);
    hud.sync(&state);
    for y in (0..height).step_by(2) {
        for x in (0..width).step_by(2) {
            if matches!(hud.hit_test(x, y), Some(crate::level::hud::HudHit::Widget(hit)) if hit == name)
            {
                return (x, y);
            }
        }
    }
    panic!("виджет {name} не находится на экране");
}

/// Щелчок по кнопке «бег» при группе — как клавиша R: бегут все; повторный — все на шаг. «Сидя» — как S.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn clicking_the_run_and_sit_buttons_while_grouped_acts_on_the_whole_group() {
    let (mut scene, members) = trio(true);
    let mut ctx = crate::testkit::ctx();
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let _ = scene.switch_to_run(members[1]);
    let (x, y) = hud_widget_point(&mut scene, "run_hot");
    live_click(&mut scene, &mut ctx, x, y);
    let_the_pair_expire(&mut scene);
    assert!(
        members
            .iter()
            .all(|&body| scene.body(body).gait == movepoints::Gait::Run),
        "бегут все"
    );
    assert_eq!(scene.world.group, members, "группа не снята");
    live_click(&mut scene, &mut ctx, x, y);
    let_the_pair_expire(&mut scene);
    assert!(
        members
            .iter()
            .all(|&body| scene.body(body).gait != movepoints::Gait::Run),
        "все на шаг"
    );
    let (x, y) = hud_widget_point(&mut scene, "sit_hot");
    live_click(&mut scene, &mut ctx, x, y);
    assert!(
        members
            .iter()
            .all(|&body| scene.body(body).stance.is_crouching()),
        "сели все"
    );
    done();
}

/// Половинная картинка собирается из настоящей `run.tga`: верхний левый треугольник — её пиксели, нижний правый — прозрачный (у кнопки нет картинки «выключено»).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_half_run_picture_is_composed_from_the_shipped_one() {
    let (mut scene, members) = trio(true);
    chord(&mut scene, KeyCode::ControlLeft, KeyCode::KeyA);
    let _ = scene.switch_to_run(members[0]);
    let _ = scene.interface_overlay(1280, 720);
    let requests = scene.ui.hud.as_ref().expect("HUD").half_pictures();
    let request = requests
        .iter()
        .find(|request| request.on.ends_with("run.tga"))
        .expect("кнопка бега рисует половинную");
    let on = scene
        .ui
        .resources
        .picture(&request.on)
        .expect("run.tga загружена")
        .clone();
    let half = scene
        .ui
        .resources
        .picture(&request.key)
        .expect("половинная собрана")
        .clone();
    assert_eq!((half.width, half.height), (on.width, on.height));
    let (w, h) = (on.width as usize, on.height as usize);
    let texel = |picture: &[u8], x: usize, y: usize| {
        let offset = (y * w + x) * 4;
        picture[offset..offset + 4].to_vec()
    };
    // Углы: левый верхний — пиксель `run.tga`, правый нижний — пустой.
    assert_eq!(
        texel(&half.rgba, 0, 0),
        texel(&on.rgba, 0, 0),
        "левый верхний угол из run.tga"
    );
    assert_eq!(
        texel(&half.rgba, w - 1, h - 1)[3],
        0,
        "правый нижний угол прозрачный"
    );
    assert_ne!(half.rgba, on.rgba, "половинная картинка не равна целой");
    done();
}
