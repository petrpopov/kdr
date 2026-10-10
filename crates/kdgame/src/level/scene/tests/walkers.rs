//! Тесты сцены: недошедшие бойцы (Walkers) -- заказ длиннее запаса, клавиша `C`, доведение перед передачей хода.

use super::*;

/// Боец отряда на `h_house` и «дальний» гекс на заданном числе шагов от него. Ничего не запускает.
struct Rig {
    body: usize,
    start: usize,
    far: usize,
    near: usize,
    mp_per_hex: i32,
}

fn rig(scene: &mut GameScene, far_steps: u32, near_steps: u32) -> Rig {
    quiet_after_load();
    let body = scene
        .world
        .entities
        .walk(
            registry::KIND_PEOPLE,
            u32::from(registry::TEAM_PLAYER_SQUAD),
            registry::ANY_PLACE,
        )
        .map(|(number, _)| number)
        .next()
        .expect("на h_house за игрока стоит Хакер");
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
        far: at(far_steps),
        near: at(near_steps),
        mp_per_hex,
    }
}

/// Дать бойцу очков ровно на `hexes` гексов и выбрать его (вне боя очки не тратятся, запас читается из живого баланса).
fn give_budget(scene: &mut GameScene, rig: &Rig, hexes: i32) {
    // В БОЮ очки тратятся, и запас режет маршрут (вне боя `sub_5C3800` ничего не списывает, запас не тает и путь не обрывается). Сначала режим боя (его смена заливает очки заново), потом очки.
    scene.debug_pin_combat_mode(Some(true));
    scene.set_possess_any(true);
    assert!(scene.debug_select(rig.body));
    scene.body_mut(rig.body).current_mp = Some(hexes * rig.mp_per_hex);
    scene.refresh_movement_of(rig.body);
}

/// Клик ЛКМ по гексу: тот же вход, что у настоящего щелчка (`CursorManager::Move` -> `start_move_to_cursor`).
fn click_walk(scene: &mut GameScene, hex: usize) {
    scene.debug_set_cursor_hex(Some(hex));
    scene.debug_start_move();
}

/// Крутить кадры, пока ходьба не кончится.
fn run_walk_out(scene: &mut GameScene) {
    for _ in 0..20_000 {
        if !scene.is_moving() {
            return;
        }
        scene.debug_advance_movement(Duration::from_millis(16));
    }
    panic!("ходьба не кончилась за 20000 кадров");
}

fn steps_to(scene: &GameScene, from: usize, to: usize) -> u32 {
    let sealed = scene.world.sealed_grid.clone().expect("сетка");
    crate::logic::path::PassField::compute(&sealed, from, |_| None)
        .distance(to)
        .expect("гекс достижим")
}

/// Путь длиннее запаса: боец идёт, сколько позволяет запас, и ВСТАЁТ ЗАПИСАННЫМ; путь в пределах запаса -- записи нет. Весь путь настоящий: клик -> менеджер хода -> ходьба -> конец действия.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_route_longer_than_the_budget_leaves_the_body_remembered_and_a_short_one_does_not() {
    let mut scene = real_h_house();
    let rig = rig(&mut scene, 12, 3);
    give_budget(&mut scene, &rig, 4);

    click_walk(&mut scene, rig.far);
    assert!(scene.is_moving(), "ходьба должна пойти");
    run_walk_out(&mut scene);
    assert_ne!(
        scene.body(rig.body).hex,
        rig.far,
        "запас на 4 гекса не доводит до гекса в 12 шагах (бой: очки тают)"
    );
    assert_eq!(
        scene.turn.walkers.target_of(rig.body),
        Some(rig.far),
        "недошедший записан с целью заказа"
    );

    // Контроль: заказ в пределах запаса записи не оставляет (и прежняя запись стирается новым действием).
    let here = scene.body(rig.body).hex;
    let near = rig_near_from(&scene, here, 3);
    give_budget(&mut scene, &rig, 4);
    click_walk(&mut scene, near);
    assert!(
        scene.turn.walkers.target_of(rig.body).is_none(),
        "новая ходьба стирает прежнюю запись"
    );
    run_walk_out(&mut scene);
    assert_eq!(scene.body(rig.body).hex, near, "дошёл");
    assert!(
        scene.turn.walkers.target_of(rig.body).is_none(),
        "дошедший в таблицу не попадает"
    );
    let _ = (rig.start, rig.near);
}

/// Гекс ровно в `steps` шагах от `from` (наименьший номер).
fn rig_near_from(scene: &GameScene, from: usize, steps: u32) -> usize {
    let sealed = scene.world.sealed_grid.clone().expect("сетка");
    let field = crate::logic::path::PassField::compute(&sealed, from, |_| None);
    (0..sealed.hexes.len())
        .find(|&hex| field.distance(hex) == Some(steps))
        .expect("есть гекс в нужном числе шагов")
}

/// Любое новое действие тела стирает запись: поворот на месте, выстрел, бросок, посадка идут той же дверью `note_activity_started`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn any_new_action_of_the_body_erases_its_walker_entry() {
    let mut scene = real_h_house();
    let rig = rig(&mut scene, 12, 3);
    give_budget(&mut scene, &rig, 4);
    click_walk(&mut scene, rig.far);
    run_walk_out(&mut scene);
    assert!(scene.turn.walkers.target_of(rig.body).is_some());

    assert!(
        scene.queue_rotation(rig.body, 1.0, crate::logic::activity::MASK_ROTATE_CLICK),
        "поворот принят"
    );
    assert!(
        scene.turn.walkers.target_of(rig.body).is_none(),
        "поворот -- новая активность тела, ячейка свободна"
    );
}

/// Клавиша `C` доводит выбранного дальше, а не выбранного или не записанного не трогает. Нажатие настоящее (`UiEvent::Key`), не вызов метода.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn key_c_brings_the_selected_walker_on_and_ignores_everyone_else() {
    let mut scene = real_h_house();
    let rig = rig(&mut scene, 12, 3);
    give_budget(&mut scene, &rig, 4);
    click_walk(&mut scene, rig.far);
    run_walk_out(&mut scene);
    let stopped_at = scene.body(rig.body).hex;
    let remaining = steps_to(&scene, stopped_at, rig.far);
    assert!(remaining > 0);

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);

    // Никто не выбран -- клавиша молчит.
    scene.world.selected = None;
    scene.on_event(key_event(KeyCode::KeyC, true), &mut ctx);
    assert!(!scene.is_moving(), "без выбранного C ничего не делает");
    assert!(scene.turn.walkers.target_of(rig.body).is_some());

    // Выбранный записан -- идёт дальше, запись переходит в движение.
    give_budget(&mut scene, &rig, 4);
    scene.on_event(key_event(KeyCode::KeyC, true), &mut ctx);
    assert!(scene.is_moving(), "C пускает выбранного дальше");
    run_walk_out(&mut scene);
    let now = scene.body(rig.body).hex;
    assert_ne!(now, stopped_at, "боец продвинулся");
    assert!(
        steps_to(&scene, now, rig.far) < remaining,
        "до цели стало ближе"
    );
}

/// Нулевой запас: `C` и конец хода записи не трогают, ход всё равно проходит (петли нет).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_walker_with_no_move_points_stays_listed_and_does_not_hold_the_turn() {
    let mut scene = real_h_house();
    let rig = rig(&mut scene, 12, 3);
    give_budget(&mut scene, &rig, 4);
    click_walk(&mut scene, rig.far);
    run_walk_out(&mut scene);
    assert!(scene.turn.walkers.target_of(rig.body).is_some());
    let stopped_at = scene.body(rig.body).hex;
    scene.body_mut(rig.body).current_mp = Some(0);

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    scene.on_event(key_event(KeyCode::KeyC, true), &mut ctx);
    assert!(!scene.is_moving(), "запас нуль -- C не ведёт");

    let before = scene.turn.counter;
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    for _ in 0..8 {
        scene.pump_turn_ring();
    }
    assert!(scene.turn.counter > before, "ход проходит");
    assert_eq!(scene.body(rig.body).hex, stopped_at, "боец остался");
    assert!(
        scene.turn.walkers.target_of(rig.body).is_some(),
        "запись остаётся в таблице (sub_568070 её не трогает)"
    );
}

/// «Передать ход» не отдаёт ход, пока недошедшие с запасом не доведены: по клавише `Enter` боец идёт отрезками до своей цели, и только потом ход уходит кольцу.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn ending_the_turn_first_brings_every_walker_with_move_points_to_its_target() {
    let mut scene = real_h_house();
    let rig = rig(&mut scene, 12, 3);
    give_budget(&mut scene, &rig, 4);
    click_walk(&mut scene, rig.far);
    run_walk_out(&mut scene);
    assert!(scene.turn.walkers.target_of(rig.body).is_some());
    assert_ne!(scene.body(rig.body).hex, rig.far);
    // Осталось 8 шагов пути: очков ровно на них, довод доходит за один отрезок.
    give_budget(&mut scene, &rig, 8);

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    let before = scene.turn.counter;
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);

    let mut passed_at = None;
    for frame in 0..40_000 {
        scene.pump_turn_ring();
        if scene.turn.counter > before {
            passed_at = Some(frame);
            break;
        }
        scene.debug_advance_movement(Duration::from_millis(16));
    }
    assert!(passed_at.is_some(), "ход в конце концов проходит");
    assert_eq!(
        scene.body(rig.body).hex,
        rig.far,
        "ход ушёл только когда боец довёден до цели"
    );
    assert!(
        scene.turn.walkers.target_of(rig.body).is_none(),
        "дошедший из таблицы вышел"
    );
}
