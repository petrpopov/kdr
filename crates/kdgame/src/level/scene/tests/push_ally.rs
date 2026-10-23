//! Тесты сцены: YOLO «подвинуть союзника» (E5) на h_house. Весь путь настоящий: клавиша `D` (раскладка) -> режим -> курсор и подпись -> щелчок `handle_tactical_click` -> ходьба цели.

use super::*;
use crate::core::config::YOLO_PUSH_ALLY_KEY;

fn on() {
    set_test_flag(YOLO_PUSH_ALLY_KEY, Some(true));
}

fn off() {
    set_test_flag(YOLO_PUSH_ALLY_KEY, None);
}

fn hold(scene: &mut GameScene, pressed: bool) {
    let mut ctx = crate::testkit::ctx();
    scene.input.frame_size = (800, 600);
    scene.on_event(key_event(KeyCode::KeyD, pressed), &mut ctx);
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

fn neighbours(scene: &GameScene, hex: usize) -> Vec<usize> {
    let sealed = scene.world.sealed_grid.as_ref().expect("сетка");
    let (x, y) = (hex / sealed.height, hex % sealed.height);
    (0..6)
        .filter_map(|dir| sealed.neighbour(x, y, dir))
        .collect()
}

/// Свободный проходимый сосед гекса.
fn free_neighbour(scene: &GameScene, hex: usize) -> usize {
    let sealed = scene.world.sealed_grid.as_ref().expect("сетка");
    let occupancy = scene.occupancy_by_hex();
    let field = crate::logic::path::PassField::compute(sealed, hex, |at| {
        occupancy.get(at).copied().flatten()
    });
    neighbours(scene, hex)
        .into_iter()
        .find(|&n| field.distance(n) == Some(1))
        .expect("рядом с бойцом есть свободная клетка")
}

struct Pair {
    pusher: usize,
    target: usize,
}

/// Боец отряда выбран, мирный Бартоломью поставлен ему вплотную.
fn pair(scene: &mut GameScene) -> Pair {
    quiet_after_load();
    let pusher = squad_body(scene);
    scene.set_possess_any(true);
    assert!(scene.debug_select(pusher));
    let target = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "bartolomiu")
        .map(|(number, _)| number)
        .expect("на h_house стоит Бартоломью");
    let beside = free_neighbour(scene, scene.body(pusher).hex);
    assert!(scene.debug_teleport_body(target, beside));
    Pair { pusher, target }
}

fn kind_over(scene: &mut GameScene, body: usize) -> crate::logic::cursors::CursorKind {
    scene.debug_set_cursor_body(Some(body));
    let (width, height) = scene.ui_canvas_i32();
    scene.refresh_cursor_manager(width, height);
    scene.cursor_kind()
}

/// Опция выключена: клавиша зажата, а курсор прежний, щелчок по союзнику прежний (выбор), никто не двигается.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn with_the_option_off_the_key_changes_nothing() {
    set_test_flag(YOLO_PUSH_ALLY_KEY, Some(false));
    let mut scene = real_h_house();
    let pair = pair(&mut scene);
    let before = scene.body(pair.target).hex;
    let kind_released = kind_over(&mut scene, pair.target);
    hold(&mut scene, true);
    let kind_held = kind_over(&mut scene, pair.target);
    assert_eq!(kind_held, kind_released, "курсор прежний");
    assert!(!scene.push_mode_on());
    scene.debug_click_body(pair.target);
    assert!(!scene.is_moving());
    assert_eq!(scene.body(pair.target).hex, before);
    off();
}

/// Вне боя: курсор Swap с подписью, щелчок двигает цель на один гекс по правилу, толкающий стоит, очки не тронуты; отпустили клавишу -- курсор прежний.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_click_moves_the_friend_one_hex_by_the_rule_and_costs_nothing_outside_combat() {
    on();
    let mut scene = real_h_house();
    let pair = pair(&mut scene);
    scene.debug_pin_combat_mode(Some(false));
    assert!(!scene.world.combat.current, "вне боя очки не тратятся");
    let target_before = scene.body(pair.target).hex;
    let pusher_before = scene.body(pair.pusher).hex;
    let mp_before = scene.body(pair.pusher).current_mp;
    let plan = scene
        .plan_push(pair.pusher, pair.target)
        .expect("можно подвинуть");

    hold(&mut scene, true);
    assert_eq!(
        kind_over(&mut scene, pair.target),
        crate::logic::cursors::CursorKind::Swap,
        "картинка CT_SWAP над союзником"
    );
    let lines = scene.debug_cursor_hint_lines();
    assert!(
        lines[0]
            .as_ref()
            .is_some_and(|(text, _)| text.starts_with("Подвинуть: ")),
        "подпись режима: {lines:?}"
    );

    scene.debug_click_body(pair.target);
    assert!(scene.is_moving(), "цель пошла");
    run_walk_out(&mut scene);
    assert_eq!(scene.body(pair.target).hex, plan.to_hex);
    assert!(neighbours(&scene, target_before).contains(&plan.to_hex));
    assert_eq!(
        scene.body(pair.pusher).hex,
        pusher_before,
        "толкающий стоит"
    );
    assert_eq!(
        scene.body(pair.pusher).current_mp,
        mp_before,
        "вне боя очков нет"
    );

    hold(&mut scene, false);
    assert_ne!(
        kind_over(&mut scene, pair.target),
        crate::logic::cursors::CursorKind::Swap,
        "отпустили -- курсор прежний"
    );
    off();
}

/// Выбор клетки: не прямо по ходу толкающего, если есть боковые; ранг 0 -- гексы сбоку (повороты 2 и 4 от направления толчка).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_chosen_hex_is_beside_the_pusher_not_straight_ahead() {
    on();
    let mut scene = real_h_house();
    let pair = pair(&mut scene);
    let sealed = scene.world.sealed_grid.clone().expect("сетка");
    let (px, py) = (
        scene.body(pair.pusher).hex / sealed.height,
        scene.body(pair.pusher).hex % sealed.height,
    );
    let target_hex = scene.body(pair.target).hex;
    let ahead = (0..6)
        .find(|&dir| sealed.neighbour(px, py, dir) == Some(target_hex))
        .expect("вплотную");
    let plan = scene.plan_push(pair.pusher, pair.target).expect("план");
    let (tx, ty) = (target_hex / sealed.height, target_hex % sealed.height);
    let dir = (0..6)
        .find(|&dir| sealed.neighbour(tx, ty, dir) == Some(plan.to_hex))
        .expect("шаг на соседа");
    let rel = (dir + 6 - ahead) % 6;
    assert!(
        rel == 2 || rel == 4 || rel == 1 || rel == 5,
        "не прямо по ходу: rel={rel}"
    );
    // Если боковой свободен -- выбран именно боковой.
    let side_free = [2usize, 4].iter().any(|r| {
        let d = (ahead + r) % 6;
        sealed
            .neighbour(tx, ty, d)
            .is_some_and(|n| n != scene.body(pair.pusher).hex)
            && scene.plan_push(pair.pusher, pair.target).is_ok()
            && {
                let occupancy = scene.occupancy_by_hex();
                occupancy
                    .get(sealed.neighbour(tx, ty, d).unwrap())
                    .copied()
                    .flatten()
                    .is_none()
            }
    });
    if side_free {
        assert!(
            rel == 2 || rel == 4,
            "боковой свободен -- берём его, rel={rel}"
        );
    }
    off();
}

/// В бою каждый платит свой шаг: толкающий -- списанием, цель -- своей ходьбой в один гекс.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn in_combat_both_pay_their_own_step() {
    on();
    let mut scene = real_h_house();
    let pair = pair(&mut scene);
    scene.debug_pin_combat_mode(Some(true));
    scene.refresh_movement_of(pair.pusher);
    scene.refresh_movement_of(pair.target);
    let pusher_step = scene
        .body(pair.pusher)
        .movement
        .as_ref()
        .unwrap()
        .mp_per_hex;
    let target_step = scene
        .body(pair.target)
        .movement
        .as_ref()
        .unwrap()
        .mp_per_hex;
    scene.body_mut(pair.pusher).current_mp = Some(20);
    scene.body_mut(pair.target).current_mp = Some(20);
    let plan = scene.plan_push(pair.pusher, pair.target).expect("план");
    assert_eq!(
        (plan.pusher_cost, plan.target_cost),
        (pusher_step, target_step)
    );

    hold(&mut scene, true);
    scene.debug_click_body(pair.target);
    run_walk_out(&mut scene);
    assert_eq!(scene.body(pair.target).hex, plan.to_hex);
    assert_eq!(scene.body(pair.pusher).current_mp, Some(20 - pusher_step));
    assert_eq!(scene.body(pair.target).current_mp, Some(20 - target_step));
    off();
}

/// Нехватка очков у любого из двоих -- отказ, ничего не списано и никто не сдвинулся.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn not_enough_points_on_either_side_refuses_without_charging() {
    on();
    let mut scene = real_h_house();
    let pair = pair(&mut scene);
    scene.debug_pin_combat_mode(Some(true));
    let target_hex = scene.body(pair.target).hex;

    scene.body_mut(pair.pusher).current_mp = Some(0);
    scene.body_mut(pair.target).current_mp = Some(40);
    assert_eq!(
        scene.plan_push(pair.pusher, pair.target),
        Err(PushRefusal::PusherPoints)
    );
    hold(&mut scene, true);
    scene.debug_click_body(pair.target);
    assert!(!scene.is_moving());
    assert_eq!(scene.body(pair.pusher).current_mp, Some(0));
    assert_eq!(scene.body(pair.target).hex, target_hex);
    assert_eq!(
        kind_over(&mut scene, pair.target),
        crate::logic::cursors::CursorKind::CannotMove,
        "курсор «нельзя»"
    );

    scene.body_mut(pair.pusher).current_mp = Some(40);
    scene.body_mut(pair.target).current_mp = Some(0);
    assert_eq!(
        scene.plan_push(pair.pusher, pair.target),
        Err(PushRefusal::TargetPoints)
    );
    scene.debug_click_body(pair.target);
    assert!(!scene.is_moving());
    assert_eq!(
        scene.body(pair.pusher).current_mp,
        Some(40),
        "ничего не списано"
    );
    assert_eq!(scene.body(pair.target).hex, target_hex);
    off();
}

/// Врага двигать нельзя; издалека -- тоже.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn enemies_and_far_bodies_are_refused() {
    on();
    let mut scene = real_h_house();
    let pair = pair(&mut scene);
    let enemy = scene
        .bodies()
        .find(|(_, placement)| placement.team == "enemy" && placement.movement.is_some())
        .map(|(number, _)| number)
        .expect("на h_house есть вражеский человек");
    // Враг вплотную с другой стороны.
    let occupied = scene.body(pair.target).hex;
    let pusher_hex = scene.body(pair.pusher).hex;
    let spot = neighbours(&scene, pusher_hex)
        .into_iter()
        .find(|&n| n != occupied && scene.occupancy_by_hex().get(n).copied().flatten().is_none())
        .expect("ещё один свободный сосед");
    assert!(scene.debug_teleport_body(enemy, spot));
    assert_eq!(
        scene.plan_push(pair.pusher, enemy),
        Err(PushRefusal::NotAlly)
    );
    // Мирный далеко: не сосед.
    let far = scene
        .bodies()
        .find(|(number, placement)| {
            *number != pair.pusher
                && placement.team == "civilian"
                && placement.movement.is_some()
                && !neighbours(&scene, pusher_hex).contains(&placement.hex)
        })
        .map(|(number, _)| number)
        .expect("есть далёкий мирный");
    assert_eq!(scene.plan_push(pair.pusher, far), Err(PushRefusal::Far));
    // Сам себя -- тоже нельзя.
    assert_eq!(
        scene.plan_push(pair.pusher, pair.pusher),
        Err(PushRefusal::NotAlly)
    );
    off();
}

/// Кандидат рядом с врагом отбрасывается; кандидат на пути недоведённого заказа -- тоже; закрытое со всех сторон -- «некуда».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn candidates_beside_enemies_or_on_the_route_are_skipped_and_a_boxed_in_friend_has_no_room() {
    on();
    let mut scene = real_h_house();
    let pair = pair(&mut scene);
    let first = scene
        .plan_push(pair.pusher, pair.target)
        .expect("план")
        .to_hex;

    // Враг вплотную к выбранной клетке -- выбор другой, и враг не рядом с новой клеткой.
    let enemy = scene
        .bodies()
        .find(|(_, placement)| placement.team == "enemy" && placement.movement.is_some())
        .map(|(number, _)| number)
        .expect("враг");
    let target_hex = scene.body(pair.target).hex;
    let pusher_hex = scene.body(pair.pusher).hex;
    let beside_first = neighbours(&scene, first)
        .into_iter()
        .find(|&n| {
            n != target_hex
                && n != pusher_hex
                && scene.occupancy_by_hex().get(n).copied().flatten().is_none()
        })
        .expect("сосед выбранной клетки");
    assert!(scene.debug_teleport_body(enemy, beside_first));
    let second = scene
        .plan_push(pair.pusher, pair.target)
        .expect("план")
        .to_hex;
    assert_ne!(second, first, "рядом с врагом не ставим");
    assert!(
        !neighbours(&scene, second).contains(&beside_first) && second != beside_first,
        "новая клетка не вплотную к врагу"
    );
    // Враг уходит -- прежний выбор вернулся.
    assert!(scene.debug_teleport_body(enemy, 0));

    // Недоведённый заказ толкающего кончается на выбранной клетке: путь её содержит -- выбор другой.
    scene.turn.walkers.add(pair.pusher, first);
    let third = scene
        .plan_push(pair.pusher, pair.target)
        .expect("план")
        .to_hex;
    assert_ne!(third, first, "на пути не оставляем");
    scene.turn.walkers.erase(pair.pusher);

    // Все свободные соседи цели заняты чужими -- некуда.
    let spare: Vec<usize> = scene
        .bodies()
        .filter(|(number, placement)| {
            *number != pair.pusher
                && *number != pair.target
                && placement.team == "civilian"
                && placement.movement.is_some()
        })
        .map(|(number, _)| number)
        .collect();
    let mut spare = spare.into_iter();
    for n in neighbours(&scene, target_hex) {
        if n == pusher_hex || scene.occupancy_by_hex().get(n).copied().flatten().is_some() {
            continue;
        }
        let body = spare.next().expect("хватает запасных тел");
        assert!(scene.debug_teleport_body(body, n));
    }
    assert_eq!(
        scene.plan_push(pair.pusher, pair.target),
        Err(PushRefusal::NoRoom)
    );
    off();
}

/// Пока клавиша зажата, щелчок по земле ходьбы не начинает; без неё -- начинает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn while_the_key_is_held_a_click_on_the_ground_does_not_walk() {
    on();
    let mut scene = real_h_house();
    let pair = pair(&mut scene);
    let goal = {
        let sealed = scene.world.sealed_grid.clone().expect("сетка");
        let start = scene.body(pair.pusher).hex;
        let field = crate::logic::path::PassField::compute(&sealed, start, |_| None);
        (0..sealed.hexes.len())
            .find(|&hex| field.distance(hex) == Some(3))
            .expect("гекс в трёх шагах")
    };
    hold(&mut scene, true);
    scene.debug_set_cursor_hex(Some(goal));
    scene.handle_tactical_click();
    assert!(!scene.is_moving(), "в режиме «подвинуть» ходьбы нет");
    hold(&mut scene, false);
    scene.debug_set_cursor_hex(Some(goal));
    let (width, height) = scene.ui_canvas_i32();
    scene.refresh_cursor_manager(width, height);
    scene.handle_tactical_click();
    assert!(
        scene.is_moving(),
        "клавишу отпустили -- обычный щелчок ведёт"
    );
    off();
}

/// Сдвиг союзника — необратимое событие для «отмены хода»: после сдвига Ctrl+Z не возвращает толкавшего на прежний гекс.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_push_trace_kind_is_irreversible_for_undo() {
    on();
    set_test_flag(crate::core::config::YOLO_UNDO_MOVE_KEY, Some(true));
    let mut scene = real_h_house();
    let pair = pair(&mut scene);
    scene.debug_pin_combat_mode(Some(false));
    // Шаг толкающего: его и пытается отменить Ctrl+Z.
    let step = free_neighbour(&scene, scene.body(pair.pusher).hex);
    scene.debug_set_cursor_hex(Some(step));
    scene.debug_start_move();
    run_walk_out(&mut scene);
    let walked = scene.body(pair.pusher).hex;
    assert_eq!(walked, step, "толкающий дошёл");
    // Союзник снова вплотную, его двигают.
    let beside = free_neighbour(&scene, walked);
    assert!(scene.debug_teleport_body(pair.target, beside));
    hold(&mut scene, true);
    scene.debug_click_body(pair.target);
    run_walk_out(&mut scene);
    hold(&mut scene, false);
    assert_ne!(scene.body(pair.target).hex, beside, "союзник сдвинут");

    let mut ctx = crate::testkit::ctx();
    scene.on_event(key_event(KeyCode::ControlLeft, true), &mut ctx);
    scene.on_event(key_event(KeyCode::KeyZ, true), &mut ctx);
    scene.on_event(key_event(KeyCode::KeyZ, false), &mut ctx);
    scene.on_event(key_event(KeyCode::ControlLeft, false), &mut ctx);
    assert_eq!(
        scene.body(pair.pusher).hex,
        walked,
        "после сдвига отмена хода запечатана"
    );
    set_test_flag(crate::core::config::YOLO_UNDO_MOVE_KEY, None);
    off();
}

/// Не только друзья: на china_town (отряд привезён из h_house) двигаются горожане и люди нейтральных к игроку фракций (`trade_coalition`, `syndicate`), а полиция -- враг игрока по `alignment.txt` -- нет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn civilians_and_neutral_factions_are_pushed_police_is_refused() {
    on();
    install_triggerless_campaign();
    pin_level_rng("china_town");
    let from = real_h_house();
    let mut scene = GameScene::open(
        Rc::new(Assets::new(game_dir())),
        LoadRequest::new(LevelSource::Name("china_town"))
            .incoming(Incoming {
                combat_flag: None,
                squad: from.squad().clone(),
                landing_point: None,
                camera_pose: None,
                rng: None,
                maps: None,
                purse: None,
                handbook: None,
            })
            .config(&SystemConfig::default())
            .progress(&mut ignore_load_progress),
    )
    .expect("china_town с отрядом");
    quiet_after_load();
    let pusher = squad_body(&scene);
    assert!(scene.debug_select(pusher));
    scene.debug_pin_combat_mode(Some(false));
    let pick = |scene: &GameScene, team: &str, subteam: &str| {
        scene
            .bodies()
            .find(|(_, p)| {
                p.team == team
                    && p.subteam == subteam
                    && p.section == Section::People
                    && !p.is_vehicle
                    && p.movement.is_some()
            })
            .map(|(number, _)| number)
            .unwrap_or_else(|| panic!("на china_town есть {team}/{subteam}"))
    };
    // Боец на открытом месте: на клетке первого горожанина (тот уходит в сторону).
    let civilian = pick(&scene, "civilian", "");
    let spot = scene.body(civilian).hex;
    assert!(scene.debug_teleport_body(civilian, 0));
    assert!(scene.debug_teleport_body(pusher, spot));
    let pusher_hex = scene.body(pusher).hex;
    for target in [
        civilian,
        pick(&scene, "enemy", "trade_coalition"),
        pick(&scene, "enemy", "syndicate"),
    ] {
        let beside = free_neighbour(&scene, pusher_hex);
        assert!(scene.debug_teleport_body(target, beside));
        let plan = scene.plan_push(pusher, target).expect("можно подвинуть");
        hold(&mut scene, true);
        scene.debug_set_cursor_body(Some(target));
        scene.debug_click_body(target);
        assert!(scene.is_moving(), "#{target} пошёл");
        run_walk_out(&mut scene);
        hold(&mut scene, false);
        assert_eq!(scene.body(target).hex, plan.to_hex, "#{target}");
        assert!(scene.debug_teleport_body(target, 0));
    }
    let police = pick(&scene, "enemy", "police");
    let beside = free_neighbour(&scene, pusher_hex);
    assert!(scene.debug_teleport_body(police, beside));
    assert_eq!(scene.plan_push(pusher, police), Err(PushRefusal::NotAlly));
    off();
}
