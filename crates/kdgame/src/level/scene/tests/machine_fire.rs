//! Тесты сцены: выстрел техники — трассер из строки `tech.txt`, шанс попадания машины, клипы.

use super::*;

/// Первая пара «машина — тело», на которой подсказка выстрела отвечает (линия открыта, ОД хватает): `(стрелок, цель, вероятность, дистанция)`. Цель дальше дальности машины (`sub_5283B0`, код `4`) — машина ставится вплотную к ней: дрону с дальностью 5 на месте загрузки не достать никого.
fn priced_pair(scene: &mut GameScene, tech: &str) -> Option<(usize, usize, i32, f32)> {
    let machines: Vec<usize> = scene
        .bodies()
        .filter(|(_, p)| p.sys_name == tech && p.health.is_some())
        .map(|(i, _)| i)
        .collect();
    let targets: Vec<usize> = scene
        .bodies()
        .filter(|(_, p)| !p.is_vehicle && p.health.is_some())
        .map(|(i, _)| i)
        .collect();
    for &machine in &machines {
        scene.body_mut(machine).current_mp = Some(500);
        for &target in &targets {
            if matches!(
                scene.price_shot(machine, target),
                Err(ShotProbeRefusal::OutOfRange)
            ) {
                scene.debug_teleport_body_beside(machine, target);
            }
            if let Ok(probe) = scene.price_shot(machine, target) {
                return Some((machine, target, probe.accuracy_percent, probe.distance));
            }
        }
    }
    None
}

/// 2: вероятность попадания машины — колонка `accuracy` её строки `tech.txt` ({ПСК sub_5B7360}: `sub_52E700(entity, sub_515D10(stats))`, `stats+80`), а не формула человека с конусом `0` оружия, дававшим 100% на любой дальности.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_machine_hits_with_its_own_tech_accuracy_not_a_hundred_percent() {
    for (tech, level, expected) in [
        ("cyber_spider", "cityhall", 60),
        ("patrol_drone", "redhot", 80),
    ] {
        let mut scene = real_level(level);
        let (machine, _, percent, distance) = priced_pair(&mut scene, tech)
            .unwrap_or_else(|| panic!("{tech} на {level} видит хоть одну цель"));
        assert_eq!(
            percent, expected,
            "{tech} на {distance:.1} единицах: точность машины — колонка accuracy, не 100"
        );
        // Электричество снимает канал точности и у машины ({ПСК sub_526B50}).
        scene.body_mut(machine).stun.accuracy_loss = 15;
        let (_, _, drained, _) = priced_pair(&mut scene, tech).expect("пара осталась");
        assert_eq!(
            drained,
            expected - 15,
            "{tech}: канал точности машины тоже падает"
        );
    }
}

/// Точность машины не зависит от дальности: у оригинала её нет в формуле машины ({ПСК sub_5B7360}).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_machine_accuracy_does_not_fall_with_distance() {
    let mut scene = real_level("cityhall");
    let machines: Vec<usize> = scene
        .bodies()
        .filter(|(_, p)| p.sys_name == "cyber_spider" && p.health.is_some())
        .map(|(i, _)| i)
        .collect();
    let targets: Vec<usize> = scene
        .bodies()
        .filter(|(_, p)| !p.is_vehicle && p.health.is_some())
        .map(|(i, _)| i)
        .collect();
    let mut seen = std::collections::BTreeSet::new();
    for &machine in &machines {
        scene.body_mut(machine).current_mp = Some(500);
        for &target in &targets {
            if let Ok(probe) = scene.price_shot(machine, target) {
                seen.insert(probe.accuracy_percent);
            }
        }
    }
    assert_eq!(seen.len(), 1, "у всех дальностей одна точность: {seen:?}");
    assert!(!seen.contains(&100), "машина не бьёт без промаха: {seen:?}");
}

/// 1: трассер машины — колонка `trace_effect` её строки `tech.txt` (`trace_lightning` у дрона, `trace_fat_orange` у паука); без неё выстрел техники шёл без видимого луча.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_machine_shot_carries_the_tracer_of_its_tech_row() {
    for (tech, level, tracer) in [
        ("patrol_drone", "redhot", "trace_lightning"),
        ("cyber_spider", "cityhall", "trace_fat_orange"),
    ] {
        let mut scene = real_level(level);
        let (machine, target, _, _) = priced_pair(&mut scene, tech).expect("пара");
        assert!(scene.fire_between(machine, target), "{tech} начал выстрел");
        let queued = scene
            .inflight
            .shot
            .as_ref()
            .map(|shot| shot.trace_effect.clone())
            .expect("выстрел поставлен");
        assert_eq!(queued, tracer, "{tech}");
    }
}

/// Прогнать начатый выстрел до конца (как `line_of_fire.rs`): часы идут по сроку активности.
fn finish_shot(scene: &mut GameScene) {
    let dt = 1.0 / 30.0;
    for _ in 0..4096 {
        let Some(shot) = scene.inflight.shot.as_ref() else {
            return;
        };
        let deadline = shot.activity.deadline();
        scene.world.clock_seconds = scene.world.clock_seconds.max(deadline) + dt;
        scene.advance_active_shot(dt);
        while scene.take_shot_action().is_some() {}
    }
    panic!("выстрел не кончился");
}

/// Пауки и живые цели-люди уровня.
fn spiders_and_targets(scene: &GameScene) -> (Vec<usize>, Vec<usize>) {
    let spiders = scene
        .bodies()
        .filter(|(_, p)| p.sys_name == "cyber_spider" && p.health.is_some())
        .map(|(i, _)| i)
        .collect();
    let targets = scene
        .bodies()
        .filter(|(_, p)| !p.is_vehicle && p.health.is_some())
        .map(|(i, _)| i)
        .collect();
    (spiders, targets)
}

/// {ДИЗ sub_512240} Остаток патронов машины стартует колонкой `shots` её строки `tech.txt` (`VehicleContext[17] = tech[+0x68]`): `cyber_spider` — 50; у человека счёта нет.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_machine_starts_with_the_shots_of_its_tech_row() {
    let scene = real_level("cityhall");
    let spider = scene
        .bodies()
        .find(|(_, p)| p.sys_name == "cyber_spider")
        .map(|(number, _)| number)
        .expect("на cityhall есть cyber_spider");
    assert_eq!(scene.debug_machine_ammo(spider), Some(50));
    assert!(scene
        .bodies()
        .filter(|(_, p)| !p.is_vehicle)
        .all(|(number, _)| scene.debug_machine_ammo(number).is_none()));
}

/// {ДИЗ sub_5BA800 → AmmoDec} каждая вылетевшая пуля снимает один патрон; {ДИЗ sub_5BABF0} спуск несёт `min(quality, остаток)`: пустая машина не стреляет вовсе, на остатке в два патрона четырёхпульный паук даёт две пули.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_machine_spends_one_round_per_bullet_and_stops_when_empty() {
    let mut scene = real_level("cityhall");
    let (spiders, targets) = spiders_and_targets(&scene);
    // Первая пара, у которой выстрел доходит до пуль (линия огня открыта).
    let mut spent_pair = None;
    'pairs: for &machine in &spiders {
        for &target in &targets {
            scene.body_mut(machine).current_mp = Some(500);
            scene.debug_set_tech_ammo(machine, 2);
            if !scene.fire_between(machine, target) {
                continue;
            }
            let rounds = scene
                .inflight
                .shot
                .as_ref()
                .map(|shot| shot.activity.manager.bullets_left)
                .expect("выстрел поставлен");
            assert_eq!(rounds, 2, "min(quality 4, остаток 2)");
            finish_shot(&mut scene);
            if scene.debug_machine_ammo(machine) == Some(0) {
                spent_pair = Some((machine, target));
                break 'pairs;
            }
        }
    }
    let (machine, target) = spent_pair.expect("хоть один выстрел паука долетел до пуль");

    // Пусто: отказ без трат (`sub_5283B0` код 1) и для игрока, и для ИИ.
    scene.body_mut(machine).current_mp = Some(500);
    assert!(
        !scene.fire_between(machine, target),
        "пустая машина не стреляет"
    );
    assert!(scene.inflight.shot.is_none());
    assert!(
        !scene.ai_can_fire(machine, target),
        "ИИ не выбирает такой выстрел"
    );
}

/// {ДИЗ sub_5BA440} Слот 2 игрока эффектов играет вспышку дула на каждой пуле: у машины — колонка `flash_effect` её строки `tech.txt` (`cyber_spider` — `flash_large_flame`), у человека — `flash_effect_name` ствола.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_machine_plays_the_muzzle_flash_of_its_tech_row() {
    let mut scene = real_level("cityhall");
    let (spiders, targets) = spiders_and_targets(&scene);
    let dt = 1.0 / 30.0;
    let mut seen = false;
    'pairs: for &machine in &spiders {
        for &target in &targets {
            scene.body_mut(machine).current_mp = Some(500);
            if !scene.fire_between(machine, target) {
                continue;
            }
            let queued = scene
                .inflight
                .shot
                .as_ref()
                .map(|shot| shot.flash_effect.clone())
                .expect("выстрел поставлен");
            assert_eq!(queued, "flash_large_flame");
            // Вспышка короткоживущая: ловим её по ходу выстрела, а не после.
            for _ in 0..4096 {
                let Some(shot) = scene.inflight.shot.as_ref() else {
                    break;
                };
                let deadline = shot.activity.deadline();
                scene.world.clock_seconds = scene.world.clock_seconds.max(deadline) + dt;
                scene.advance_active_shot(dt);
                while scene.take_shot_action().is_some() {}
                seen |= scene
                    .audio
                    .effects
                    .live_systems()
                    .contains(&"flash_large_flame");
            }
            if seen {
                break 'pairs;
            }
        }
    }
    assert!(
        scene.world_is_drawn(),
        "мир нарисован: иначе вспышки нет по построению"
    );
    assert!(seen, "вспышка дула сыграна хоть раз за выстрел");
}

/// Дальность машины — `sub_5283B0`, код `4` (`aiu_out_of_rng`): `sqrt(dx² + dy²) <= range` строки `tech.txt` (`patrol_drone` — `5.5`, целым `5`). Живая проверка владельца 2026-10-09: дрон без этой проверки бил шоком через полкарты (`redhot` 11–20 единиц, `china_town` до 64). Отказ одинаков для клика, подсказки и ИИ; вплотную тот же дрон до цели достаёт.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_machine_does_not_shoot_beyond_its_tech_range() {
    let mut scene = real_level("redhot");
    let drone = scene
        .bodies()
        .find(|(_, p)| p.sys_name == "patrol_drone" && p.health.is_some())
        .map(|(i, _)| i)
        .expect("на redhot есть патрульный дрон");
    let target = scene
        .bodies()
        .find(|(_, p)| !p.is_vehicle && p.health.is_some())
        .map(|(i, _)| i)
        .expect("на redhot есть человек");
    let range = scene
        .body(drone)
        .tech_weapon
        .as_ref()
        .map(|weapon| weapon.range)
        .expect("дрон вооружён");
    assert_eq!(range, 5, "5.5 из tech.txt, целым");
    scene.body_mut(drone).current_mp = Some(500);

    // Дальше дальности на единицу — отказ всеми тремя путями.
    let at = scene.body(target).position;
    scene.body_mut(drone).position = [at[0] + 6.0, at[1], at[2]];
    assert!(matches!(
        scene.price_shot(drone, target),
        Err(ShotProbeRefusal::OutOfRange)
    ));
    assert!(
        !scene.ai_can_fire(drone, target),
        "ИИ не выбирает выстрел дальше дальности"
    );
    assert!(!scene.fire_between(drone, target), "клик отказан");
    assert!(scene.inflight.shot.is_none());

    // Вплотную — дальность не мешает (линия огня — отдельный вопрос).
    assert!(scene.debug_teleport_body_beside(drone, target));
    assert!(!matches!(
        scene.price_shot(drone, target),
        Err(ShotProbeRefusal::OutOfRange)
    ));
    assert!(
        scene.ai_can_fire(drone, target),
        "в пределах дальности ИИ стреляет"
    );
}

/// Отыграть ход стороны ИИ кольцом: игрок сдаёт ход, сцена тикает, пока ход не вернётся к игроку.
fn play_one_enemy_round(scene: &mut GameScene) {
    scene.debug_end_turn();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let frame = std::time::Duration::from_millis(16);
    let mut frames = 0;
    while scene.current_turn_side() != Some(turn::Side::Player) {
        scene.tick(frame, &mut ctx);
        frames += 1;
        assert!(
            frames < 20000,
            "кольцо не вернулось к игроку: {:?}",
            scene.current_turn_side()
        );
    }
}

/// Баг владельца (`redhot`, лог 2026-10-09 16-08-29): дрон видел игрока дальше своей дальности `5` и полз к нему по клетке за ход. После дальности машины (`sub_5283B0`, код `4`) недосягаемость стала у порта прерыванием «нет линии огня», а ветка завершения стационарного листа (его ведёт и `patroltech`) САЖАЛА дрона: шаг на корточках 12 ОД вместо 2, радиус выбора клетки — одна.
/// Оригинал: у машины человека нет (`VehicleEntity` слот 5 = `return 0`), `sub_5B6D30` ничего не делает; отказ фабрики `sub_5B7360` у техники сдаёт ход (фаза `3`); сближение — выбор клетки `WalkingTechHexComparator` в начале КАЖДОГО хода, радиус `(МП − выстрел − полный оборот) / цена клетки` без резерва позы (`{ДИЗ 0x5A9229}`).
/// Краснеет без правки: дрон после первого хода сидит, и его второй ход — шаг в одну клетку.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_drone_out_of_range_keeps_standing_and_closes_in_every_turn() {
    install_triggerless_campaign();
    // Отряд на свежей загрузке не сажается — он приходит переходом, как в игре.
    let mut scene = real_h_house()
        .arrive_at_named_level("redhot", None)
        .expect("redhot поставляется");
    install_triggerless_campaign();
    let drone = scene
        .bodies()
        .find(|(_, p)| p.sys_name == "patrol_drone" && p.health.is_some())
        .map(|(i, _)| i)
        .expect("на redhot есть патрульный дрон");
    let targets: Vec<usize> = scene
        .bodies()
        .filter(|(_, p)| !p.is_vehicle && p.health.is_some_and(|h| h.current > 0))
        .map(|(i, _)| i)
        .filter(|&i| scene.hostile_between(drone, i))
        .collect();
    assert!(!targets.is_empty(), "на redhot у дрона есть враги");
    let range = scene
        .body(drone)
        .tech_weapon
        .as_ref()
        .map(|weapon| weapon.range)
        .expect("дрон вооружён");

    // Радиус выбора клетки — формула техники: без `mps_for_pose_change`.
    let unit_inv = scene.level.unit_inv.expect("unit_inv.txt загружен");
    let full_turn = ai_node::angle_mp(std::f32::consts::TAU, unit_inv.turn_threshold_radians());
    let shot_mp = {
        let weapon = scene
            .body(drone)
            .tech_weapon
            .as_ref()
            .expect("дрон вооружён");
        shot::mp_cost(
            weapon,
            accuracy::FireMode::Aimed,
            &scene.level.unit_inv_extra(),
        )
    };
    let mp = scene.body(drone).current_mp.expect("у дрона есть ОД");
    let per_hex = scene
        .body(drone)
        .movement
        .as_ref()
        .expect("дрон ходит")
        .mp_per_hex;
    assert_eq!(
        scene.ai_walk_radius(drone),
        (mp - shot_mp - full_turn) / per_hex,
        "радиус техники: МП {mp} − выстрел {shot_mp} − оборот {full_turn}, по {per_hex} за клетку"
    );

    // Клетка, откуда дрон видит врага в 9–13 единицах — заведомо дальше дальности.
    let planar = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
    let mut found = None;
    'search: for &target in &targets {
        let target_at = scene.body(target).position;
        let ring: Vec<usize> = scene
            .world
            .grid
            .as_ref()
            .expect("сетка")
            .hexes
            .iter()
            .enumerate()
            .filter(|(_, hex)| (9.0..=13.0).contains(&planar(hex.center, target_at)))
            .map(|(index, _)| index)
            .collect();
        for hex in ring {
            if scene.occupancy_by_hex()[hex].is_none_or(|id| id as usize == drone)
                && scene.debug_teleport_body(drone, hex)
                && scene.ai_target_for(drone) == Some(target)
            {
                found = Some(target);
                break 'search;
            }
        }
    }
    let player = found.expect("на redhot есть клетка, откуда дрон видит врага дальше дальности");
    let target_at = scene.body(player).position;
    assert!(scene.ai_out_of_reach(drone, player));
    scene.world.combat.current = true;

    let distance_at_start = planar(scene.body(drone).position, target_at);
    play_one_enemy_round(&mut scene);
    assert_eq!(
        scene.body(drone).stance,
        movepoints::Stance::SimpleStand,
        "машина не садится: у неё нет человека (`sub_5B6D30` — no-op)"
    );
    let after_first = planar(scene.body(drone).position, target_at);
    assert!(
        after_first < distance_at_start,
        "первый ход сближает: {distance_at_start:.1} → {after_first:.1}"
    );
    if after_first > range as f32 && scene.body(player).health.is_some_and(|h| h.current > 0) {
        play_one_enemy_round(&mut scene);
        let after_second = planar(scene.body(drone).position, target_at);
        assert!(
            after_second <= range as f32 || after_first - after_second > 2.0,
            "второй ход тоже сближает полным шагом, а не клеткой: {after_first:.1} → {after_second:.1}"
        );
    }
}

/// Цена посадки и высадки на поставляемых данных — 8 МП: ключей `movepoints_for_shipment`/`_landing` в `unit_inv.txt` КДР нет, и оригинал работает со значением образа `{ДАН}` `.data` `0x703F4C`/`0x703F50` = `08 00 00 00` (единственный писатель — лоадер `sub_531020` по ключу). ⛔ Краснеет на прежнем «BSS, ноль».
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn boarding_and_landing_cost_eight_move_points_on_the_shipped_data() {
    let scene = real_h_house();
    assert_eq!(scene.shipment_price(), 8);
    assert_eq!(scene.landing_price(), 8);
}

/// Одна пуля паука из первой пары с открытой линией; ответ — флаг костей дула после неё (`Vehicle+0x3E0`, [`crate::logic::vehicle_muzzle`]).
fn muzzle_flag_after_one_spider_bullet(
    world_drawn: bool,
    row: Option<crate::logic::vehicle_muzzle::VehicleMuzzles>,
) -> bool {
    let mut scene = real_level("cityhall");
    if let Some(row) = row {
        let mut rows = std::collections::BTreeMap::new();
        rows.insert("cyber_spider".to_owned(), row);
        scene.level.vehicle_muzzles = std::cell::OnceCell::from(rows);
    }
    scene.ui.screens.set_world_render(world_drawn);
    let (spiders, targets) = spiders_and_targets(&scene);
    for &machine in &spiders {
        for &target in &targets {
            scene.body_mut(machine).current_mp = Some(500);
            scene.debug_set_tech_ammo(machine, 1);
            scene.inflight.muzzle_cycles.borrow_mut().clear();
            if !scene.fire_between(machine, target) {
                continue;
            }
            finish_shot(&mut scene);
            if scene.debug_machine_ammo(machine) == Some(0) {
                return scene.debug_muzzle_flag(machine);
            }
        }
    }
    panic!("ни одна пуля паука не вылетела");
}

/// Слот 5 машины зовут по пуле: сама пуля (`sub_5BA800`), под поднятым миром ещё вспышка (`sub_5BA440`) и гильза (`sub_5BA3B0`, только при `shells_effect`); каждый вызов с найденной костью переключает флаг {ДИЗ 0x444E2E}. Флаг после ОДНОЙ пули различает все три провода:
/// паук (`shell_1_8`) при мире — три вызова, флаг поднят; строка без гильзы (как у ракетного танка) — два, флаг на месте (все ракеты из `Bone one`); мир опущен — один вызов, флаг поднят.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn each_muzzle_call_of_a_bullet_flips_the_machine_barrel_flag() {
    use crate::logic::vehicle_muzzle::VehicleMuzzles;
    assert!(
        muzzle_flag_after_one_spider_bullet(true, None),
        "паук при мире: пуля + вспышка + гильза = три переключения"
    );
    let no_shells = VehicleMuzzles::new("Cyber_spider_gun_end01", "Cyber_spider_gun_end02", "-");
    assert!(
        !muzzle_flag_after_one_spider_bullet(true, Some(no_shells.clone())),
        "без гильзы: пуля + вспышка = два переключения, следующая пуля снова из Bone one"
    );
    assert!(
        muzzle_flag_after_one_spider_bullet(false, Some(no_shells)),
        "мир опущен: слот 2 молчит, одно переключение"
    );
}

/// Ракета танка ЛЕТИТ моделью: трассер `rocket_tank_police` ({ДАН} tech.txt `trace_effect = trace_small_tail_black`) кончается слоем `TracerLineModel missile.skel/missile.skin`; слот 2 `sub_4DEE10` сабмитит модель каждый кадр полёта. Прежде порт рисовал только дым, пятна и блики — тела ракеты не было.
/// Кадр сцены несёт модель скина `missile.skin` в голове полёта (`VelFactor 30`), локальная Z — вдоль выстрела ({ДИЗ 0x4DD7B8..0x4DD94C}); после прилёта модели нет.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_tank_rocket_flies_as_a_missile_model_along_the_shot() {
    let mut scene = real_level("cityhall");
    let anchor = scene
        .body_numbers()
        .next()
        .map(|body| scene.body(body).position)
        .expect("на cityhall есть тела");
    let from = [anchor[0], anchor[1], anchor[2] + 1.5];
    let to = [anchor[0] + 10.0, anchor[1], anchor[2] + 1.5];
    let start = scene.clock_seconds();
    scene.debug_play_tracer_effect("trace_small_tail_black", from, to);
    scene.debug_tick_effects(start);
    let now = start + 0.2;
    scene.set_clock_seconds(now);
    scene.debug_tick_effects(now);
    let key = "tracer:animations/skins/items/missile.skin";
    let drawn = scene.debug_scattered_items();
    let missile = drawn
        .iter()
        .find(|item| item.kind == key)
        .unwrap_or_else(|| panic!("в кадре нет модели ракеты: {drawn:?}"));
    let head = [from[0] + 30.0 * 0.2, from[1], from[2]];
    assert!(
        (0..3).all(|axis| (missile.position[axis] - head[axis]).abs() < 1e-3),
        "модель в голове полёта: {:?} против {head:?}",
        missile.position
    );
    let basis = missile.basis.expect("у летящей модели готовый базис");
    assert!(
        (basis[2][0] - 1.0).abs() < 1e-5 && basis[2][1].abs() < 1e-5 && basis[2][2].abs() < 1e-5,
        "локальная Z модели — вдоль выстрела: {basis:?}"
    );
    let arrived = start + 0.5;
    scene.set_clock_seconds(arrived);
    scene.debug_tick_effects(arrived);
    assert!(
        !scene
            .debug_scattered_items()
            .iter()
            .any(|item| item.kind == key),
        "после прилёта (10/30 с) модели нет"
    );
}
