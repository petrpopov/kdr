//! Тесты сцены: оверлей сетки.

use super::*;

/// Выделение тела переносит якорь слоя `path` на ЕГО гекс, а не на якорь отряда; сверяется по `anchored_overlay`, а не по `path`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn selecting_a_body_moves_the_overlay_anchor_to_its_own_hex() {
    let mut scene = real_h_house();
    let anchor_hex = scene
        .squad_anchor_hex()
        .expect("h_house names exactly one player-team body");
    let (other_index, other_hex) = scene
        .bodies()
        .find(|(_, placement)| placement.hex != anchor_hex)
        .map(|(index, placement)| (index, placement.hex))
        .expect("h_house places more than one body");

    scene.set_possess_any(true);
    assert!(scene.debug_select(other_index));

    // `path` якорный гекс вообще не содержит ([`PassField::path_to`]: стартовый гекс не кладётся, как у оригинала), только шаги ОТ него, поэтому `path[0]` — ближайший сосед якоря, на один гекс в сторону. Прямая проверка — ключ `AnchoredOverlay::anchor`, его и строит `grid_overlay_layers`.
    let _ = scene.grid_overlay_layers();
    assert_eq!(
        scene.overlay.anchored.as_ref().map(|cached| cached.anchor),
        Some(other_hex),
        "the overlay must now be anchored on the newly selected body's own hex, not the squad \
             anchor's"
    );
    assert_eq!(
        scene
            .overlay
            .anchored
            .as_ref()
            .map(|cached| cached.field.start()),
        Some(other_hex),
        "the cached PassField itself must also have been recomputed from the new anchor"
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

/// Свип, которым пересняты [`H_HOUSE_HEX_POINTS`]. Не проверка, а инструмент: гоняется руками (`--ignored`), когда камера захода или расстановка сдвинулись и четвёрка перестала попадать.
///
/// ⛔ Отбор идёт по РАЗНООБРАЗИЮ, а не по длине маршрута: самые длинные маршруты кучкуются у дальнего края карты, и снятая так четвёрка легла в один угол (гексы одним столбцом с шагом `308`) — четыре проверки трассировки курсора щупали две области кадра вместо четырёх.
#[test]
#[ignore = "прибор: пересъём H_HOUSE_HEX_POINTS, гоняется руками"]
fn sweep_h_house_hex_points() {
    let Some(mut scene) = h_house_with_a_mouse() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.debug_pin_combat_mode(Some(false));
    scene.set_path_preview(true);
    let mut hits: Vec<((i32, i32), usize, usize)> = Vec::new();
    for y in (60..=560).step_by(20) {
        for x in (60..=740).step_by(20) {
            move_mouse(&mut scene, &mut ctx, x, y);
            let Some(hex) = scene.cursor_target_hex() else {
                continue;
            };
            let layers = scene.grid_overlay_layers();
            // Годной точка считается ТОЛЬКО когда превью довело маршрут ровно до гекса под курсором: иначе слой показывает запасную «самую дальнюю клетку», а сам гекс недосягаем, и клик по нему никуда не отправит.
            let reaches = layers.path.last().is_some_and(|tail| {
                *tail == scene.world.grid.as_ref().expect("grid").hexes[hex].center
            });
            if reaches && layers.path.len() >= 3 {
                hits.push(((x, y), hex, layers.path.len()));
            }
        }
    }
    // Четвёрка по «самой дальней точке»: сперва ближайшая к центру кадра, затем трижды точка, наиболее удалённая от УЖЕ выбранных. ⛔ Делить кадр на четверти НЕЛЬЗЯ: на `h_house` в правой нижней четверти ходибельных точек нет вовсе (0 из 121), и отбор молча отдал бы три точки вместо четырёх.
    let mut pool: Vec<((i32, i32), usize, usize)> = Vec::new();
    for &(point, hex, route) in &hits {
        // Гексы четвёрки обязаны быть РАЗНЫМИ, иначе две проверки щупают одно и то же.
        if route >= 5 && !pool.iter().any(|&(_, seen, _)| seen == hex) {
            pool.push((point, hex, route));
        }
    }
    let dist2 = |(ax, ay): (i32, i32), (bx, by): (i32, i32)| (ax - bx).pow(2) + (ay - by).pow(2);
    let mut chosen: Vec<((i32, i32), usize, usize)> = Vec::new();
    if let Some(&first) = pool.iter().min_by_key(|&&(p, _, _)| dist2(p, (400, 300))) {
        chosen.push(first);
    }
    while chosen.len() < 4 {
        let Some(&next) = pool
            .iter()
            .filter(|&&(_, hex, _)| chosen.iter().all(|&(_, seen, _)| seen != hex))
            .max_by_key(|&&(p, _, _)| {
                chosen
                    .iter()
                    .map(|&(c, _, _)| dist2(p, c))
                    .min()
                    .unwrap_or(0)
            })
        else {
            break;
        };
        chosen.push(next);
    }
    println!(
        "четвёрка по разнообразию (годных точек с маршрутом >= 5: {}):",
        pool.len()
    );
    for (point, hex, route) in &chosen {
        println!(
            "    ({}, {}), // hex {hex}, маршрут {route}",
            point.0, point.1
        );
    }
    println!("всего годных точек: {}", hits.len());
}

/// ⛔ Дефект «серый путь остаётся после снятия выделения». Выделение снимает `Esc` ([`GameScene::deselect`] в каскаде `on_event`), поэтому и тест давит клавишу, а не пишет поле. В оригинале `path_grid` к выделению не привязан вовсе ({ДИЗ} по выделению гасятся ДРУГИЕ два слоя, `front` через `sub_52C620` и `land` через `sub_52C600`), так что «остаться» нечему.
/// Вторая половина доказывает, что тест не пустой: с включённой опцией порта тот же `Esc` оставляет маршрут на экране (якорь падает на отряд, а не исчезает) — это и видел владелец.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn dropping_the_selection_leaves_no_grey_route_behind() {
    let Some(mut scene) = h_house_with_a_mouse() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let ((x, y), hovered) = H_HOUSE_HEX_POINTS[0];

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

/// Бюджет гексов `front_grid` берётся из настоящего [`crate::logic::movepoints::hex_budget`] якорного тела, а не из фиксированной заглушки [`GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES`].
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn front_grid_budget_uses_the_anchor_bodys_real_movement_not_the_fixed_placeholder() {
    let mut scene = real_h_house();
    let movement = scene
        .overlay_anchor_movement()
        .cloned()
        .expect("h_house's squad anchor must resolve a movement snapshot");
    let expected_budget = movepoints::hex_budget(
        movement.turn_start_mp,
        movement.mp_per_hex,
        movement.overloaded,
    );
    eprintln!(
        "h_house squad anchor: mp_per_hex={} turn_start_mp={} -> budget={expected_budget} hexes \
             (old fixed placeholder was {GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES})",
        movement.mp_per_hex, movement.turn_start_mp
    );
    assert_ne!(
        expected_budget, GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES,
        "sanity: h_house's real budget must differ from the old fixed placeholder, or this \
             test cannot tell the two apart"
    );

    let layers = scene.grid_overlay_layers();
    let grid = scene.world.grid.clone().expect("h_house ships a grid");
    let anchored = scene
        .overlay
        .anchored
        .as_ref()
        .expect("anchor set after grid_overlay_layers");
    let mut max_distance = None;
    for &center in &layers.front {
        let hex = grid
            .world_to_hex(center[0], center[1])
            .expect("a front hex centre must resolve back to a real hex");
        let distance = anchored
            .field
            .distance(hex)
            .expect("a front hex must be reachable by the same field it was built from");
        assert!(
            distance <= expected_budget,
            "front hex at distance {distance} exceeds the real budget {expected_budget}"
        );
        max_distance = Some(max_distance.map_or(distance, |current: u32| current.max(distance)));
    }
    // Верхняя граница (`distance <= expected_budget`) не поймает слишком МАЛЫЙ бюджет: при `hex_budget(...) / 2` `front` просто сжимался, оставаясь в границах. На `h_house` вокруг якоря волна доходит до полного бюджета, поэтому максимум расстояния по `front` обязан равняться ему ровно — это и закрепляет само ЗНАЧЕНИЕ бюджета.
    assert_eq!(
        max_distance,
        Some(expected_budget),
        "front must reach exactly the real budget's own distance, not merely stay under it -- \
             a too-small budget (e.g. hex_budget(...)/2) would still pass every <= check above"
    );
}

/// [`GameScene::cursor_route_cost`] совпадает с [`crate::logic::movepoints::route_cost`], посчитанным вручную по тому же снимку движения якоря и числу шагов того же кэша [`PassField`].
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn cursor_route_cost_matches_the_movepoints_formula_for_a_reachable_hex() {
    let mut scene = real_h_house();
    // Превью нужно лишь назвать достижимый гекс для оценки; сама цена (`cursor_route_cost`) от опции не зависит.
    scene.set_path_preview(true);
    let grid = scene.world.grid.clone().expect("h_house ships a grid");
    let default_layers = scene.grid_overlay_layers();
    assert!(
        default_layers.path.len() >= 2,
        "h_house's squad anchor must reach at least one hex away"
    );
    let target_center = default_layers.path[1];
    let target_hex = grid
        .world_to_hex(target_center[0], target_center[1])
        .expect("a path centre must resolve back to a real hex");

    scene.debug_set_cursor_hex(Some(target_hex));
    let _ = scene.grid_overlay_layers();

    let movement = scene
        .overlay_anchor_movement()
        .cloned()
        .expect("h_house's squad anchor must resolve a movement snapshot");
    let anchored = scene
        .overlay
        .anchored
        .as_ref()
        .expect("anchor set after grid_overlay_layers");
    let hexes = anchored
        .field
        .distance(target_hex)
        .expect("the cursor's own hex must be reachable");
    let expected = movepoints::route_cost(
        hexes,
        movement.mp_per_hex,
        movement.turn_start_mp,
        true,
        movement.overloaded,
    );

    assert_eq!(scene.cursor_route_cost(), Some(expected));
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
