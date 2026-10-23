//! Тесты сцены: оверлей сетки.

use super::*;

/// Соседи гекса `hex` по сетке.
fn is_neighbour(grid: &crate::logic::grid::Grid, hex: usize, other: usize) -> bool {
    let (x, y) = grid.coords(hex).expect("гекс в сетке");
    (0..crate::logic::grid::EDGES).any(|dir| grid.neighbour(x, y, dir) == Some(other))
}

/// Выделение тела переносит начало маршрута на ЕГО гекс, а не на якорь отряда: маршрут до соседней клетки выделенного — один шаг.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn selecting_a_body_moves_the_overlay_anchor_to_its_own_hex() {
    let mut scene = real_h_house();
    scene.set_path_preview(true);
    let grid = scene.world.grid.clone().expect("h_house ships a grid");
    let anchor_hex = scene
        .squad_anchor_hex()
        .expect("h_house names exactly one player-team body");
    let (other_index, other_hex) = scene
        .bodies()
        .find(|(_, placement)| {
            placement.movement.is_some()
                && placement.hex != anchor_hex
                && !is_neighbour(&grid, placement.hex, anchor_hex)
        })
        .map(|(index, placement)| (index, placement.hex))
        .expect("h_house places a walking body away from the squad");

    scene.set_possess_any(true);
    assert!(scene.debug_select(other_index));

    // `path` стартового гекса не содержит ([`PassField::path_to`]): маршрут к соседу начала — ровно один шаг. От якоря отряда, который стоит дальше соседа, шагов было бы больше.
    let (x, y) = grid.coords(other_hex).expect("гекс выделенного в сетке");
    let one_step = (0..crate::logic::grid::EDGES)
        .filter_map(|dir| grid.neighbour(x, y, dir))
        .find_map(|next| {
            scene.debug_set_cursor_hex(Some(next));
            let path = scene.grid_overlay_layers().path;
            (!path.is_empty()).then_some((next, path))
        });
    let (next, path) = one_step.expect("у выделенного тела есть проходимый сосед");
    assert_eq!(
        path,
        vec![grid.hexes[next].center],
        "маршрут начинается у выделенного тела, а не у якоря отряда"
    );
}

/// ≙ `sub_585D60` {ПСК 0x585D60}: фронт-слой (зелёная зона досягаемости) оригинал рисует ТОЛЬКО В БОЮ — четвёртая отрисовка стоит за `v3 = sub_5C3800(); if (v3 == 0 && *(this+2028) != 0)`, а `sub_5C3800() != 0` означает «вне боя».
/// Оба прохода идут по ОДНОМУ якорю (кэш [`GridOverlay::anchored`] пином боевого режима не сбрасывается — запрет стоит на выдаче содержимого, не на заливке), поэтому пара различается ровно боевым флагом.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_front_layer_is_withheld_out_of_combat_and_drawn_in_combat() {
    let mut scene = real_h_house();
    let anchor_hex = scene
        .squad_anchor_hex()
        .expect("h_house names exactly one player-team body");
    let _ = anchor_hex;

    // В БОЮ (`sub_5C3800() == 0`): у якоря есть зона досягаемости, слой включён (game.mark_wave_front = 1 по умолчанию).
    scene.debug_pin_combat_mode(Some(true));
    let in_combat = scene.grid_overlay_layers();
    assert!(
        !in_combat.front.is_empty(),
        "в бою зелёная зона обязана рисоваться (слой включён, якорь есть)"
    );

    // ВНЕ боя (`sub_5C3800() != 0`): тот же якорь и поле, но фронт погашен.
    scene.debug_pin_combat_mode(Some(false));
    let out_of_combat = scene.grid_overlay_layers();
    assert!(
        out_of_combat.front.is_empty(),
        "вне боя фронт-слой рисовать нельзя: sub_585D60 гасит его при sub_5C3800() != 0 \
             ({} гексов)",
        out_of_combat.front.len()
    );

    // Запрет бьёт ТОЛЬКО по фронту: зоны выхода (joint) оригинал включает на входе в уровень и не гасит никогда, путь — отдельный слой.
    assert!(!in_combat.joint.is_empty(), "sanity: зоны выхода есть");
    assert_eq!(
        out_of_combat.joint, in_combat.joint,
        "joint не зависит от боевого режима"
    );

    // Обратно: тот же якорь в бою снова даёт фронт (кэш поля цел).
    scene.debug_pin_combat_mode(Some(true));
    let again = scene.grid_overlay_layers();
    assert_eq!(again.front, in_combat.front, "гейт обратим, кэш поля цел");
}

/// ⛔ Дефект «серый путь остаётся после снятия выделения». Выделение снимает `Esc` ([`GameScene::deselect`] в каскаде `on_event`), поэтому и тест давит клавишу, а не пишет поле. В оригинале `path_grid` к выделению не привязан вовсе ({ДИЗ} по выделению гасятся ДРУГИЕ два слоя, `front` через `sub_52C620` и `land` через `sub_52C600`), так что «остаться» нечему.
/// Вторая половина доказывает, что тест не пустой: с включённой опцией порта тот же `Esc` оставляет маршрут на экране (якорь падает на отряд, а не исчезает) — это и видел владелец.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn dropping_the_selection_leaves_no_grey_route_behind() {
    let Some(mut scene) = h_house_with_a_mouse() else {
        return;
    };
    let mut ctx = crate::testkit::ctx();
    let ((x, y), hovered) = h_house_hex_points(&mut scene, &mut ctx)[0];

    move_mouse(&mut scene, &mut ctx, x, y);
    assert_eq!(scene.cursor_target_hex(), Some(hovered));
    assert!(
        scene.world.selected.is_some(),
        "the level enters with a body up"
    );

    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(scene.world.selected.is_none(), "`Esc` drops the selection");
    // Мышь двигается и после снятия — именно тогда устаревший маршрут и был виден.
    move_mouse(&mut scene, &mut ctx, x + 3, y + 3);
    assert!(
        scene.grid_overlay_layers().path.is_empty(),
        "nothing is walking, so layer 0 must be dark"
    );

    // То же с превью порта: маршрут переживает снятие, потому что якорь слоя падает на отряд. Это поведение, на которое опция соглашается, и причина, почему она выключена по умолчанию.
    let Some(mut scene) = h_house_with_a_mouse() else {
        return;
    };
    scene.set_path_preview(true);
    move_mouse(&mut scene, &mut ctx, x, y);
    assert!(!scene.grid_overlay_layers().path.is_empty());
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    move_mouse(&mut scene, &mut ctx, x + 3, y + 3);
    assert!(
        !scene.grid_overlay_layers().path.is_empty(),
        "with the preview on the route outlives the selection -- if this ever stops holding, \
             the default's own assertion above has stopped discriminating"
    );
}

/// `debug_set_cursor_hex` ведёт `path` ровно на этот гекс, а сброс в `None` возвращает превью «самый дальний достижимый гекс», а не оставляет `path` на последнем названном.
///
/// ⚠️ Тест СОБСТВЕННОГО превью порта под курсором — опции `-path-preview`, по умолчанию выключенной ([`GridOverlay::path_preview`]); оригинала он не описывает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn debug_set_cursor_hex_routes_the_path_and_none_restores_the_farthest_fallback() {
    let mut scene = real_h_house();
    scene.set_path_preview(true);
    let grid = scene.world.grid.clone().expect("h_house ships a grid");
    let default_layers = scene.grid_overlay_layers();
    assert!(
        default_layers.path.len() >= 2,
        "h_house's squad anchor must reach at least one hex away"
    );
    let second_step_center = default_layers.path[1];
    let target_hex = grid
        .world_to_hex(second_step_center[0], second_step_center[1])
        .expect("a path center must resolve back to a real hex");

    scene.debug_set_cursor_hex(Some(target_hex));
    let cursor_layers = scene.grid_overlay_layers();
    assert_eq!(
        cursor_layers.path.last().copied(),
        Some(second_step_center),
        "path must now end at the cursor's own hex"
    );

    scene.debug_set_cursor_hex(None);
    let fallback_layers = scene.grid_overlay_layers();
    assert_eq!(
        fallback_layers.path.last().copied(),
        default_layers.path.last().copied(),
        "clearing the cursor must restore the farthest-hex fallback"
    );
}

/// Зелёная зона в бою зависит от ЖИВЫХ очков хода якорного тела: меньше очков — меньше зона.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn front_grid_budget_uses_the_anchor_bodys_real_movement_not_the_fixed_placeholder() {
    let mut scene = real_h_house();
    scene.debug_pin_combat_mode(Some(true));
    let body = squad_body(&scene);
    let other = scene
        .bodies()
        .find(|(number, placement)| *number != body && placement.movement.is_some())
        .map(|(number, _)| number)
        .expect("на h_house есть второе ходячее тело");
    let grid = scene.world.grid.clone().expect("h_house ships a grid");
    // Дальность зоны — самый дальний её гекс в шагах от бойца, по собственной волне теста.
    let field = {
        let sealed = scene.world.sealed_grid.as_ref().expect("сетка");
        let occupancy = scene.occupancy_by_hex();
        crate::logic::path::PassField::compute(sealed, scene.body(body).hex, |at| {
            occupancy.get(at).copied().flatten()
        })
    };
    let reach_with = |scene: &mut GameScene, mp: i32| {
        scene.body_mut(body).current_mp = Some(mp);
        // Выбор другого и снова этого бойца: зона якоря строится заново.
        scene.set_possess_any(true);
        assert!(scene.debug_select(other));
        let _ = scene.grid_overlay_layers();
        assert!(scene.debug_select(body));
        scene
            .grid_overlay_layers()
            .front
            .iter()
            .filter_map(|center| grid.world_to_hex(center[0], center[1]))
            .filter_map(|hex| field.distance(hex))
            .max()
            .unwrap_or(0)
    };
    // Очки задаются в ценах клетки этого бойца: на запасе входа зона упирается в стены дома, а не в очки.
    let per_hex = scene
        .body(body)
        .movement
        .as_ref()
        .expect("боец ходит")
        .mp_per_hex;
    let at_full = reach_with(&mut scene, 6 * per_hex);
    let at_half = reach_with(&mut scene, 3 * per_hex);
    let at_zero = reach_with(&mut scene, 0);
    assert!(
        at_half < at_full,
        "половина очков — зона ближе: {at_half} против {at_full}"
    );
    assert!(
        at_zero < at_half,
        "без очков зона ближе, чем при половине: {at_zero} против {at_half}"
    );
}

/// Цена маршрута под курсором ([`GameScene::cursor_route_cost`]) растёт по гексам: два шага того же маршрута стоят ровно вдвое дороже одного.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn cursor_route_cost_matches_the_movepoints_formula_for_a_reachable_hex() {
    let mut scene = real_h_house();
    // Превью нужно лишь назвать достижимые гексы; сама цена от опции не зависит.
    scene.set_path_preview(true);
    let grid = scene.world.grid.clone().expect("h_house ships a grid");
    let default_layers = scene.grid_overlay_layers();
    assert!(
        default_layers.path.len() >= 2,
        "h_house's squad anchor must reach at least two hexes away"
    );
    let cost_to = |scene: &mut GameScene, center: [f32; 3]| {
        let hex = grid
            .world_to_hex(center[0], center[1])
            .expect("a path centre must resolve back to a real hex");
        scene.debug_set_cursor_hex(Some(hex));
        let _ = scene.grid_overlay_layers();
        scene
            .cursor_route_cost()
            .expect("у достижимого гекса есть цена")
    };
    let one = cost_to(&mut scene, default_layers.path[0]);
    let two = cost_to(&mut scene, default_layers.path[1]);
    assert!(one > 0, "шаг стоит очков хода: {one}");
    assert_eq!(two, 2 * one, "второй шаг стоит столько же, сколько первый");
}

/// Без цели курсора маршрута для оценки нет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn cursor_route_cost_is_none_with_no_cursor_target() {
    let mut scene = real_h_house();
    let _ = scene.grid_overlay_layers();
    scene.debug_set_cursor_hex(None);
    assert_eq!(scene.cursor_route_cost(), None);
}

/// У выделенного СИДЯЩЕГО волны нет: `sub_572720` зовёт `sub_526FB0`, и круг клеток высадки вокруг носителя (`carrier::drop_cells`) ложится в слой `3` (`land`), а не во фронт ходьбы («должен быть круг активных точек, куда он может высадиться»).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_seated_body_lights_the_carriers_landing_ring() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    let beside = a_free_cell_beside(&scene, jeep, 0);
    let moru = a_player_mechanic(&mut scene, beside);
    assert!(scene.debug_board_carrier(jeep, moru));
    scene.debug_select(moru);

    let layers = scene.grid_overlay_layers();
    assert!(
        !layers.land.is_empty(),
        "круг высадки обязан подсвечиваться"
    );
    assert!(layers.front.is_empty(), "волны ходьбы у сидящего нет");
    let grid = scene.debug_grid().expect("china_town ships a grid").clone();
    let (jx, jy) = grid
        .coords(scene.body(jeep).hex)
        .expect("hex джипа валиден");
    let rings = scene.body(jeep).footprint_rings;
    for point in &layers.land {
        let hex = grid
            .hexes
            .iter()
            .position(|cell| {
                (cell.center[0] - point[0]).abs() < 1e-3 && (cell.center[1] - point[1]).abs() < 1e-3
            })
            .expect("подсвеченная точка — центр клетки сетки");
        let (x, y) = grid.coords(hex).unwrap();
        assert!(
            (x.abs_diff(jx) <= rings + 1) && (y.abs_diff(jy) <= rings + 1),
            "подсвечена клетка вне круга высадки вокруг носителя"
        );
    }
}
