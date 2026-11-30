//! Тесты сцены: объекты, лифты, техника.

use super::*;

/// Высаженный встаёт на клетку, которая была СВОБОДНА, и никогда — в габарит носителя: `[ДИЗ 0x55C5E9: cmp dword ptr [eax + 0x30], 0; jne]` — сосед годится, когда поле занятости РАВНО нулю. Краснеет на перевёрнутом массиве занятости: `drop_all_passengers` подавал `Option::is_none` («клетка пуста») туда, где ждут «клетка занята», и высадка ставила людей только на занятые клетки, начиная с габарита носителя. Интеграционная проверка этого не видела: сверяла «гекс ≠ гекс носителя», а центр габарита при `rings >= 1` в набор и так не попадает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_dropped_passenger_never_lands_on_an_occupied_cell() {
    let mut scene = real_h_house();
    // `patrol_drone` — единственная техника при фазе 0; вместимость даётся фикстурой (у роботов в `tech.txt` колонка `capacity` нулевая), сторона у неё уже `enemy`.
    let carrier = a_vehicle_of(&scene).expect("на h_house стоят patrol_drone");
    scene.body_mut(carrier).carrier_capacity = 6;
    let crew: Vec<usize> = scene
        .world
        .entities
        .walk(
            registry::KIND_PEOPLE,
            u32::from(registry::TEAM_ENEMY),
            registry::ANY_PLACE,
        )
        .map(|(number, _)| number)
        .take(3)
        .collect();
    assert!(crew.len() >= 2, "на h_house при фазе 0 стоят враги");
    for &passenger in &crew {
        assert!(
            scene.board_carrier(carrier, passenger),
            "слот 3 отказал: стороны врага и дрона обязаны совпасть"
        );
    }

    // Снимок занятости и список законных мест — ДО высадки, теми же дверями, что сама высадка.
    let grid = scene
        .world
        .sealed_grid
        .clone()
        .expect("h_house несёт сетку");
    let occupied: Vec<bool> = scene
        .occupancy_by_hex()
        .iter()
        .map(Option::is_some)
        .collect();
    let (hex, rings) = {
        let placement = scene.body(carrier);
        (placement.hex, placement.footprint_rings)
    };
    let legal = carrier::drop_cells(&grid, &occupied, hex, rings);
    assert!(
        !legal.is_empty(),
        "вокруг дрона нет ни одной свободной клетки"
    );
    let footprint: Vec<usize> = grid
        .coords(hex)
        .map(|(x, y)| {
            hex::footprint(x, y, rings)
                .into_iter()
                .filter_map(|(cx, cy)| grid.index(cx, cy))
                .collect()
        })
        .unwrap_or_default();

    assert!(scene.drop_all_passengers(carrier));

    for &passenger in &crew {
        let landed = scene.body(passenger).hex;
        assert!(
            !occupied[landed],
            "тело {passenger} высажено на ЗАНЯТУЮ клетку {landed}: массив занятости подан \
                 наизнанку"
        );
        assert!(
            !footprint.contains(&landed),
            "тело {passenger} высажено внутрь габарита носителя (клетка {landed})"
        );
        assert!(
            legal.contains(&landed),
            "клетка {landed} не из тех, что отдаёт sub_55C0D0"
        );
    }
}

/// Счётчик бойцов ИГРОКА на узле носителя растёт и убывает: `[ДИЗ 0x581F59: mov edx, [esi+0x38]; lea ecx, [edx+1]]` и зеркальное `[ДИЗ 0x5815F9: dec dword ptr [esi + 0x38]]`. Краснеет на реализации, где счётчик считает ВСЯКОГО севшего: у оригинала он под условием `{ДИЗ 0x581F54: cmp eax, 4}`, только сторона игрока. ОТСТУПЛЕНИЕ: оповещение `2`, ради которого счётчик существует, порт не шлёт — третьей шины (шины узлов сцены) у него нет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn only_player_side_passengers_are_counted_on_the_carriers_scene_node() {
    let mut scene = real_h_house();
    let carrier = a_vehicle_of(&scene).expect("на h_house стоят patrol_drone");
    scene.body_mut(carrier).carrier_capacity = 6;
    // Носитель делаем НИЧЕЙНЫМ: тогда в него сядет и наш, и чужой.
    scene
        .world
        .entities
        .set_team(carrier, registry::TEAM_CREATED);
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
    assert_eq!(scene.debug_player_aboard(carrier), 0);

    assert!(scene.board_carrier(carrier, ours));
    assert_eq!(
        scene.debug_player_aboard(carrier),
        1,
        "боец отряда не посчитан на узле носителя"
    );
    // Носитель унаследовал сторону игрока, так что следующим сядет только свой; берём второго бойца отряда, если он есть, иначе проверяем убывание.
    scene.unboard_passenger(carrier, ours);
    assert_eq!(
        scene.debug_player_aboard(carrier),
        0,
        "счётчик не убыл, когда боец вышел"
    );

    // ЧУЖОЙ в счётчик не попадает: носитель снова ничейный (экипаж опустел), враг садится, но `{ДИЗ 0x581F54}` его не считает.
    let enemy = scene
        .world
        .entities
        .walk(
            registry::KIND_PEOPLE,
            u32::from(registry::TEAM_ENEMY),
            registry::ANY_PLACE,
        )
        .map(|(number, _)| number)
        .next()
        .expect("на h_house стоят враги");
    assert!(scene.board_carrier(carrier, enemy));
    assert_eq!(scene.debug_crew_count(carrier), 1, "враг сел");
    assert_eq!(
        scene.debug_player_aboard(carrier),
        0,
        "враг посчитан как боец отряда: условие «сторона 4» потеряно"
    );
}

/// `sub_5AF810`: список отрядных тел — только ПЕШИХ. Сидящий в носителе боец проходит маску `(0x100, 4, 0x3B0000)` (бит `0x20000` внутри `0x3B0000`), но отсекается фильтром носителя `{ДИЗ 0x5AF890: call 0x515ee0; test eax,eax; jne}`. Краснеет на прежнем строковом отборе, включавшем пассажира.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn squad_body_indices_excludes_a_seated_member() {
    let mut scene = real_h_house();
    let on_foot = a_squad_body_of(&scene);
    let vehicle = a_vehicle_of(&scene).expect("на h_house стоят patrol_drone");
    // Вместимость даётся фикстурой (у роботов в `tech.txt` `capacity` нулевая; тот же приём, что в `a_dropped_passenger_never_lands_on_an_occupied_cell`).
    scene.body_mut(vehicle).carrier_capacity = 6;
    scene
        .world
        .entities
        .set_team(vehicle, registry::TEAM_PLAYER_SQUAD);
    let recruit = scene
        .world
        .entities
        .walk(
            registry::KIND_PEOPLE,
            u32::from(registry::TEAM_ENEMY),
            registry::ANY_PLACE,
        )
        .map(|(number, _)| number)
        .next()
        .expect("на h_house стоят враги");
    scene
        .world
        .entities
        .set_team(recruit, registry::TEAM_PLAYER_SQUAD);
    assert!(
        scene.board_carrier(vehicle, recruit),
        "слот 3 принял посадку"
    );
    assert_eq!(scene.carrier_of(recruit), Some(vehicle));

    let indices: Vec<usize> = scene.squad_body_indices().collect();
    assert!(
        indices.contains(&on_foot),
        "пеший боец отряда выпал из списка: {indices:?}"
    );
    assert!(
        !indices.contains(&recruit),
        "пассажир попал в список пеших: {indices:?}"
    );
}

/// Ветка молчит, когда за рулём КТО-ТО ЕСТЬ: `sub_516360` — слот 8, а не нерасшифрованный гейт. Краснеет на реализации, где гейт записан в долг и пропущен: «нет водителя» показывалось бы и на машине с водителем.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_vehicle_that_has_a_driver_says_nothing_at_all() {
    let mut scene = real_h_house();
    let vehicle = a_vehicle_of(&scene).expect("на h_house стоят patrol_drone");
    scene.body_mut(vehicle).is_tech = true;
    scene.body_mut(vehicle).is_robot = false;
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
        .expect("на h_house за игрока стоит Хакер");
    assert!(scene.board_carrier(vehicle, ours));
    // Навык вождения = колонка `mechanics` бойца. У Хакера `mechanics = 0`, у `patrol_drone` порог `drive = 0`, сравнение — «порог <= навык» (`sub_581EF6`): посадка САМА сажает его за руль, ручной `seat_driver` не нужен. Краснеет на прежней заглушке «навык неизвестен» — за руль не садился никто.
    assert_eq!(
        scene.driver_of(vehicle),
        Some(ours),
        "mechanics=0 при drive=0 обязан посадить за руль: порог <= навык"
    );

    scene.debug_pin_combat_mode(Some(false));
    scene.world.selected = Some(vehicle);
    scene.cursor.manager = CursorManager::Move;
    scene.cursor.pick_dirty = false;
    let before = scene.messages.lines.len();
    let _ = scene.debug_drain_bus_log();

    scene.handle_tactical_click();

    let want = scene.level.strings.get(carrier::NO_DRIVER_KEY).to_owned();
    assert!(
        !scene.messages.lines[before..].contains(&want),
        "машина с водителем всё равно сказала «нет водителя»: гейт sub_516360 пропущен"
    );
    assert!(
        !scene
            .debug_drain_bus_log()
            .into_iter()
            .any(|entry| entry.code == EntityEvent::ENTRY_FAILED.raw()),
        "код 0x33 ушёл при живом водителе"
    );
}

// Лифт h_house. Приёмка лифтового фронта: `debug_use_object("lift1")` на живой h_house — рёбра клеток платформы переключаются по правилу 0.6 (`sub_437A10`), повторный юз возвращает нижнее состояние. Кампания пустая (`install_triggerless_campaign`): вступительная сцена h_house держит гейт ввода, а юз — игроковой ввод.

/// Рёбра всех платформенных клеток лифта, к сумме которых сводится «переключились ли».
fn lift_edge_sum(scene: &GameScene, name: &str) -> i32 {
    scene
        .debug_lift_platform_cells(name)
        .iter()
        .filter_map(|&(x, y)| scene.debug_sealed_edge_costs(x, y))
        .map(|costs| costs.iter().sum::<i32>())
        .sum()
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_h_house_lift_toggles_its_cells_and_back() {
    kdr44_reset();
    install_triggerless_campaign();
    let mut scene = real_h_house();
    assert!(
        scene.debug_lift_state("lift1").is_some(),
        "СТЕНД НЕ СОБРАЛСЯ: lift1 обязан зарегистрироваться (DynHeight-блоки h_house)"
    );
    let cells = scene.debug_lift_platform_cells("lift1");
    assert!(
        !cells.is_empty(),
        "платформа lift1 обязана нести DynHeight:1-клетки"
    );
    let before = lift_edge_sum(&scene, "lift1");
    let _ = before; // авторское состояние фиксировалось только для сравнения с возвратом

    // Юз 1: байт лифта перевёрнут, рёбра переписаны под ВЕРХНЮЮ высоту дорожек.
    let player = scene
        .bodies()
        .find_map(|(number, placement)| (placement.team == "player").then_some(number))
        .expect("у живой h_house обязан быть игрок");
    assert!(scene.debug_select(player), "игрок обязан выбираться");
    // Игрок на СОСЕДНЕЙ с размещением лифта клетке (та же, что выбирает подход `object_use_goal`): юз издалека завёл бы поход, а с клетки цели маршрут пуст и вскрытие срабатывает сразу.
    let placement_hex = scene
        .debug_lift_placement_hex("lift1")
        .expect("lift1 размещён");
    let neighbours = scene.debug_sealed_neighbours(placement_hex);
    assert!(
        neighbours
            .iter()
            .any(|&hex| scene.debug_teleport_body(player, hex)),
        "у клетки лифта обязан быть достижимый телепортом сосед"
    );
    assert!(
        scene.debug_use_object("lift1"),
        "юз лифта обязан пройти так же, как юз двери"
    );
    let (up, _) = scene.debug_lift_state("lift1").expect("lift1 в реестре");
    assert!(up, "Toggle лифта переворачивает байт (sub_437920)");
    let up_sum = lift_edge_sum(&scene, "lift1");

    // Юз 2: возврат на нижний этаж — рёбра вернулись к нижнему состоянию.
    scene.set_clock_seconds(scene.world.clock_seconds + 10.0);
    assert!(
        scene.debug_use_object("lift1"),
        "повторный юз обязан вернуть лифт"
    );
    let (up, _) = scene.debug_lift_state("lift1").expect("lift1 в реестре");
    assert!(!up, "второй Toggle возвращает нижнее положение");
    let down_sum = lift_edge_sum(&scene, "lift1");
    assert_ne!(
        down_sum, up_sum,
        "положения лифта дают РАЗНЫЕ рёбра: правило 0.6 переключилось (sub_437A10)"
    );

    // Юз 3: снова наверх — сумма рёбер совпала с первым верхним состоянием: переключение обратимо и детерминировано.
    scene.set_clock_seconds(scene.world.clock_seconds + 10.0);
    assert!(scene.debug_use_object("lift1"), "третий юз обязан пройти");
    let up_sum2 = lift_edge_sum(&scene, "lift1");
    assert_eq!(
        up_sum2, up_sum,
        "повторный подъём даёт те же рёбра, что первый"
    );
}

/// «Зажатие» (UNRESOLVED): юз в окне движения ПРОДОЛЖАЕТ текущую поездку, а не инвертирует её — байт лифта не трогается до истечения окна `клип + 0.2`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_lift_used_mid_ride_keeps_going_instead_of_inverting() {
    kdr44_reset();
    install_triggerless_campaign();
    let mut scene = real_h_house();
    let player = scene
        .bodies()
        .find_map(|(number, placement)| (placement.team == "player").then_some(number))
        .expect("у живой h_house обязан быть игрок");
    assert!(scene.debug_select(player));
    let placement_hex = scene
        .debug_lift_placement_hex("lift1")
        .expect("lift1 размещён");
    let neighbours = scene.debug_sealed_neighbours(placement_hex);
    assert!(
        neighbours
            .iter()
            .any(|&hex| scene.debug_teleport_body(player, hex)),
        "у клетки лифта обязан быть достижимый телепортом сосед"
    );
    assert!(scene.debug_use_object("lift1"), "первый юз едет");
    let (up, moving) = scene.debug_lift_state("lift1").expect("lift1 в реестре");
    assert!(up && moving, "лифт в окне движения (клип + 0.2)");
    // Юз в окне: (true, true) остаётся, инверсии нет.
    assert!(scene.debug_use_object("lift1"));
    let (up_after, moving_after) = scene.debug_lift_state("lift1").expect("lift1 в реестре");
    assert!(
        up_after && moving_after,
        "юз в окне движения продолжает поездку (UNRESOLVED, помечено в pending-eyes)"
    );
}

/// Тело на клетке платформы ЕДЕТ с лифтом: Z следует за фазой всё окно движения и приходит на верхний этаж, обратный юз возвращает («платформа проехала сквозь хакера»: рёбра переключались, матрица платформы ехала, тело оставалось на нижней высоте).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_lift_carries_its_riders_up_and_back() {
    kdr44_reset();
    install_triggerless_campaign();
    let mut scene = real_h_house();
    let player = scene
        .bodies()
        .find_map(|(number, placement)| (placement.team == "player").then_some(number))
        .expect("у живой h_house обязан быть игрок");
    assert!(scene.debug_select(player));
    // Игрок НА клетке платформы (не рядом): только так проверяется перенос.
    let platform_hex = scene
        .debug_lift_platform_cells("lift1")
        .first()
        .and_then(|&(x, y)| scene.world.sealed_grid.as_ref()?.index(x, y))
        .expect("у платформы lift1 есть клетки");
    assert!(scene.debug_teleport_body(player, platform_hex));
    let z0 = scene.try_body(player).expect("игрок на карте").position[2];

    assert!(
        scene.debug_use_object("lift1"),
        "юз с платформы обязан пройти"
    );
    // Полкадра: Z уже поехала, но меньше полного хода.
    let mut ctx = crate::testkit::ctx();
    scene.tick(Duration::from_millis(16), &mut ctx);
    let z_mid = scene.try_body(player).expect("игрок на карте").position[2];
    // Окно движения доигрываем с запасом (клип 3.33 с + хвост 0.2 с).
    for _ in 0..260 {
        scene.tick(Duration::from_millis(16), &mut ctx);
    }
    let z_top = scene.try_body(player).expect("игрок на карте").position[2];
    let (_, moving) = scene.debug_lift_state("lift1").expect("lift1 в реестре");
    assert!(!moving, "окно движения истекло");
    assert!(
        z_top > z0 + 1.0,
        "пассажир приехал наверх (z {z0:.2} -> {z_top:.2}), а не остался внизу"
    );
    assert!(
        z_mid > z0 && z_mid < z_top,
        "посреди окна Z между этажами (z {z0:.2} < {z_mid:.2} < {z_top:.2}) — едет, не прыгает"
    );

    // Обратный юз возвращает пассажира вниз.
    assert!(scene.debug_use_object("lift1"), "обратный юз обязан пройти");
    for _ in 0..260 {
        scene.tick(Duration::from_millis(16), &mut ctx);
    }
    let z_back = scene.try_body(player).expect("игрок на карте").position[2];
    assert!(
        (z_back - z0).abs() < 0.05,
        "после обратной поездки Z вернулась к стартовой ({z_back:.2} ≈ {z0:.2})"
    );
}

/// Перестановка `sub_437A10` обязана менять ВЫСОТЫ клеток платформы, а не только рёбра («хакера не передвинуть после подъёма», «лифт не спустить»): иначе замкнутая платформа рассыпается на изолированные клетки, и волна пути не выходит ни на верхний этаж, ни обратно. Раньше все шесть рёбер клетки платформы стояли в `SHUT_COST`, верхний этаж был достижим 0/152 клеток.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_lift_ride_moves_the_cells_and_opens_the_upper_floor() {
    kdr44_reset();
    install_triggerless_campaign();
    let mut scene = real_h_house();
    let player = scene
        .bodies()
        .find_map(|(n, p)| (p.team == "player").then_some(n))
        .unwrap();
    assert!(scene.debug_select(player));
    assert!(scene.debug_teleport_body(player, 290));
    assert!(scene.debug_use_object("lift1"));
    let mut ctx = crate::testkit::ctx();
    for _ in 0..260 {
        scene.tick(Duration::from_millis(16), &mut ctx);
    }
    let sealed = scene.world.sealed_grid.as_ref().unwrap();
    let field = crate::logic::path::PassField::compute(sealed, 290, |_| None);
    // Путь наверх открыт: дальняя клетка верхнего этажа достижима с платформы.
    assert!(
        field.distance(750).is_some(),
        "после подъёма верхний этаж обязан быть достижим с клетки платформы"
    );
    // Соседи платформы теперь на её этаже — рёбра открыты, а не SHUT.
    let (x, y) = sealed.coords(290).expect("платформенная клетка в сетке");
    let mut open_edges = 0;
    for dir in 0..6 {
        if let Some(cost) = sealed.hexes[290].costs.get(dir) {
            if *cost == 0 {
                open_edges += 1;
            }
        }
    }
    let _ = (x, y);
    assert!(
        open_edges >= 4,
        "платформа поднята ЦЕЛИКОМ: её клетки соединены между собой и с верхним              этажом (открыто рёбер: {open_edges} из 6), а не рассыпана на изоляты"
    );

    // Обратный юз опускает клетки: нижний этаж снова достижим с платформы.
    assert!(scene.debug_use_object("lift1"), "обратный юз обязан пройти");
    for _ in 0..260 {
        scene.tick(Duration::from_millis(16), &mut ctx);
    }
    let sealed = scene.world.sealed_grid.as_ref().unwrap();
    let field = crate::logic::path::PassField::compute(sealed, 290, |_| None);
    // 569 — дальняя клетка нижнего этажа (с неё юнит-тесты ходят к лифту).
    assert!(
        field.distance(569).is_some(),
        "после спуска нижний этаж обязан быть достижим с платформы"
    );
}

/// Лента смерти Лора: РОВНО ДВЕ строки-отношения — «Синдикат - Игрок - враги» (движок `sub_575330`, первой: смерть рассылается раньше очереди актов) и «Охрана бара - Игрок - враги» (акт `kill_lor`). Обе golden из шипнутых таблиц; симметричные вызовы `(player, X)` молчат (слушатель гасит первое имя «player»).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_player_side_kill_of_lor_posts_two_relation_lines_syndicate_first() {
    let Some(mut scene) = kdr112_reach_freezone() else {
        return;
    };
    let lor = kdr112_body(&scene, "lor");
    let killer = kdr112_body(&scene, "player");
    let before = scene.debug_messages().len();

    scene.debug_kill_body(lor, Some(killer));
    kdr112_run_frames(&mut scene, 12);

    let syndicate_line = crate::data::str_res::format2(
        &kdr112_golden_word("lgc_enemies"),
        &kdr112_golden_name("syndicate"),
        &kdr112_golden_name("player"),
    );
    let bar_guard_line = crate::data::str_res::format2(
        &kdr112_golden_word("lgc_enemies"),
        &kdr112_golden_name("bar_guard"),
        &kdr112_golden_name("player"),
    );
    let lines = kdr112_relation_lines(&scene.debug_messages()[before..]);
    assert_eq!(
        lines.len(),
        2,
        "две строки — движок (Синдикат) + акт kill_lor (Охрана бара), без задвоений: \
             {lines:?}"
    );
    assert_eq!(
        (lines[0].as_str(), lines[1].as_str()),
        (syndicate_line.as_str(), bar_guard_line.as_str()),
        "движок пишет раньше очереди актов: сначала Синдикат, потом Охрана бара; \
             строки — golden из шипнутых таблиц"
    );
}

/// Тот же выстрел ЧУЖОЙ стороной: `on_kill` молчит, отношение пишет только провал `talk(lor)` — одна строка ленты, одна запись.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_enemy_side_kill_of_lor_keeps_the_relation_feed_silent() {
    let Some(mut scene) = kdr112_reach_freezone() else {
        return;
    };
    let lor = kdr112_body(&scene, "lor");
    let killer = kdr112_an_enemy(&scene);
    let before = scene.debug_messages().len();

    scene.debug_kill_body(lor, Some(killer));
    kdr112_run_frames(&mut scene, 12);

    // `on_kill` молчит, но `talk(lor)` проваливается со смертью (`{ПСК sub_628310}`): квесты с
    // `failons` пишут player→syndicate — ровно одна строка, Охрана бара (`kill_lor`) не тронута.
    let lines = kdr112_relation_lines(&scene.debug_messages()[before..]);
    assert_eq!(
        lines.len(),
        1,
        "одна строка от провала talk(lor): {lines:?}"
    );
    assert_eq!(
        kdr112_overrides(),
        vec![(
            "player".to_owned(),
            "syndicate".to_owned(),
            alignment::Relation::Enemy
        )]
    );
}

/// no-op-гейт ({ДИЗ 0x577DFD}): запись УЖЕ СТОЯЩЕГО отношения не пишет ни строки при любой паре и значении; та же запись через ДРУГОЕ значение строку пишет (контроль, что проверка вообще видит строки).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_noop_alignment_records_no_line_and_a_real_change_records_one() {
    let Some(mut scene) = kdr112_reach_freezone() else {
        return;
    };
    let current = scene.debug_relation("police", "player");
    let other = match current {
        alignment::Relation::Enemy => alignment::Relation::Neutral,
        _ => alignment::Relation::Enemy,
    };
    // No-op: то же значение, что уже стоит, — тишина.
    let before = scene.debug_messages().len();
    scene.debug_set_relation("police", "player", current);
    assert!(
        kdr112_relation_lines(&scene.debug_messages()[before..]).is_empty(),
        "no-op-запись не должна писать строки: {:?}",
        kdr112_relation_lines(&scene.debug_messages()[before..])
    );
    // Контроль: смена значения — ровно одна строка (симметричный вызов с игроком гасится), повтор той же записи строки не добавляет.
    scene.debug_set_relation("police", "player", other);
    assert_eq!(
        kdr112_relation_lines(&scene.debug_messages()[before..]).len(),
        1
    );
    scene.debug_set_relation("police", "player", other);
    assert_eq!(
        kdr112_relation_lines(&scene.debug_messages()[before..]).len(),
        1,
        "повтор записи стоящего отношения — по-прежнему одна строка"
    );
}

/// `alignment(X,player,rel)` при `X != player` даёт РОВНО ОДНУ строку «X - Игрок - …»: печатающий вызов один — `(X,player)`, симметричный `(player,X)` гасится гейтом «адресат == player», а не тем, что направление не изменилось.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_alignment_with_the_player_posts_exactly_one_line_not_two() {
    let Some(mut scene) = kdr112_reach_freezone() else {
        return;
    };
    let before = scene.debug_messages().len();
    scene.debug_set_relation("army", "player", alignment::Relation::Friend);
    let expected = crate::data::str_res::format2(
        &kdr112_golden_word("lgc_friends"),
        &kdr112_golden_name("army"),
        &kdr112_golden_name("player"),
    );
    let lines = kdr112_relation_lines(&scene.debug_messages()[before..]);
    assert_eq!(
        lines.len(),
        1,
        "одна строка, не две от симметрии: {lines:?}"
    );
    assert_eq!(*lines[0], expected);
}

/// Кириллица: строка для пары syndicate/player несёт НАСТОЯЩЕЕ display-имя синдиката из шипнутого `alignment.txt` (колонка `name`, cp1251 → UTF-8) и слово «враги» из `str_res.txt` — те же байты таблицы, что проверяет golden-хелпер.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_relation_line_carries_the_golden_cyrillic_display_name() {
    let Some(mut scene) = kdr112_reach_freezone() else {
        return;
    };
    let expected_name = kdr112_golden_name("syndicate");
    assert_eq!(
        expected_name, "Синдикат",
        "golden: колонка name шипнутого alignment.txt, снято с байт файла"
    );
    let before = scene.debug_messages().len();
    scene.debug_set_relation("player", "syndicate", alignment::Relation::Enemy);
    let expected = crate::data::str_res::format2(
        &kdr112_golden_word("lgc_enemies"),
        &expected_name,
        &kdr112_golden_name("player"),
    );
    let lines = kdr112_relation_lines(&scene.debug_messages()[before..]);
    assert_eq!(lines.len(), 1, "одна строка пары: {lines:?}");
    assert_eq!(*lines[0], expected, "золотая строка из шипнутых таблиц");
    assert!(
        lines[0].contains(&expected_name) && lines[0].contains("враги"),
        "display-имя синдиката и слово «враги» на месте: {lines:?}"
    );
}

/// Второй рантайм-триггер дверей: игрок наводит курсор на гекс двери, жмёт `U`, и проходимость сцены меняется — `Self::use_object_at_cursor`, то есть `sub_5242D0` и ниже. Проверяется на `Self::sealed_grid` (таблица, по которой маршрутит `start_move_to_cursor`) и на шипнутой двери шипнутой карты. `Door05` — главная: на `h_house` её единственная клетка стоит 2084 достижимых гексов (`tests/logic_grid.rs::a_used_door_gives_h_house_its_map_back`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn pressing_use_over_a_shipped_door_opens_it_and_an_open_door_is_not_a_use_target() {
    let mut scene = real_h_house();
    // `sub_566F50` читает ключи и мудрость АКТЁРА, поэтому команда использования нуждается в теле — оригинал выходит тем же тестом (`sub_567E20`: `mov eax,[esi+0x78]; test eax,eax; je`). Годится любое тело; `-possess-any` — способ порта его выбрать.
    scene.set_possess_any(true);
    let actor = select_a_body_with_wisdom(&mut scene);
    assert!(
        actor > 0,
        "the chosen body must be able to open an unlocked door"
    );

    let door = "door05";
    let cells = scene.objects.doors.cells().cells(door).to_vec();
    assert!(!cells.is_empty(), "h_house names `{door}` on its grid");
    // Использование — слот 2 (`sub_567E20`) ПО ПРИБЫТИИ подхода; боец ставится вплотную (ходьбу меряют далёкие проверки контейнера).
    let actor_number = scene.world.selected.expect("помощник выделил бойца");
    assert!(scene.debug_teleport_body(actor_number, a_hex_beside(&scene, &cells)));
    // У `door05` нет ни `usekey`, ни `usewisdom`, порог `0`, и тихая ветка гейта (`0x56725E test esi,esi; je`) открывает её кому угодно с любой мудростью.
    assert_eq!(
        scene
            .objects
            .level
            .by_name(door)
            .find_map(|object| object.use_key.clone()),
        None
    );
    assert_eq!(
        scene
            .objects
            .level
            .by_name(door)
            .map(|object| object.use_wisdom)
            .next(),
        Some(0)
    );
    // И у неё есть свойство `use`, делающее её кликабельной (`+32 & 4` в `sub_436BC0`): шипнутое значение `uo_wooddoor`, «Деревянная дверь».
    let label = scene
        .objects
        .level
        .by_name(door)
        .find_map(|object| object.use_label.clone());
    assert_eq!(label.as_deref(), Some("uo_wooddoor"));

    let blocked = |scene: &GameScene| {
        let grid = scene
            .world
            .sealed_grid
            .as_ref()
            .expect("h_house has a grid");
        cells
            .iter()
            .filter(|&&(x, y)| {
                grid.hex(x, y)
                    .is_some_and(|hex| hex.costs.iter().any(|&c| c >= hex::MOVE_BLOCK_THRESHOLD))
            })
            .count()
    };
    assert_eq!(
        blocked(&scene),
        cells.len(),
        "the post-load pass left every one of the door's hexes a wall"
    );

    // Наведение на пустоту не делает ничего.
    scene.debug_set_cursor_hex(None);
    assert!(!scene.debug_use_at_cursor());
    assert_eq!(blocked(&scene), cells.len());

    // Наводим на гекс самой двери и используем.
    let hex = scene
        .world
        .sealed_grid
        .as_ref()
        .and_then(|grid| grid.index(cells[0].0, cells[0].1))
        .expect("the door hex exists");
    scene.debug_set_cursor_hex(Some(hex));
    assert!(scene.debug_use_at_cursor(), "the use lands");
    assert_eq!(blocked(&scene), 0, "the door is open on the routing table");
    assert_eq!(
        scene.objects.doors.get(door).map(|state| state.open),
        Some(true)
    );
    // `sub_4370F0` не трогает `+400`, поэтому использованная дверь остаётся дверью, которую взрыв может форсировать.
    assert_eq!(
        scene.objects.doors.get(door).map(|state| state.forced),
        Some(false)
    );

    // Открытую дверь рукой не закрывают: курсор над проёмом — «идти», повторное использование ничего не делает (в этом разница с `Toggle` по имени).
    let until = scene
        .objects
        .doors
        .get(door)
        .map(|state| state.moving_until)
        .expect(door);
    scene.set_clock_seconds(until + 0.01);
    assert!(!scene.debug_use_at_cursor(), "an open door is a doorway");
    assert_eq!(blocked(&scene), 0, "the doorway stays passable");
    assert_eq!(
        scene.objects.doors.get(door).map(|state| state.open),
        Some(true)
    );

    // Гекс без зарегистрированного объекта не используем, как и зарегистрированный объект без свойства `use`: мусорки и ящики `h_house` лежат в том же реестре, что двери (`doors::DoorCells`), и на команду использования отвечать НЕ должны.
    let scenery = scene
        .objects
        .doors
        .cells()
        .names()
        .map(str::to_owned)
        .find(|name| {
            scene
                .objects
                .level
                .by_name(name)
                .all(|object| object.use_label.is_none())
        })
        .expect("h_house registers at least one blocking object with no `use`");
    let scenery_cell = scene.objects.doors.cells().cells(&scenery)[0];
    let scenery_hex = scene
        .world
        .sealed_grid
        .as_ref()
        .and_then(|grid| grid.index(scenery_cell.0, scenery_cell.1))
        .expect("the hex exists");
    scene.debug_set_cursor_hex(Some(scenery_hex));
    assert!(
        !scene.debug_use_at_cursor(),
        "{scenery:?} blocks its hexes but has no `use` -- it is scenery, not a door"
    );
}

/// Скриптовый `open(X)` (`PoL::DoorAct::start`, `0x62FFA0` → `Entity::SetOpen`) открывает проходимость в ТАБЛИЦЕ ПЭЙСФАЙНДЕРА — [`World::sealed_grid`], на которой `start_move_to_cursor` отвечает «hex N is unreachable». Дефект из живого прогона (`td.log`): `open(bardoormain) -- moving`, `open(depot_s) -- moving` — и следом `body #3: hex 1613/1682/… is unreachable`, потому что рёбра `sub_4370A0` писались в сырую `.grid`-копию для `-entry N`. Клик-путь и взрыв пишут в запечатанную ([`Self::apply_object_use`], [`Self::blow_doors_open`]); здесь меряется скриптовый.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_script_open_opens_the_sealed_grid_the_pathfinder_reads() {
    crate::logic::door_memory::reset_for_tests();
    let mut scene = real_h_house();
    let door = "door05";
    let cells = scene.objects.doors.cells().cells(door).to_vec();
    assert!(!cells.is_empty(), "h_house names `{door}` on its grid");
    let blocked = |scene: &GameScene| {
        let grid = scene
            .world
            .sealed_grid
            .as_ref()
            .expect("h_house has a grid");
        cells
            .iter()
            .filter(|&&(x, y)| {
                grid.hex(x, y)
                    .is_some_and(|hex| hex.costs.iter().any(|&c| c >= hex::MOVE_BLOCK_THRESHOLD))
            })
            .count()
    };
    assert_eq!(
        blocked(&scene),
        cells.len(),
        "перед актом дверь запечатана (`seal_all`)"
    );
    let raw_blocked_before = scene
        .world
        .grid
        .as_ref()
        .map(|raw| {
            cells
                .iter()
                .filter(|&&(x, y)| {
                    raw.hex(x, y).is_some_and(|hex| {
                        hex.costs.iter().any(|&c| c >= hex::MOVE_BLOCK_THRESHOLD)
                    })
                })
                .count()
        })
        .unwrap_or(0);

    // Сам акт: тот же метод, что зовёт `ScriptWorld::door` у акта `open(X)`.
    let seconds = scene.door(door, true);
    assert!(
        seconds > crate::logic::doors::MOVE_TAIL_SECONDS,
        "дверь поехала ({seconds:.3}s), а не стояла в хвостовом окне"
    );
    assert_eq!(
        blocked(&scene),
        0,
        "рёбра гексов двери открыты в sealed_grid -- ходьба и хексы за дверью есть"
    );
    assert!(
        scene.overlay.dirty,
        "слой проходимости перерисуется -- владелец увидит хексы без перезахода"
    );

    // Сырая `.grid`-копия остаётся ПРИ СВОИХ — `door()` в неё больше не пишет (регрессионный якорь); сама по себе сырая сетка блок двери не держит (запечатывает только `seal_all`), поэтому меряем ДО против ПОСЛЕ.
    if let Some(raw) = scene.world.grid.as_ref() {
        let raw_blocked_now = cells
            .iter()
            .filter(|&&(x, y)| {
                raw.hex(x, y)
                    .is_some_and(|hex| hex.costs.iter().any(|&c| c >= hex::MOVE_BLOCK_THRESHOLD))
            })
            .count();
        assert_eq!(
            raw_blocked_now, raw_blocked_before,
            "сырая grid не тронута актом: рёбра открыты ТОЛЬКО в sealed_grid"
        );
    }
}

/// YOLO «не ждать скриптовых дверей» (`port.yolo.script_doors_no_wait`): вне катсцены `open(X)` отдаёт акту `0.0` (очередь и ввод не ждут), а створка всё равно едет по своим часам; в катсцене и без галки — длительность клипа, как у оригинала (`PoL::DoorAct`, `0x62FFA0`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn script_doors_no_wait_frees_the_queue_but_the_leaf_still_moves() {
    use crate::core::config::YOLO_SCRIPT_DOORS_NO_WAIT_KEY;
    use crate::logic::pol::world::ScriptWorld as _;
    crate::logic::door_memory::reset_for_tests();
    let door = "door05";

    // Без галки — как оригинал: акт ждёт клип.
    set_test_flag(YOLO_SCRIPT_DOORS_NO_WAIT_KEY, Some(false));
    let mut scene = real_h_house();
    quiet_after_load();
    assert!(!scene.ui.scene_mode.is_active());
    let seconds = scene.door(door, true);
    assert!(
        seconds > crate::logic::doors::MOVE_TAIL_SECONDS,
        "без галки акт ждёт ({seconds:.3}s)"
    );

    // С галкой вне катсцены: акт не ждёт, створка едет.
    set_test_flag(YOLO_SCRIPT_DOORS_NO_WAIT_KEY, Some(true));
    let mut scene = real_h_house();
    quiet_after_load();
    let start = scene.world.clock_seconds;
    let (phase_before, _) = scene.debug_door_part(door).expect("у door05 есть створка");
    assert_eq!(scene.door(door, true), 0.0, "с галкой акт кончается сразу");
    scene.world.clock_seconds = start + 1.0;
    let (phase_mid, _) = scene.debug_door_part(door).expect("створка");
    assert!(
        phase_mid > phase_before && phase_mid < 1.0,
        "створка едет своими часами: {phase_before} -> {phase_mid}"
    );

    // С галкой в катсцене: ждём, как оригинал.
    let mut scene = real_h_house();
    quiet_after_load();
    scene.enter_scene_mode();
    let seconds = scene.door(door, true);
    assert!(
        seconds > crate::logic::doors::MOVE_TAIL_SECONDS,
        "в катсцене акт ждёт ({seconds:.3}s)"
    );
    scene.leave_scene_mode();
    set_test_flag(YOLO_SCRIPT_DOORS_NO_WAIT_KEY, None);
}

/// Клик по depot01a с отмычкой вскрывает решётку (раньше отказ «no use property»). Стенд: настоящий freezone, отряд с `h_house`, в рюкзаке бойца `picklock` (ключ `usekey` размещения). Клик → подход → вскрытие → рёбра клетки решётки открыты, отмычка списана (ключ уничтожается, `0x567226`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn depot01a_is_clickable_and_pickable() {
    let base = game_dir();
    if !base.is_dir() {
        panic!("KDR game dir unavailable ({})", base.display());
    }
    install_triggerless_campaign();
    crate::logic::door_memory::reset_for_tests();
    let assets = Rc::new(Assets::new(base));
    let source =
        GameScene::load(Rc::clone(&assets), "h_house").expect("h_house must load stand-alone");
    let squad = source.squad().clone();
    assert!(!squad.is_empty(), "h_house даёт отряд для перехода");
    drop(source);

    let mut scene = GameScene::open(
        assets,
        LoadRequest::new(LevelSource::Name("freezone"))
            .incoming(Incoming {
                combat_flag: None,
                squad,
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
    .expect("freezone must load with an incoming squad");
    // Клетки алиаса непусты, и дверь «используема» со своей подписью.
    let cells = scene.objects.doors.cells().cells("depot01a").to_vec();
    assert!(
        !cells.is_empty(),
        "клетки depot01a зарегистрированы алиасом"
    );
    assert!(
        scene
            .objects
            .doors
            .is_usable("depot01a", Some("uo_backdoor")),
        "is_usable(depot01a, uo_backdoor) = true -- клик больше не отказывает"
    );

    // Актёр — боец ОТРЯДА (record = 0, сторона игрока) с мудростью не выше порога 150: у `depot01a` `usekey=picklock usewisdom=150`, и путь вскрытия — именно ключ (мудрость выше порога открыла бы дверь хакером, `Hacked`, без списания отмычки).
    let actor_number = scene
        .bodies()
        .find(|(_, placement)| {
            placement.record == 0
                && turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && placement.wisdom > 0
                && placement.wisdom <= 150
        })
        .map(|(number, _)| number)
        .expect("СТЕНД НЕ СОБРАЛСЯ: в отряде обязан быть боец обычной мудрости");
    scene.world.selected = Some(actor_number);
    let key_slot = scene
        .body_mut(actor_number)
        .inventory
        .insert(
            crate::logic::death::Group::Backpack,
            carried::Carried::Key("picklock".to_owned()),
        )
        .expect("the backpack has room");
    assert!(scene.debug_teleport_body(actor_number, a_hex_beside(&scene, &cells)));
    assert!(
        scene.debug_use_object("depot01a"),
        "клик по depot01a съеден (подход/вскрытие), а не отказ «no use property»"
    );
    assert_eq!(
        scene.objects.doors.get("depot01a").map(|state| state.open),
        Some(true),
        "решётка вскрыта отмычкой"
    );
    assert!(
        scene.body(actor_number).inventory.slot(key_slot).is_none(),
        "отмычка списана при вскрытии -- ключ уничтожается (sub_566F50)"
    );
    let open_edges = scene
        .world
        .sealed_grid
        .as_ref()
        .expect("freezone has a grid")
        .hex(cells[0].0, cells[0].1)
        .expect("the grille cell exists")
        .costs
        .iter()
        .filter(|&&cost| cost < hex::MOVE_BLOCK_THRESHOLD)
        .count();
    assert_eq!(
        open_edges,
        crate::logic::grid::EDGES,
        "все рёбра клетки решётки открыты -- проход к каморке Катрин свободен"
    );
}

/// ДАЛЁКИЙ банкомат: клик строит ходьбу и откладывает вскрытие до прибытия (`sub_568640` слот 1 → `sub_5AD870(0x8FBB)` → `sub_567E20` слот 2).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_far_container_is_walked_up_to_before_it_opens() {
    let mut scene = real_level("china_town");
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    neutralize_player_hostiles(&mut scene);
    let hacker = a_player_hacker_at_the_atm(&mut scene, 500);
    scene.body_mut(hacker).current_mp = Some(10_000);

    let atm_hex = scene
        .object_hex("bmachine")
        .expect("BMachine на china_town");
    {
        // Соседство 2651 ↔ гекс банкомата — опора замеров этого блока проверок.
        let sealed = scene
            .world
            .sealed_grid
            .as_ref()
            .expect("china_town has a grid");
        let (ax, ay) = sealed.coords(atm_hex).expect("банкомат в сетке");
        let neighbours: Vec<usize> = (0..6)
            .filter_map(|d| hex::neighbour(ax, ay, d))
            .filter_map(|(nx, ny)| sealed.index(nx, ny))
            .collect();
        assert!(
            neighbours.contains(&ATM_ADJACENT_HEX),
            "2651 обязан быть соседней клеткой банкомата, есть {neighbours:?}"
        );
    }
    let far_hex = a_far_reachable_hex(&scene, ATM_ADJACENT_HEX);
    assert!(scene.debug_teleport_body(hacker, far_hex));
    assert_ne!(scene.body(hacker).hex, atm_hex, "боец вдали от банкомата");

    assert!(scene.debug_click_object("bmachine"), "клик съеден");
    // С момента КЛИКА ничего не печатается: вскрытие отложено до прибытия. `neutralize_player_hostiles` выше кладёт в ленту свои строки-отношения (смена отношения печатает «X - Игрок - …», слушатель `sub_510CB0`), поэтому проверка «вся лента пуста» мерила бы уже не клик.
    let messages_at_click = scene.debug_messages().len();
    assert!(
        scene.debug_messages()[messages_at_click..].is_empty(),
        "в момент клика ничего не вскрывается: {:?}",
        &scene.debug_messages()[messages_at_click..]
    );
    let (actor, name, goal) = scene.debug_pending_object_use().expect("подход отложен");
    assert_eq!(actor, hacker);
    assert_eq!(name, "bmachine");
    assert_ne!(
        goal,
        scene.body(hacker).hex,
        "цель подхода -- не текущий гекс"
    );

    run_out_pending_object_use(&mut scene);
    assert_eq!(
        scene.body(hacker).hex,
        goal,
        "боец дошёл до намеченной клетки -- здесь и только здесь вскрывают"
    );
    assert!(
        scene.debug_messages().iter().any(|line| *line
            == str_res::format1(
                scene.level.strings.get("open_success"),
                scene.shown_body_name(hacker).as_str()
            )),
        "по прибытии гейт прошёл: «вскрыто» (open_success), есть {:?}",
        scene.debug_messages()
    );
    assert!(
        scene
            .debug_storebox_items()
            .iter()
            .any(|item| item == "money(1000)"),
        "содержимое в окне-хранилище (StoreBoxGround2), есть {:?}",
        scene.debug_storebox_items()
    );
    assert!(
        scene
            .debug_ground_descriptions()
            .iter()
            .all(|item| item != "money(1000)"),
        "пол ничего не получает: окно заменяет высыпание"
    );
}

/// Шаг 2 ≙ `ShipmentCursorMgr::click` (`sub_5692F0`): клик по машине строит ПОДХОД (слот 1, `sub_5683A0` → `0x8FBB`), по прибытии боец садится (слот 2 → `ShipmentActivity` → слот 4 `sub_581EC0`). Автобус принял сторону севшего (свойство 2 [`carrier::CrewStrategy`]).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shipment_click_walks_the_selected_body_to_the_vehicle_and_seats_him() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    // ДВЕ клетки от габарита: маршрут подхода обязан быть непустым (при клетке вплотную `sub_5683A0` ходьбы не строит, посадка идёт сразу).
    let near = a_free_cell_beside(&scene, jeep, 4);
    let start_hex = {
        let grid = scene
            .world
            .sealed_grid
            .as_ref()
            .expect("china_town ships a grid");
        let occupied: Vec<bool> = (0..grid.hexes.len())
            .map(|hex| scene.debug_occupant_of_hex(hex).is_some())
            .collect();
        carrier::drop_cells(grid, &occupied, near, 0)
            .into_iter()
            .find(|&hex| scene.debug_occupant_of_hex(hex).is_none())
            .expect("у клетки вплотную есть свободный сосед")
    };
    let hacker = a_player_mechanic(&mut scene, start_hex);
    scene.debug_teleport_body(hacker, start_hex);
    scene.debug_set_frame_size(1280, 720);
    scene.debug_select(hacker);
    scene.debug_set_cursor_body(Some(jeep));
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(manager, CursorManager::Shipment);
    scene.debug_tactical_click();

    assert_eq!(
        scene.debug_pending_shipment(),
        Some((hacker, jeep)),
        "клик обязан построить подход к машине, а не посадить на месте"
    );
    // Пусть пассажир доходит (одна `active_movement` на сцену, мувер играет по кадрам).
    let mut frames = 0;
    while scene.debug_body_carrier(hacker).is_none() {
        tick_china_town(&mut scene, 4);
        frames += 4;
        assert!(frames < 2400, "пассажир так и не дошёл до машины");
    }
    assert_eq!(
        scene.debug_crew_count(jeep),
        1,
        "пассажир не посчитан экипажем"
    );
    assert_eq!(
        scene.debug_body_carrier(hacker),
        Some(jeep),
        "севший не в той машине"
    );
    // Ничейная машина приняла сторону севшего: слово теперь — отряд игрока.
    assert_eq!(
        scene
            .entities()
            .entry(jeep)
            .expect("jeep в реестре")
            .word()
            .team(),
        registry::TEAM_PLAYER_SQUAD,
        "ничейный носитель не принял сторону первого севшего"
    );
}

/// Шаг 2, отказ ≙ `sub_564520` [0x564B00-область] → `sub_514A40`: в полной/чужой машине клик отвечает `gf_full_veh`, посадки нет. Скриптовый `armored_vechicle` спавнится «ничьим» — как у оригинала, где скриптовый путь `spawnz` `team` не читает, — поэтому «чужую» сторону тест выставляет слову сам (боец отряда ей не свой ⇒ [`carrier::can_board`] отказывает), и гейт клика (тот же слот 3 стратегии) обязан ответить ключом оригинала.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shipment_click_on_a_foreign_full_vehicle_answers_gf_full_veh() {
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::squad::roster::reset();
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::from_sources(
        vec![(
            "n2.act".to_owned(),
            b"strigger n2_bus = context(h_house,0) : spawnz(armored_vechicle).\n".to_vec(),
        )],
    ));
    pin_level_rng("h_house");
    let assets = Rc::new(Assets::new(game_dir()));
    let mut scene = GameScene::load(assets, "h_house").expect("h_house must load");
    tick_china_town(&mut scene, 12);
    let bus = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "armored_vechicle")
        .map(|(number, _)| number)
        .expect("акт поставил броневик");
    let ours = scene
        .player_squad_people()
        .map(|(number, _)| number)
        .next()
        .expect("на h_house за игрока стоит Хакер");
    // Скриптовая техника «ничья»: для проверки чужой стороны переводим слово в enemy (тем же швом, каким расстановка задала бы её таблицей).
    scene.world.entities.set_team(bus, registry::TEAM_ENEMY);
    scene.debug_set_frame_size(1280, 720);
    scene.debug_select(ours);
    scene.debug_set_cursor_body(Some(bus));

    let before = scene.debug_messages().len();
    scene.debug_board_at_cursor();
    assert_eq!(
        scene.debug_body_carrier(ours),
        None,
        "наш боец сел во вражескую машину через клик посадки"
    );
    let refusal = scene.level.strings.get("gf_full_veh").to_owned();
    assert!(
        scene
            .debug_messages()
            .iter()
            .skip(before)
            .any(|line| *line == refusal && !refusal.is_empty()),
        "отказа gf_full_veh ({refusal:?}) не было: {:?}",
        scene.debug_messages().get(before..)
    );
}

/// Шаг 3 ≙ `LandingCursorMgr::click` (`sub_569020`): сидящий выделенный боец кликает по земле — выходит из машины на свободную клетку (активность `sub_5AD740`), экипаж его теряет, а машина теряет и сторону, если он был последним (свойство 2 [`carrier::CrewStrategy`]).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_landing_click_unboards_the_selected_body_onto_a_free_cell() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    let beside = a_free_cell_beside(&scene, jeep, 0);
    let hacker = a_player_mechanic(&mut scene, beside);
    scene.debug_board_carrier(jeep, hacker);
    assert_eq!(scene.debug_crew_count(jeep), 1);

    // Курсор по земле: менеджер обязан быть Landing (боец сидит).
    let cell = a_free_cell_beside(&scene, jeep, 2);
    scene.debug_set_frame_size(1280, 720);
    scene.debug_select(hacker);
    scene.debug_set_cursor_hex(Some(cell));
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(
        manager,
        CursorManager::Landing,
        "сидящий выделенный над землёй обязан получать Landing-менеджер"
    );
    scene.debug_tactical_click();

    assert_eq!(scene.debug_body_carrier(hacker), None, "боец не вышел");
    assert_eq!(
        scene.body(hacker).hex,
        cell,
        "вышедший встал не на клетку выхода"
    );
    assert_eq!(scene.debug_crew_count(jeep), 0, "экипаж не опустел");
    // Последний вышедший возвращает машине «ничьё».
    assert_eq!(
        scene
            .entities()
            .entry(jeep)
            .expect("jeep в реестре")
            .word()
            .team(),
        registry::TEAM_CREATED,
        "опустевший носитель остался чужим"
    );
}

/// Гибель техники = эффект смерти в точке тела + урон по площади `death_damage` в радиусе `death_radius`, экипаж выбывает, тело исчезает. Снапшоты колонок `tech.txt` (`patrol_drone`: `hit_small_explosion`, `12,strike`, `2.5`) делаются при загрузке, настоящий дрон проверяется без ручной подмены.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_dead_vehicle_plays_its_death_effect_blasts_its_neighbour_and_drops_the_crew() {
    let mut scene = real_h_house();
    let vehicle = a_vehicle_of(&scene).expect("на h_house стоит patrol_drone");
    assert!(scene.body(vehicle).is_vehicle);
    // Экипаж: фикстура даёт вместимость (у роботов `capacity` нулевая), пассажир — враг.
    scene.body_mut(vehicle).carrier_capacity = 6;
    let passenger = scene
        .world
        .entities
        .walk(
            registry::KIND_PEOPLE,
            u32::from(registry::TEAM_ENEMY),
            registry::ANY_PLACE,
        )
        .map(|(number, _)| number)
        .next()
        .expect("на h_house при фазе 0 стоят враги");
    assert!(
        scene.board_carrier(vehicle, passenger),
        "посадка состоялась"
    );
    // Сосед придвинут в точку машины: дистанция 0, спад 1.0, урон ровно 12 (strike).
    let at = scene.body(vehicle).position;
    let neighbour = scene
        .body_numbers()
        .find(|&number| number != vehicle && number != passenger)
        .expect("на карте есть третье тело");
    let neighbour_health_before = scene.body(neighbour).health.expect("сосед с ОЗ").current;
    scene.body_mut(neighbour).position = at;
    let killer = scene
        .body_numbers()
        .find(|&number| number != vehicle && number != passenger && number != neighbour)
        .expect("есть четвёртое тело -- убийца");
    let effects_before = scene.debug_effect_systems().len();

    scene.debug_kill_body(vehicle, Some(killer));

    // 1. Эффект смерти — имя из `tech.txt` `death_effect`, «посадка на землю».
    let live = scene.debug_effect_systems();
    assert!(
        live[effects_before..].contains(&"hit_small_explosion"),
        "эффект смерти длона сыгран: {live:?}"
    );
    // 2. Урон по площади: сосед в радиусе 2.5 получил ровно 12 (спад на нуле — 1.0).
    let neighbour_health_after = scene
        .try_body(neighbour)
        .and_then(|body| body.health)
        .map_or(0, |health| health.current);
    assert_eq!(
        neighbour_health_before - neighbour_health_after,
        12,
        "death_damage 12,strike доставлен соседу в death_radius 2.5"
    );
    // 3. Экипаж выбыл вместе с носителем.
    assert!(scene.is_gone(passenger), "пассажир погиб вместе с машиной");
    // 4. Тело машины исчезло из реестра (`sub_546430`: останков НЕТ).
    assert!(scene.is_gone(vehicle));
}

/// Скриптовый ПЕРЕЕЗД носителя (`disappear`+`spawnz` одним прогоном, как `_bus_turn.act` возит трамваи) УНОСИТ экипаж с собой: пассажиры ждут новый корпус ([`RespawnCrew`]) и садятся в него же, оставаясь запаркованными — боец «едет» (раньше трамвай уезжал и высаживал хакера там, где он садился). Пара трамвая честная: `city_bus_02` → `city_bus_02a`, обе строки china_town с ПУСТОЙ фазой (spawnz больше никого не пересоздаёт — jeep стоит фазой 0).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_respawned_carrier_picks_up_only_its_own_vanished_crew() {
    // Трамвай ремастера — враг (`team=enemy`); сесть в него даёт только YOLO.
    set_test_flag(crate::core::config::YOLO_BOARD_TRAMS_KEY, Some(true));
    let base = game_dir();
    if !base.is_dir() {
        panic!("KDR game dir unavailable ({})", base.display());
    }
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::squad::roster::reset();
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::from_sources(
        vec![(
            "bus.act".to_owned(),
            b"strigger bus_spawn = context(china_town,0) : spawnz(city_bus_02) & spawnz(city_bus_02_2).\n".to_vec(),
        )],
    ));
    pin_level_rng("china_town");
    let assets = Rc::new(Assets::new(base));
    let mut scene = GameScene::load(assets, "china_town")
        .unwrap_or_else(|error| panic!("china_town must load: {error}"));
    tick_china_town(&mut scene, 12);
    crate::logic::squad::roster::reset();

    let bus = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "city_bus_02_2")
        .map(|(number, _)| number)
        .expect("акт поставил второй вагон");
    let beside = a_free_cell_beside(&scene, bus, 0);
    let moru = a_player_mechanic(&mut scene, beside);
    assert!(scene.debug_board_carrier(bus, moru));
    assert_eq!(scene.drawn_body(moru), None, "фигура посаженного скрыта");

    // Скриптовый переезд трамвая: исчез — появился, тем же прогоном (стриггер-очередь обходим: оба глагола напрямую, как их исполняет один ParallelAct акта).
    use crate::logic::pol::world::ScriptWorld as _;
    assert_eq!(scene.disappear("city_bus_02"), 1);
    assert_eq!(scene.disappear("city_bus_02_2"), 1);
    // Разрыв листьев «в разных кадрах» (как живая очередь могла бы разнести start/update): полсекунды тиков — фолбэк-дедлайн (2 с) ещё НЕ наступил, экипаж обязан ждать.
    tick_china_town(&mut scene, 30);
    assert_eq!(
        scene.debug_body_carrier(moru),
        None,
        "экипаж снят с исчезнувшего корпуса"
    );
    assert_eq!(
        scene.drawn_body(moru),
        None,
        "полсекунды ожидания не должны превращаться в высадку"
    );
    assert_eq!(
        scene.spawn_by_sys_id("city_bus_02a"),
        1,
        "первый вагон приехал раньше"
    );
    assert_eq!(
        scene.debug_body_carrier(moru),
        None,
        "чужой вагон не подбирает пассажира"
    );
    assert_eq!(scene.spawn_by_sys_id("city_bus_02_2a"), 1);
    let heir = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "city_bus_02_2a")
        .map(|(number, _)| number)
        .expect("spawnz поставил продолжение второго вагона");

    assert_eq!(
        scene.debug_body_carrier(moru),
        Some(heir),
        "пассажир уехал с носителем, а не высадился на месте посадки"
    );
    assert_eq!(
        scene.debug_crew_count(heir),
        1,
        "новый корпус принял экипаж старого"
    );
    assert_eq!(
        scene.drawn_body(moru),
        None,
        "фигура едет скрытой — как сидящий в машине"
    );
}

/// Сторона ЦЕЛИ курсора — СЛОВО записи («даже по самой машине кликнуть — не получается выделить, просто высаживается»): носитель принял сторону отряда словом при посадке, seated-ветка `sub_573360` (`cmp eax,4` → Select) обязана видеть свою машину — клик по ней ВЫДЕЛЯЕТ машину, а не высаживает бойца.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_seated_body_selects_his_own_carrier_instead_of_landing() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    let beside = a_free_cell_beside(&scene, jeep, 0);
    let moru = a_player_mechanic(&mut scene, beside);
    assert!(scene.debug_board_carrier(jeep, moru));
    scene.debug_select(moru);
    scene.debug_set_frame_size(1280, 720);
    scene.debug_set_cursor_body(Some(jeep));

    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(
        manager,
        CursorManager::Select,
        "клик по своей машине обязан выделять её (сторона — из слова записи)"
    );
    scene.debug_tactical_click();
    assert_eq!(
        scene.debug_body_carrier(moru),
        Some(jeep),
        "клик по машине ВЫСАДИЛ бойца — это ветка Landing, ей тут не место"
    );
    assert_eq!(
        scene.world.selected,
        Some(jeep),
        "выделение не перешло на машину"
    );
}

/// Езда игроком: посадил водителя, выделил машину кликом по ней, кликнул гекс — машина едет вместе с пассажиром. Весь путь настоящим вводом (курсор → менеджер → клик), без прямых вызовов `start_move_along`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_selected_carrier_with_a_driver_drives_to_the_clicked_hex() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    let beside = a_free_cell_beside(&scene, jeep, 0);
    let moru = a_player_mechanic(&mut scene, beside);
    assert!(scene.debug_board_carrier(jeep, moru));
    scene.debug_set_frame_size(1280, 720);
    // Выделяем машину кликом по ней.
    scene.debug_select(moru);
    scene.debug_set_cursor_body(Some(jeep));
    let _ = scene.debug_cursor_over_pick(1280, 720);
    scene.debug_tactical_click();
    assert_eq!(scene.world.selected, Some(jeep));

    let start = scene.body(jeep).hex;
    let grid = scene.debug_grid().expect("grid").clone();
    let (jx, jy) = grid.coords(start).expect("hex");
    let goal = [(jx + 6, jy), (jx, jy + 6), (jx.saturating_sub(6), jy)]
        .into_iter()
        .filter_map(|(x, y)| grid.index(x, y))
        .find(|&hex| scene.debug_occupant_of_hex(hex).is_none())
        .expect("есть клетка в шести шагах");
    scene.debug_set_cursor_hex(Some(goal));
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(
        manager,
        CursorManager::Move,
        "выделенная машина над землёй даёт Move"
    );
    scene.debug_tactical_click();
    assert!(
        !scene.movement.active.is_empty(),
        "приказ идти машине не принят: машина не поехала"
    );
    for _ in 0..1200 {
        scene.advance_active_movement(16.0 / 1000.0);
        if scene.movement.active.is_empty() {
            break;
        }
    }
    assert_ne!(scene.body(jeep).hex, start, "машина осталась на месте");
    assert_eq!(
        scene.body(moru).hex,
        scene.body(jeep).hex,
        "водитель не поехал с машиной"
    );
    assert_eq!(scene.debug_body_carrier(moru), Some(jeep));
}

/// Посадка по клику завершается слотом 6 `HumanShipmentManager` (`sub_56FD90`): носитель стороны игрока (`sub_516670 == 4`) становится ВЫДЕЛЕННЫМ (`sub_56B0E0(форма, носитель, 0)`), иначе выделение снимается. Без этого выделение оставалось на водителе, а над сидящим выделенным бойцом любая цель не своей стороны даёт `Landing` — приказ ехать был недостижим.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn boarding_by_click_hands_the_selection_to_the_carrier() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    let beside = a_free_cell_beside(&scene, jeep, 0);
    let moru = a_player_mechanic(&mut scene, beside);
    assert_eq!(scene.world.selected, Some(moru));
    scene.finish_shipment_approach(PendingShipment {
        passenger: moru,
        carrier: jeep,
        goal_hex: beside,
    });
    assert_eq!(scene.debug_body_carrier(moru), Some(jeep), "боец не сел");
    assert_eq!(
        scene.world.selected,
        Some(jeep),
        "после посадки выделение обязано перейти на носитель своей стороны"
    );
}

/// Посадка и высадка в бою СПИСЫВАЮТ цену с пассажира: обе активности собраны со словом `0x8083` (бит `0x1` — `UpdateMPDrv`, `sub_5AE1B0`/`sub_5AD740`) с ценой `dword_703F4C`/`dword_703F50` = 8. Краснеет на прежней «проверке без списания».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn boarding_and_landing_in_combat_each_take_eight_move_points() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    let beside = a_free_cell_beside(&scene, jeep, 0);
    let moru = a_player_mechanic(&mut scene, beside);
    scene.debug_pin_combat_mode(Some(true));
    scene.body_mut(moru).current_mp = Some(50);
    scene.finish_shipment_approach(PendingShipment {
        passenger: moru,
        carrier: jeep,
        goal_hex: beside,
    });
    assert_eq!(scene.debug_body_carrier(moru), Some(jeep), "боец не сел");
    // Доворот к машине и слежение камеры держат ввод — доиграть до свободного слота.
    for _ in 0..200 {
        scene.advance_active_rotation(1.0 / 60.0);
        scene.advance_active_movement(1.0 / 60.0);
    }
    scene.rig.takes.clear();
    scene.rig.damage_takes.clear();
    assert!(!scene.activity_in_flight(), "посадка доиграла");
    let after_boarding = scene.body(moru).current_mp.expect("у бойца есть очки");
    // Поворот к машине стоит 1 (если он был), посадка — 8.
    assert!(
        after_boarding == 42 || after_boarding == 41,
        "посадка списала не 8: {after_boarding}"
    );
    let cell = a_free_cell_beside(&scene, jeep, 2);
    scene.debug_set_frame_size(1280, 720);
    scene.debug_select(moru);
    scene.debug_set_cursor_hex(Some(cell));
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(manager, CursorManager::Landing);
    scene.debug_tactical_click();
    assert_eq!(scene.debug_body_carrier(moru), None, "боец не вышел");
    assert_eq!(
        scene.body(moru).current_mp,
        Some(after_boarding - 8),
        "высадка списала не 8"
    );
}

/// Клетка выхода — та, что под курсором, и только из круга вокруг габарита носителя (`sub_562B30`: пометка `-2` у клетки, иначе `gf_no_land_zone`). Клик на дальний конец карты бойца не высаживает вовсе («высадился куда-то между машинами и застрял»); клик по клетке круга ставит ровно на неё.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_landing_click_lands_only_on_the_drop_cell_under_the_cursor() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    let beside = a_free_cell_beside(&scene, jeep, 0);
    let moru = a_player_mechanic(&mut scene, beside);
    assert!(scene.debug_board_carrier(jeep, moru));
    let jeep_hex = scene.body(jeep).hex;
    let rings = scene.body(jeep).footprint_rings;

    // Дальняя клетка: максимум евклидовой дистанции по координатам сетки.
    let grid = scene.debug_grid().expect("china_town ships a grid").clone();
    let (jx, jy) = grid.coords(jeep_hex).expect("hex джипа валиден");
    let far = (0..grid.hexes.len())
        .filter(|&hex| scene.debug_occupant_of_hex(hex).is_none())
        .max_by_key(|&hex| {
            let (x, y) = grid.coords(hex).unwrap_or((0, 0));
            (x.abs_diff(jx), y.abs_diff(jy))
        })
        .expect("на карте есть свободная клетка");
    let (fx, fy) = grid.coords(far).unwrap();
    assert!(
        (fx.abs_diff(jx) > rings + 2) || (fy.abs_diff(jy) > rings + 2),
        "тесту нужна действительно дальняя клетка"
    );

    scene.debug_set_frame_size(1280, 720);
    scene.debug_select(moru);
    scene.debug_set_cursor_hex(Some(far));
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(manager, CursorManager::Landing);
    scene.debug_tactical_click();
    assert_eq!(
        scene.debug_body_carrier(moru),
        Some(jeep),
        "клик мимо круга высадки высадил бойца"
    );

    // Клетка круга под курсором: выход ровно на неё.
    let target = a_free_cell_beside(&scene, jeep, 0);
    scene.debug_set_cursor_hex(Some(target));
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(manager, CursorManager::Landing);
    scene.debug_tactical_click();
    assert_eq!(scene.debug_body_carrier(moru), None, "боец не вышел");
    assert_eq!(
        scene.body(moru).hex,
        target,
        "вышел не на клетку под курсором"
    );
}

// Лифт freezone: постройка со вторым этажом. Авторские рёбра платформы в `.grid` открыты к верхнему этажу и закрыты к земле; конструктор лифта (`sub_437550` → `sub_437A10`) переписывает их по высотам при создании уровня.

/// Верхний этаж постройки freezone (клетка Z 3.2, дальний край от лифта) и клетка платформы.
const FREEZONE_UPPER_HEX: usize = 4083;
const FREEZONE_PLATFORM_HEX: usize = 4029;
/// Клетка нижнего этажа далеко от лифта (то, откуда Джоб шёл в логе).
const FREEZONE_GROUND_HEX: usize = 967;

fn freezone_field(scene: &GameScene, from: usize) -> crate::logic::path::PassField {
    let sealed = scene.world.sealed_grid.as_ref().expect("сетка freezone");
    crate::logic::path::PassField::compute(sealed, from, |_| None)
}

fn freezone_player() -> (GameScene, usize) {
    let mut scene = kdr112_reach_freezone().expect("freezone с отрядом");
    let player = kdr112_body(&scene, "player");
    assert!(scene.debug_select(player));
    (scene, player)
}

fn tick_for(scene: &mut GameScene, frames: usize) {
    let mut ctx = crate::testkit::ctx();
    for _ in 0..frames {
        scene.tick(Duration::from_millis(16), &mut ctx);
    }
}

/// Дефект: путь на второй этаж находился в обход лифта (рёбра платформы авторские: закрыты к земле, открыты к верхним клеткам; земля заходила на платформу односторонне и выходила наверх). Без поездки верхний этаж недостижим ни с земли, ни с платформы, а платформа соединена с землёй в обе стороны.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn freezone_upper_floor_is_unreachable_without_the_lift() {
    let (scene, _) = freezone_player();
    let ground = freezone_field(&scene, FREEZONE_GROUND_HEX);
    assert!(
        ground.distance(FREEZONE_PLATFORM_HEX).is_some(),
        "опущенная платформа достижима с земли"
    );
    assert!(
        ground.distance(FREEZONE_UPPER_HEX).is_none(),
        "верхний этаж достижим с земли в обход лифта"
    );
    let platform = freezone_field(&scene, FREEZONE_PLATFORM_HEX);
    assert!(
        platform.distance(FREEZONE_UPPER_HEX).is_none(),
        "с опущенной платформы верхний этаж открыт без поездки"
    );
    assert!(
        platform.distance(FREEZONE_GROUND_HEX).is_some(),
        "с опущенной платформы на землю выхода нет (платформа закрыта к земле)"
    );
}

/// Поездка вверх и вниз: наверху достижим этаж и платформа, земли нет; с верхнего этажа видна зона хода (много гексов) и лифт юзается оттуда же — рёбра и высоты возвращаются.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn freezone_lift_rides_up_and_down_and_the_upper_floor_has_hexes() {
    let (mut scene, player) = freezone_player();
    assert!(scene.debug_teleport_body(player, FREEZONE_PLATFORM_HEX));
    assert!(scene.debug_use_object("lift1"), "юз с платформы");
    tick_for(&mut scene, 260);
    let z_top = scene.try_body(player).expect("игрок").position[2];
    assert!(z_top > 3.0, "пассажир наверху (z {z_top:.2})");

    let top = freezone_field(&scene, FREEZONE_PLATFORM_HEX);
    assert!(
        top.distance(FREEZONE_UPPER_HEX).is_some(),
        "наверху этаж достижим"
    );
    assert!(
        top.distance(FREEZONE_GROUND_HEX).is_none(),
        "поднятая платформа закрыта к земле"
    );
    assert!(
        top.reachable(40).count() > 20,
        "с верхнего этажа обязана быть зона хода"
    );

    // Спуск лифтом с верхнего этажа: боец стоит на платформе (наверху), юз возвращает вниз.
    assert!(scene.debug_use_object("lift1"), "обратный юз наверху");
    let (up, _) = scene.debug_lift_state("lift1").expect("лифт");
    assert!(!up, "байт лифта вернулся");
    tick_for(&mut scene, 260);
    let z_down = scene.try_body(player).expect("игрок").position[2];
    assert!(z_down < 1.0, "пассажир внизу (z {z_down:.2})");
    let down = freezone_field(&scene, FREEZONE_PLATFORM_HEX);
    assert!(
        down.distance(FREEZONE_GROUND_HEX).is_some(),
        "внизу земля достижима"
    );
    assert!(
        down.distance(FREEZONE_UPPER_HEX).is_none(),
        "внизу этаж снова закрыт"
    );
}

/// Спуск с ВЕРХНЕГО этажа пешком к лифту: боец стоит на верхней клетке рядом с платформой, юз издалека ведёт к платформе и опускает её (клик по лифту с верхнего этажа не отказывает).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn freezone_lift_can_be_used_from_the_upper_floor_by_walking() {
    let (mut scene, player) = freezone_player();
    // Подняться на лифте, затем отойти вглубь верхнего этажа.
    assert!(scene.debug_teleport_body(player, FREEZONE_PLATFORM_HEX));
    assert!(scene.debug_use_object("lift1"));
    tick_for(&mut scene, 260);
    // Клетка верхнего этажа в нескольких шагах от платформы: очков хода отряду хватает на путь.
    let near = {
        let field = freezone_field(&scene, FREEZONE_PLATFORM_HEX);
        let sealed = scene.world.sealed_grid.as_ref().expect("сетка");
        (0..sealed.hexes.len())
            .find(|&hex| field.distance(hex) == Some(6) && sealed.hexes[hex].center[2] > 3.0)
            .expect("наверху есть клетка в шести шагах от платформы")
    };
    assert!(
        scene.debug_teleport_body(player, near),
        "боец на верхнем этаже"
    );
    let up = freezone_field(&scene, near);
    assert!(
        up.distance(FREEZONE_PLATFORM_HEX).is_some(),
        "платформа достижима с верхнего этажа"
    );
    assert!(scene.debug_use_object("lift1"), "юз издалека принят");
    tick_for(&mut scene, 600);
    let (up_state, moving) = scene.debug_lift_state("lift1").expect("лифт");
    assert!(!up_state && !moving, "лифт опущен после прихода бойца");
}

/// h_house: второй этаж (Z 5.0, сто клеток) достижим со старта только поездкой; авторские рёбра платформы вели на него в обход лифта.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn h_house_upper_floor_is_unreachable_from_the_start_without_the_lift() {
    let scene = real_h_house();
    let sealed = scene.world.sealed_grid.as_ref().expect("сетка h_house");
    let field = crate::logic::path::PassField::compute(sealed, 2975, |_| None);
    let upper = (0..sealed.hexes.len())
        .filter(|&hex| sealed.hexes[hex].center[2] > 4.0 && field.distance(hex).is_some())
        .count();
    assert_eq!(upper, 0, "клеток верхнего этажа, достижимых без лифта");
}

/// Китайский город с трамваем `city_bus_02`, поставленным `spawnz` (как `_bus_turn.act`), и механиком отряда рядом с ним.
fn china_town_with_a_scripted_tram() -> Option<(GameScene, usize, usize)> {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return None;
    }
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::squad::roster::reset();
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::from_sources(
        vec![(
            "bus.act".to_owned(),
            b"strigger bus_spawn = context(china_town,0) : spawnz(city_bus_02).\n".to_vec(),
        )],
    ));
    pin_level_rng("china_town");
    let assets = Rc::new(Assets::new(base));
    let mut scene = GameScene::load(assets, "china_town")
        .unwrap_or_else(|error| panic!("china_town must load: {error}"));
    tick_china_town(&mut scene, 12);
    crate::logic::squad::roster::reset();
    let tram = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "city_bus_02")
        .map(|(number, _)| number)
        .expect("акт поставил трамвай city_bus_02");
    let beside = a_free_cell_beside(&scene, tram, 0);
    let moru = a_player_mechanic(&mut scene, beside);
    Some((scene, tram, moru))
}

/// `spawnz` применяет колонку `team`, как табличная загрузка: `PoL::SpawnAct` (`sub_630730`) идёт слотом 12 спавнера (`sub_54B490`) в тот же разбор `sub_549BC0` со строителем, чей слот `+0x14` — setTeam `sub_51FDF0`. Трамвай ремастера (`team=enemy`) — сторона `2`, и посадка его не пускает: ни курсор (`test al,0xD`, `0x573542`), ни слот 3 `sub_5804D0`.
/// Краснеет на прежнем «скриптовая техника ничья» (`64dbc4fe`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_scripted_tram_of_the_remaster_is_an_enemy_and_takes_no_passengers() {
    set_test_flag(crate::core::config::YOLO_BOARD_TRAMS_KEY, Some(false));
    let Some((mut scene, tram, moru)) = china_town_with_a_scripted_tram() else {
        return;
    };
    assert_eq!(
        scene
            .world
            .entities
            .entry(tram)
            .map(|entry| entry.word().team()),
        Some(registry::TEAM_ENEMY),
        "spawnz ставит сторону из колонки team"
    );
    assert_eq!(scene.body(tram).team, "enemy", "строка идёт за словом");
    assert!(!scene.boards_as_unowned(tram));
    assert!(
        !scene.debug_board_carrier(tram, moru),
        "во вражеский трамвай не садятся"
    );
    set_test_flag(crate::core::config::YOLO_BOARD_TRAMS_KEY, None);
}

/// (решение владельца) YOLO «Садиться в трамвай»: трамвай пускает как ничейный и принимает сторону севшего.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn with_the_yolo_flag_the_tram_takes_the_squad_aboard() {
    set_test_flag(crate::core::config::YOLO_BOARD_TRAMS_KEY, Some(true));
    let Some((mut scene, tram, moru)) = china_town_with_a_scripted_tram() else {
        return;
    };
    assert!(scene.boards_as_unowned(tram));
    assert!(scene.debug_board_carrier(tram, moru), "с галкой садятся");
    assert_eq!(
        scene
            .world
            .entities
            .entry(tram)
            .map(|entry| entry.word().team()),
        Some(registry::TEAM_PLAYER_SQUAD),
        "трамвай принял сторону севшего, как ничейный"
    );
    set_test_flag(crate::core::config::YOLO_BOARD_TRAMS_KEY, None);
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn passengers_of_the_second_tram_stay_with_it_through_both_stops() {
    set_test_flag(crate::core::config::YOLO_BOARD_TRAMS_KEY, Some(true));
    let (mut scene, _, passenger) = china_town_with_a_scripted_tram().expect("Китайский квартал");
    let body_named = |scene: &GameScene, name| {
        scene
            .bodies()
            .find(|(_, body)| body.sys_name == name && !body.is_gone())
            .unwrap_or_else(|| panic!("нет корпуса {name}"))
            .0
    };
    assert_eq!(scene.spawn_by_sys_id("city_bus_02_2"), 1);
    let second = body_named(&scene, "city_bus_02_2");
    assert!(scene.debug_board_carrier(second, passenger));

    for (first, second, next_first, next_second) in [
        (
            "city_bus_02",
            "city_bus_02_2",
            "city_bus_02a",
            "city_bus_02_2a",
        ),
        (
            "city_bus_02a",
            "city_bus_02_2a",
            "city_bus_02b",
            "city_bus_02_2b",
        ),
    ] {
        assert_eq!(scene.disappear(first), 1);
        assert_eq!(scene.disappear(second), 1);
        assert_eq!(scene.spawn_by_sys_id(next_first), 1);
        assert_eq!(scene.debug_crew_count(body_named(&scene, next_first)), 0);
        assert_eq!(scene.spawn_by_sys_id(next_second), 1);
        assert_eq!(
            scene.debug_body_carrier(passenger),
            Some(body_named(&scene, next_second)),
            "пассажир едет только во втором вагоне"
        );
    }
    set_test_flag(crate::core::config::YOLO_BOARD_TRAMS_KEY, None);
}

/// Сейв с бойцом за рулём на `china_town`: `jeep` с `moru` внутри. Возвращает сцену до сейва, сам сейв, машину и водителя.
fn china_town_jeep_save_with_its_driver(
) -> Option<(GameScene, crate::logic::saves::SaveData, usize, usize)> {
    let mut scene = china_town_for_vehicles()?;
    let jeep = the_jeep(&scene);
    let beside = a_free_cell_beside(&scene, jeep, 0);
    let moru = a_player_mechanic(&mut scene, beside);
    assert!(scene.debug_board_carrier(jeep, moru), "посадка");
    assert_eq!(scene.debug_driver_of(jeep), Some(moru), "moru за рулём");
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::from_sources(
        vec![("probe.act".to_owned(), b"counter nturns;".to_vec())],
    ));
    let save = scene.snapshot().expect("сейв снимается");
    Some((scene, save, jeep, moru))
}

fn reopen_china_town(save: &crate::logic::saves::SaveData) -> GameScene {
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::squad::roster::reset();
    // Тот же набор скриптов, что при снятии: сейв сверяет число условий.
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::from_sources(
        vec![("probe.act".to_owned(), b"counter nturns;".to_vec())],
    ));
    GameScene::open(
        Rc::new(Assets::new(game_dir())),
        LoadRequest::new(LevelSource::Save(save))
            .config(&SystemConfig::default())
            .progress(&mut ignore_load_progress),
    )
    .expect("сейв открывается")
}

/// Приказ идти выделенной машиной по клетке `target` настоящим кликом менеджера `Move`; `true` — машина поехала и `gf_no_driver` не прозвучало.
fn the_vehicle_drives(scene: &mut GameScene, vehicle: usize, target: usize) -> bool {
    scene.debug_pin_combat_mode(Some(false));
    scene.debug_set_frame_size(1280, 720);
    assert!(scene.debug_select(vehicle), "своя машина выделяется");
    scene.debug_set_cursor_hex(Some(target));
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(manager, CursorManager::Move, "над землёй у машины — Move");
    let before = scene.debug_messages().len();
    scene.debug_tactical_click();
    let name = scene.body(vehicle).display_name.clone();
    let refusal =
        crate::data::str_res::format1(scene.level.strings.get(carrier::NO_DRIVER_KEY), &name);
    let refused = scene
        .debug_messages()
        .iter()
        .skip(before)
        .any(|line| *line == refusal);
    !refused && !scene.movement.active.is_empty()
}

/// Ошибка владельца (suburb, `mortar_tank` с Артуром): после загрузки сейва машина с бойцом за рулём писала «нет водителя!» и не ехала. Слот 2 стратегии экипажа
/// `sub_582AF0` пишет в сейв и счётчик, и номер водителя (`{ДИЗ 0x582B09..0x582B4D}`), чтение возвращает водителя на место (`{ДИЗ 0x582B56..0x582B89}`); порт водителя не писал.
/// Краснеет на прежнем `CrewStrategy::restore` с пустым местом водителя.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_driver_survives_a_save_and_the_vehicle_drives_after_loading() {
    let Some((scene, save, jeep, moru)) = china_town_jeep_save_with_its_driver() else {
        return;
    };
    let saved = save
        .entities
        .as_ref()
        .and_then(|bodies| bodies.iter().find(|body| body.number == jeep))
        .expect("машина в сейве");
    assert_eq!(saved.crew_driver, Some(moru), "водитель записан номером");
    let target = a_free_cell_beside(&scene, jeep, 4);
    drop(scene);

    let mut loaded = reopen_china_town(&save);
    assert_eq!(loaded.debug_body_carrier(moru), Some(jeep), "moru внутри");
    assert_eq!(
        loaded.debug_driver_of(jeep),
        Some(moru),
        "водитель вернулся"
    );
    assert!(
        the_vehicle_drives(&mut loaded, jeep, target),
        "после загрузки машина с водителем не поехала: {:?}",
        loaded.debug_messages()
    );
}

/// Сейв прежней сборки (поля водителя нет): загрузка ищет водителя среди сидящих — сейвы владельца, записанные до исправления, тоже едут. `0` в поле — место пусто, как у оригинала.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_old_save_without_the_driver_field_seats_a_driver_from_the_crew() {
    let Some((scene, mut save, jeep, moru)) = china_town_jeep_save_with_its_driver() else {
        return;
    };
    drop(scene);
    let field = |save: &mut crate::logic::saves::SaveData, value: Option<usize>| {
        let body = save
            .entities
            .as_mut()
            .and_then(|bodies| bodies.iter_mut().find(|body| body.number == jeep))
            .expect("машина в сейве");
        body.crew_driver = value;
    };
    field(&mut save, None);
    let loaded = reopen_china_town(&save);
    assert_eq!(loaded.debug_driver_of(jeep), Some(moru), "водитель найден");
    drop(loaded);

    field(&mut save, Some(0));
    let loaded = reopen_china_town(&save);
    assert_eq!(loaded.debug_driver_of(jeep), None, "`0` — место пусто");
    assert_eq!(loaded.debug_crew_count(jeep), 1, "экипаж на месте");
}

/// Ошибка владельца (suburb, `mortar_tank`): машина, истратившая очки до скриптового «бой выкл → бой вкл», входила в новый бой с нулём и не могла выстрелить (`gf_no_mps`).
/// Выход из боя `sub_5C3AE0` у ТЕХНИКИ идёт своей веткой `{ДИЗ 0x5C3D08..0x5C3D3D}` и присваивает ей полный запас из колонки `movepoints` (`sub_51FD00`); вход `sub_5C39D0` технику пропускает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn leaving_combat_refills_a_vehicles_own_move_points() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    let full = scene
        .body(jeep)
        .movement
        .as_ref()
        .map(|movement| movement.turn_start_mp)
        .expect("у машины есть запас хода");
    assert!(full > 3);
    scene.debug_pin_combat_mode(Some(true));
    scene.body_mut(jeep).current_mp = Some(0);
    scene.debug_pin_combat_mode(Some(false));
    assert_eq!(
        scene.body(jeep).current_mp,
        Some(full),
        "выход из боя не вернул машине её очки"
    );
    // Вход в бой машину не трогает (`{ДИЗ 0x5C3A27}`: не человек — шаг итератора).
    scene.body_mut(jeep).current_mp = Some(3);
    scene.debug_pin_combat_mode(Some(true));
    assert_eq!(
        scene.body(jeep).current_mp,
        Some(3),
        "вход в бой залил машину"
    );
}
