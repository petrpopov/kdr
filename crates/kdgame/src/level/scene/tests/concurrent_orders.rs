//! Тесты сцены: YOLO «приказы нескольким бойцам сразу» (`port.yolo.concurrent_orders`) на h_house. Путь настоящий: курсор над гексом или телом -> `handle_tactical_click` -> менеджер -> ходьба.

use super::*;
use crate::core::config::YOLO_CONCURRENT_ORDERS_KEY;

const FRAME: Duration = Duration::from_millis(16);

/// Два бойца отряда на h_house: свой герой и Бартоломью, переведённый в отряд. Вне боя, очки с запасом, выбран первый.
struct Pair {
    a: usize,
    b: usize,
}

fn pair(option: bool) -> (GameScene, Pair) {
    set_test_flag(YOLO_CONCURRENT_ORDERS_KEY, Some(option));
    let mut scene = real_h_house();
    quiet_after_load();
    let a = squad_body(&scene);
    let b = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "bartolomiu")
        .map(|(number, _)| number)
        .expect("на h_house стоит Бартоломью");
    assert!(scene.debug_set_body_team(b, registry::TEAM_PLAYER_SQUAD));
    scene.debug_pin_combat_mode(Some(false));
    scene.debug_cheat_squad_mp(999);
    scene.debug_set_frame_size(1280, 720);
    assert!(scene.debug_select(a));
    (scene, Pair { a, b })
}

fn done() {
    set_test_flag(YOLO_CONCURRENT_ORDERS_KEY, None);
}

/// Достижимый из `from` гекс на расстоянии 6..=10 шагов, не из `avoid` и не рядом с ними (по занятости сцены).
fn target_from(scene: &GameScene, from: usize, avoid: &[usize]) -> usize {
    let sealed = scene.world.sealed_grid.as_ref().expect("сетка");
    let occupancy = scene.occupancy_by_hex();
    let field = PassField::compute(sealed, from, occupant_lookup(&occupancy));
    (0..sealed.hexes.len())
        .filter(|hex| !avoid.contains(hex))
        .filter_map(|hex| field.distance(hex).map(|hops| (hops, hex)))
        .filter(|&(hops, _)| (6..=10).contains(&hops))
        .map(|(_, hex)| hex)
        .find(|&hex| {
            field
                .path_to(sealed, hex)
                .is_some_and(|path| path.iter().all(|step| !avoid.contains(step)))
        })
        .expect("есть гекс в 6..10 шагах")
}

fn click_hex(scene: &mut GameScene, hex: usize) -> CursorManager {
    scene.debug_set_cursor_hex(Some(hex));
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    scene.debug_tactical_click();
    manager
}

fn walking(scene: &GameScene, body: usize) -> bool {
    scene
        .movement
        .active
        .iter()
        .any(|active| active.index == body)
}

/// Где тело сейчас: клетка живой ходьбы или клетка размещения.
fn live_hex(scene: &GameScene, body: usize) -> usize {
    scene
        .movement
        .active
        .iter()
        .find(|active| active.index == body)
        .and_then(|active| active.body.reached_hex())
        .unwrap_or_else(|| scene.body(body).hex)
}

fn route_of(scene: &GameScene, body: usize) -> Vec<usize> {
    scene
        .movement
        .active
        .iter()
        .find(|active| active.index == body)
        .map(|active| active.body.path().to_vec())
        .unwrap_or_default()
}

/// Первый боец пошёл и прошёл пару кадров.
fn send_a(scene: &mut GameScene, pair: &Pair) -> usize {
    let target = target_from(scene, scene.body(pair.a).hex, &[scene.body(pair.b).hex]);
    assert_eq!(click_hex(scene, target), CursorManager::Move);
    assert!(walking(scene, pair.a), "первый боец пошёл");
    for _ in 0..10 {
        scene.debug_advance_movement(FRAME);
    }
    assert!(walking(scene, pair.a), "первый боец ещё идёт");
    target
}

/// Выключено: пока первый идёт, щелчок по второму его не выбирает, а приказ второму (выбранному в обход) не принимается — как у оригинала.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn with_the_option_off_the_second_order_waits() {
    let (mut scene, pair) = pair(false);
    send_a(&mut scene, &pair);
    scene.debug_click_body(pair.b);
    assert_eq!(scene.world.selected, Some(pair.a), "выбор не сменился");
    assert!(scene.player_input_locked());
    assert!(scene.selection_input_locked());
    assert!(scene.move_or_shot_order_locked());
    // В обход щелчка: второй выбран, приказ всё равно ждёт.
    assert!(scene.debug_select(pair.b));
    let avoid = route_of(&scene, pair.a);
    let target = target_from(&scene, scene.body(pair.b).hex, &avoid);
    click_hex(&mut scene, target);
    assert!(!walking(&scene, pair.b), "второй приказ не принят");
    done();
}

/// Включено: второй выбирается щелчком и идёт, пока первый ещё в пути; два ходока ни разу не стоят на одной клетке, оба доходят до своих целей.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn with_the_option_on_two_soldiers_walk_at_once_without_sharing_a_hex() {
    let (mut scene, pair) = pair(true);
    let target_a = send_a(&mut scene, &pair);
    // Сам идущий боец нового приказа не получает.
    assert!(scene.move_or_shot_order_locked(), "идущий выбранный занят");
    scene.debug_click_body(pair.b);
    assert_eq!(scene.world.selected, Some(pair.b), "второй выбран щелчком");
    assert!(
        !scene.move_or_shot_order_locked(),
        "свободному второму можно приказать"
    );
    // Цель на пути первого занята: приказ туда не строится.
    let route_a = route_of(&scene, pair.a);
    let on_a_path = *route_a.last().expect("путь первого");
    assert_eq!(on_a_path, target_a);
    click_hex(&mut scene, on_a_path);
    assert!(
        !walking(&scene, pair.b),
        "клетку цели первого второй не берёт"
    );
    // Свободная цель: второй идёт рядом с первым.
    let target_b = target_from(&scene, scene.body(pair.b).hex, &route_a);
    assert_eq!(click_hex(&mut scene, target_b), CursorManager::Move);
    assert!(
        walking(&scene, pair.a) && walking(&scene, pair.b),
        "идут оба"
    );
    let route_b = route_of(&scene, pair.b);
    assert!(
        route_b.iter().all(|hex| !route_a.contains(hex)),
        "путь второго обходит путь первого"
    );
    // Камера смотрит на последний приказ.
    assert!(
        scene.rig.takes.iter().all(|take| take.owner() != pair.a),
        "слежение за первым снято"
    );
    let mut frames = 0;
    while scene.is_moving() {
        scene.debug_advance_movement(FRAME);
        assert_ne!(
            live_hex(&scene, pair.a),
            live_hex(&scene, pair.b),
            "двое на одной клетке"
        );
        frames += 1;
        assert!(frames < 20_000, "ходьбы не кончились");
    }
    assert_eq!(scene.body(pair.a).hex, target_a, "первый дошёл");
    assert_eq!(scene.body(pair.b).hex, target_b, "второй дошёл");
    done();
}

/// Включено: конец хода посреди ходьб ждёт, пока все остановятся.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn end_turn_waits_for_every_walk() {
    let (mut scene, pair) = pair(true);
    send_a(&mut scene, &pair);
    scene.press_end_turn();
    assert!(scene.turn.end_turn_deferred, "конец хода отложен");
    assert!(!scene.turn.catching_up, "ход ещё не передаётся");
    scene.pump_deferred_end_turn();
    assert!(scene.turn.end_turn_deferred, "пока идут — ждём");
    while scene.is_moving() {
        scene.debug_advance_movement(FRAME);
    }
    // Хвост слежения камеры (0.2 с) тоже часть активности.
    scene.rig.takes.clear();
    scene.pump_deferred_end_turn();
    assert!(!scene.turn.end_turn_deferred, "отложенное сработало");
    assert!(
        scene.turn.catching_up || scene.questions.exit.is_some(),
        "конец хода запрошен"
    );
    done();
}

/// Включено: бой начался посреди двух ходьб — обе встают на ближайшей клетке.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn combat_starting_mid_way_halts_concurrent_walks() {
    let (mut scene, pair) = pair(true);
    let target_a = send_a(&mut scene, &pair);
    scene.debug_click_body(pair.b);
    let route_a = route_of(&scene, pair.a);
    let target_b = target_from(&scene, scene.body(pair.b).hex, &route_a);
    click_hex(&mut scene, target_b);
    assert!(walking(&scene, pair.b));
    scene.debug_pin_combat_mode(Some(true));
    for _ in 0..2_000 {
        if !scene.is_moving() {
            break;
        }
        scene.debug_advance_movement(FRAME);
    }
    assert!(!scene.is_moving(), "обе ходьбы встали");
    assert_ne!(scene.body(pair.a).hex, target_a, "первый встал раньше цели");
    assert_ne!(scene.body(pair.b).hex, target_b, "второй встал раньше цели");
    done();
}

/// Одиночная ходьба и при включённой функции бой не обрывает: стоп только у параллельных.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_lone_walk_is_not_halted_by_combat_even_with_the_option_on() {
    let (mut scene, pair) = pair(true);
    let target_a = send_a(&mut scene, &pair);
    scene.debug_pin_combat_mode(Some(true));
    while scene.is_moving() {
        scene.debug_advance_movement(FRAME);
    }
    assert_eq!(scene.body(pair.a).hex, target_a);
    done();
}

/// Стрелок для варианта «один идёт, другой стреляет»: герой с оружием в руках и враг h_house под курсором.
fn aim_hero_at_the_enemy(scene: &mut GameScene, hero: usize) -> usize {
    let armed = GameScene::body_weapon(scene.body(hero), &scene.level.item_tables).is_some();
    if !armed {
        assert!(scene.debug_arm_weapon(hero, "mag31", "electric_police_shell"));
    }
    scene.body_mut(hero).current_mp = Some(500);
    let enemy = scene
        .bodies()
        .find(|(_, placement)| turn::side_of_team(&placement.team) == Some(turn::Side::Enemy))
        .map(|(number, _)| number)
        .expect("на h_house есть враг");
    scene.debug_set_cursor_body(Some(enemy));
    enemy
}

/// Включено: пока Бартоломью идёт, герой стреляет; ходьба не обрывается, а пока летит выстрел, новые приказы ждут. Выключено: выстрел не начинается.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_second_soldier_shoots_while_the_first_walks_only_with_the_option_on() {
    for option in [false, true] {
        let (mut scene, pair) = pair(option);
        // Идёт Бартоломью, стреляет герой.
        assert!(scene.debug_select(pair.b));
        let walker = Pair {
            a: pair.b,
            b: pair.a,
        };
        send_a(&mut scene, &walker);
        assert!(scene.debug_select(pair.a));
        aim_hero_at_the_enemy(&mut scene, pair.a);
        let fired = scene.debug_fire_at_cursor();
        if !option {
            assert!(!fired, "выключено: выстрел ждёт конца ходьбы");
            assert!(scene.inflight.shot.is_none());
            continue;
        }
        assert!(fired, "включено: свободный боец стреляет");
        assert!(scene.inflight.shot.is_some(), "выстрел летит");
        assert!(walking(&scene, pair.b), "ходьба первого продолжается");
        assert!(
            scene.selection_input_locked() && scene.move_or_shot_order_locked(),
            "пока летит выстрел, новые приказы ждут"
        );
    }
    done();
}

// Живой путь: события окна, как их шлёт игра. Дрожь мыши между нажатием и отпусканием обязательна — клик без неё слеп (проект уже выпускал сборку, где не работала ни одна кнопка, при зелёных тестах).

/// Физическая точка кадра, в которую камера проецирует `world`.
fn screen_of(scene: &GameScene, world: Vec3) -> (i32, i32) {
    let (width, height) = scene.input.frame_size;
    let clip = scene
        .rig
        .camera
        .view_projection_matrix(width as f32 / height as f32)
        * world.extend(1.0);
    let ndc = clip.truncate() / clip.w;
    (
        ((ndc.x + 1.0) * 0.5 * width as f32) as i32,
        ((1.0 - ndc.y) * 0.5 * height as f32) as i32,
    )
}

/// Движение мыши событием окна и кадр после него (`GameForm::updateCursor`).
fn live_move(scene: &mut GameScene, ctx: &mut SceneCtx<'_>, x: i32, y: i32) {
    scene.on_event(
        UiEvent::CursorPosition {
            physical: (f64::from(x), f64::from(y)),
        },
        ctx,
    );
    let (width, height) = scene.ui_canvas_i32();
    scene.refresh_cursor_manager(width, height);
}

/// Целый щелчок ЛКМ событиями окна: навести, нажать, дрогнуть на пиксель, отпустить, вернуться.
fn live_click(scene: &mut GameScene, ctx: &mut SceneCtx<'_>, x: i32, y: i32) {
    live_move(scene, ctx, x, y);
    scene.on_event(mouse_event(true), ctx);
    live_move(scene, ctx, x + 1, y + 1);
    scene.on_event(mouse_event(false), ctx);
    live_move(scene, ctx, x, y);
}

/// Точка панели бойца `body` в отряде (`HudHit::Monitor`).
fn monitor_point_of(scene: &mut GameScene, body: usize) -> (i32, i32) {
    let (width, height) = scene.input.frame_size;
    let (width, height) = (width as i32, height as i32);
    let state = scene.hud_state();
    let panel = state
        .monitors
        .iter()
        .position(|row| row.body == body)
        .expect("у второго бойца есть панель отряда");
    let hud = scene.ui.hud.as_mut().expect("HUD h_house");
    hud.layout(width, height);
    hud.sync(&state);
    for y in (0..height).step_by(4) {
        for x in (0..width).step_by(4) {
            if matches!(hud.hit_test(x, y), Some(crate::level::hud::HudHit::Monitor(index)) if index == panel)
            {
                return (x, y);
            }
        }
    }
    panic!("панель {panel} не находится на экране");
}

/// Точка экрана над свободным гексом пола в 3..=10 шагах от `walker`, не на `avoid`: гекс под курсором совпадает с проекцией, менеджер курсора — `Move`. Возвращает точку и гекс.
fn live_floor_point_for(
    scene: &mut GameScene,
    ctx: &mut SceneCtx<'_>,
    walker: usize,
    avoid: &[usize],
) -> ((i32, i32), usize) {
    let from = live_hex(scene, walker);
    let floor = scene.body(walker).position[2];
    let candidates: Vec<usize> = {
        let sealed = scene.world.sealed_grid.as_ref().expect("сетка");
        let occupancy = scene.occupancy_by_hex();
        let field = PassField::compute(sealed, from, occupant_lookup(&occupancy));
        (0..sealed.hexes.len())
            .filter(|hex| !avoid.contains(hex))
            .filter(|&hex| {
                field
                    .distance(hex)
                    .is_some_and(|hops| (3..=10).contains(&hops))
            })
            .filter(|&hex| {
                field
                    .path_to(sealed, hex)
                    .is_some_and(|path| path.iter().all(|step| !avoid.contains(step)))
            })
            .collect()
    };
    let (width, height) = scene.input.frame_size;
    let (width, height) = (width as i32, height as i32);
    for hex in candidates {
        let Some(point) = scene.hex_world_point(hex) else {
            continue;
        };
        let (x, y) = screen_of(scene, Vec3::new(point[0], point[1], floor));
        if !(40..width - 40).contains(&x) || !(40..height - 40).contains(&y) {
            continue;
        }
        live_move(scene, ctx, x, y);
        if scene.cursor_target_hex() == Some(hex) && scene.cursor.manager == CursorManager::Move {
            return ((x, y), hex);
        }
    }
    panic!("на экране нет свободного гекса пола для второго бойца");
}

/// Второй (уже выбранный) получает приказ идти щелчком по полу событиями окна; первый всё ещё идёт.
fn send_b_live(scene: &mut GameScene, ctx: &mut SceneCtx<'_>, pair: &Pair) {
    assert!(walking(scene, pair.a), "первый ещё идёт");
    let mut avoid = route_of(scene, pair.a);
    avoid.push(live_hex(scene, pair.a));
    let ((x, y), target_b) = live_floor_point_for(scene, ctx, pair.b, &avoid);
    live_click(scene, ctx, x, y);
    assert_eq!(scene.world.selected, Some(pair.b), "выбран второй");
    assert!(
        walking(scene, pair.b),
        "второй пошёл к гексу {target_b} по живому щелчку"
    );
    assert!(walking(scene, pair.a), "первый не остановлен");
}

/// Включено, живые события окна: пока первый идёт, щелчок по панели второго выбирает его, щелчок по полу отправляет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn live_events_select_the_second_by_his_panel_and_send_him_while_the_first_walks() {
    let (mut scene, pair) = pair(true);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    send_a(&mut scene, &pair);
    let (x, y) = monitor_point_of(&mut scene, pair.b);
    live_click(&mut scene, &mut ctx, x, y);
    assert_eq!(scene.world.selected, Some(pair.b), "второй выбран панелью");
    send_b_live(&mut scene, &mut ctx, &pair);
    done();
}

/// Включено, живые события окна: пока первый идёт, щелчок по ТЕЛУ второго на карте выбирает его, щелчок по полу отправляет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn live_events_select_the_second_by_his_body_and_send_him_while_the_first_walks() {
    let (mut scene, pair) = pair(true);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    send_a(&mut scene, &pair);
    let chest = Vec3::from_array(scene.body(pair.b).position) + Vec3::Z * 1.2;
    let (x, y) = screen_of(&scene, chest);
    live_move(&mut scene, &mut ctx, x, y);
    assert_eq!(
        scene
            .cursor
            .pick
            .map(|pick| matches!(pick, Pick::Body { id, .. } if id as usize == pair.b)),
        Some(true),
        "курсор над телом второго"
    );
    assert_eq!(scene.cursor.manager, CursorManager::Select, "курсор выбора");
    live_click(&mut scene, &mut ctx, x, y);
    assert_eq!(
        scene.world.selected,
        Some(pair.b),
        "второй выбран щелчком по телу"
    );
    send_b_live(&mut scene, &mut ctx, &pair);
    done();
}

/// Включено, живые события окна, в БОЮ (пошаговый режим): то же — панель второго выбирает его, щелчок по полу отправляет, пока первый идёт.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn live_events_send_the_second_while_the_first_walks_in_combat_too() {
    let (mut scene, pair) = pair(true);
    scene.debug_pin_combat_mode(Some(true));
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    send_a(&mut scene, &pair);
    let (x, y) = monitor_point_of(&mut scene, pair.b);
    live_click(&mut scene, &mut ctx, x, y);
    assert_eq!(scene.world.selected, Some(pair.b), "второй выбран панелью");
    send_b_live(&mut scene, &mut ctx, &pair);
    done();
}

/// Щелчок событиями окна с НАСТОЯЩИМИ кадрами сцены (`tick`) между каждым событием, как в игре.
fn ticked_click(scene: &mut GameScene, ctx: &mut SceneCtx<'_>, x: i32, y: i32) {
    live_move(scene, ctx, x, y);
    scene.tick(FRAME, ctx);
    scene.on_event(mouse_event(true), ctx);
    scene.tick(FRAME, ctx);
    live_move(scene, ctx, x + 1, y + 1);
    scene.tick(FRAME, ctx);
    scene.on_event(mouse_event(false), ctx);
    scene.tick(FRAME, ctx);
}

/// Включено, весь путь живой: первый уходит щелчком по полу, кадры идут настоящим `tick`, второй выбирается панелью и уходит щелчком по полу.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn live_events_and_real_frames_send_two_soldiers_one_after_another() {
    let (mut scene, pair) = pair(true);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.tick(FRAME, &mut ctx);
    let avoid_b = [scene.body(pair.b).hex];
    let ((x, y), _) = live_floor_point_for(&mut scene, &mut ctx, pair.a, &avoid_b);
    ticked_click(&mut scene, &mut ctx, x, y);
    assert!(walking(&scene, pair.a), "первый пошёл по живому щелчку");
    for _ in 0..5 {
        scene.tick(FRAME, &mut ctx);
    }
    assert!(walking(&scene, pair.a), "первый ещё идёт");
    let (x, y) = monitor_point_of(&mut scene, pair.b);
    ticked_click(&mut scene, &mut ctx, x, y);
    assert_eq!(scene.world.selected, Some(pair.b), "второй выбран панелью");
    let mut avoid = route_of(&scene, pair.a);
    avoid.push(live_hex(&scene, pair.a));
    let ((x, y), target_b) = live_floor_point_for(&mut scene, &mut ctx, pair.b, &avoid);
    ticked_click(&mut scene, &mut ctx, x, y);
    assert!(
        walking(&scene, pair.b),
        "второй пошёл к гексу {target_b} по живому щелчку"
    );
    done();
}
