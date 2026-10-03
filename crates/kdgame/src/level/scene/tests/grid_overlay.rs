//! Тесты сцены: оверлей сетки.

use super::*;

/// Review fix #4: selecting a body moves the overlay's `path` anchor to ITS hex (task
/// brief requirement 5, "оверлей от выделенного"), not the squad anchor's -- checked against
/// `path`'s own first element, since [`PassField::path_to`]'s "movement order" (that method's
/// own doc) starts AT the anchor.
#[test]
fn selecting_a_body_moves_the_overlay_anchor_to_its_own_hex() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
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

    // `grid_overlay_layers` builds `Self::anchored_overlay` keyed by exactly the anchor hex
    // (`AnchoredOverlay::anchor`'s own doc) -- the direct way to check "the overlay is now
    // anchored on this body", unlike `path`'s own first element: `PassField::path_to`'s doc
    // ("reached start's own hex -- matching the original, it is never pushed") means `path`
    // never actually CONTAINS the anchor's own hex at all, only the steps AWAY from it, so
    // checking `path.first()` against the anchor's own centre is checking the wrong thing
    // entirely (an earlier revision of this test did exactly that, and failed on real data:
    // `path[0]` is the anchor's NEAREST neighbour along the route, one hex off).
    let _ = scene.grid_overlay_layers();
    assert_eq!(
        scene.anchored_overlay.as_ref().map(|cached| cached.anchor),
        Some(other_hex),
        "the overlay must now be anchored on the newly selected body's own hex, not the squad \
             anchor's"
    );
    assert_eq!(
        scene
            .anchored_overlay
            .as_ref()
            .map(|cached| cached.field.start()),
        Some(other_hex),
        "the cached PassField itself must also have been recomputed from the new anchor"
    );
}

/// п.4 аудита 28.09 ≙ `sub_585D60` [ПСК 0x585D60]: фронт-слой (зелёная зона
/// досягаемости) оригинал рисует ТОЛЬКО В БОЮ — четвёртая отрисовка стоит за
/// `v3 = sub_5C3800(); if (v3 == 0 && *(this+2028) != 0)`, а `sub_5C3800() != 0`
/// означает «вне боя». Красная на прежнем коде (гейта не было): вне боя фронт
/// оставался непустым — «порт рисует зелёную зону всегда» (обратное расхождение
/// аудита п.4).
///
/// Оба прохода делаются по ОДНОМУ якорю (кэш [`Self::anchored_overlay`] не
/// инвалидируется пином боевого режима — гейт стоит на выдаче содержимого, не на
/// заливке), поэтому пара отличается ровно одним слагаемым: боевым флагом.
#[test]
fn the_front_layer_is_withheld_out_of_combat_and_drawn_in_combat() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let anchor_hex = scene
        .squad_anchor_hex()
        .expect("h_house names exactly one player-team body");
    let _ = anchor_hex;

    // В БОЮ (`sub_5C3800() == 0`): фронт непуст — у якоря есть зона досягаемости,
    // и слой включён (game.mark_wave_front = 1 по умолчанию).
    scene.debug_pin_combat_mode(Some(true));
    let in_combat = scene.grid_overlay_layers();
    assert!(
        !in_combat.front.is_empty(),
        "в бою зелёная зона обязана рисоваться (слой включён, якорь есть)"
    );

    // ВНЕ боя (`sub_5C3800() != 0`): тот же якорь и то же поле, но фронт погашен.
    scene.debug_pin_combat_mode(Some(false));
    let out_of_combat = scene.grid_overlay_layers();
    assert!(
        out_of_combat.front.is_empty(),
        "вне боя фронт-слой рисовать нельзя: sub_585D60 гасит его при sub_5C3800() != 0 \
             ({} гексов)",
        out_of_combat.front.len()
    );

    // Гейт бьёт ТОЛЬКО по фронту: зоны выхода (joint) оригинал включает на входе в
    // уровень и не гасит никогда (recon-tactical-markers), путь — отдельный слой.
    assert!(!in_combat.joint.is_empty(), "sanity: зоны выхода есть");
    assert_eq!(
        out_of_combat.joint, in_combat.joint,
        "joint не зависит от боевого режима"
    );

    // И обратно: тот же якорь в бою снова даёт фронт (гейт не разрушил кэш поля).
    scene.debug_pin_combat_mode(Some(true));
    let again = scene.grid_overlay_layers();
    assert_eq!(again.front, in_combat.front, "гейт обратим, кэш поля цел");
}

/// Свип, которым пересняты [`H_HOUSE_HEX_POINTS`]. Не проверка — инструмент: гоняется руками
/// (`--ignored`), когда камера захода или расстановка сдвинулись и четвёрка перестала попадать.
///
/// ⛔ **Отбор идёт по РАЗНООБРАЗИЮ, а не по длине маршрута** (задача `U3`, 2026-08-22).
/// Раньше свип сортировал годные точки по убыванию длины маршрута и печатал верхние два
/// десятка — а самые длинные маршруты кучкуются у дальнего края карты. Снятая так четвёрка
/// легла одним отрезком в правом верхнем углу, гексы `2863/2555/2247` оказались одним столбцом
/// сетки с шагом ровно `308`, и четыре проверки трассировки курсора щупали две области кадра
/// вместо четырёх. Теперь кадр делится на четверти и от каждой берётся своя точка — та, что
/// дальше всех от центра своей четверти занята, поэтому берётся ближайшая к её середине с
/// маршрутом подлиннее.
#[test]
#[ignore]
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
            // Годной точка считается ТОЛЬКО когда превью довело маршрут ровно до гекса под
            // курсором: иначе слой показывает запасную «самую дальнюю клетку», а сам гекс
            // недосягаем, и клик по нему никуда не отправит.
            let reaches = layers
                .path
                .last()
                .is_some_and(|tail| *tail == scene.grid.as_ref().expect("grid").hexes[hex].center);
            if reaches && layers.path.len() >= 3 {
                hits.push(((x, y), hex, layers.path.len()));
            }
        }
    }
    // Четвёрка отбирается «самой дальней точкой»: сперва берётся та, что ближе всех к центру
    // кадра, затем трижды добавляется точка, наиболее удалённая от УЖЕ выбранных. Так четыре
    // проверки трассировки щупают четыре разных места кадра, а не один отрезок.
    //
    // ⛔ Делить кадр на четверти и брать по одной из каждой НЕЛЬЗЯ: на `h_house` в правой
    // нижней четверти ходибельных точек нет вовсе (0 из 121 при замере 2026-08-22), и такой
    // отбор молча отдавал бы три точки вместо четырёх.
    let mut pool: Vec<((i32, i32), usize, usize)> = Vec::new();
    for &(point, hex, route) in &hits {
        // Гексы у четвёрки обязаны быть РАЗНЫМИ, иначе две проверки щупают одно и то же.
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

/// ⛔ **The defect the 2026-08-15 recon closed: the port drew a route under the cursor and the
/// engine never does.** Moving the mouse across the level must light NOTHING in layer 0
/// (`docs/audit/recon-path-preview.md` §1: the layer is filled from `0x5C01F8`/`0x5C032D` and
/// switched on from `0x5C0208`/`0x5C033D`, all four inside `PathShowDrv`, and that class is
/// constructed only by `sub_5AD870` under `test bl,0x10` — a factory that always ends in
/// `MoveActivity::ctor`).
///
/// The second half is what makes this test discriminating rather than vacuous: with the port's
/// own `-path-preview` option on, the SAME mouse moves do fill the layer, and it ends on the
/// hex under the cursor. So the empty answer above is the option being off, not the picking
/// being broken.
#[test]
fn moving_the_mouse_over_the_level_lights_no_route_and_the_option_brings_it_back() {
    let Some(mut scene) = h_house_with_a_mouse() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    assert!(
        !scene.path_preview,
        "off is the default, and the default is what matches the original"
    );

    for ((x, y), expected_hex) in H_HOUSE_HEX_POINTS {
        move_mouse(&mut scene, &mut ctx, x, y);
        assert_eq!(
            scene.cursor_target_hex(),
            Some(expected_hex),
            "({x},{y}) must still trace onto hex {expected_hex} -- if the camera or the trace \
                 moved, this test stopped hovering anything and proves nothing"
        );
        assert!(
            scene.grid_overlay_layers().path.is_empty(),
            "hovering hex {expected_hex} must light no route: the engine has no hover preview \
                 at all"
        );
    }

    scene.set_path_preview(true);
    let grid = scene.grid.clone().expect("h_house ships a grid");
    for ((x, y), expected_hex) in H_HOUSE_HEX_POINTS {
        move_mouse(&mut scene, &mut ctx, x, y);
        let path = scene.grid_overlay_layers().path;
        let last = path
            .last()
            .copied()
            .unwrap_or_else(|| panic!("-path-preview must fill layer 0 over hex {expected_hex}"));
        assert_eq!(
            grid.world_to_hex(last[0], last[1]),
            Some(expected_hex),
            "-path-preview must end the route on the hovered hex"
        );
    }
}

/// ⛔ **The live-run defect this round closes: «серый путь остаётся после снятия выделения».**
///
/// Дропнуть выделение — это `Esc` ([`GameScene::deselect`] в каскаде `on_event`), поэтому и
/// снимается оно здесь клавишей, а не полем. В оригинале `path_grid` к выделению не привязан
/// вовсе ([ДИЗ] `docs/audit/recon-path-preview.md` §3: по выделению гасятся ДРУГИЕ два слоя,
/// `front` через `sub_52C620` и `land` через `sub_52C600`), поэтому «остаться» тут нечему —
/// слой и до снятия был пуст.
///
/// Вторая половина снова показывает, что тест не пустой: с включённой опцией порта тот же
/// `Esc` действительно оставляет маршрут на экране (якорь падает на отряд, а не исчезает) —
/// ровно то, что видел владелец.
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
    assert!(scene.selected.is_some(), "the level enters with a body up");

    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(scene.selected.is_none(), "`Esc` drops the selection");
    // ...and the mouse keeps moving afterwards, which is exactly when the stale route used to
    // be seen: the player deselects and then looks around.
    move_mouse(&mut scene, &mut ctx, x + 3, y + 3);
    assert!(
        scene.grid_overlay_layers().path.is_empty(),
        "nothing is walking, so layer 0 must be dark"
    );

    // The same gesture with the port's own preview on: the route survives the deselection,
    // because the overlay anchor falls back to the squad. That is the behaviour the option
    // opts INTO, and the reason it is off by default.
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

/// `PathShowDrv::ctor` (`0x5C0190`) reached the way the game reaches it: a left click on a
/// hex, with the mouse moving between the press and the release.
///
/// ⚠️ The jitter is not decoration. A click test with no movement between the two button edges
/// is a gesture no hand can make, and this project has already shipped 1876 green tests over a
/// build in which not one button worked, for exactly that reason.
#[test]
fn a_move_order_clicked_with_the_mouse_lights_the_grey_route() {
    let Some(mut scene) = h_house_with_a_mouse() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    // Out of combat the whole route is walked, so the layer's length is the route's own length
    // and nothing is truncated by a move budget (`MovingBody::affordable_hexes`).
    scene.debug_pin_combat_mode(Some(false));
    let ((x, y), target_hex) = H_HOUSE_HEX_POINTS[0];

    move_mouse(&mut scene, &mut ctx, x, y);
    assert_eq!(scene.cursor_target_hex(), Some(target_hex));
    assert!(
        scene.grid_overlay_layers().path.is_empty(),
        "before the order there is no route"
    );

    scene.on_event(mouse_event(true), &mut ctx);
    move_mouse(&mut scene, &mut ctx, x + 1, y + 1);
    scene.on_event(mouse_event(false), &mut ctx);

    assert!(
        scene.is_moving(),
        "a left click on a reachable hex is `CursorManager::Move` -- the order must have built \
             a mover"
    );
    let path = scene.grid_overlay_layers().path;
    assert_eq!(
        path.len(),
        scene.moving_route_hexes().len(),
        "layer 0 is the walk's own remaining route, hex for hex"
    );
    assert!(
        !path.is_empty(),
        "the order lights the route (sub_5478C0(0, path) @ 0x5C01F8)"
    );
    let grid = scene.grid.clone().expect("h_house ships a grid");
    let last = path.last().copied().expect("checked non-empty");
    assert_eq!(
        grid.world_to_hex(last[0], last[1]),
        Some(target_hex),
        "and it ends on the hex that was clicked"
    );
}

/// Review fix #4: [`GameScene::debug_set_cursor_hex`] must route `path` to that EXACT
/// hex, and clearing it back to `None` must fall back to the pre-M5.4 farthest-reachable-hex
/// preview again -- not leave `path` pointing at whatever the cursor last named.
///
/// ⚠️ This is a test OF THE PORT'S OWN HOVER PREVIEW, which is now the
/// `-path-preview` option and is off by default ([`GameScene::path_preview`]) -- hence the
/// explicit switch. Nothing about it describes the original.
#[test]
fn debug_set_cursor_hex_routes_the_path_and_none_restores_the_farthest_fallback() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    scene.set_path_preview(true);
    let grid = scene.grid.clone().expect("h_house ships a grid");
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

/// a: `front_grid`'s hex budget must come from the anchor body's real
/// [`crate::logic::movepoints::hex_budget`], not the fixed
/// [`GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES`] placeholder every earlier milestone used
/// unconditionally.
#[test]
fn front_grid_budget_uses_the_anchor_bodys_real_movement_not_the_fixed_placeholder() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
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
    let grid = scene.grid.clone().expect("h_house ships a grid");
    let anchored = scene
        .anchored_overlay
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
    // The UPPER-BOUND check above (`distance <= expected_budget`) alone cannot catch a budget
    // that is too SMALL -- a review found exactly that hole: mutating the budget computation to
    // `hex_budget(...) / 2` still passed every assertion above, because `front` simply shrank
    // to a smaller, still entirely-within-bounds set. h_house is open enough around the squad
    // anchor that the wave genuinely reaches the full `expected_budget` distance, so the
    // MAXIMUM distance among `front` hexes must equal it exactly, not merely be bounded by it --
    // this is the assertion that actually pins the budget's own VALUE, not just its ceiling.
    assert_eq!(
        max_distance,
        Some(expected_budget),
        "front must reach exactly the real budget's own distance, not merely stay under it -- \
             a too-small budget (e.g. hex_budget(...)/2) would still pass every <= check above"
    );
}

/// a: [`GameScene::cursor_route_cost`] must agree with
/// [`crate::logic::movepoints::route_cost`] computed by hand from the same anchor movement
/// snapshot and the same cached [`PassField`]'s own hop count.
#[test]
fn cursor_route_cost_matches_the_movepoints_formula_for_a_reachable_hex() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // The preview is only used here to NAME a reachable hex to price; the price itself
    // (`cursor_route_cost`) does not depend on the option at all.
    scene.set_path_preview(true);
    let grid = scene.grid.clone().expect("h_house ships a grid");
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
        .anchored_overlay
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

/// a: with no cursor target at all, there is no route to price.
#[test]
fn cursor_route_cost_is_none_with_no_cursor_target() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let _ = scene.grid_overlay_layers();
    scene.debug_set_cursor_hex(None);
    assert_eq!(scene.cursor_route_cost(), None);
}

/// (живой прогон 09.09 вечер-4: «должен быть круг активных точек, куда он может
/// высадиться»): фронт подсветки выделенного СИДЯЩЕГО — круг клеток высадки вокруг носителя
/// (`carrier::drop_cells`), а не волна ходьбы от устаревшей точки посадки.
#[test]
fn a_seated_body_wave_front_is_the_carriers_landing_ring() {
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
        !layers.front.is_empty(),
        "круг высадки обязан подсвечиваться"
    );
    let grid = scene.debug_grid().expect("china_town ships a grid").clone();
    let (jx, jy) = grid
        .coords(scene.body(jeep).hex)
        .expect("hex джипа валиден");
    let rings = scene.body(jeep).footprint_rings;
    for point in &layers.front {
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
