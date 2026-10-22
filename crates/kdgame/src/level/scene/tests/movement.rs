//! Тесты сцены: движение, клики по карте, посадка.

use super::*;

/// Приказ идти ВЫДЕЛЕННОЙ машиной без водителя говорит `gf_no_driver`, а сидящему в ней бойцу шлёт код `0x33`. Ввод настоящий: [`GameScene::handle_tactical_click`] при менеджере [`CursorManager::Move`] — слот 1 которого (`sub_569110`) и наполняет `EntityMoveManager` (`sub_56BB00`); адреса — [`GameScene::warn_if_the_move_order_has_no_driver`]. Краснеет на реализации, где сообщение показывают ТОЛЬКО когда никого не нашли (у оригинала ветка «нашёл» падает на общий хвост), и на прежней проводке ветки в [`CursorManager::Use`] (менеджера `Use` над техникой отбор порта не выдаёт, приказ идти бы сюда не дошёл).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_move_order_by_a_driverless_vehicle_names_gf_no_driver_and_tells_its_passenger() {
    let mut scene = real_h_house();
    // Машину делаем «техникой» и своей: приказ идти отдают ВЫДЕЛЕННОЙ сущности, выделяется только своё. `patrol_drone` — робот, колонку `type` подменяем фикстурой нарочно.
    let vehicle = a_vehicle_of(&scene).expect("на h_house стоят patrol_drone");
    scene.body_mut(vehicle).is_tech = true;
    scene.body_mut(vehicle).is_robot = false;
    scene
        .world
        .entities
        .set_team(vehicle, registry::TEAM_PLAYER_SQUAD);
    let ours = scene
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
    scene.seat_passenger(ours, Some(vehicle));

    scene.debug_pin_combat_mode(Some(false));
    scene.world.selected = Some(vehicle);
    scene.cursor.manager = CursorManager::Move;
    scene.cursor.pick_dirty = false;
    let _ = scene.debug_drain_bus_log();

    scene.handle_tactical_click();

    let sent: Vec<(Option<usize>, u16)> = scene
        .debug_drain_bus_log()
        .into_iter()
        .filter(|entry| entry.bus == BusKind::Entity)
        .map(|entry| (entry.sender, entry.code))
        .collect();
    assert!(
        sent.contains(&(Some(ours), EntityEvent::ENTRY_FAILED.raw())),
        "сидящий не получил код 0x33 по своей шине: {sent:?}"
    );
    // `%s` — имя МАШИНЫ (`sub_52B5B0(sub_5B23E0(машина))`), шаблон не печатается сырым.
    let placement = scene.body(vehicle);
    let name = if placement.display_name.trim().is_empty() {
        placement.sys_name.clone()
    } else {
        placement.display_name.clone()
    };
    let want =
        crate::data::str_res::format1(scene.level.strings.get(carrier::NO_DRIVER_KEY), &name);
    assert!(!want.contains("%s"), "шаблон не подставлен: {want}");
    assert!(
        scene.messages.lines.contains(&want),
        "сообщение gf_no_driver не показано, хотя пассажира нашли: {:?}",
        scene.messages.lines
    );
    // Приказ снят: менеджер обнуляет сущность, хода нет, кода 0x28 «принял приказ» нет.
    assert!(
        scene.movement.active.is_empty(),
        "машина без водителя поехала"
    );
    assert!(
        !sent.contains(&(Some(vehicle), 40)),
        "код 0x28 ушёл при снятом приказе: {sent:?}"
    );
}

/// «Фигурка хакера осталась на месте, а кружки переместились и очки действий списались». Весь путь одним тестом: дойти до стыка, `Enter`, «да» (тот самый вход, что остался у перехода после удаления `Shift`+цифры), прибыть на `china_town`, пойти — и сверить то, что уходит в РЕНДЕР, а не логику. Причина: на `china_town` расстановка положила `71` тело, рисуемых `68` — три торговца (`toru`, `samlee`, `doshi`) не рисуются; пришедший боец лежит в `placements[70]` и `characters[67]`, а пуш уходил по индексу `70`, которого среди рисуемых нет. На `h_house` (`31` = `31`) перекоса нет — баг и появился «вместе с переходом». Числа — в нумерации списка расстановки; сегодня тот же боец — номер сущности `71`. Индекс пуша сверяется точно, обе стороны границы: он обязан отличаться от индекса тела и попадать в список рисуемых тел.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn walking_after_a_level_transition_moves_the_body_on_screen_too() {
    let mut scene = real_h_house();
    quiet_after_load();
    if walk_the_party_onto_a_crossing(&mut scene).is_none() {
        panic!("h_house offered no reachable crossing hex");
    }
    let mut ctx = crate::testkit::ctx();
    scene.input.frame_size = (800, 600);

    // 1. Настоящий путь до перехода: `Enter` → вопрос → «да».
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    assert_eq!(
        scene.questions.exit.as_ref().map(|pending| pending.slot),
        Some(1),
        "the party stands on h_house's crossing point 1"
    );
    let command = click_interface(&mut scene, &mut ctx, YES_BUTTON.0, YES_BUTTON.1);
    assert!(
        matches!(command, SceneCmd::Switch(SceneNode::Gpu(_))),
        "«да» must switch the scene to the destination"
    );

    // 2. Та же функция, которую «да» только что выполнил (`arrive_through_exit`), но с прибывшей сценой в руках: `SceneCmd::Switch` снаружи непрозрачен. Состояние `scene` после шага 1 не изменилось — отряд на том же стыке.
    let mut arrived = scene
        .arrive_through_exit(1, None)
        .expect("h_house's exit 1 leads to china_town, which ships a map");
    assert_eq!(arrived.level.name, "china_town");

    // 3. Перекос, названный числами.
    let player = arrived
        .bodies()
        .find(|(_, placement)| {
            placement.team == squad::PLAYER_TEAM && placement.section == Section::People
        })
        .map(|(number, _)| number)
        .expect("the carried squad member must be among china_town's placements");
    let drawn = arrived
        .drawn_body(player)
        .expect("the carried squad member IS drawn");
    let characters = arrived.prepared().characters.len();
    eprintln!(
        "china_town: placements={} characters={characters} player=#{player} drawn=#{drawn}",
        arrived.bodies().count(),
    );
    assert!(
        drawn < characters,
        "the drawn index {drawn} must address a body that exists ({characters} drawn)"
    );
    // Проверяется СВОЙСТВО, а не «нумерации обязаны разойтись»: торговцы теперь рисуются, и на этой карте нумерации совпали, но перевод обязателен — они расходятся на любом ПРОПУСКЕ (нерасшифрованный скин, `undraw_bodies`). Ловится тем, что перевод идёт через `drawn_body`: номер рисуемого тела указывает на модель именно этого бойца.
    assert_eq!(
        arrived.prepared().characters[drawn].position,
        arrived.body(player).position,
        "the drawn index must address the SQUAD MEMBER's own model, not a neighbour's"
    );
    // Торговец рисуется: {ДАН} `traders.txt` несёт ему `skin` и `animations` («Сам-Ли не оказалось в доме»).
    let traders: Vec<&str> = arrived
        .bodies()
        .filter(|(_, placement)| placement.section == Section::Traders)
        .map(|(_, placement)| placement.sys_name.as_str())
        .collect();
    assert!(
        traders.contains(&"samlee"),
        "china_town сажает Сам-Ли -- иначе тест меряет не то: {traders:?}"
    );
    for (index, placement) in arrived.bodies() {
        if placement.section == Section::Traders {
            let trader_drawn = arrived
                .drawn_body(index)
                .unwrap_or_else(|| panic!("торговец {:?} обязан рисоваться", placement.sys_name));
            assert_eq!(
                arrived.prepared().characters[trader_drawn].position,
                placement.position,
                "и рисоваться там, где стоит: {:?}",
                placement.sys_name
            );
        }
    }

    // 4. Ходьба и сверка того, что уходит в рендер.
    let start = arrived.body(player).position;
    let sealed = arrived
        .world
        .sealed_grid
        .clone()
        .expect("china_town.grid must have sealed");
    let hex_count = arrived
        .world
        .grid
        .as_ref()
        .expect("china_town.grid must have loaded")
        .hexes
        .len();
    let from_hex = arrived.body(player).hex;
    let field = PassField::compute(&sealed, from_hex, |_| None);
    let target = (0..hex_count)
        .filter(|&hex| hex != from_hex)
        .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
        .min()
        .expect("the landing hex must have a walkable neighbour")
        .1;
    arrived.debug_pin_combat_mode(Some(false));
    assert!(arrived.debug_select(player), "the squad body is selectable");
    arrived.debug_set_cursor_hex(Some(target));
    arrived.debug_start_move();
    assert!(arrived.is_moving(), "the walk must have started");
    // Шаг начинается с ПОВОРОТА на месте (`movement::action_for`), поэтому «прошло 160 мс» не значит «тело сдвинулось»: крутим кадры, пока позиция не изменится, и не дольше самой ходьбы.
    for _ in 0..600 {
        if !arrived.is_moving() {
            break;
        }
        if arrived
            .active_movement_transform()
            .is_some_and(|(_, position, _)| position != start)
        {
            break;
        }
        arrived.debug_advance_movement(Duration::from_millis(16));
    }

    let (logic_index, logic_position, logic_facing) = arrived
        .active_movement_transform()
        .expect("somebody is walking");
    assert_eq!(
        logic_index, player,
        "the walker IS the carried squad member"
    );
    assert_ne!(
        logic_position, start,
        "the body must actually have left its landing spot"
    );
    let pushes = arrived.take_character_pushes();
    assert_eq!(
        pushes.transforms,
        vec![(drawn, logic_position, logic_facing)],
        "the frame must move the DRAWN body #{drawn}; pushing #{player} (the entity number) \
             is what left the figure standing while the hexes and the move points moved"
    );
    assert!(
        pushes.actions.iter().all(|&(index, _, _)| index == drawn),
        "the walk clip goes to the same drawn body: {:?}",
        pushes.actions
    );
}

/// Сидящего в машине КУРСОР НЕ ЛОВИТ, а тот же пеший на том же месте — ловит. Курсор оригинала — `sub_55D980` → `sub_4993C0(…, 103)`, конструктор трассировщика идёт в `sub_5208F0`, третья маска обхода `0x10000` (`{ДИЗ 0x520CD2}`); пассажир несёт бит `0x20000`, взаимоисключающий с `0x10000`, и обходу не выдаётся. Краснеет на маске `0x3B0000` — то есть на том, что порт делал, кормя все трассировки одной широкой дверью `GameScene::bodies`. Место тела посадка не трогает (проверено тут же), поэтому «луч перестал его находить» не объясняется отъездом тела.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_seated_body_drops_out_of_the_cursor_ray_although_it_has_not_moved() {
    let Some((mut scene, bus)) = r6_h_house_with_a_bus() else {
        return;
    };
    let candidates = r6_enemy_people(&scene);
    assert!(
        !candidates.is_empty(),
        "на h_house при фазе 0 стоят враги-люди"
    );
    // Тест мерит МАСКУ курсора, не зрение: враги вне зоны видимости отряда, и туман снял бы их с луча до маски. Помечаем «уже видели» тем же швом; посадка и маски тумана не касаются.
    for &number in &candidates {
        scene.debug_mark_ever_seen(number);
    }
    let passenger = candidates
        .iter()
        .copied()
        .find(|&number| r6_aim_cursor_at(&mut scene, number))
        .expect("хотя бы одного врага луч курсора обязан находить");
    let position_before = scene.body(passenger).position;

    assert!(
        scene.debug_board_carrier(bus, passenger),
        "слот 3 отказал: сторона автобуса и сторона врага обязаны совпасть (обе `enemy`)"
    );
    assert_eq!(
        scene.body(passenger).position,
        position_before,
        "посадка сдвинула тело -- дальше проверка мерила бы не маску, а переезд"
    );
    assert!(
        !scene.bodies_on_map().any(|(number, _)| number == passenger),
        "узкая дверь всё ещё выдаёт пассажира: маска обхода шире `0x10000`"
    );

    // Мышь дёрнулась на том же месте: настоящее событие, тот же луч.
    let after = r6_move_mouse_and_pick(&mut scene, (400.0, 300.0));
    assert_ne!(
        after,
        Some(passenger),
        "курсор навёлся на пассажира сквозь корпус машины: третья маска шире `0x10000`"
    );
}

/// Предмет в руке — третья разовая вещь пересборки. Пуш предмета — ДИФФ против [`PopulationPlacement::drawn_prop_kind`] («рендеру уже сказали»), а пересборка строит инстанс заново из слепка загрузки, и рендер забывает; диффу после этого сказать нечего НИКОГДА, поэтому назвать тело обязан список пересборки ([`GameScene::all_body_held_kinds`]) — иначе в руке навсегда предмет времён загрузки. Настоящий путь до пересборки сторожит `tests/level_rebuild_transforms.rs` (настоящий `GpuScene::render`); здесь правило отбора.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_rebuild_re_establishes_the_prop_the_hand_is_really_holding() {
    let mut scene = real_level("prison");
    assert!(
        scene.all_body_held_kinds().is_empty(),
        "на только что загруженной карте слепок и живой предмет совпадают у всех"
    );
    // То же тело, что у `the_prop_in_the_hand_follows_the_active_item`: пистолет в руках и другой предмет в рюкзаке.
    let (body, other_slot, other_kind) = scene
        .body_numbers()
        .find_map(|index| {
            let slots = prop_slots(&scene, index);
            let hands = slots.iter().find(|(slot, _)| *slot == 3).map(|(_, k)| *k)?;
            let (slot, kind) = slots.iter().find(|(slot, k)| *slot != 3 && *k != hands)?;
            Some((index, *slot, *kind))
        })
        .expect("prison arms somebody with a gun in hand and another prop in the pack");
    let drawn = scene.drawn_body(body).expect("это тело рисуется");

    scene.body_mut(body).fast_access = true;
    scene.body_mut(body).fast_access_slot = Some(other_slot);
    assert_eq!(
        scene.take_held_kind_changes(),
        vec![(body, Some(other_kind))],
        "обычный кадр сообщает рендеру смену предмета"
    );
    assert!(
        scene.take_held_kind_changes().is_empty(),
        "и больше не повторяет: это диффу и положено"
    );

    assert_eq!(
        scene.all_body_held_kinds(),
        vec![(drawn, Some(other_kind))],
        "а пересборка обязана назвать это тело сама -- диффу сказать уже нечего"
    );
}

/// Сам бит: `test bl,0x10` @ `0x5AD99C`. ИИ-ходьба несёт [`activity::MASK_MOVE`] (`0x3A7`) без `0x10` — `PathShowDrv` не строится и ничего не горит; собственная [`activity::MASK_MOVE_PLAYER`] (`0x8FBB`) строит. Обе ходьбы идут через ОДИН мувер, по одному маршруту, от одного тела: слово флагов — единственное отличие, в чём и утверждение.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn only_the_players_own_order_carries_the_path_show_decorator() {
    let mut scene = real_h_house();
    scene.debug_pin_combat_mode(Some(false));
    let body = scene.world.selected.expect("h_house enters with a body up");
    let start_hex = scene.body(body).hex;
    let sealed = scene
        .world
        .sealed_grid
        .clone()
        .expect("h_house ships a walkable grid");
    let field = PassField::compute(&sealed, start_hex, |_| None);
    let (_, target) = (0..sealed.hexes.len())
        .filter(|&hex| hex != start_hex)
        .filter_map(|hex| field.distance(hex).map(|hops| (hops, hex)))
        .max_by_key(|&(hops, hex)| (hops, hex))
        .expect("some hex is reachable");
    let route = field
        .path_to(&sealed, target)
        .expect("the farthest reachable hex has a route");

    assert!(scene.start_move_along(body, &route, activity::MASK_MOVE));
    assert!(scene.is_moving());
    assert!(
        scene.grid_overlay_layers().path.is_empty(),
        "0x3A7 has no 0x10: an AI walk lights no grey route"
    );

    assert!(scene.start_move_along(body, &route, activity::MASK_MOVE_PLAYER));
    assert_eq!(
        scene.grid_overlay_layers().path.len(),
        route.len(),
        "0x8FBB does carry 0x10, and the same walk now lights its whole route"
    );
}

/// Обычный заказ (слово игрока, `0x8FBB`) телу B во время СКРИПТОВОЙ ходьбы тела A НЕ убивает чужую ходьбу: слоты ПЕР-ТЕЛЬНЫЕ, как муверы оригинала на сущностях ({ДИЗ sub_449ED0}: мувер хранится в `RealEntity+44` КАЖДОГО тела); один слот сцены затирал бы ходьбу A заказом B.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_player_order_during_another_bodys_script_walk_kills_nothing() {
    let mut scene = real_h_house();
    let walkers: Vec<usize> = scene
        .bodies()
        .filter(|(_, placement)| {
            placement.section == Section::People
                && placement.movement.is_some()
                && placement.walk_speed.is_some()
        })
        .map(|(index, _)| index)
        .collect();
    let Some((a, b)) = walkers.first().copied().zip(walkers.get(1).copied()) else {
        panic!("h_house must place two walkable people");
    };
    let sealed = scene
        .world
        .sealed_grid
        .clone()
        .expect("h_house ships a walkable grid");
    let far = |from: usize| -> Vec<usize> {
        let field = PassField::compute(&sealed, from, |_| None);
        let target = (0..sealed.hexes.len())
            .filter(|&hex| hex != from)
            .filter_map(|hex| field.distance(hex).map(|hops| (hops, hex)))
            .max_by_key(|&(hops, hex)| (hops, hex))
            .expect("some hex is reachable")
            .1;
        field.path_to(&sealed, target).expect("a route exists")
    };
    let route_a = far(scene.body(a).hex);
    let route_b = far(scene.body(b).hex);

    // Скриптовая ходьба тела A (forced, 0x80020) идёт.
    assert!(scene.start_move_along(a, &route_a, activity::MASK_MOVE_SCRIPT));
    // 30 тиков (секунда): заведомо за фазой доворота на первый шаг.
    for _ in 0..30 {
        scene.advance_active_movement(1.0 / 30.0);
    }
    let mid_a = scene
        .active_movement_transforms()
        .iter()
        .find(|(index, _, _)| *index == a)
        .expect("A is walking mid-route")
        .1;

    // Заказ игрока телу B ПОВЕРХ чужой скриптовой ходьбы принимается и живёт РЯДОМ.
    assert!(
        scene.start_move_along(b, &route_b, activity::MASK_MOVE_PLAYER),
        "a default order to a DIFFERENT body must be taken while a script walk runs"
    );
    for _ in 0..6 {
        scene.advance_active_movement(1.0 / 30.0);
    }
    let walkers_now: std::collections::BTreeSet<usize> = scene
        .active_movement_transforms()
        .iter()
        .map(|(index, _, _)| *index)
        .collect();
    assert!(
        walkers_now.contains(&a) && walkers_now.contains(&b),
        "both walks are alive TOGETHER (per-body slots), got {walkers_now:?}"
    );
    // Ходьба A не просто «числится» — она ПРОДОЛЖАЛА двигаться после заказа B.
    let later_a = scene
        .active_movement_transforms()
        .iter()
        .find(|(index, _, _)| *index == a)
        .expect("A is still walking")
        .1;
    assert!(
        (later_a[0] - mid_a[0]).abs() > 1e-3 || (later_a[1] - mid_a[1]).abs() > 1e-3,
        "A's walk must keep advancing through B's order (was {mid_a:?}, now {later_a:?})"
    );
}

/// «В баре внезапно сломалась ходьба»: награда Билла перевесила лимит, отказ первого шага молчал. {ДИЗ sub_572470}: калькулятор цены маршрута оригинала в этом случае печатает `gf_weight_overload` («Слишком большой вес.», цвет 0xFF00) в бегущую строку; порт обязан говорить то же.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_overloaded_refusal_posts_the_weight_overload_line() {
    let mut scene = real_h_house();
    let Some(index) = scene
        .bodies()
        .filter(|(_, placement)| {
            placement.section == Section::People
                && placement.movement.is_some()
                && placement.walk_speed.is_some()
        })
        .map(|(index, _)| index)
        .next()
    else {
        panic!("h_house must place a walkable person");
    };
    let from = scene.body(index).hex;
    let sealed = scene
        .world
        .sealed_grid
        .clone()
        .expect("h_house ships a walkable grid");
    let field = PassField::compute(&sealed, from, |_| None);
    let route = field
        .path_to(&sealed, (from + 1).min(sealed.hexes.len() - 1))
        .or_else(|| {
            (0..sealed.hexes.len())
                .filter(|&hex| hex != from)
                .find_map(|hex| field.path_to(&sealed, hex))
        })
        .expect("a route exists");
    // Тест-шов: `start_move_along` пересчитывает снапшот (`refresh_movement_of`) из живого инвентаря, затирая ручную мутацию; без `unit_inv` пересчёт холостой, и подготовленный перевес доживает до гейта первого шага.
    scene.level.unit_inv = None;
    if let Some(movement) = scene
        .try_body_mut(index)
        .and_then(|placement| placement.movement.as_mut())
    {
        movement.carried_weight = movement.max_weight + 1.0;
        movement.overloaded = true;
    }
    let started = scene.start_move_along(index, &route, activity::MASK_MOVE_PLAYER);
    assert!(!started, "the overloaded gate must refuse the order");
    assert!(
        scene
            .messages
            .lines
            .iter()
            .any(|line| line.contains("Слишком большой вес")),
        "the tape must carry the original's gf_weight_overload line, got {:?}",
        scene.messages.lines
    );
}

/// Лэтч `RealEntity+596` ({ДИЗ sub_449ED0/sub_448EA0}): обычный заказ ТОМУ ЖЕ телу во время его СКРИПТОВОЙ (принуждённой) ходьбы — ОТКАЗ: слот 8 при поднятом лэтче не создаёт мувер вовсе, катсцену кликом не перебить; скриптовая ходьба выживает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_default_order_cannot_displace_a_forced_walk_of_the_same_body() {
    let mut scene = real_h_house();
    let body = scene
        .bodies()
        .find(|(_, placement)| {
            placement.section == Section::People
                && placement.movement.is_some()
                && placement.walk_speed.is_some()
        })
        .map(|(index, _)| index)
        .expect("h_house places a walkable person");
    let sealed = scene
        .world
        .sealed_grid
        .clone()
        .expect("h_house ships a walkable grid");
    let start = scene.body(body).hex;
    let field = PassField::compute(&sealed, start, |_| None);
    let target = (0..sealed.hexes.len())
        .filter(|&hex| hex != start)
        .filter_map(|hex| field.distance(hex).map(|hops| (hops, hex)))
        .max_by_key(|&(hops, hex)| (hops, hex))
        .expect("some hex is reachable")
        .1;
    let route = field.path_to(&sealed, target).expect("a route exists");

    assert!(scene.start_move_along(body, &route, activity::MASK_MOVE_SCRIPT));
    for _ in 0..30 {
        scene.advance_active_movement(1.0 / 30.0);
    }
    let mid = scene
        .active_movement_transforms()
        .iter()
        .find(|(index, _, _)| *index == body)
        .expect("the scripted walk runs")
        .1;

    assert!(
        !scene.start_move_along(body, &route, activity::MASK_MOVE_PLAYER),
        "a DEFAULT order against a FORCED walk of the same body is a no-op (latch +596)"
    );
    assert!(
        scene
            .active_movement_transforms()
            .iter()
            .any(|(index, _, _)| *index == body),
        "the forced walk survived the refused order"
    );
    for _ in 0..6 {
        scene.advance_active_movement(1.0 / 30.0);
    }
    let later = scene
        .active_movement_transforms()
        .iter()
        .find(|(index, _, _)| *index == body)
        .expect("the scripted walk still runs")
        .1;
    assert!(
        (later[0] - mid[0]).abs() > 1e-3 || (later[1] - mid[1]).abs() > 1e-3,
        "the scripted walk keeps advancing after the refused default order"
    );
}

/// ОБЫЧНЫЙ КЛИК по банкомату — тот вход, которым оригинал контейнер и вскрывает: гейт `sub_566F50` по мудрости (строго больше порога); успех — «вскрыто» + окно с money1000 на полке + опыт, отказ — gf_no_wisdom + open_fail и пусто (деньги не высыпаются на пол — осознанное изменение поведения). Менеджер над банкоматом разрешался в `Move`, клик уходил в ходьбу, ни сообщения, ни содержимого.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_plain_click_on_the_atm_opens_it_and_the_gate_reads_wisdom() {
    let mut scene = real_level("china_town");
    scene.debug_set_frame_size(1280, 720);
    let atm_hex = scene
        .object_hex("bmachine")
        .expect("BMachine на china_town");

    // Отказ: мудрость 60 против порога 60 — сравнение СТРОГОЕ (`cmp eax, esi; jle fail`).
    let _hacker = a_player_hacker_at_the_atm(&mut scene, 60);
    scene.debug_set_cursor_hex(Some(atm_hex));
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(
        manager,
        CursorManager::Use,
        "курсор предлагает использование"
    );
    scene.handle_tactical_click();
    let actor_name = scene.shown_body_name(scene.world.selected.expect("выделен"));
    let messages: Vec<String> = scene.debug_messages().to_vec();
    assert!(
        messages
            .iter()
            .any(|line| *line
                == str_res::format1(scene.level.strings.get("gf_no_wisdom"), &actor_name)),
        "отказ гейта называет gf_no_wisdom, есть {messages:?}"
    );
    assert!(
        messages.iter().any(
            |line| *line == str_res::format1(scene.level.strings.get("open_fail"), &actor_name)
        ),
        "и open_fail (`%s: не поддаётся!`)"
    );
    assert!(
        scene.debug_ground_descriptions().is_empty(),
        "отказ не высыпает содержимое"
    );
    assert!(
        !scene.objects.doors.was_used("bmachine"),
        "отказ не отмечает объект использованным"
    );

    // Успех: мудрость 75 строго больше порога 60 — «вскрыто», деньги, опыт.
    let hacker = scene.world.selected.expect("выделен");
    let experience_before = scene
        .debug_body_experience(hacker)
        .expect("у человека есть опыт")
        .exp;
    assert!(scene.debug_set_wisdom(hacker, 75));
    scene.debug_set_cursor_hex(Some(atm_hex));
    let _ = scene.debug_cursor_over_pick(1280, 720);
    scene.handle_tactical_click();
    assert!(
        scene.debug_messages().iter().any(|line| *line
            == str_res::format1(
                scene.level.strings.get("open_success"),
                scene.shown_body_name(hacker).as_str()
            )),
        "успех гейта печатает «вскрыто» (open_success), есть {:?}",
        scene.debug_messages()
    );
    assert_eq!(
        scene.current_screen(),
        Some("InventoryScreen"),
        "⭐ KDR-86: успех открывает окно-хранилище (sub_5729A0 -> sub_550850)"
    );
    assert_eq!(
        scene
            .debug_storebox_items()
            .iter()
            .filter(|description| *description == "money(1000)")
            .count(),
        1,
        "money1000 лежит НА ПОЛКЕ ОКНА после вскрытия"
    );
    assert!(
        scene.debug_ground_descriptions().is_empty(),
        "⭐ KDR-86: пол ничего не получает -- окно заменяет высыпание"
    );
    let experience_after = scene
        .debug_body_experience(hacker)
        .expect("у человека есть опыт")
        .exp;
    assert_eq!(
        experience_after - experience_before,
        100,
        "storage experience(100) начислен актёру"
    );
}

/// ГЕЙТ ПРОВОДКИ ПОВОРОТА: дрон в упор развернулся на игрока и дважды выстрелил, а на экране смотрел в другую сторону. Логика верна (дрон кончил на `300.0°` при пеленге `299.3°`), до отрисовки не доезжало НИЧЕГО: из трёх писателей `facing_degrees` GPU трогал один, и то случайно — он сидел на пути ходьбы; `RotateActivity` и `ShootOrder::Turn` писали поле и всё. Тест проверяет не поле, а ЧТО УЕХАЛО В КАДР.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_body_that_turns_on_the_spot_pushes_its_new_facing_to_the_renderer() {
    let mut scene = real_h_house();
    let body = scene
        .body_numbers()
        .find(|&index| scene.body(index).team == squad::PLAYER_TEAM)
        .expect("на h_house есть боец игрока");
    // Свежий кадр: накопленного нет.
    let _ = scene.take_facing_changes();
    assert!(
        scene.take_facing_changes().is_empty(),
        "неподвижное тело не шлёт ничего"
    );

    scene.set_body_facing(body, 1.0);
    let pushes = scene.take_facing_changes();
    assert_eq!(pushes.len(), 1, "поворот обязан породить ровно один пуш");
    assert_eq!(pushes[0].0, body);
    assert!(
        (pushes[0].2 - 1.0_f32.to_degrees()).abs() < 1e-3,
        "в кадр обязан уехать НОВЫЙ угол, а уехал {}",
        pushes[0].2
    );
    assert_eq!(
        pushes[0].1,
        scene.body(body).position,
        "позиция едет вместе с углом -- пуш несёт оба"
    );
    assert!(
        scene.take_facing_changes().is_empty(),
        "накопитель обязан осушаться, иначе кадр шлёт одно и то же вечно"
    );

    // То же ЧЕРЕЗ БОЕВОЙ ПУТЬ: `RotateActivity` — тот писатель, что раньше до кадра не доезжал.
    let before = scene.body(body).facing_degrees;
    assert!(scene.debug_select(body));
    let target = (before + 90.0).to_radians();
    if scene.queue_rotation(body, target, crate::logic::activity::MASK_ROTATE_AIM) {
        for _ in 0..400 {
            scene.advance_active_rotation(0.05);
        }
        let pushes = scene.take_facing_changes();
        assert!(
            !pushes.is_empty(),
            "⛔ поворот активностью обязан доезжать до кадра"
        );
        assert!(
            (pushes.last().unwrap().2 - scene.body(body).facing_degrees).abs() < 1e-3,
            "в кадр уехал не тот угол, который в логике"
        );
    }
}

/// Заказанное движение доезжает до пересборки С ВЫБРАННЫМ вариантом клипа: вариант лежит на сущности `+0x160` и пишется каждым стартовавшим клипом (`[ДИЗ 0x44A1FA: mov dword ptr [ebx + 0x160], edi]`), перебрасывать жребий «заново» движку нечем. Запись порта (`Body::playing`) варианта не знала, и четвёртый сборщик ([`Self::all_body_actions`]) отдавал живым телам пустоту — каждая пересборка перетряхивала варианты. Ходьба заказывается настоящим кликом ([`Self::start_a_long_watched_walk`]), ввод — событием кадра ([`Self::take_character_pushes`]).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_ordered_action_reaches_the_rebuild_with_its_chosen_clip() {
    let mut scene = real_h_house();
    let Some(index) = start_a_long_watched_walk(&mut scene) else {
        panic!("h_house offered no walkable body/route");
    };
    let drawn = scene.drawn_body(index).expect("ходок рисуется");
    let stance = scene.body(index).stance;
    let cell_len = scene
        .body_pools(index)
        .map(|pools| pools.for_stance(stance).walk.len())
        .unwrap_or(0);
    assert!(cell_len > 0, "предусловие: у ходока непустая Walk-ячейка");

    let _ = scene.take_character_pushes();
    let playing = scene
        .debug_body_playing(index)
        .expect("запись узнала о заказанном движении");

    let rebuild = scene
        .all_body_actions()
        .into_iter()
        .find(|&(instance, _, _, _)| instance == drawn)
        .expect("тело с заказанным движением едет в четвёртый сборщик пересборки");
    assert_eq!(
        rebuild.1,
        playing.action(),
        "сборщик везёт ту же строку, что играет запись"
    );
    // Сборщик везёт ВЫБРАННЫЙ вариант — тот же номер, что запись выбрала жребием при заказе и что ушёл в пуш этого кадра.
    assert_eq!(
        rebuild.3,
        playing.clip(),
        "сборщик везёт ВЫБРАННЫЙ вариант клипа, а не пустоту"
    );
    assert_eq!(
        playing.clip().is_some(),
        cell_len > 0,
        "вариант выбран тогда и только тогда, когда ячейка непуста"
    );

    // Гейт того же заказа: ходок пушит Walk каждый кадр, но заказ того же действия — не-действие (ранний выход `sub_448B40`), запись не трогается, жребий НЕ крутится.
    let before_rng = scene.world.rng;
    for _ in 0..5 {
        let _ = scene.take_character_pushes();
    }
    let same = scene.debug_body_playing(index).expect("запись на месте");
    assert_eq!(
        same, playing,
        "повторные заказы того же движения не перевыбирают вариант и не сдвигают отсчёт"
    );
    assert_eq!(
        scene.world.rng, before_rng,
        "генератор сцены за пять кадров заказов не сдвинулся ни разу"
    );
}

/// САМА СМЕРТЬ осиротила труп, и дом кормит пересборку с этого мгновения: шов, ради которого дом заведён ([`GameScene::orphaned_corpses`]). Три сборщика пересборки ходят обходом общего списка, а смерть снимает запись из него (`{ДИЗ 0x518C28..0x518C63}`), так что трупу неоткуда взяться, кроме дома. Дважды труп не приезжает: живых тел с его номером в списке нет, «два пуша на один номер рисуемого тела» невозможно по устройству, а не по фильтру.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_death_orphans_the_corpse_and_the_home_feeds_the_rebuild() {
    let mut scene = real_h_house();
    let index = scene
        .body_numbers()
        .find(|&number| scene.drawn_body(number).is_some() && scene.body_pools(number).is_some())
        .expect("h_house ставит рисуемое тело с набором клипов");
    let drawn = scene.drawn_body(index).expect("тело рисуется");
    let position = scene.body(index).position;
    let facing = scene.body(index).facing_degrees;
    assert_eq!(scene.orphaned_corpses().count(), 0, "до смерти трупов нет");

    scene.retire_dead_body(index, false, None);

    assert!(scene.try_body(index).is_none(), "записи больше нет");
    assert_eq!(
        scene.orphaned_corpses().count(),
        1,
        "труп осиротел смертью, а не чем-то ещё"
    );
    // Узел показа смерть НЕ снимает (`{ДИЗ 0x518C5B..0x518C63}`: между `push` и `call` пусто), номер рисуемого тела у трупа остаётся, и все три пуша пересборки его находят.
    let laid = scene.debug_corpse_display(index);
    assert_eq!(laid.len(), 1);
    let (laid_drawn, laid_at, laid_facing, has_pools, death_clip, _held_kind) = laid[0];
    assert_eq!(laid_drawn, Some(drawn));
    assert_eq!(laid_at, position);
    assert_eq!(laid_facing, facing);
    assert!(has_pools);
    // Клип смерти выбран и записан в дом при смерти (пересборки обязаны его переиспользовать); жребий сцены не предсказуем, но у рисованного тела с пулами death-ячейка непуста, значит `Some`.
    assert!(
        death_clip.is_some(),
        "у рисованного тела death-ячейка непуста"
    );
    assert!(
        scene
            .all_body_transforms()
            .iter()
            .any(|&(instance, at, angle)| instance == drawn && at == position && angle == facing),
        "пересборка обязана переустановить трансформ трупа — иначе фигура уедет туда, где \
             тело стояло при загрузке"
    );
    assert_eq!(
        scene
            .all_body_transforms()
            .iter()
            .filter(|&&(instance, _, _)| instance == drawn)
            .count(),
        1,
        "ровно один пуш на номер рисуемого тела"
    );
}

/// Дом хранит ВЫБРАННЫЙ клип смерти из СВОЕЙ строки тела, сборщик пересборки везёт его. `{ДИЗ 0x44A000}` `sub_44A000` берёт `rand() % счёт` по клипам ячейки `[стойка][Death][класс оружия В РУКАХ УБИТОГО]` (`sub_547A50`/`0x449850`: колонку даёт то, что убитый держал), выбранный вариант лежит на сущности `+0x160` (`{ДИЗ 0x44A107..0x44A10E}`) — поэтому у оригинала пересборки позу смерти не трогают. У порта вариант выбирается при смерти и едет в доме ([`CorpseDisplay::death_clip`]).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_death_pins_the_death_clip_in_the_home_from_the_bodys_own_row() {
    let mut scene = real_h_house();
    // Тело стоячее (стойка при загрузке SimpleStand), рисуемое, с непустой death-ячейкой: иначе сверять колонку не с чем. Строку берём у ЛОГИКИ ([`Self::body_pools`]) — модульная проверка рендера не собирает.
    let index = scene
        .body_numbers()
        .find(|&number| {
            scene.body(number).stance == movepoints::Stance::SimpleStand
                && scene.drawn_body(number).is_some()
                && scene.body_pools(number).is_some_and(|pools| {
                    !pools.for_stance(scene.body(number).stance).death.is_empty()
                })
        })
        .expect("h_house ставит стоящее рисуемое тело с клипами смерти");
    let drawn = scene.drawn_body(index).expect("отобрано выше");
    let before = scene
        .body_pools(index)
        .map(|pools| pools.for_stance(scene.body(index).stance).clone())
        .expect("отобрано выше");

    scene.retire_dead_body(index, false, None);

    // Дом несёт СВОЮ строку тела (та же стойка и колонка, что тело носило стоя), а не чужой блок или колонку: та же death-ячейка по идентичности Arc.
    let display = scene
        .orphaned_corpses()
        .find(|display| display.drawn == Some(drawn))
        .expect("труп осиротел и лежит в доме");
    let pools = display
        .stance_pools
        .as_ref()
        .expect("строка матрицы у трупа есть");
    assert!(
        Arc::ptr_eq(&pools.death, &before.death) && Arc::ptr_eq(&pools.stay, &before.stay),
        "труп обязан играть СВОЮ death-ячейку (колонка оружия убитого), а не другую колонку \
             или другой блок"
    );
    // Жребий брошен ровно один раз, в границах ячейки, и записан в дом: пересборки переиспользуют ЭТОТ номер, а не перебрасывают.
    let pinned = display.death_clip.expect("клип смерти выбран при смерти");
    assert!(
        pinned < pools.death.len(),
        "выбранный клип {pinned} вне death-ячейки длиной {}",
        pools.death.len()
    );
    let actions = scene.all_body_actions();
    let (_, action, _, fixed) = actions
        .iter()
        .find(|&&(instance, _, _, _)| instance == drawn)
        .expect("труп обязан доехать до четвёртого сборщика пересборки");
    assert_eq!(
        *action,
        Action::Death,
        "труп едет в пересборку со строкой Death"
    );
    assert_eq!(
        *fixed,
        Some(pinned),
        "сборщик пересборки везёт ВЫБРАННЫЙ клип смерти, а не пустоту"
    );
}

/// Тело, ИДУЩЕЕ по горящим клеткам, получает урон flame КАЖДЫЙ ПЯТЫЙ шаг (счётчик `strategy[+88]` ≙ [`PopulationPlacement::fire_steps`]); СТОЯЩЕЕ в огне — ноль (`sub_5BF2B0` ветки стояния не имеет).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn walking_ten_burning_cells_hurts_twice_and_standing_in_fire_hurts_never() {
    let base = game_dir();
    if !base.is_dir() {
        panic!("KDR game dir unavailable ({})", base.display());
    }
    let assets = Rc::new(Assets::new(base));
    let mut scene = GameScene::load(assets, "h_sandbox").expect("h_sandbox must load");
    let Some(walker) = scene
        .bodies()
        .find(|(_, placement)| placement.team == crate::logic::squad::PLAYER_TEAM)
        .map(|(number, _)| number)
    else {
        panic!("h_sandbox расставляет бойца игрока");
    };
    // Маршрут: 10 РАЗЛИЧНЫХ свободных проходимых клеток от текущей (DFS с откатами); сплайновый «вход» в клетку — середина ребра, зигзаг туда-сюда середины схлопывает.
    let grid = scene.debug_grid().expect("h_sandbox ships a grid").clone();
    let route =
        fire_route_of(&mut scene, &grid, 10).expect("от старта есть цепь из 10 свободных клеток");

    // Поджиг БЕЗ броска: каждая клетка маршрута ОБЖЕЧЕНА пробой в DFS (шаг кладётся только на клетку, которая реально загорелась), сумма flame-пары 10.0.
    assert!(
        route
            .iter()
            .all(|&cell| scene.debug_fire_amount_at(cell) == Some(4.0)),
        "весь маршрут горит"
    );

    // Стояние: сколько кадров ни тикай, шагов нет — урона нет.
    let before = scene.body(walker).health.map(|health| health.current);
    for _ in 0..120 {
        scene.advance_active_movement(16.0 / 1000.0);
    }
    assert_eq!(
        scene.debug_fire_steps(walker),
        0,
        "стояние не инкрементирует"
    );
    assert_eq!(scene.body(walker).health.map(|h| h.current), before);
    assert!(
        scene.start_move_along(walker, &route, activity::MASK_MOVE_SCRIPT),
        "скриптовое слово (0x80020): бит 0x20 = разрешение урона, без прерываний и ОД"
    );
    for _ in 0..2000 {
        scene.advance_active_movement(16.0 / 1000.0);
        if scene.movement.active.is_empty() {
            break;
        }
    }
    assert!(scene.movement.active.is_empty(), "маршрут доиграл");

    // 10 горящих шагов ⇒ счётчик 10 ⇒ урон на 5-м и 10-м: два применения `damage::route(4.0, flame)` (резист flame, как у взрыва); 4.0, чтобы боец с двадцатью HP пережил оба и запись не снялась смертью.
    assert_eq!(scene.debug_fire_steps(walker), 10, "каждый горящий шаг");
    let resistances = scene.body(walker).resistances;
    let crate::logic::damage::DamageOutcome::Health(points) =
        damage::route(4.0, crate::logic::items::DamageType::Flame, resistances)
    else {
        panic!("flame доходит до пула здоровья");
    };
    let after = scene.body(walker).health.map(|health| health.current);
    assert_eq!(
        before.unwrap_or(0) - after.unwrap_or(0),
        2 * points,
        "урон на 5-м и 10-м шагах"
    );
}

/// Шаг 4, второй проход `sub_5573C0` (`{ДИЗ 0x55743E..0x5574B0}`): на НАЧАЛЕ ХОДА игрока ЧУЖАЯ техника с capacity != 0 получает полный пул (`movepoints` прототипа, SET, не прибавление). Пул — `VehicleContext+0x40` ≙ [`PopulationPlacement::current_mp`]; пополняется целиком: `60 → 1 → 60`.
/// Посадка СКРЫВАЕТ фигуру бойца с карты (`sub_548450(0)` цепочкой `sub_51FAD0` → `HumanMarker` → `sub_581620`, {ДИЗ 0x581630}), высадка возвращает её на то же место плотного списка (`sub_582180`-финал, {ДИЗ 0x582391}); без этого фигура оставалась рядом с машиной, «сливаясь» с ней.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn boarding_parks_the_figure_off_the_map_and_alighting_restores_it() {
    let mut scene = real_h_house();
    let vehicle = a_vehicle_of(&scene).expect("h_house places patrol_drone");
    scene.body_mut(vehicle).is_tech = true;
    scene.body_mut(vehicle).carrier_capacity = 6;
    scene
        .world
        .entities
        .set_team(vehicle, registry::TEAM_PLAYER_SQUAD);
    let ours = scene
        .world
        .entities
        .walk(
            registry::KIND_PEOPLE,
            u32::from(registry::TEAM_PLAYER_SQUAD),
            registry::ANY_PLACE,
        )
        .map(|(number, _)| number)
        .next()
        .expect("h_house carries the Hacker");
    let figures_before = scene.world.prepared.characters.len();
    let drawn_before = scene.drawn_body(ours);
    assert!(scene.board_carrier(vehicle, ours), "посадка состоялась");
    assert_eq!(
        scene.drawn_body(ours),
        None,
        "фигура посаженного обязана уйти с карты"
    );
    assert_eq!(scene.world.prepared.characters.len(), figures_before - 1);

    // Высадка возвращает фигуру: та же длина списка и тот же слот.
    scene.world.selected = Some(ours);
    scene.cursor.manager = crate::logic::cursor_manager::CursorManager::Landing;
    let grid = scene.world.sealed_grid.clone().expect("grid");
    let free = vec![false; grid.hexes.len()];
    if let Some(hex) = crate::logic::carrier::drop_cells(
        &grid,
        &free,
        scene.body(vehicle).hex,
        scene.body(vehicle).footprint_rings,
    )
    .first()
    .copied()
    {
        scene.cursor.pick = Some(crate::logic::pick::Pick::Hex {
            hex,
            point: [0.0; 3],
            distance: 0.0,
        });
        scene.alight_at_cursor();
    }
    assert_eq!(scene.world.prepared.characters.len(), figures_before);
    assert_eq!(scene.drawn_body(ours), drawn_before);
}

/// «По факту он с трамваем никуда не ехал»: финал ходьбы носителя перевозит и пассажиров ([`GameScene::carry_riders_to`]) — высадка и диагностики после езды меряются от машины, а не от точки посадки.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn riders_arrive_with_their_carrier() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    let beside = a_free_cell_beside(&scene, jeep, 0);
    let moru = a_player_mechanic(&mut scene, beside);
    assert!(scene.debug_board_carrier(jeep, moru));
    let boarding_hex = scene.body(moru).hex;
    assert_ne!(boarding_hex, scene.body(jeep).hex);

    // Путь в две произвольные валидные клетки от габарита джипа: `start_move_along` сам строит ходока по центрам, занятость на этом шве не спрашивается.
    let grid = scene.debug_grid().expect("china_town ships a grid").clone();
    let (jx, jy) = grid
        .coords(scene.body(jeep).hex)
        .expect("hex джипа валиден");
    let step1 = grid
        .index(jx + 3, jy)
        .or_else(|| grid.index(jx, jy + 3))
        .expect("на карте есть клетка в трёх шагах");
    let step2 = grid
        .index(jx + 4, jy)
        .or_else(|| grid.index(jx, jy + 4))
        .expect("на карте есть клетка в четырёх шагах");
    assert!(
        scene.start_move_along(jeep, &[step1, step2], activity::MASK_MOVE),
        "джип обязан поехать (у техники из tech.txt есть и пул, и скорость)"
    );
    for _ in 0..600 {
        scene.advance_active_movement(16.0 / 1000.0);
        if scene.movement.active.is_empty() {
            break;
        }
    }
    assert!(
        scene.movement.active.is_empty(),
        "поездка обязана закончиться за 600 тиков"
    );
    let jeep_hex = scene.body(jeep).hex;
    assert_ne!(jeep_hex, boarding_hex, "носитель не уехал — тест пуст");
    assert_eq!(
        scene.body(moru).hex,
        jeep_hex,
        "пассажир приехал вместе с носителем, а не остался на точке посадки"
    );
}

/// ПЕШИЙ ходок стороны игрока получает ПОЛНУЮ занятость: враждебное тело занимает свою клетку, и маршрут [`Self::start_move_to_cursor`] обязан его ОБХОДИТЬ — пеший поток оригинала (`sub_55A080`/`sub_55AC80`) блокирует занятые клетки ВСЕГДА, правило «давить врагов» корпусное, пешеходу не положено. Живая карта `china_town`, враг — субкоманда «police» (пустая subteam не враждебна никому).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_pedestrian_player_cannot_path_through_a_hostile_body() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let grid = scene.debug_grid().expect("china_town ships a grid").clone();
    let sealed = scene
        .debug_sealed_grid()
        .expect("china_town ships a sealed grid")
        .clone();
    let free = |hex: usize| scene.debug_occupant_of_hex(hex).is_none();
    let free_neighbours = |hex: usize| -> usize {
        let Some((x, y)) = grid.coords(hex) else {
            return 0;
        };
        (0..6)
            .filter_map(|dir| crate::logic::hex::neighbour(x, y, dir))
            .filter(|&(nx, ny)| grid.index(nx, ny).is_some_and(&free))
            .count()
    };
    // Тройка по прямой: W — старт, E — сосед W (туда встанет враг), T — сосед E в ТОМ ЖЕ направлении. У коллинеарной тройки шестигранной сетки ровно ОДНА общая клетка соседства W и T — сама E, поэтому кратчайший маршрут W→T обязан пройти сквозь E (её запрещаем), а любой обход длиннее. Достижимость T проверяем волной по запечатанной сетке С ЗАБЛОКИРОВАННОЙ E — как её увидит ходок после расстановки врага: фикстура гарантирует и обход, и «сквозь было короче».
    let triple = (0..grid.hexes.len()).find_map(|w| {
        if !free(w) || free_neighbours(w) < 4 {
            return None;
        }
        let (wx, wy) = grid.coords(w)?;
        let mut occupancy = scene.occupancy_by_hex();
        (0..6).find_map(|dir| {
            let e =
                crate::logic::hex::neighbour(wx, wy, dir).and_then(|(x, y)| grid.index(x, y))?;
            if !free(e) || free_neighbours(e) < 3 {
                return None;
            }
            // E сейчас займёт враг: блокируем заранее — волна обязана дать ОБХОД.
            occupancy[e] = Some(u32::MAX);
            let field = PassField::compute(&sealed, w, occupant_lookup(&occupancy));
            let (ex, ey) = grid.coords(e)?;
            let t =
                crate::logic::hex::neighbour(ex, ey, dir).and_then(|(x, y)| grid.index(x, y))?;
            (free(t) && t != w && field.distance(t).is_some()).then_some((w, e, t))
        })
    });
    let Some((walk_hex, enemy_hex, target)) = triple else {
        panic!("на живой карте не нашлось свободной тройки W→E→T — фиксура пуста");
    };
    let walker = a_player_mechanic(&mut scene, walk_hex);
    scene.debug_set_current_mp(walker, 200);
    // Враг: чужое People-тело, субкоманда «police» враждебна игроку по alignment.txt.
    let enemy = scene
        .bodies()
        .find(|(number, placement)| {
            *number != walker && placement.section == Section::People && !placement.is_gone()
        })
        .map(|(number, _)| number)
        .expect("на карте есть чужое People-тело");
    assert!(scene.debug_teleport_body(enemy, enemy_hex));
    scene.body_mut(enemy).subteam = "police".to_owned();
    assert!(
        scene.hostile_between(walker, enemy),
        "фикстура: police враждебна игроку по alignment.txt"
    );

    scene.debug_set_cursor_hex(Some(target));
    scene.start_move_to_cursor();
    assert!(
        scene.is_moving(),
        "враг — не стена: обходной маршрут обязан существовать"
    );
    let route = scene.debug_active_route();
    assert!(
        !route.contains(&enemy_hex),
        "пеший маршрут игрока не имеет права проходить через тело врага \
             (гекс {enemy_hex}), got {route:?}"
    );
}

/// «Давить врагов»: проезд корпуса по клетке враждебного тела УБИВАЕТ его ([`GameScene::crush_enemies_under`]) — гарантированно, вне зависимости от ОЗ.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_player_side_vehicle_crushes_hostiles_it_drives_over() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    scene
        .world
        .entities
        .set_team(jeep, registry::TEAM_PLAYER_SQUAD);
    let grid = scene.debug_grid().expect("china_town ships a grid").clone();
    let jeep_hex = scene.body(jeep).hex;
    let (jx, jy) = grid.coords(jeep_hex).expect("hex джипа валиден");
    // Ищем направление с двумя СВОБОДНЫМИ соседними клетками; жертву ставим на вторую — она и клетка проезда, и клетка полосы первого перехода.
    let found = (0..6).find_map(|dir| {
        let step1 =
            crate::logic::hex::neighbour(jx, jy, dir).and_then(|(x, y)| grid.index(x, y))?;
        if scene.debug_occupant_of_hex(step1).is_some() {
            return None;
        }
        let step2 = crate::logic::hex::neighbour(jx, jy, (dir + 1) % 6)
            .and_then(|(x, y)| grid.index(x, y))?;
        if scene.debug_occupant_of_hex(step2).is_some() {
            return None;
        }
        Some((step1, step2))
    });
    let Some((step1, step2)) = found else {
        crate::testkit::skip::no_case("no free two-step corridor around the jeep on this map seed");
        return;
    };

    let victim = scene
        .bodies()
        .find(|(number, placement)| {
            placement.section == Section::People
                && !placement.is_gone()
                && scene
                    .world
                    .entities
                    .entry(*number)
                    .is_some_and(|entry| entry.word().team() != registry::TEAM_PLAYER_SQUAD)
        })
        .map(|(number, _)| number)
        .expect("на карте есть чужое тело для давки");
    assert!(scene.debug_teleport_body(victim, step2));
    scene.body_mut(victim).subteam = "police".to_owned();
    assert!(scene.hostile_between(jeep, victim));
    let hp_before = scene.body(victim).health.map_or(1, |health| health.max);
    assert!(hp_before >= 1, "у жертвы есть ОЗ");

    assert!(
        scene.start_move_along(jeep, &[step1, step2], activity::MASK_MOVE),
        "джип обязан поехать сквозь врага (полоса врага не блокирует)"
    );
    for _ in 0..600 {
        scene.advance_active_movement(16.0 / 1000.0);
        if scene.movement.active.is_empty() {
            break;
        }
    }
    assert!(
        scene.is_gone(victim),
        "задавленный враг обязан погибнуть (проезд корпуса)"
    );
}

/// НЕ-давимое тело под стопой корпуса ОСТАНАВЛИВАЕТ машину (`PassDrv`: «нейтралы — не давятся, остановится»), а не пропускается под колёса сбоку от полосы (прогон: «проехал сквозь бездельника и контроллера — умер только контроллер»). Мирный под габаритом: машина встала, он жив.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_non_hostile_under_the_hull_halts_the_vehicle_alive() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    scene
        .world
        .entities
        .set_team(jeep, registry::TEAM_PLAYER_SQUAD);
    let grid = scene.debug_grid().expect("china_town ships a grid").clone();
    let jeep_hex = scene.body(jeep).hex;
    let (jx, jy) = grid.coords(jeep_hex).expect("hex джипа валиден");
    let found = (0..6).find_map(|dir| {
        let step1 =
            crate::logic::hex::neighbour(jx, jy, dir).and_then(|(x, y)| grid.index(x, y))?;
        if scene.debug_occupant_of_hex(step1).is_some() {
            return None;
        }
        let step2 = crate::logic::hex::neighbour(jx, jy, (dir + 1) % 6)
            .and_then(|(x, y)| grid.index(x, y))?;
        if scene.debug_occupant_of_hex(step2).is_some() {
            return None;
        }
        Some((step1, step2))
    });
    let Some((step1, step2)) = found else {
        crate::testkit::skip::no_case("no free two-step corridor around the jeep on this map seed");
        return;
    };
    // МИРНЫЙ пешеход на второй клетке коридора.
    let bystander = a_player_mechanic(&mut scene, step2);

    assert!(
        scene.start_move_along(jeep, &[step1, step2], activity::MASK_MOVE),
        "джип обязан поехать"
    );
    for _ in 0..600 {
        scene.advance_active_movement(16.0 / 1000.0);
        if scene.movement.active.is_empty() {
            break;
        }
    }
    assert!(
        scene.movement.active.is_empty(),
        "движение обязано закончиться"
    );
    assert!(
        !scene.is_gone(bystander),
        "мирный под стопой жив — техника давит только врагов"
    );
    assert_ne!(
        scene.body(jeep).hex,
        step2,
        "машина обязана ОСТАНОВИТЬСЯ, не доехав до клетки мирного"
    );
}

/// Путь из `depth` РАЗЛИЧНЫХ СГОРАЮЩИХ клеток от гекса тела — DFS с откатами; шаг кладётся только на клетку, которую удалось поджечь пробным поджигом (сумма 10.0): «негорючий» карман за стеной диск клиньев не даёт.
fn fire_route_of(scene: &mut GameScene, grid: &Grid, depth: usize) -> Option<Vec<usize>> {
    let walker = scene
        .bodies()
        .find(|(_, placement)| placement.team == crate::logic::squad::PLAYER_TEAM)
        .map(|(number, _)| number)?;
    let mut path = Vec::new();
    if fire_route_dfs(scene, grid, scene.body(walker).hex, depth, &mut path) {
        Some(path)
    } else {
        None
    }
}

fn fire_route_dfs(
    scene: &mut GameScene,
    grid: &Grid,
    current: usize,
    depth: usize,
    path: &mut Vec<usize>,
) -> bool {
    if path.len() == depth {
        return true;
    }
    let Some((x, y)) = grid.coords(current) else {
        return false;
    };
    for dir in 0..crate::logic::grid::EDGES {
        let Some(next) = grid.neighbour(x, y, dir) else {
            continue;
        };
        if path.contains(&next) {
            continue;
        }
        if !hex::edge_passable(&grid.hexes[current], dir) {
            continue;
        }
        if scene.debug_occupant_of_hex(next).is_some() {
            continue;
        }
        // Проба горючести: ретраи, пока случайная выборка клиньев не накроет саму клетку; так в маршрут попадают только реально горящие клетки.
        let mut tries = 0;
        while scene.debug_fire_amount_at(next) != Some(4.0) && tries < 12 {
            scene.debug_ignite_ground(grid.hexes[next].center, 3.0, 4.0);
            tries += 1;
        }
        if scene.debug_fire_amount_at(next) != Some(4.0) {
            continue;
        }
        path.push(next);
        if fire_route_dfs(scene, grid, next, depth, path) {
            return true;
        }
        path.pop();
    }
    false
}

/// Пятый шаг по огню печатает в ленту «опасная зона» (`act_danger_zone`, `sub_5BF2B0`): бит 8 `PassDrv` взведён, когда клетка СТАРТА не горит (`sub_5BEF60`). Десять горящих шагов — два пятых шага — две строки.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_fifth_burning_step_posts_the_danger_zone_line_when_the_walk_started_off_fire() {
    let mut scene = real_level("h_sandbox");
    let walker = scene
        .bodies()
        .find(|(_, placement)| placement.team == crate::logic::squad::PLAYER_TEAM)
        .map(|(number, _)| number)
        .expect("h_sandbox расставляет бойца игрока");
    scene.body_mut(walker).health = Some(crate::logic::health::Health::full(500));
    let grid = scene.debug_grid().expect("h_sandbox ships a grid").clone();
    let start = scene.body(walker).hex;
    let (sx, sy) = grid.coords(start).expect("hex бойца валиден");
    // Первый шаг пути — негорящая клетка, дальше десять горящих: ни старт, ни первый шаг не в огне.
    let mut route = None;
    for dir in 0..crate::logic::grid::EDGES {
        let Some(first) = grid.neighbour(sx, sy, dir) else {
            continue;
        };
        if !hex::edge_passable(&grid.hexes[start], dir)
            || scene.debug_occupant_of_hex(first).is_some()
        {
            continue;
        }
        let mut path = Vec::new();
        if fire_route_dfs(&mut scene, &grid, first, 10, &mut path)
            && scene.debug_fire_amount_at(first).is_none()
            && scene.debug_fire_amount_at(start).is_none()
        {
            path.insert(0, first);
            route = Some(path);
            break;
        }
    }
    let route = route.expect("есть негорящий первый шаг и цепь из 10 горящих клеток");
    scene.debug_clear_messages();
    assert!(scene.start_move_along(walker, &route, activity::MASK_MOVE_SCRIPT));
    for _ in 0..4000 {
        scene.advance_active_movement(16.0 / 1000.0);
        if scene.movement.active.is_empty() {
            break;
        }
    }
    assert_eq!(scene.debug_fire_steps(walker), 10, "десять горящих шагов");
    let placement = scene.body(walker);
    let name = if placement.display_name.trim().is_empty() {
        placement.sys_name.clone()
    } else {
        placement.display_name.clone()
    };
    let want = crate::data::str_res::format1(scene.level.strings.get("act_danger_zone"), &name);
    assert!(!want.is_empty(), "act_danger_zone резолвится из str_res");
    let posted = scene
        .debug_messages()
        .iter()
        .filter(|line| **line == want)
        .count();
    assert_eq!(
        posted,
        2,
        "две строки (5-й и 10-й горящие шаги); лента: {:?}",
        scene.debug_messages()
    );
    // Удар идёт с флагами `0x2F`: бит 4 — строка «Повреждение N(ог)» на каждый урон (`sub_584D60` → `sub_5299B0`).
    let damaged =
        crate::data::str_res::format2(scene.level.strings.get("aiu_entity_damaged"), &name, "");
    let hurt = scene
        .debug_messages()
        .iter()
        .filter(|line| line.starts_with(damaged.trim_end()))
        .count();
    assert_eq!(
        hurt,
        2,
        "две строки урона огнём; лента: {:?}",
        scene.debug_messages()
    );
}

/// Тело, стоящее на горящей клетке, в начале СВОЕГО хода получает удар огнём (шаг 6 `sub_530710`, флаги `0xF`) — каждый ход, пока клетка горит, и каждый раз со строкой ленты «Повреждение N(ог)».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn standing_in_ground_fire_burns_every_own_turn_start_with_a_feed_line() {
    let mut scene = real_level("h_sandbox");
    let walker = scene
        .bodies()
        .find(|(_, placement)| placement.team == crate::logic::squad::PLAYER_TEAM)
        .map(|(number, _)| number)
        .expect("h_sandbox расставляет бойца игрока");
    scene.body_mut(walker).health = Some(crate::logic::health::Health::full(500));
    let grid = scene.debug_grid().expect("h_sandbox ships a grid").clone();
    let hex = scene.body(walker).hex;
    let mut tries = 0;
    while scene.debug_fire_amount_at(hex).is_none() && tries < 12 {
        scene.debug_ignite_ground(grid.hexes[hex].center, 3.0, 4.0);
        tries += 1;
    }
    assert!(
        scene.debug_fire_amount_at(hex).is_some(),
        "клетка бойца горит"
    );
    let crate::logic::damage::DamageOutcome::Health(points) = damage::route(
        scene.debug_fire_amount_at(hex).unwrap(),
        crate::logic::items::DamageType::Flame,
        scene.body(walker).resistances,
    ) else {
        panic!("flame доходит до пула здоровья");
    };
    assert!(points > 0);
    scene.debug_clear_messages();
    let start = scene.body(walker).health.unwrap().current;
    for turn in 1..=3 {
        scene.begin_side_turn(turn::Side::Player);
        assert_eq!(
            scene.body(walker).health.unwrap().current,
            start - turn * points,
            "ход {turn}: удар огнём на начале хода"
        );
    }
    let placement = scene.body(walker);
    let name = if placement.display_name.trim().is_empty() {
        placement.sys_name.clone()
    } else {
        placement.display_name.clone()
    };
    let want = crate::data::str_res::format2(
        scene.level.strings.get("aiu_entity_damaged"),
        &name,
        &format!(
            " {points}({})",
            scene.level.strings.get(damage::short_name_key(
                crate::logic::items::DamageType::Flame
            ))
        ),
    );
    let posted = scene
        .debug_messages()
        .iter()
        .filter(|line| **line == want)
        .count();
    assert_eq!(
        posted,
        3,
        "строка урона на каждом из трёх ходов; лента: {:?}",
        scene.debug_messages()
    );
}

/// Подсказка «перегруз» читает ЖИВОЙ вес выбранного бойца: протухший снимок (вещь выложена, сила восстановлена после постройки тела) пересчитывается на кадре курсора, а не на первом приказе идти. Живой прогон: Кэти на `c_road44_1` — «39.6 из 22.5, перегруз» до первого шага и «39.6 из 63.5» после.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_overload_hint_follows_the_live_weight_of_the_selected_fighter() {
    let mut scene = real_h_house();
    quiet_after_load();
    let fighter = squad_body(&scene);
    scene.select(fighter);
    let live = scene
        .body(fighter)
        .movement
        .as_ref()
        .expect("у бойца есть снимок движения")
        .overloaded;
    assert!(!live, "боец h_house не перегружен");
    // Снимок протух: так он выглядел у Кэти до первого шага.
    scene
        .body_mut(fighter)
        .movement
        .as_mut()
        .unwrap()
        .overloaded = true;
    let _ = scene.refresh_cursor_manager(800, 600);
    assert!(
        !scene.body(fighter).movement.as_ref().unwrap().overloaded,
        "кадр курсора пересчитывает перегруз по живому инвентарю"
    );
}
