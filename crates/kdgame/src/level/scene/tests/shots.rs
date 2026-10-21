//! Тесты сцены: выстрелы и попадания.

use super::*;

/// ≙ `EntityShootManager` (`sub_5AE2E0`): `0x5AE327 push 1` / `0x5AE332 call 0x516A10` — спуск стреляет АКТИВНЫМ предметом и отказывает, если он не оружие.
/// Фиксирует два факта: активный предмет — граната → выстрела нет (не «стрелять руками»); активный — оружие в РЮКЗАКЕ → магазин списывается ИМЕННО у него, оружие в руках сохраняет все патроны.
/// На `prison`, не `h_house`: нужно тело с настоящим оружием в руках и местом в рюкзаке, а `h_house` на фазе 0 вооружает лишь `player` и пятерых `controller` ([`the_loader_resolves_a_prop_skin_for_every_carried_hand_holdable_item`]).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_shot_comes_from_the_active_item_and_a_non_weapon_refuses_it() {
    let mut scene = real_level("prison");
    // Перебор по НОМЕРАМ тел, а не по длине списка с дырами.
    let numbers: Vec<usize> = scene.body_numbers().collect();
    // Тот же поиск, что у других тестов выстрела: любая пара, которую принимает фабрика, от тела с настоящим оружием в инвентаре.
    let mut pair = None;
    'search: for shooter in numbers.iter().copied() {
        if carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables).is_none() {
            continue;
        }
        for target in numbers.iter().copied() {
            if shooter == target
                || scene
                    .try_body(target)
                    .is_none_or(|placement| placement.health.is_none())
                // Линию стрельбы спрашивает первая пуля очереди: пара за стеной отказывается без трат, а тесту нужен выстрел, который вылетает.
                || !r6_line(&scene, shooter, target).is_clear()
            {
                continue;
            }
            let full = scene.body(target).health;
            scene.body_mut(shooter).current_mp = Some(500);
            let fired = scene.fire_between(shooter, target);
            scene.debug_finish_shot();
            // Выстрел может УБИТЬ цель — умершее тело уходит с карты (`retire_dead_body`), а хвост читает `body(target)`: пара годится, только если цель пережила пробный выстрел.
            if fired && scene.try_body(target).is_some() {
                scene.body_mut(target).health = full;
                pair = Some((shooter, target));
                break 'search;
            }
        }
    }
    let (shooter, target) =
        pair.expect("prison must offer one shot from a body holding a real weapon");
    let (hands_slot, _) =
        carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables)
            .expect("the search only accepted a body with an inventory weapon");

    // Граната и ВТОРОЕ оружие в рюкзаке, чтобы «руки» и «активный предмет» могли разойтись.
    let grenade_slot = scene
        .body_mut(shooter)
        .inventory
        .insert(
            crate::logic::death::Group::Backpack,
            carried::Carried::Grenade("handy_grenade".to_owned()),
        )
        .expect("the backpack grows");
    let spare_slot = scene
        .body_mut(shooter)
        .inventory
        .insert(
            crate::logic::death::Group::Backpack,
            carried::Carried::Weapon {
                weapon: "du".to_owned(),
                ammo: Some("standart_shell".to_owned()),
                rounds: Some(100),
            },
        )
        .expect("the backpack grows");
    assert!(carried::set_rounds(
        &mut scene.body_mut(shooter).inventory,
        hands_slot,
        100
    ));

    // 1. Активный предмет — граната: выстрела нет, патроны ствола в руках не тратятся. Проверяется `sub_516A10(inv, 1)` напрямую, а не булев ответ `fire_between`: при метательном активном предмете тот идёт в ветку броска (`Self::throw_item_slot_of` ≙ `sub_516A10(inv, 772)`) и отвечает, ПОЛЕТЕЛА ли граната.
    // Эта половина фиксирует, что пока курсор стоит на гранате, ствол не стреляет вовсе (так делает `0x5AE327 push 1`), и магазин ниже это доказывает.
    scene.body_mut(shooter).fast_access = true;
    scene.body_mut(shooter).fast_access_slot = Some(grenade_slot);
    scene.body_mut(shooter).current_mp = Some(500);
    let full = scene.body(target).health;
    assert!(
        GameScene::body_weapon(scene.body(shooter), &scene.level.item_tables).is_none(),
        "`sub_516A10(inv, 1)` answers nullptr for a grenade and `sub_5AE2E0` returns early"
    );
    scene.fire_between(shooter, target);
    scene.debug_finish_shot();
    // Контрольный выстрел бьёт по-настоящему и может убить цель; умершее тело уходит с карты, восстанавливать нечего.
    if scene.try_body(target).is_some() {
        scene.body_mut(target).health = full;
    }
    assert_eq!(
        carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables),
        Some((hands_slot, Some(100))),
        "a refused shot spends nothing"
    );

    // Контрольный бросок гранаты из ветки 1 реально взрывается и может убить цель. Второй ветке нужна ЖИВАЯ цель с чистой линией огня: перебор пробным выстрелом из того же рюкзачного ствола, чтобы не трогать магазин в руках (его неизменность проверяется ниже).
    scene.body_mut(shooter).fast_access = true;
    scene.body_mut(shooter).fast_access_slot = Some(spare_slot);
    let target = match scene.try_body(target) {
        Some(_) => target,
        None => numbers
            .iter()
            .copied()
            .find(|&number| {
                number != shooter
                    && scene
                        .try_body(number)
                        .and_then(|placement| placement.health)
                        .is_some_and(|health| health.current > 0)
                    && r6_line(&scene, shooter, number).is_clear()
                    && {
                        scene.body_mut(shooter).current_mp = Some(500);
                        let ok = scene.fire_between(shooter, number);
                        scene.debug_finish_shot();
                        if ok && scene.try_body(number).is_some() {
                            let full = scene.body(number).health;
                            scene.body_mut(number).health = full;
                        }
                        ok
                    }
            })
            .expect("prison keeps a living body with a clear line of fire"),
    };
    // Пробный выстрел перевыбора списал патрон; магазин для проверки ставим заново.
    assert!(carried::set_rounds(
        &mut scene.body_mut(shooter).inventory,
        spare_slot,
        100
    ));
    // 2. Активный предмет — запасное оружие в РЮКЗАКЕ: стреляет и списывается именно его магазин.
    scene.body_mut(shooter).fast_access_slot = Some(spare_slot);
    let (weapon, _ammo) = GameScene::body_weapon(scene.body(shooter), &scene.level.item_tables)
        .expect("the active item is a weapon again");
    assert_eq!(
        weapon.common.sys_name, "du",
        "the resolved weapon is the ACTIVE one, not the one in the hands"
    );
    let mode = scene.body(shooter).fire_mode;
    let expected = shot::rounds_per_pull(weapon, mode, Some(100));
    scene.body_mut(shooter).current_mp = Some(500);
    let full = scene.body(target).health;
    assert!(scene.fire_between(shooter, target));
    scene.debug_finish_shot();
    if scene.try_body(target).is_some() {
        scene.body_mut(target).health = full;
    }
    let rounds_of = |scene: &GameScene, slot: usize| match scene.body(shooter).inventory.slot(slot)
    {
        Some(carried::Carried::Weapon { rounds, .. }) => *rounds,
        _ => None,
    };
    assert_eq!(
        rounds_of(&scene, spare_slot),
        Some(100 - expected),
        "the ACTIVE weapon's magazine is the one that pays"
    );
    assert_eq!(
        rounds_of(&scene, hands_slot),
        Some(100),
        "and the gun in the hands, which nothing fired, is untouched"
    );
}

/// ≙ `sub_5BDF90`: подбор отклонения ПЕРВОЙ пули при ПРОМАХЕ. Два враждебных соседа вплотную к линии С ОБЕИХ СТОРОН — любое ненулевое отклонение в конусе заденет одного, и детерминированный исход проверяет само правило: не-игрок получает задетого ВРАЖДЕБНОГО (никогда цель, никогда своего),
/// игрок — всегда «мимо всех» (кандидат, задевший кого-то, стрелку отряда не годен, `{ДИЗ 0x5BE402 cmp eax,4}`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_first_bullet_miss_scatters_into_a_hostile_for_the_ai_and_past_everyone_for_the_player() {
    let mut scene = real_h_house();
    let enemy = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
                && placement.strength.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house places an enemy with stats");
    // Враждебность идёт по SUBTEAM (alignment.txt): «police» враждебна «player» — иначе стрелок с пустой подгруппой не враждебен никому и задевающих кандидатов нет.
    scene.body_mut(enemy).subteam = "police".to_owned();
    let target = scene
        .bodies()
        .find(|(_, placement)| turn::side_of_team(&placement.team) == Some(turn::Side::Player))
        .map(|(number, _)| number)
        .expect("h_house places the player");
    let near_left = scene
        .bodies()
        .find(|&(number, placement)| {
            number != enemy
                && number != target
                && turn::side_of_team(&placement.team) == Some(turn::Side::Civilian)
        })
        .map(|(number, _)| number)
        .expect("h_house places a civilian");
    let near_right = scene
        .bodies()
        .find(|&(number, placement)| {
            number != enemy
                && number != target
                && number != near_left
                && turn::side_of_team(&placement.team) == Some(turn::Side::Civilian)
        })
        .map(|(number, _)| number)
        .expect("h_house places a second civilian");
    // Соседи — «игрок»: цель и оба соседа одной фракции, все враждебны стрелку. И строкой, и СЛОВОМ: враждебность читает слово записи (`hostile_between_in`), строка — второй хозяин для остальных читателей.
    for body in [near_left, near_right] {
        scene.body_mut(body).team = squad::PLAYER_TEAM.to_owned();
        scene
            .world
            .entities
            .set_team(body, registry::TEAM_PLAYER_SQUAD);
    }
    let at = scene.body(enemy).position;
    let sky = at[2] + 50.0;
    scene.body_mut(enemy).position = [at[0], at[1], sky];
    // Прицел НЕ по оси (x+6, y+2): перпендикуляр движка (|d|²·eₓ − x·d) на осевом направлении вырождается в ноль, как у оригинала; диагональ этого не даёт. Сосед ПРЯМО НА ЛИНИИ ближе цели: горизонтальный кандидат с малой долей конуса упирается в него раньше цели.
    // Конус трёхмерен — вертикальные кандидаты уходят над цилиндрами, исход одной попытки не константа; сид генератора сцены фиксирован, тест детерминирован.
    scene.body_mut(target).position = [at[0] + 6.0, at[1] + 2.0, sky];
    scene.body_mut(near_left).position = [at[0] + 3.0, at[1] + 1.0, sky];
    scene.body_mut(near_right).position = [at[0] + 3.1, at[1] + 1.15, sky];
    let muzzle = Vec3::new(at[0], at[1], sky + 1.8);
    let aim = Vec3::new(at[0] + 6.0, at[1] + 2.0, sky + 1.8);

    // ИИ: за 200 попыток задевание враждебного соседа обязано случиться, а цель и не-враждебные не задеваются НИКОГДА (гейты кандидата).
    let mut strays = 0;
    let candidates = scene.bullet_bodies(&[enemy]);
    for _ in 0..200 {
        let stray = scatter_first_miss_in(
            &scene.world.entities,
            &mut scene.world.rng,
            &scene.world.alignment,
            &candidates,
            enemy,
            target,
            muzzle,
            aim,
            10.0,
        );
        let stray = stray.map(|(body, _distance)| body);
        assert!(
            stray.is_none() || stray == Some(near_left) || stray == Some(near_right),
            "задет обязан быть враждебный сосед или никто, выпало {stray:?}"
        );
        strays += usize::from(stray.is_some());
    }
    assert!(
        strays > 0,
        "за 200 подборов враждебный сосед на линии не задет ни разу"
    );

    // Игрок: всегда мимо — гейт `{ДИЗ 0x5BE402}` не пускает задевающих кандидатов.
    let civ_enemy_side = scene
        .bodies()
        .find(|&(number, placement)| {
            number != enemy && turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
        })
        .map(|(number, _)| number)
        .expect("h_house places a second enemy");
    scene.body_mut(target).position = [at[0] - 9.0, at[1], sky];
    scene.body_mut(near_left).position = [at[0] + 3.0, at[1], sky];
    // Теперь стреляет «игрок» — civilians перекрашиваются в enemy для симметрии соседей.
    for body in [near_left, near_right] {
        scene.body_mut(body).team = "enemy".to_owned();
    }
    scene.body_mut(civ_enemy_side).position = [at[0] - 9.0, at[1] - 3.0, sky];
    scene
        .world
        .entities
        .set_team(enemy, registry::TEAM_PLAYER_SQUAD);
    scene.body_mut(enemy).team = squad::PLAYER_TEAM.to_owned();
    let candidates = scene.bullet_bodies(&[enemy]);
    for _ in 0..24 {
        assert_eq!(
            scatter_first_miss_in(
                &scene.world.entities,
                &mut scene.world.rng,
                &scene.world.alignment,
                &candidates,
                enemy,
                near_left,
                muzzle,
                aim,
                10.0
            ),
            None,
            "стрелку отряда не годен ни один задевающий кандидат"
        );
    }
}

/// Очередь из ≥3 пуль, каждая мимо цели: КАЖДАЯ пуля подбирает своё отклонение. {ПСК sub_5BA800} `sub_5B9AA0` обнуляет `rec[14]` во временной записи, так что `++rec[14] == 1` всегда и каждая пуля идёт по `sub_5BDCA0` → `sub_5BDF90` со своими жребиями; ветка «направление из `0x711244`» (`sub_5BDE90` без разброса) достижима только из перетрассировки насосом `sub_5BA6B0`, а `0x711244` — незаписываемый нулевой вектор. Точность стрелка глубоко в минус: `shot_accuracy` клампит в 0, все пули промахиваются детерминированно.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn every_bullet_of_a_missed_burst_picks_its_own_scatter_direction() {
    let mut scene = real_h_house();
    // Стрелок с оружием, чей автог даёт ≥3 пуль, и любая живая цель.
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut pair = None;
    'search: for &shooter in &numbers {
        if carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables).is_none() {
            continue;
        }
        let Some((weapon, _ammo)) =
            GameScene::body_weapon(scene.body(shooter), &scene.level.item_tables)
        else {
            continue;
        };
        if shot::rounds_per_pull(weapon, accuracy::FireMode::Autoshot, Some(100)) < 3 {
            continue;
        }
        for &target in &numbers {
            if target == shooter
                || scene
                    .try_body(target)
                    .is_none_or(|placement| placement.health.is_none())
            {
                continue;
            }
            let full = scene.body(target).health;
            scene.body_mut(shooter).current_mp = Some(500);
            scene.body_mut(shooter).fire_mode = accuracy::FireMode::Autoshot;
            if scene.fire_between(shooter, target) {
                pair = Some((shooter, target));
                break 'search;
            }
            scene.debug_finish_shot();
            if scene.try_body(target).is_some() {
                scene.body_mut(target).health = full;
            }
        }
    }
    let (shooter, target) =
        pair.expect("h_house обязана предложить автог на ≥3 пули с живой целью");
    let slot = carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables)
        .expect("стрелок найден по оружию")
        .0;
    assert!(carried::set_rounds(
        &mut scene.body_mut(shooter).inventory,
        slot,
        100
    ));
    scene.body_mut(shooter).current_mp = Some(500);
    scene.body_mut(shooter).fire_mode = accuracy::FireMode::Autoshot;
    scene.body_mut(shooter).accuracy_bonus = -10_000;
    let (weapon, _ammo) = GameScene::body_weapon(scene.body(shooter), &scene.level.item_tables)
        .expect("стрелок при оружии");
    let rounds = shot::rounds_per_pull(weapon, accuracy::FireMode::Autoshot, Some(100));
    assert!(
        rounds >= 3,
        "предусловие поиска: очередь не короче трёх пуль"
    );

    assert!(scene.fire_between(shooter, target));
    // Прогон всей очереди с ручным продвижением часов, как [`Self::debug_finish_shot`].
    for _ in 0..4096 {
        let Some(shot) = scene.inflight.shot.as_ref() else {
            break;
        };
        let deadline = shot.activity.deadline();
        scene.world.clock_seconds = scene.world.clock_seconds.max(deadline) + 1.0 / 30.0;
        scene.advance_active_shot(1.0 / 30.0);
        scene.take_shot_action();
    }
    assert!(!scene.debug_shot_playing(), "очередь обязана доиграться");

    let (_slot, loaded) =
        carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables)
            .expect("стрелок при оружии");
    assert_eq!(
        loaded,
        Some(100 - rounds),
        "все {rounds} пуль очереди обязаны выстрелить"
    );
    assert_eq!(
        scene.debug_scatter_picks(),
        rounds as usize,
        "каждая промахнувшаяся пуля очереди подбирает своё отклонение, а не летит точно в прицел"
    );
}

/// Звук очереди идёт ОДИН раз на спуск: `sub_5BA230` зовёт слот 2 плеера эффектов только при `++rec[14] == 1`, на первом проходе. До правки каждая пуля запускала его заново.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_burst_starts_its_sound_once_not_per_bullet() {
    let mut scene = real_h_house();
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut pair = None;
    'search: for &shooter in &numbers {
        if carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables).is_none() {
            continue;
        }
        let Some((weapon, _ammo)) =
            GameScene::body_weapon(scene.body(shooter), &scene.level.item_tables)
        else {
            continue;
        };
        if shot::rounds_per_pull(weapon, accuracy::FireMode::Autoshot, Some(100)) < 3 {
            continue;
        }
        let name = weapon.common.sys_name.clone();
        for &target in &numbers {
            if target != shooter
                && scene
                    .try_body(target)
                    .is_some_and(|placement| placement.health.is_some())
            {
                pair = Some((shooter, target, name));
                break 'search;
            }
        }
    }
    let (shooter, target, name) = pair.expect("h_house обязана предложить автог на >=3 пули");
    if let Some(record) = scene.level.item_tables.weapons.get_mut(name.as_str()) {
        record.autoshot_sound = "weapons/test_burst".to_owned();
    }
    let slot = carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables)
        .expect("стрелок найден по оружию")
        .0;
    assert!(carried::set_rounds(
        &mut scene.body_mut(shooter).inventory,
        slot,
        100
    ));
    scene.body_mut(shooter).current_mp = Some(500);
    scene.body_mut(shooter).fire_mode = accuracy::FireMode::Autoshot;
    // Оба в небо: промах летит по отклонённому лучу и может сломать объект уровня (его звук — не звук очереди).
    let at = scene.body(shooter).position;
    let sky = at[2] + 50.0;
    scene.body_mut(shooter).position = [at[0], at[1], sky];
    scene.body_mut(target).position = [at[0] + 6.0, at[1] + 2.0, sky];
    let before = scene.audio.sound.emit_requests();
    assert!(scene.fire_between(shooter, target));
    for _ in 0..4096 {
        let Some(shot) = scene.inflight.shot.as_ref() else {
            break;
        };
        let deadline = shot.activity.deadline();
        scene.world.clock_seconds = scene.world.clock_seconds.max(deadline) + 1.0 / 30.0;
        scene.advance_active_shot(1.0 / 30.0);
        scene.take_shot_action();
    }
    let (_slot, loaded) =
        carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables)
            .expect("стрелок при оружии");
    assert!(
        loaded.is_some_and(|left| left <= 97),
        "очередь не короче трёх пуль"
    );
    assert_eq!(
        scene.audio.sound.emit_requests() - before,
        1,
        "звук очереди запускается один раз, а не на каждую пулю"
    );
}

/// P7 (в): визуальный трассер идёт к ФАКТИЧЕСКОМУ концу трассы. Первая пуля промахивается и задевает враждебного соседа — трассер смотрит В СОСЕДА, а не в исходную цель (прежнее «дуло → aim до всякого подбора»). Задевание случайно (жребий конуса), стреляем до первого.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_tracer_visual_follows_the_actually_hit_bystander() {
    let mut scene = real_h_house();
    // Враждебный стрелок с LineEffect-трассером в патроне.
    let mut shooter = None;
    for number in scene.body_numbers().collect::<Vec<_>>() {
        let placement = scene.body(number);
        if turn::side_of_team(&placement.team) == Some(turn::Side::Player)
            || placement.strength.is_none()
        {
            continue;
        }
        let Some((slot, _)) = carried::armed_slot(&placement.inventory, &scene.level.item_tables)
        else {
            continue;
        };
        let Some((_weapon, ammo)) = GameScene::body_weapon(placement, &scene.level.item_tables)
        else {
            continue;
        };
        let Some(ammo) = ammo else {
            continue;
        };
        let trace = ammo.trace_effect.clone();
        let layers = scene.audio.effect_table.effects(&trace);
        if !crate::level::effects::playable(&trace)
            || !layers.iter().any(|layer| layer.class == "LineEffect")
        {
            continue;
        }
        assert!(carried::set_rounds(
            &mut scene.body_mut(number).inventory,
            slot,
            100
        ));
        shooter = Some(number);
        break;
    }
    let shooter = shooter.expect("h_house обязана заселить врага с LineEffect-патроном");
    scene.body_mut(shooter).subteam = "police".to_owned();
    // Стрелок — «enemy» строкой И словом реестра (враждебность читает оба).
    scene.body_mut(shooter).team = "enemy".to_owned();
    scene.world.entities.set_team(shooter, registry::TEAM_ENEMY);
    let target = scene
        .bodies()
        .find(|(_, placement)| turn::side_of_team(&placement.team) == Some(turn::Side::Player))
        .map(|(number, _)| number)
        .expect("h_house places the player");
    let near_left = scene
        .bodies()
        .find(|&(number, placement)| {
            number != shooter
                && number != target
                && turn::side_of_team(&placement.team) == Some(turn::Side::Civilian)
        })
        .map(|(number, _)| number)
        .expect("h_house places a civilian");
    let near_right = scene
        .bodies()
        .find(|&(number, placement)| {
            number != shooter
                && number != target
                && number != near_left
                && turn::side_of_team(&placement.team) == Some(turn::Side::Civilian)
        })
        .map(|(number, _)| number)
        .expect("h_house places a second civilian");
    for body in [near_left, near_right] {
        scene.body_mut(body).team = squad::PLAYER_TEAM.to_owned();
        scene
            .world
            .entities
            .set_team(body, registry::TEAM_PLAYER_SQUAD);
    }
    let at = scene.body(shooter).position;
    let sky = at[2] + 50.0;
    // ВСЕ тела в небо: луч строго горизонтален на z+1.8, геометрия уровня не вмешивается. Соседи РЯДОМ с линией, не на ней (сбоку 0.62 > радиуса наведения 0.5): центральный луч свободен (иначе пуля отказана целиком), отклонённые лучи конуса их достают при любой поставочной max_scatter (5..20°).
    scene.body_mut(shooter).position = [at[0], at[1], sky];
    scene.body_mut(target).position = [at[0] + 6.0, at[1] + 2.0, sky];
    scene.body_mut(near_left).position = [at[0] + 3.60, at[1] + 1.85, sky];
    scene.body_mut(near_right).position = [at[0] + 4.56, at[1] + 0.87, sky];
    // Все пули мимо цели; режим огня — собственный телу, хватает ОДНОЙ пули.
    scene.body_mut(shooter).accuracy_bonus = -10_000;
    scene.body_mut(shooter).current_mp = Some(500);
    let muzzle = [at[0], at[1], sky + 1.8];
    let eye_of = |scene: &GameScene, number: usize| {
        let placement = scene.body(number);
        [
            placement.position[0],
            placement.position[1],
            vision::eye_height(
                placement.position[2],
                placement.stance == movepoints::Stance::Crouch,
            ),
        ]
    };
    let into = |point: [f32; 3], eye: [f32; 3]| {
        point
            .iter()
            .zip(eye)
            .all(|(axis, origin)| (axis - origin).abs() < 0.5)
    };
    let heal = |scene: &mut GameScene| {
        for &body in &[target, near_left, near_right] {
            if let Some(health) = scene.try_body(body).and_then(|placement| placement.health) {
                scene.body_mut(body).health = Some(crate::logic::health::Health {
                    current: health.max,
                    max: health.max,
                });
            }
        }
    };

    let mut attempt = 0;
    let (victim, tracer_to) = loop {
        attempt += 1;
        assert!(
            attempt <= 40,
            "за 40 выстрелов сосед в конусе не задет ни разу — проверка невозможна"
        );
        heal(&mut scene);
        assert!(scene.fire_between(shooter, target));
        let mut record = None;
        for _ in 0..4096 {
            let Some(shot) = scene.inflight.shot.as_ref() else {
                break;
            };
            let deadline = shot.activity.deadline();
            scene.world.clock_seconds = scene.world.clock_seconds.max(deadline) + 1.0 / 30.0;
            scene.advance_active_shot(1.0 / 30.0);
            scene.take_shot_action();
            let Some(shot) = scene.inflight.shot.as_ref() else {
                break;
            };
            if let Some(pending) = shot.activity.manager.in_flight.first() {
                record = Some(*pending);
                break;
            }
        }
        let Some(record) = record else {
            continue;
        };
        let Some(stray) = record.target.filter(|&hit| hit != target) else {
            // Мимо всех: доигрываем и пробуем снова.
            scene.debug_finish_shot();
            continue;
        };
        let (_from, to) = scene
            .audio
            .effects
            .debug_line_ends()
            .last()
            .copied()
            .expect("трассер LineEffect обязан родиться в менеджере эффектов");
        let from = scene
            .audio
            .effects
            .debug_line_ends()
            .last()
            .copied()
            .expect("тот же трассер")
            .0;
        for (axis, origin) in from.iter().zip(muzzle) {
            assert!(
                (axis - origin).abs() < 1e-3,
                "трассер выходит из дула, получили {from:?}"
            );
        }
        break (stray, to);
    };

    assert!(
        into(tracer_to, eye_of(&scene, victim)),
        "трассер обязан смотреть в задетого соседа {victim}, получили {tracer_to:?}"
    );
    assert!(
        !into(tracer_to, eye_of(&scene, target)),
        "трассер не в исходную цель: попадание в соседа уже решено трассой"
    );
}

/// P7 (б): время прилёта пули — АБСОЛЮТНОЕ время трассера (`now + distance3d/VelFactor`, §6.1), а не «следующий продвинувший время тик» (`arrive_at: clock`). Поле записи `+0x4C` получает готовое значение: `now` второй раз не прибавляется.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_bullets_arrival_is_its_tracer_flight_time() {
    let mut scene = real_h_house();
    // Любой стрелок с LineEffect-трассером в патроне и живая цель.
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut pair = None;
    'search: for &shooter in &numbers {
        let Some((slot, _)) =
            carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables)
        else {
            continue;
        };
        let Some((_weapon, ammo)) =
            GameScene::body_weapon(scene.body(shooter), &scene.level.item_tables)
        else {
            continue;
        };
        let Some(ammo) = ammo else {
            continue;
        };
        let trace = ammo.trace_effect.clone();
        if !crate::level::effects::playable(&trace)
            || !scene
                .audio
                .effect_table
                .effects(&trace)
                .iter()
                .any(|layer| layer.class == "LineEffect")
        {
            continue;
        }
        for &target in &numbers {
            if target == shooter
                || scene
                    .try_body(target)
                    .is_none_or(|placement| placement.health.is_none())
                // Линию стрельбы спрашивает первая пуля очереди: пара за стеной отказывается без трат, а тесту нужен выстрел, который вылетает.
                || !r6_line(&scene, shooter, target).is_clear()
            {
                continue;
            }
            let full = scene.body(target).health;
            scene.body_mut(shooter).current_mp = Some(500);
            if scene.fire_between(shooter, target) {
                pair = Some((shooter, target, slot));
                break 'search;
            }
            scene.debug_finish_shot();
            if scene.try_body(target).is_some() {
                scene.body_mut(target).health = full;
            }
        }
    }
    let (_shooter, _target, _slot) =
        pair.expect("h_house обязана предложить стрелка с LineEffect-патроном");
    let dt = 1.0 / 30.0;
    let mut record = None;
    let mut fire_clock = 0.0;
    for _ in 0..4096 {
        let Some(shot) = scene.inflight.shot.as_ref() else {
            break;
        };
        let deadline = shot.activity.deadline();
        scene.world.clock_seconds = scene.world.clock_seconds.max(deadline) + dt;
        scene.advance_active_shot(dt);
        scene.take_shot_action();
        let Some(shot) = scene.inflight.shot.as_ref() else {
            break;
        };
        if let Some(pending) = shot.activity.manager.in_flight.first() {
            // Ровно это показание часов прочёл advance: выстрел прозвучал в нём же.
            fire_clock = scene.world.clock_seconds;
            record = Some(*pending);
            break;
        }
    }
    let record = record.expect("очередь обязана отправить пулю в полёт");
    assert!(
        record.arrive_at > fire_clock,
        "прилёт строго в будущем (старый код писал clock): {} <= {}",
        record.arrive_at,
        fire_clock
    );
    // Ожидание меряется РЕАЛЬНО нарисованным трассером: его `to` — фактический конец трассы (при задетом соседе — сосед), `from` — дуло.
    let (from, to) = scene
        .audio
        .effects
        .debug_line_ends()
        .first()
        .copied()
        .expect("трассер LineEffect обязан родиться");
    let distance = (to[0] - from[0]).mul_add(
        to[0] - from[0],
        (to[1] - from[1]) * (to[1] - from[1]) + (to[2] - from[2]) * (to[2] - from[2]),
    );
    let distance = distance.sqrt();
    let shot = scene.inflight.shot.as_ref().expect("пуля ещё летит");
    let velocity = scene
        .audio
        .effect_table
        .effects(&shot.trace_effect)
        .iter()
        .filter(|layer| layer.class == "LineEffect")
        .filter_map(|layer| layer.param(3))
        .next_back()
        .expect("предусловие: LineEffect с VelFactor");
    let expected = fire_clock + distance / velocity;
    assert!(
        (record.arrive_at - expected).abs() < 1e-2,
        "now + dist/VelFactor: ждали {expected}, запись несёт {}",
        record.arrive_at
    );
}

/// Приёмка (г): таймер действия меряет длительность РЕАЛЬНО выбранного клипа, не `pool.first()`.
/// Шипленные ячейки одноклиповые, поэтому «варианты разной длины» ДЕЛАЮТСЯ: ячейке `Stay` стрелка
/// подменяется пул из двух его клипов (`Shoot` — короткий, `Stay` — длинный); жребий перекатывается
/// каждым выстрелом, за ограниченное число выстрелов ненулевой вариант обязан выпасть, дедлайн —
/// совпасть с ЕГО длительностью.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_action_timer_measures_the_clip_actually_selected() {
    let mut scene = real_h_house();
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut pair = None;
    'search: for &shooter in &numbers {
        if carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables).is_none() {
            continue;
        }
        for &target in &numbers {
            if target == shooter
                || scene
                    .try_body(target)
                    .is_none_or(|placement| placement.health.is_none())
            {
                continue;
            }
            let full = scene.body(target).health;
            scene.body_mut(shooter).current_mp = Some(500);
            if scene.fire_between(shooter, target) {
                pair = Some((shooter, target));
                break 'search;
            }
            scene.debug_finish_shot();
            if scene.try_body(target).is_some() {
                scene.body_mut(target).health = full;
            }
        }
    }
    let (shooter, target) = pair.expect("h_house обязана предложить пару для выстрела");

    // Подмена ячеек `Shoot`/`ShootRecoil`/`Stay` во ВСЕХ стойках: два реальных клипа тела разной длины — короткий из `Shoot`, длинный из `Stay`; живым таймером до конца активности остаётся Recoil — он и несёт проверку.
    let short = Arc::clone(&scene.anim_action_pool(shooter, Action::Shoot)[0]);
    let long = Arc::clone(&scene.anim_action_pool(shooter, Action::Stay)[0]);
    assert_ne!(
        short.duration(),
        long.duration(),
        "предусловие: два клипа тела обязаны иметь разную длину"
    );
    let two_variants: Arc<[Arc<Clip>]> = Arc::from(vec![short, long]);
    let body = scene
        .world
        .entities
        .payload_mut(shooter)
        .expect("стрелок в реестре");
    if let Some(pools) = body.stance_pools.as_mut() {
        for stance in [&mut pools.stand, &mut pools.guard, &mut pools.crouch] {
            stance.stay = Arc::clone(&two_variants);
            stance.shoot = Arc::clone(&two_variants);
            stance.shoot_recoil = Arc::clone(&two_variants);
        }
    }

    let dt = 1.0 / 30.0;
    let mut saw_nonzero_variant = false;
    let mut checked = 0;
    for _ in 0..12 {
        let full = scene.body(target).health;
        scene.body_mut(shooter).current_mp = Some(500);
        if !scene.fire_between(shooter, target) {
            scene.debug_finish_shot();
            if scene.try_body(target).is_some() {
                scene.body_mut(target).health = full;
            }
            continue;
        }
        let mut saw_shot_play = false;
        for _ in 0..4096 {
            let Some(shot) = scene.inflight.shot.as_ref() else {
                break;
            };
            let deadline = shot.activity.deadline();
            scene.world.clock_seconds = scene.world.clock_seconds.max(deadline) + dt;
            let clock = scene.world.clock_seconds;
            scene.advance_active_shot(dt);
            if let Some((_index, action, clip)) = scene.take_shot_action() {
                let playing = scene
                    .debug_body_playing(shooter)
                    .expect("заказ движения пишется реестром");
                assert_eq!(playing.action(), action, "запись и заказ согласны");
                assert_eq!(playing.clip(), clip, "один вариант в заказе и в записи");
                if let Some(clip) = clip {
                    // `ANIM_RETURN` (Walk) — единственный заказ с sets_deadline: false (`fstp st(0)`): его ответ оригинал выбрасывает.
                    if action != Action::Walk {
                        let expected = clock + scene.anim_seconds_for_clip(shooter, action, clip);
                        if let Some(shot) = scene.inflight.shot.as_ref() {
                            let deadline = shot.activity.deadline();
                            assert!(
                                (deadline - expected).abs() < 1e-2,
                                "дедлайн = длительность выбранного клипа {clip}: ждали \
                                     {expected}, стоит {deadline}"
                            );
                            checked += 1;
                            saw_nonzero_variant |= clip >= 1;
                        }
                    }
                    saw_shot_play = true;
                }
            }
            if !scene.debug_shot_playing() {
                break;
            }
        }
        assert!(saw_shot_play, "выстрел обязан заказать клипы");
        if scene.try_body(target).is_some() {
            scene.body_mut(target).health = full;
        }
        if saw_nonzero_variant {
            break;
        }
    }
    assert!(
        saw_nonzero_variant,
        "жребий обязан хоть раз пасть не на первый вариант — иначе проверка пуста"
    );
    assert!(checked > 0);
}

/// Вторая половина правила: НЕ-игрок сквозь ВРАЖДЕБНОГО стреляет свободно (`sub_5767A0` — «враг»), сквозь СВОЕГО/НЕЙТРАЛА — отказ.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_ai_shot_through_a_hostile_body_is_allowed_and_through_a_friend_is_not() {
    let mut scene = real_h_house();
    let shooter = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
                && placement.strength.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house places an enemy with stats");
    let hostile_blocker = scene
        .bodies()
        .find(|&(number, placement)| {
            number != shooter && turn::side_of_team(&placement.team) == Some(turn::Side::Player)
        })
        .map(|(number, _)| number)
        .expect("h_house places a player body");
    // Целью «игрока» делаем гражданского той же заменой команды: на h_house игрок один.
    let target = scene
        .bodies()
        .find(|&(number, placement)| {
            number != shooter
                && number != hostile_blocker
                && turn::side_of_team(&placement.team) == Some(turn::Side::Civilian)
        })
        .map(|(number, _)| number)
        .expect("h_house places a civilian as the target");
    scene.body_mut(target).team = squad::PLAYER_TEAM.to_owned();
    let friendly_blocker = scene
        .bodies()
        .find(|&(number, placement)| {
            number != shooter && turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
        })
        .map(|(number, _)| number)
        .expect("h_house places a second enemy");
    let at = scene.body(shooter).position;
    let sky = at[2] + 50.0;
    scene.body_mut(shooter).position = [at[0], at[1], sky];
    scene.body_mut(target).position = [at[0] + 6.0, at[1], sky];
    scene.body_mut(shooter).current_mp = Some(100);

    // Враждебное тело на линии (игрок для врага) выстрелу не мешает: вопрос линии снят с `ai_can_fire`, правило живёт в кандидатах [`Self::line_bodies_for_shot`].
    scene.body_mut(hostile_blocker).position = [at[0] + 3.0, at[1], sky];
    assert!(
        r6_line(&scene, shooter, target).is_clear(),
        "враждебный задетый не отказывает: sub_5767A0 ответил «враг»"
    );

    // Своё тело на линии — отказ.
    scene.body_mut(hostile_blocker).position = [at[0] - 9.0, at[1], sky];
    scene.body_mut(friendly_blocker).position = [at[0] + 3.0, at[1], sky];
    assert!(
        !r6_line(&scene, shooter, target).is_clear(),
        "невраждебный задетый отказывает выстрел не-игрока"
    );
}

/// `fire_between` ДИСПЕТЧЕРИТ по тому, что в руках: тело с ГРАНАТОЙ бросает её вместо выстрела — ветка `sub_5B6E20` по `sub_4FB390(item)`, единственный путь ИИ к броску. Проверяется по эффекту, не по вызову: выстрел задевает цель, взрыв — всех в радиусе, включая метателя, которого выстрел не ранит.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_body_holding_a_grenade_throws_it_instead_of_firing() {
    let mut scene = real_h_house();
    let thrower = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && placement.strength.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house places a player body with people.txt stats");
    let victim = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
                && placement.health.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house places an enemy with an HP pool");

    let at = scene.body(thrower).position;
    scene.body_mut(victim).position = [at[0] + 1.0, at[1], at[2]];
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(thrower).inventory.slot_count())
        .start;
    // Оружие, которое дала строка спавна, ЗАМЕНЯЕТСЯ: ветка — единственная причина броска.
    scene
        .body_mut(thrower)
        .inventory
        .place(hands, carried::Carried::Grenade("handy_grenade".to_owned()));

    // Запас, которого взрыв не выберет: иначе метатель гибнет, смерть снимает его запись (`{ДИЗ 0x518C28..0x518C63}`), и здоровье после броска спросить не у кого. Меряется ветка «бросок вместо выстрела», не смертельность гранаты.
    scene.body_mut(thrower).health = Some(health::Health::full(100_000));
    let thrower_before = scene
        .body(thrower)
        .health
        .expect("a person has an HP pool")
        .current;
    assert!(
        scene.fire_between(thrower, victim),
        "the attack must happen"
    );
    // Детонация отложена до конца полёта — доигрываем активность.
    scene.debug_finish_throw();
    let thrower_after = scene
        .body(thrower)
        .health
        .expect("a person has an HP pool")
        .current;
    assert!(
        thrower_after < thrower_before,
        "only a blast can hurt the attacker itself -- a shot never does: \
             {thrower_before} -> {thrower_after}"
    );
    assert!(
        carried::grenade_slot(&scene.body(thrower).inventory).is_none(),
        "the grenade must have been spent"
    );
}

/// Вторая половина находки про `from_rear`: ТОЧКА ВЫСТРЕЛА считает флаг, а не отдаёт резолверу константу (`fire_between` писал `from_rear: false` литерально; `damage::armour_multiplier` всегда был верен). Отличить можно, лишь увидев, что получил резолвер ([`GameScene::debug_last_shot_from_rear`]).
/// Находится один разрешимый выстрел и стреляется ДВАЖДЫ, меняя только `facing_degrees` цели: вдоль линии огня (в спину) и против (в лицо). Зашитый `false` падает на первом утверждении, `true` на втором, чтение курса СТРЕЛКА — на одном из них (повёрнута только цель).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shot_site_computes_the_rear_flag_from_the_targets_own_live_facing() {
    let mut scene = real_h_house();
    // Перебор по номерам тел.
    let numbers: Vec<usize> = scene.body_numbers().collect();
    // Любая пара, чей выстрел резолвер принимает (линия чиста, оружие в руке); ОД и ОЗ восстанавливаются вокруг каждой пробы, чтобы поиск не исчерпал и не убил никого.
    let mut pair = None;
    'search: for shooter in numbers.iter().copied() {
        for target in numbers.iter().copied() {
            if shooter == target
                || scene
                    .try_body(target)
                    .is_none_or(|placement| placement.health.is_none())
            {
                continue;
            }
            let full = scene.body(target).health;
            scene.body_mut(shooter).current_mp = Some(500);
            scene.inflight.last_shot_from_rear = None;
            let fired = scene.fire_between(shooter, target);
            scene.body_mut(target).health = full;
            if fired && scene.debug_last_shot_from_rear().is_some() {
                pair = Some((shooter, target));
                break 'search;
            }
        }
    }
    let (shooter, target) =
        pair.expect("h_house must offer at least one shot the resolver accepts");

    let along = {
        let (from, to) = (scene.body(shooter).position, scene.body(target).position);
        glam::Vec2::new(to[0] - from[0], to[1] - from[1])
    };
    // `facing_from_heading` — точная обратная `forward` (`logic::facing`): курс тела, смотрящего ВДОЛЬ входящего выстрела (спиной к стрелку).
    let mut fire_with_target_facing = |heading: glam::Vec2| {
        let full = scene
            .body(target)
            .health
            .map(|health| health::Health::full(health.max));
        scene.body_mut(target).health = full;
        scene.body_mut(target).facing_degrees = facing::facing_from_heading(heading).to_degrees();
        scene.body_mut(shooter).current_mp = Some(500);
        scene.inflight.last_shot_from_rear = None;
        assert!(
            scene.fire_between(shooter, target),
            "the pair the search accepted must keep resolving"
        );
        scene.debug_last_shot_from_rear()
    };
    assert_eq!(
        fire_with_target_facing(along),
        Some(true),
        "the target is looking away along the line of fire -- this is a shot in the back"
    );
    assert_eq!(
        fire_with_target_facing(-along),
        Some(false),
        "the same shot with the target turned to face it"
    );
}

/// F4: выстрел действительно забирает патроны, пустой магазин действительно отказывает. Ожидаемое списание считается по колонкам оружия через [`crate::logic::shot::rounds_per_pull`] — независимо от проводки сцены, магазин заряжен с запасом: реализация, всегда списывающая `1`, падает при `qty_in_aim_shot` не `1`.
/// Половину с пустым магазином не удовлетворить удачным числом: утверждается, что отказан весь вызов.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shot_spends_the_pulls_rounds_and_an_empty_magazine_refuses_to_fire() {
    let mut scene = real_h_house();
    // Перебор по номерам тел.
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut pair = None;
    'search: for shooter in numbers.iter().copied() {
        if carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables).is_none() {
            continue;
        }
        for target in numbers.iter().copied() {
            if shooter == target
                || scene
                    .try_body(target)
                    .is_none_or(|placement| placement.health.is_none())
                // Линию стрельбы спрашивает первая пуля очереди: пара за стеной отказывается без трат, а тесту нужен выстрел, который вылетает.
                || !r6_line(&scene, shooter, target).is_clear()
            {
                continue;
            }
            let full = scene.body(target).health;
            scene.body_mut(shooter).current_mp = Some(500);
            let fired = scene.fire_between(shooter, target);
            scene.body_mut(target).health = full;
            if fired {
                pair = Some((shooter, target));
                break 'search;
            }
        }
    }
    let (shooter, target) =
        pair.expect("h_house must offer one shot from a body holding a real weapon");
    let (slot, _) = carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables)
        .expect("the search only accepted a body with an inventory weapon");
    let (weapon, _ammo) = GameScene::body_weapon(scene.body(shooter), &scene.level.item_tables)
        .expect("the same body resolves a weapon record");
    let mode = scene.body(shooter).fire_mode;
    let expected = shot::rounds_per_pull(weapon, mode, Some(100));

    // Полный магазин, записанный напрямую: счёт точен, что бы ни написал спавн.
    assert!(carried::set_rounds(
        &mut scene.body_mut(shooter).inventory,
        slot,
        100
    ));
    scene.body_mut(shooter).current_mp = Some(500);
    let full = scene.body(target).health;
    assert!(scene.fire_between(shooter, target));
    // `fire_between` только ЗАПУСКАЕТ спуск: патроны уходят по одному на пулю внутри состояния 13 `ShootActivity`, спуск нужно доиграть.
    scene.debug_finish_shot();
    scene.body_mut(target).health = full;
    assert_eq!(
        carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables),
        Some((slot, Some(100 - expected))),
        "one pull must take `rounds_per_pull` rounds, not a constant"
    );

    assert!(carried::set_rounds(
        &mut scene.body_mut(shooter).inventory,
        slot,
        0
    ));
    scene.body_mut(shooter).current_mp = Some(500);
    assert!(
        !scene.fire_between(shooter, target),
        "an empty magazine is `sub_5BA800`'s own first refusal"
    );
    assert!(
        carried::set_rounds(&mut scene.body_mut(shooter).inventory, slot, 1),
        "and the refusal is about the count, not about the slot"
    );
    scene.body_mut(shooter).current_mp = Some(500);
    let full = scene.body(target).health;
    assert!(scene.fire_between(shooter, target));
    scene.body_mut(target).health = full;
}

/// M13: критерий приёмки вехи. Жалоба: «хакера на каком-то ходу застрелили, но непонятно кто, потому что анимации стрельбы нету». Стрелок обязан ЗАПРОСИТЬ строку `Shoot` при подъёме оружия и `Shoot Recoil` **раз на пулю**, на поставочном уровне и данных. Закрепляются три факта (три бага дают неподвижное тело):
/// 1. спуск ПЕРЕЖИВАЕТ вызов, что его начал (`fire_between` — фабрика, не резолвер);
/// 2. точная последовательность клипов `sub_5BC260`: anim `12` (`Shoot`), затем `13` (`ShootRecoil`) раз на пулю `shot::rounds_per_pull`, затем `1` (`Walk`) и `2` (`Stay`) — коды из таблицы дизассемблированной `sub_545CF0`;
/// 3. обе строки РАЗРЕШАЮТ клипы в поставочном `species/*.txt` этого тела; без этого зелёный результат доказал бы лишь, что порт просит то, чего в данных может не быть.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shooting_body_asks_for_the_shoot_and_recoil_rows_once_per_bullet() {
    let mut scene = real_h_house();
    // Перебор по номерам тел.
    let numbers: Vec<usize> = scene.body_numbers().collect();
    // Любая пара, чей выстрел принимает фабрика, от тела с настоящим оружием в инвентаре (магазин, а значит число пуль, под контролем теста).
    let mut pair = None;
    'search: for shooter in numbers.iter().copied() {
        if carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables).is_none() {
            continue;
        }
        for target in numbers.iter().copied() {
            if shooter == target
                || scene
                    .try_body(target)
                    .is_none_or(|placement| placement.health.is_none())
                // Линию стрельбы спрашивает первая пуля очереди: пара за стеной отказывается без трат, а тесту нужен выстрел, который вылетает.
                || !r6_line(&scene, shooter, target).is_clear()
            {
                continue;
            }
            let full = scene.body(target).health;
            scene.body_mut(shooter).current_mp = Some(500);
            let fired = scene.fire_between(shooter, target);
            scene.debug_finish_shot();
            // Пробный выстрел может убить цель; умершее тело с карты ушло.
            if scene.try_body(target).is_some() {
                scene.body_mut(target).health = full;
            }
            if fired {
                pair = Some((shooter, target));
                break 'search;
            }
        }
    }
    let (shooter, target) =
        pair.expect("h_house must offer one shot from a body holding a real weapon");
    let (slot, _) = carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables)
        .expect("the search only accepted a body with an inventory weapon");
    assert!(carried::set_rounds(
        &mut scene.body_mut(shooter).inventory,
        slot,
        100
    ));
    let (weapon, _ammo) = GameScene::body_weapon(scene.body(shooter), &scene.level.item_tables)
        .expect("the same body resolves a weapon record");
    let mode = scene.body(shooter).fire_mode;
    let rounds = shot::rounds_per_pull(weapon, mode, Some(100));
    assert!(
        rounds > 0,
        "a pull that sends no bullet proves nothing here"
    );

    scene.body_mut(shooter).current_mp = Some(500);
    let full = scene.body(target).health;
    assert!(scene.fire_between(shooter, target));
    // (1) Спуск — ОБЪЕКТ: раньше этот вызов уже разрешал всё.
    assert!(
        scene.debug_shot_playing(),
        "the shot must outlive the call that started it -- that is the whole milestone"
    );
    let played = scene.debug_finish_shot();
    scene.body_mut(target).health = full;
    assert!(!scene.debug_shot_playing(), "and it must finish");

    // (2) Каждый запрос идёт СТРЕЛКУ, последовательность — движка.
    assert!(
        played.iter().all(|&(index, _)| index == shooter),
        "a shot animates the shooter, nobody else: {played:?}"
    );
    let actions: Vec<Action> = played.iter().map(|&(_, action)| action).collect();
    assert_eq!(
        actions.first(),
        Some(&Action::Shoot),
        "anim code 12 first -- the weapon comes up: {actions:?}"
    );
    assert_eq!(
        actions
            .iter()
            .filter(|&&action| action == Action::ShootRecoil)
            .count(),
        rounds as usize,
        "anim code 13 once per bullet of `rounds_per_pull`: {actions:?}"
    );
    assert_eq!(
        actions.last(),
        Some(&Action::Stay),
        "anim code 2 closes the activity out: {actions:?}"
    );
    assert!(
        actions.contains(&Action::Walk),
        "anim code 1 -- back onto the firing cell -- sits between the last recoil and the \
             settle: {actions:?}"
    );

    // (3) Поставочные данные реально имеют эти клипы для тела: то, что просили, можно нарисовать.
    assert!(
        scene.debug_action_clip_count(shooter, Action::Shoot) > 0,
        "the species matrix must resolve a Shoot clip for the body this test picked"
    );
    assert!(
        scene.debug_action_clip_count(shooter, Action::ShootRecoil) > 0,
        "...and a Shoot Recoil clip -- if this ever fails, MEASURE the cell, do not invent one"
    );
}

/// F3: ранение поднимает штраф характеристик тела в живой игре, аптечка опускает. Ожидаемый штраф — `delta / 5` `sub_526B50`, посчитанный здесь по реально потерянному здоровью, а не прочитанный из [`crate::logic::treatment`]: проводка с НЕВЕРНЫМ ЗНАКОМ (путаница, ради которой есть `after_health_change`) падает — спустила бы каждый слот в ноль.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_wound_raises_the_stat_penalty_and_a_medikit_lowers_it() {
    let mut scene = real_h_house();
    // Перебор по номерам тел.
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut wounded = None;
    'search: for shooter in numbers.iter().copied() {
        for target in numbers.iter().copied() {
            if shooter == target
                || scene
                    .try_body(target)
                    .is_none_or(|placement| placement.health.is_none())
            {
                continue;
            }
            scene.body_mut(shooter).current_mp = Some(5000);
            scene.body_mut(target).health = scene
                .body(target)
                .health
                .map(|health| health::Health::full(health.max));
            scene.body_mut(target).stat_penalties =
                crate::logic::treatment::StatPenalties::default();
            let before = scene.body(target).health.expect("checked above").current;
            if scene.fire_between(shooter, target) {
                // Урон ложится, когда прилетает ПУЛЯ, а не при спуске: спуск доигрывается до чтения пула.
                scene.debug_finish_shot();
                let after = scene.body(target).health.expect("checked above").current;
                if after < before {
                    wounded = Some((target, before - after));
                    break 'search;
                }
            }
        }
    }
    let (body, lost) =
        wounded.expect("h_house must offer at least one shot that actually connects");
    let expected_step = (lost / 5).max(1);
    assert_eq!(
        scene.body(body).stat_penalties.slots(),
        &[expected_step; 5],
        "{lost} points lost must raise every one of the five slots by `delta / 5`"
    );

    // Лечим аптечкой ИЗВЕСТНОЙ силы. У тела, на которое упал поиск, уже может лежать своя (`specops_1` на h_house несёт `advanced_medikit`), поэтому её аптечки изымаются первыми: ожидаемые числа — строки поставочной `standart_medikit`, а не чужой.
    let existing: Vec<usize> = scene
        .body(body)
        .inventory
        .iter_group(crate::logic::death::Group::Everything)
        .filter(|(_, item)| matches!(item, carried::Carried::Medikit { .. }))
        .map(|(slot, _)| slot)
        .collect();
    for slot in existing {
        scene.body_mut(body).inventory.take(slot);
    }
    assert_eq!(carried::medikit_slot(&scene.body(body).inventory), None);
    // Лечение берёт АКТИВНУЮ аптечку (`sub_516A10(info, 32)` = слот рук; раньше рюкзак и всёинвентарный `medikit_slot`): аптечка кладётся В РУКИ. Руки вооружённого тела заняты стволом — освобождаем.
    let held: Vec<usize> = scene
        .body(body)
        .inventory
        .iter_group(crate::logic::death::Group::Hands)
        .map(|(slot, _)| slot)
        .collect();
    for slot in held {
        scene.body_mut(body).inventory.take(slot);
    }
    let slot = scene
        .body_mut(body)
        .inventory
        .insert(
            crate::logic::death::Group::Hands,
            carried::Carried::Medikit {
                equipment: "standart_medikit".to_owned(),
                charge: Some(24),
            },
        )
        .expect("the hands take the kit");
    assert!(slot > 0);
    let hurt = scene.body(body).health.expect("checked above").current;
    let done = scene
        .debug_use_medikit(body)
        .expect("`standart_medikit` is `basic_effect 6`, `charge 24` in the shipped table");
    assert_eq!(done.spent, 6, "the shipped row's own `basic_effect`");
    assert_eq!(
        done.remaining_charge, 18,
        "24 - 6, a POOL and not a use count"
    );
    assert_eq!(
        scene.body(body).health.expect("checked above").current,
        hurt + done.restored
    );
    // `aiu_got_health` в ленте подставлен: имя пациента и прибавка, без голых `%s`/`%i`.
    let patient = &scene.body(body);
    let shown = if patient.display_name.trim().is_empty() {
        patient.sys_name.clone()
    } else {
        patient.display_name.clone()
    };
    let expected = crate::data::str_res::format2(
        scene.level.strings.get("aiu_got_health"),
        &shown,
        &done.restored.to_string(),
    );
    assert!(!expected.contains('%'), "{expected:?}");
    assert!(
        scene.debug_messages().contains(&expected),
        "лента несёт подставленное сообщение {expected:?}: {:?}",
        scene.debug_messages()
    );
    assert_eq!(
        carried::medikit_slot(&scene.body(body).inventory),
        Some((slot, Some(18))),
        "the debited charge is written back into the item, not thrown away"
    );
    // Лечение чинит штраф тем же движком: каждый слот упал.
    let after = *scene.body(body).stat_penalties.slots();
    assert!(
        after.iter().all(|slot| *slot < expected_step) || expected_step == 0,
        "healing must LOWER the penalty ({expected_step} before, {after:?} after) -- a wiring \
             that passed the health delta through unflipped would raise it instead"
    );
}

/// Огненная граната поджигает ДИСК клиньев, а не один очаг: `fiery_grenade` (range 4 ⇒ `budget = (int)(4·0.8+1) = 3` клиньев) зажигает RiskSite'ы, каждая горящая клетка отвечает `amount` flame-пары (10.0) через `cell+0x2C` и гаснет в свои [`effects::GROUND_FLAME_TURNS`] ходов (пошаговый тик), очистив всё поле.
/// Точка броска — ПРОБНАЯ открытая клетка: диск огня не кладётся на рёбра стоимостью от 80 ({ДИЗ} предикат `sub_55AB90`), бросок «куда попало» мог бы дать ноль клиньев в замурованном кармане.
/// «С Ctrl в оригинале можно кинуть гранату в рандомное место» (владелец): голая земля под Attack-курсором + метательный активный предмет = бросок В ТОЧКУ курсора, а не отказ «no body under the cursor».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_grenade_throw_goes_to_the_bare_ground_point_under_the_cursor() {
    let base = game_dir();
    if !base.is_dir() {
        return;
    }
    let assets = Rc::new(Assets::new(base));
    let mut scene = GameScene::load(assets, "china_town").expect("load");
    let thrower = a_player_hacker_at_the_atm(&mut scene, 61);
    {
        let body = scene.body_mut(thrower);
        body.strength = Some(90);
        body.dexterity = Some(90);
    }
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(thrower).inventory.slot_count())
        .start;
    scene
        .body_mut(thrower)
        .inventory
        .place(hands, carried::Carried::Grenade("handy_grenade".to_owned()));
    scene.debug_select(thrower);
    // Пустая клетка в паре клеток от бросающего: курсор-пик по земле.
    let grid = scene.debug_grid().expect("grid").clone();
    let at = scene.body(thrower).position;
    let target = grid
        .world_to_hex(at[0] + 2.0, at[1])
        .expect("a hex two units away");
    scene.debug_set_cursor_hex(Some(target));
    assert!(
        scene.debug_fire_at_cursor(),
        "бросок в точку земли должен начаться"
    );
    assert!(
        scene.debug_active_throw().is_some(),
        "граната летит -- активность броска жива"
    );
}

/// Дуга обязана КОСНУТЬСЯ пола в точке прицела (первое касание, gr3.log: «кинул зажигательную в боевика — не умер»), а докат после отскока — физика оригинала (`scripts/grenade.txt`: затухание 0.6, порог 2.0), может унести гранату на ~3 юнита. Раньше логический z клетки был ниже виденного пола, и дуга «прокусывала» его у порога цели.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_grenade_arc_touches_the_floor_at_the_aim_point() {
    let base = game_dir();
    if !base.is_dir() {
        return;
    }
    let assets = Rc::new(Assets::new(base));
    let mut scene = GameScene::load(assets, "china_town").expect("load");
    let thrower = scene
        .bodies()
        .find(|(_, placement)| placement.strength.is_some())
        .map(|(number, _)| number)
        .expect("a body with stats");
    {
        let body = scene.body_mut(thrower);
        body.strength = Some(90);
        body.dexterity = Some(90);
    }
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(thrower).inventory.slot_count())
        .start;
    scene
        .body_mut(thrower)
        .inventory
        .place(hands, carried::Carried::Grenade("handy_grenade".to_owned()));
    // Координаты владельца (gr3.log): прицел [30.5, 44.17], дистанция 5.3.
    let aim = [30.5_f32, 44.167, 0.100];
    let spot = scene
        .debug_grid()
        .and_then(|grid| grid.world_to_hex(35.5, 45.9))
        .expect("his thrower hex");
    assert!(scene.debug_teleport_body(thrower, spot), "teleport");
    assert!(scene.debug_throw_between(thrower, aim), "бросок");
    scene.debug_finish_throw();
    let flight = scene
        .debug_last_flight()
        .expect("полёт записан детонацией")
        .clone();
    // Первое касание пола: первый узел, опустившийся до z виденного пола (~0.11) ПОСЛЕ снижения с высоты глаз — узел сразу за первым «отскоком вверх».
    let first_touch = flight
        .nodes
        .windows(2)
        .find(|w| w[0].1[2] <= 0.2 && w[1].1[2] > w[0].1[2])
        .map(|w| w[0].1)
        .or_else(|| flight.nodes.last().map(|last| last.1));
    let Some(touch) = first_touch else {
        panic!("полилиния пуста: {:?}", flight.nodes);
    };
    let miss = ((touch[0] - aim[0]).powi(2) + (touch[1] - aim[1]).powi(2)).sqrt();
    assert!(
        miss <= 0.75,
        "первое касание должно быть В точке прицела, а не у порога: {miss:.2}              (касание {touch:?}, прицел {aim:?})"
    );
}

/// Радиус разброса броска меряется от ПОЗИЦИИ бросающего: {ДИЗ} `sub_5BC750` (случай `0xD`) берёт `sub_546990` тела, а не точку вылета на высоте глаз. Раньше `release_grenade` мерил от глаз и завышал дистанцию (радиус растёт с ней линейно).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_throw_scatter_distance_is_measured_from_the_thrower_position() {
    let base = game_dir();
    if !base.is_dir() {
        return;
    }
    let assets = Rc::new(Assets::new(base));
    let mut scene = GameScene::load(assets, "china_town").expect("load");
    let thrower = scene
        .bodies()
        .find(|(_, placement)| placement.strength.is_some())
        .map(|(number, _)| number)
        .expect("a body with stats");
    {
        let body = scene.body_mut(thrower);
        body.strength = Some(90);
        body.dexterity = Some(90);
    }
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(thrower).inventory.slot_count())
        .start;
    scene
        .body_mut(thrower)
        .inventory
        .place(hands, carried::Carried::Grenade("handy_grenade".to_owned()));
    let aim = [30.5_f32, 44.167, 0.100];
    let spot = scene
        .debug_grid()
        .and_then(|grid| grid.world_to_hex(35.5, 45.9))
        .expect("his thrower hex");
    assert!(scene.debug_teleport_body(thrower, spot), "teleport");
    assert!(scene.debug_throw_between(thrower, aim), "бросок");
    scene.debug_finish_throw();
    let at = scene.body(thrower).position;
    let expected =
        ((aim[0] - at[0]).powi(2) + (aim[1] - at[1]).powi(2) + (aim[2] - at[2]).powi(2)).sqrt();
    let measured = scene
        .debug_last_throw_distance()
        .expect("release_grenade записал дистанцию разброса");
    assert!(
        (measured - expected).abs() < 1e-3,
        "дистанция разброса {measured} против позиции бросающего {expected}"
    );
}

/// Параметры обломков — формулы ctor `sub_4EE760` до инструкций: масштаб
/// `(random(ScaleFactor)·0.8 + ScaleFactor·0.2)·объём^¼` в double (`0x4EEF04..0x4EEF5B`), НЕ `1+rand`; скорость — X/Y
/// величина `U[Min..Max]` с ОТДЕЛЬНЫМ знаком (`0x4EECB8`/`0x4EED02`), Z только положительная
/// (`0x4EED33`); старт-углы `U[0..2π]` (`0x40C90FDB`); RNG — 15 бросков на обломок (позиция 3,
/// скорость 5, спин 3, углы 3, масштаб 1); `age >= lifetime` ({ДИЗ} `0x4EF265` `comiss`+`jb`): на
/// равенстве исчезает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn debris_pieces_follow_the_original_ctor_formulas_and_rng_budget() {
    let mut scene = real_h_house();
    assert_eq!(scene.world.clock_seconds, 0.0, "свежая сцена: birth = 0");
    // Куб 1×1×1: r = объём^¼ = 1, слои дают int(Density)+3 = 53/153/53 обломков (Density 50/150/50, кап 384 не достигнут).
    let aabb = ([2.0, 2.0, 2.0], [3.0, 3.0, 3.0]);
    // Расход RNG: ровно 15 вещественных бросков на обломок; клон до спавна догоняет состояние за столько шагов, сколько спавн потратил.
    let mut probe = scene.world.rng;
    let spawned =
        scene.debug_spawn_debris_flight(objects::CrushType::Wood, [2.5, 2.5, 3.5], aabb, None);
    assert_eq!(spawned, 259, "int(Density·1)+3 на каждый из трёх слоёв");
    for _ in 0..15 * spawned {
        let _ = probe.next_f32();
    }
    assert_eq!(
        probe, scene.world.rng,
        "расход вещества != 15·N; probe={probe:?}, rng={:?}",
        scene.world.rng
    );
    let pieces = &scene.destruction.debris;
    let layers = [
        (50.0, 6.0, 10.0), // Density, ScaleFactor, LifeTime слоя 1
        (150.0, 3.0, 7.0), // слоя 2
        (50.0, 1.0, 12.0), // слоя 3
    ];
    let counts: [usize; 3] = layers.map(|(density, _, _)| (density as usize) + 3);
    let mut low = 0;
    for (index, &(_, scale_factor, lifetime)) in layers.iter().enumerate() {
        let high = low + counts[index];
        let layer_pieces = &pieces[low..high];
        // Масштаб слоя: [0.2·SF·r, SF·r) при r = 1; 50+ бросков не садятся на границы (min-бросок < 0.125 и max-бросок > 0.75 в выборке).
        let (min_scale, max_scale) = layer_pieces
            .iter()
            .map(|piece| piece.scale)
            .fold((f32::MAX, f32::MIN), |(a, b), s| (a.min(s), b.max(s)));
        assert!(
            min_scale >= 0.2 * scale_factor - 1e-4 && min_scale < 0.3 * scale_factor,
            "слой {index}: min масштаб {min_scale} около 0.2·SF·r = {}",
            0.2 * scale_factor
        );
        assert!(
            max_scale < scale_factor && max_scale > 0.8 * scale_factor,
            "слой {index}: max масштаб {max_scale} под верхней границей SF·r = {scale_factor}"
        );
        // Z-скорость положительна (min + dir_z·Expl, dir = +Z, Expl = 1).
        assert!(
            layer_pieces.iter().all(|piece| piece.vel[2] > 0.0),
            "слой {index}: z-скорость только вверх"
        );
        // Знаки X/Y — отдельные броски: в 100+ обломках есть оба знака.
        for axis in 0..2 {
            assert!(
                layer_pieces.iter().any(|piece| piece.vel[axis] < 0.0)
                    && layer_pieces.iter().any(|piece| piece.vel[axis] > 0.0),
                "слой {index}, ось {axis}: знаков более одного"
            );
        }
        // Старт-углы в полном обороте: выборка из 50+ накрывает больше 3π/2 (при старом `rand·π` разброс не превысил бы 180°).
        let (min_angle, max_angle) = layer_pieces
            .iter()
            .flat_map(|piece| piece.angles)
            .fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let spread = max_angle - min_angle;
        assert!(
            spread > 270.0,
            "слой {index}: углы должны жить в 2π, разброс {spread}"
        );
        // Срок жизни = LifeTime СЛОЯ.
        assert!(layer_pieces
            .iter()
            .all(|piece| (piece.lifetime - lifetime).abs() < 1e-5));
        low = high;
    }
    // Граница жизни: на age == lifetime слой уже НЕ жив ({ДИЗ} 0x4EF265 `jb`).
    scene.debug_advance_destruction(7.0);
    assert_eq!(
        scene.destruction.debris.len(),
        counts[0] + counts[2],
        "на 7.0 слой 2 умер на равенстве, слои 1/10 и 3/12 живы"
    );
    scene.debug_advance_destruction(3.0); // age = 10.0 ровно
    assert_eq!(
        scene.destruction.debris.len(),
        counts[2],
        "слой 1 умер на age == 10"
    );
    scene.debug_advance_destruction(2.0); // age = 12.0 ровно
    assert!(
        scene.destruction.debris.is_empty(),
        "слой 3 умер на age == 12"
    );
}

/// Стекло — вход ПУЛИ (прилёт без цели в AABB) и вход СКРИПТА (`destruct(имя)`, DestructAct 0x630D10: radius 0 ⇒ безусловно). china_town ставит 85 стеклянных записей; обе записи ломаются одноразово, прилёт мимо всех коробок ничего не меняет.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_point_shot_arrival_and_a_script_destruct_break_glass_on_china_town() {
    let mut scene = real_level("china_town");
    // (а) Скриптовый destruct по имени — первая стеклянная запись карты.
    let glass = scene
        .objects
        .level
        .iter()
        .find(|object| object.crush_type == objects::CrushType::Glass && object.is_destructible())
        .expect("china_town ставит стекло")
        .clone();
    crate::logic::pol::world::ScriptWorld::destruct(&mut scene, &glass.name);
    assert!(
        scene.objects.level.is_destroyed(&glass.name),
        "DestructAct ломает без проверки прочности (hp {:?})",
        glass.hitpoints
    );
    assert_eq!(
        scene.destroy_object(&glass.name, "script", None),
        None,
        "повторный акт ничего не делает"
    );
    // Меш скрыт тем же механизмом, что у взрыва.
    let placement_index = scene
        .objects
        .level
        .iter()
        .position(|object| object.name == glass.name)
        .expect("размещение найдено");
    for &draw_index in scene
        .objects
        .object_draws
        .get(&placement_index)
        .into_iter()
        .flatten()
    {
        assert!(scene.world.prepared.draws[draw_index].indices.is_empty());
    }
    // Скриптовый destruct БЕЗ точки удара тоже даёт осколки — треугольники меша (dir = 0,0,1), каждый отдельным дроу `shard:{имя}:{i}` в слепке уровня.
    let shards = scene.debug_shard_pushes();
    assert!(
        !shards.is_empty(),
        "разбитое стекло оставило осколки-треугольники"
    );
    assert!(
        scene
            .world
            .prepared
            .draws
            .iter()
            .any(|draw| draw.name.starts_with(&format!("shard:{}:", glass.name))),
        "осколкам заведены свои дроу в слепке"
    );

    // (б) Пуля: прилёт БЕЗ цели внутрь AABB ЦЕЛОГО стекла (с ненулевым габаритом — бывают и нулевые компоненты) — разрушение безусловное.
    let target = scene
        .objects
        .level
        .iter()
        .find(|object| {
            object.crush_type == objects::CrushType::Glass
                && object.is_destructible()
                && !scene.objects.level.is_destroyed(&object.name)
                && object
                    .box_size
                    .is_some_and(|size| size.iter().all(|axis| axis.abs() > f32::EPSILON))
        })
        .expect("есть целое стекло с полным габаритом")
        .clone();
    let centre = target.box_centre().expect("box_size есть");
    let destroyed_before = scene
        .objects
        .level
        .iter()
        .filter(|object| scene.objects.level.is_destroyed(&object.name))
        .count();
    scene.apply_bullet_arrival(
        0,
        shoot_activity::PendingHit {
            arrive_at: 0.0,
            target: None,
            point: centre,
            outcome: attack::BulletResolved {
                roll: None,
                accuracy_percent: 0,
                distance: 0.0,
                hit: false,
                zone: None,
                damage: None,
                reaction: None,
            },
        },
        "trace_small_line_orange",
    );
    assert!(scene.objects.level.is_destroyed(&target.name));
    // (в) Прилёт мимо всех коробок не ломает ничего.
    scene.apply_bullet_arrival(
        0,
        shoot_activity::PendingHit {
            arrive_at: 0.0,
            target: None,
            point: [1.0e5, 1.0e5, 0.0],
            outcome: attack::BulletResolved {
                roll: None,
                accuracy_percent: 0,
                distance: 0.0,
                hit: false,
                zone: None,
                damage: None,
                reaction: None,
            },
        },
        "trace_small_line_orange",
    );
    assert_eq!(
        scene
            .objects
            .level
            .iter()
            .filter(|object| scene.objects.level.is_destroyed(&object.name))
            .count(),
        destroyed_before + 1,
        "ровно одно новое разрушение -- мимо коробок пуля ничего не ломает"
    );
    let trace = scene.debug_drain_trace();
    assert_eq!(
        trace
            .iter()
            .filter(|event| event.kind == "object_smash")
            .count(),
        2,
        "обе поломки в трассе: {trace:?}"
    );
    // LifeTime слоя (3.5 с) убирает осколки В ПОЛЁТЕ, и они двигались до того (тик sub_4D1570: sub-шаг меняет матрицы).
    let before: Vec<[f32; 16]> = scene.debug_shard_pushes().iter().map(|(_, m)| *m).collect();
    scene.debug_advance_destruction(0.25);
    let after: Vec<[f32; 16]> = scene.debug_shard_pushes().iter().map(|(_, m)| *m).collect();
    assert!(
        !before.is_empty() && before != after,
        "осколки летают: подшаг тика двигает их"
    );
    for _ in 0..80 {
        scene.debug_advance_destruction(0.05); // 4.0 сек > LifeTime 3.5
    }
    assert!(
        scene.debug_shard_pushes().is_empty(),
        "осколки исчезают по LifeTime, не оседая"
    );
}

/// «Исход 4»: пуля видит меш объекта. Выстрел В ТОЧКУ сквозь целое стекло разрушает его точкой ПЕРЕСЕЧЕНИЯ (не прицела), прилёт за стекло не летит — разрушено ровно одно, это стекло.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_point_shot_through_intact_glass_breaks_the_glass_and_nothing_else() {
    let mut scene = real_level("china_town");
    // Стекло с полным габаритом и СВОИМИ дроу: габарит кандидата не должен пересекаться с ЧУЖИМ destructible-габаритом, иначе прилёт в точку пересечения поймает и соседа, а проверка требует ровно одно разрушение.
    let glass = scene
        .objects
        .level
        .iter()
        .enumerate()
        .find(|(_, object)| {
            object.crush_type == objects::CrushType::Glass
                && object.is_destructible()
                && !scene.objects.level.is_destroyed(&object.name)
                && object
                    .box_size
                    .is_some_and(|size| size.iter().all(|axis| axis.abs() > 0.2))
                && object.box_aabb().is_some_and(|own| {
                    scene.objects.level.iter().all(|other| {
                        other.name == object.name
                            || !other.is_destructible()
                            || scene.objects.level.is_destroyed(&other.name)
                            || !other.box_aabb().is_some_and(|(low, high)| {
                                // Пересечение AABB по всем осям; касающиеся коробки (общая грань, зазор < 1e-3) тоже считаются: прилёт на грань ловит соседа включительно.
                                (0..3).all(|axis| {
                                    low[axis] - 1e-3 < own.1[axis]
                                        && own.0[axis] < high[axis] + 1e-3
                                })
                            })
                    })
                })
        })
        .map(|(index, object)| (index, object.clone()))
        .expect("china_town ставит уединённое стекло");
    let draws: Vec<usize> = scene
        .objects
        .object_draws
        .get(&glass.0)
        .cloned()
        .unwrap_or_default();
    assert!(!draws.is_empty(), "у стекла есть свои дроу");
    let centre = glass.1.box_centre().expect("box_size есть");
    // Стрелок: игрок с оружием и ходами, в 2 гексах от стекла.
    let grid = scene.debug_grid().expect("china_town ships a grid").clone();
    let (gx, gy) = crate::logic::hex::world_to_hex_coords(centre[0], centre[1]);
    let (gx, gy) = (gx.max(0) as usize, gy.max(0) as usize);
    let near = (0..crate::logic::grid::EDGES)
        .filter_map(|dir| grid.neighbour(gx, gy, dir))
        .find(|&hex| scene.debug_occupant_of_hex(hex).is_none())
        .or_else(|| grid.neighbour(gx, gy, 0))
        .expect("у стекла есть соседний гекс");
    let shooter = scene
        .bodies()
        .map(|(number, _)| number)
        .next()
        .expect("china_town расставляет тела — любой годится в стрелки");
    assert!(
        scene.debug_teleport_body(shooter, near),
        "телепорт к стеклу"
    );
    {
        let body = scene.body_mut(shooter);
        body.current_mp = Some(50);
        body.fire_mode = crate::logic::accuracy::FireMode::Aimed;
    }
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(shooter).inventory.slot_count())
        .start;
    scene.body_mut(shooter).inventory.place(
        hands,
        carried::Carried::Weapon {
            weapon: "du".to_owned(),
            ammo: Some("standart_shell".to_owned()),
            rounds: Some(10),
        },
    );
    // Точка ЗА стеклом: центр + направление «от стрелка через центр», 1.2 юнита дальше.
    let shooter_pos = scene
        .debug_body_world_position(shooter)
        .expect("тело на месте");
    let forward = normalized_dir(centre, Some(shooter_pos));
    let aim = [
        centre[0] + forward[0] * 1.2,
        centre[1] + forward[1] * 1.2,
        centre[2] + forward[2] * 1.2,
    ];
    // Разрушение ИМЕННОЕ (одно имя — один флаг), счёт по УНИКАЛЬНЫМ именам: у china_town есть дубликаты записей (light03×2) с общим флагом.
    let destroyed_before: usize = scene
        .objects
        .level
        .iter()
        .filter(|object| scene.objects.level.is_destroyed(&object.name))
        .map(|object| object.name.clone())
        .collect::<BTreeSet<_>>()
        .len();
    assert!(
        scene.debug_shoot_at_point(shooter, aim),
        "выстрел в точку состоялся (линия огня чиста)"
    );
    scene.debug_finish_shot();
    assert!(
        scene.objects.level.is_destroyed(&glass.1.name),
        "стекло разрушено пулей «исходом 4»"
    );
    let destroyed_names: BTreeSet<String> = scene
        .objects
        .level
        .iter()
        .filter(|object| scene.objects.level.is_destroyed(&object.name))
        .map(|object| object.name.clone())
        .collect();
    assert_eq!(
        destroyed_names.len(),
        destroyed_before + 1,
        "ровно одно разрушение (разрушено: {destroyed_names:?}): прилёт в точку \
             пересечения больше ничего не сломал"
    );
    assert!(
        !scene.debug_shard_pushes().is_empty(),
        "разбитое пулей стекло оставило осколки"
    );
}

/// Реальный корпус: попадание пули ПО ЖИВОМУ ТЕЛУ играет эффект в момент ПРИЛЁТА — тот, что назвала колонка `hit_effect`, но по ЗАКОНУ НАБОРА ДВУХТОЧЕЧНОЙ перегрузки `sub_49BF30` ([`effects::PlayRoute::TwoPoint`], контракт крови):
/// фонтаны крови (26) и декали (31) в наборе ЖИВУТ, линии трассеров (1), дым/огонь (12/14) и искры (4) — нет. Раньше попадание гнали через выстрельный набор `sub_49F010`, кровь не рисовалась вовсе.
/// `hit_small_blood` — слой `ShootSmokeEffect` (26): порождается. `trace_small_line_orange` (`LineEffect`, 1) отсюда НЕ порождается — трассером заведует `sub_5BA690`. `hit_huge_g_explosion_fire` из своего состава порождает ТОЛЬКО декаль (31).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_landed_shot_plays_its_hit_effect_on_arrival_and_not_at_the_pull() {
    let mut scene = real_level("h_sandbox");
    let target = scene
        .bodies()
        .find(|(_, placement)| placement.health.is_some_and(|health| health.current > 1))
        .map(|(number, _)| number)
        .expect("на h_sandbox есть тело с запасом HP");
    let shooter = scene
        .body_numbers()
        .find(|&number| number != target)
        .expect("на карте не одно тело");
    assert!(scene.debug_effect_systems().is_empty());
    // `hit: true, damage: None, reaction: None` — попадание «без последствий», чтобы проверять ИМЕННО маршрут эффекта. Имя системы — второй аргумент [`Self::apply_bullet_arrival`] (колонка `hit_effect` патрона).
    let arrival = |target: usize| shoot_activity::PendingHit {
        arrive_at: 0.0,
        target: Some(target),
        point: [0.0; 3],
        outcome: attack::BulletResolved {
            roll: None,
            accuracy_percent: 100,
            distance: 0.0,
            hit: true,
            zone: None,
            damage: None,
            reaction: None,
        },
    };
    // Кровавый патрон: фонтан (26 ∈ TWO_POINT) жив — кровь при попадании ЕСТЬ.
    scene.apply_bullet_arrival(shooter, arrival(target), "hit_small_blood");
    let live = scene.debug_effect_systems();
    assert!(
        live.contains(&"hit_small_blood"),
        "эффект патрона идёт двухточечным маршрутом sub_49BF30: {live:?}"
    );
    // Попадание без урона кровь повреждателя не зовёт: драйвер `sub_584D60` включается только от строки урона типа «удар/энергия» больше 10 или от смерти.
    assert!(
        !live.contains(&effects::FRESH_MEAT)
            && !live.contains(&effects::HIT_BLOOD)
            && !live.contains(&effects::HIT_LARGE_BLOOD),
        "обычное попадание не рисует ни мяса, ни фонтанов повреждателя: {live:?}"
    );

    // Линия-трассер (1) из набора `sub_49BF30` выпадает: трассер — отдельный вызов.
    let mut quiet_tracer = real_level("h_sandbox");
    quiet_tracer.apply_bullet_arrival(shooter, arrival(target), "trace_small_line_orange");
    assert!(
        quiet_tracer
            .debug_effect_systems()
            .iter()
            .all(|name| *name != "trace_small_line_orange"),
        "LineEffect не входит в набор sub_49BF30: {:?}",
        quiet_tracer.debug_effect_systems()
    );

    // Взрывная система даёт только декаль (31 ∈ TWO_POINT): дым/огонь/вспышки молчат.
    let mut mark_only = real_level("h_sandbox");
    mark_only.apply_bullet_arrival(shooter, arrival(target), "hit_huge_g_explosion_fire");
    let materials: Vec<String> = mark_only
        .debug_effect_sprites(mark_only.world.clock_seconds)
        .into_iter()
        .map(|(material, _)| material)
        .collect();
    assert!(
        materials
            .iter()
            .any(|material| material.starts_with("blackmark")),
        "декаль взрывной системы (31) жива в наборе sub_49BF30: {materials:?}"
    );
    assert!(
        materials.iter().all(|material| {
            material.starts_with("blackmark")
                || material == "fresh_meat"
                || material == "hit_blood2"
        }),
        "дым/огонь/искры из этого пути НЕ порождаются: {materials:?}"
    );

    // Промах не играет ничего: `sub_5B9D60` на кодах 0/1 отдаёт пустую строку.
    let miss = |target: usize| shoot_activity::PendingHit {
        arrive_at: 0.0,
        target: Some(target),
        point: [0.0; 3],
        outcome: attack::BulletResolved {
            roll: None,
            accuracy_percent: 100,
            distance: 0.0,
            hit: false,
            zone: None,
            damage: None,
            reaction: None,
        },
    };
    let mut quiet = real_level("h_sandbox");
    quiet.apply_bullet_arrival(shooter, miss(target), "trace_small_line_orange");
    assert!(
        quiet.debug_effect_systems().is_empty(),
        "промах визуала не даёт"
    );
}

/// Слот драйвера по исходу попадания {ДИЗ 0x584D60}: живая цель — фонтаны только от строки урона типа «удар/энергия» больше 10; смерть без разрыва — фонтаны; смерть с разрывом — куски.
#[test]
fn the_damager_calls_its_blood_driver_only_for_heavy_hits_and_deaths() {
    use crate::level::scene::combat::hits::Bleeding;
    use crate::logic::damage::{BlockOutcome, DamageOutcome, SlotOutcome};
    use crate::logic::items::DamageType;
    let slot = |damage_type, scaled| SlotOutcome {
        damage_type,
        base: scaled,
        scaled,
        outcome: DamageOutcome::Nothing,
        counted: 0,
    };
    let bullet = |slots: [SlotOutcome; 3]| attack::BulletResolved {
        roll: None,
        accuracy_percent: 100,
        distance: 0.0,
        hit: true,
        zone: None,
        damage: Some(BlockOutcome {
            slots,
            health_lost: 0,
            total: 0,
        }),
        reaction: None,
    };
    let none = slot(DamageType::None, 0);
    let light = bullet([slot(DamageType::Strike, 10), none, none]);
    assert_eq!(
        Bleeding::of_hit(&light, false, false),
        Bleeding::None,
        "10 — не больше 10"
    );
    let heavy = bullet([slot(DamageType::Strike, 11), none, none]);
    assert_eq!(Bleeding::of_hit(&heavy, false, false), Bleeding::Fountains);
    let energy_third = bullet([none, none, slot(DamageType::Energy, 30)]);
    assert_eq!(
        Bleeding::of_hit(&energy_third, false, false),
        Bleeding::Fountains
    );
    let fire = bullet([
        slot(DamageType::Flame, 90),
        slot(DamageType::Shock, 90),
        none,
    ]);
    assert_eq!(
        Bleeding::of_hit(&fire, false, false),
        Bleeding::None,
        "огонь и шок не кровоточат"
    );
    assert_eq!(
        Bleeding::of_hit(&light, true, false),
        Bleeding::Fountains,
        "смерть: порога нет"
    );
    assert_eq!(
        Bleeding::of_hit(&light, true, true),
        Bleeding::Gibs,
        "разрыв — куски"
    );
}

/// Живое тело: два фонтана `hit_blood` рождаются у ЖЕРТВЫ (не у стрелка), куски `fresh_meat` — только при разрыве и без фонтанов.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn blood_fountains_and_gibs_come_from_the_victim() {
    let mut scene = real_level("h_sandbox");
    let target = scene
        .bodies()
        .find(|(_, placement)| !placement.is_tech && !placement.is_robot)
        .map(|(number, _)| number)
        .expect("есть живое тело");
    let at = scene.body(target).position;
    scene.debug_bullet_impact_effects(target, [at[0] + 1.0, at[1], at[2] + 1.2], "", 1);
    let live = scene.debug_effect_systems();
    assert_eq!(
        live.iter()
            .filter(|name| **name == effects::HIT_BLOOD)
            .count(),
        2,
        "{live:?}"
    );
    assert!(!live.contains(&effects::FRESH_MEAT));
    // Спрайты фонтана рождаются в точке жертвы (z + 1.0 над землёй), а не в точке выстрела.
    let sprites = scene.debug_effect_sprites(scene.world.clock_seconds);
    let blood = sprites
        .iter()
        .find(|(m, _)| m == "hit_blood2")
        .expect("кровь рисуется");
    for sprite in &blood.1 {
        assert!(
            (sprite.position[0] - at[0]).abs() < 0.05 && (sprite.position[1] - at[1]).abs() < 0.05,
            "{sprite:?}"
        );
    }

    let mut gibs = real_level("h_sandbox");
    gibs.debug_bullet_impact_effects(target, [at[0] + 1.0, at[1], at[2] + 1.2], "", 2);
    let live = gibs.debug_effect_systems();
    assert_eq!(live, vec![effects::FRESH_MEAT], "разрыв: только куски");
    // Куски летят: через секунду капли разбросаны по пути, а не стоят в точке жертвы.
    let mut now = gibs.world.clock_seconds;
    for _ in 0..20 {
        now += 0.05;
        gibs.debug_tick_effects(now);
    }
    let sprites = gibs.debug_effect_sprites(now);
    let meat = sprites
        .iter()
        .find(|(m, _)| m == "fresh_meat")
        .expect("капли есть");
    let spread = meat
        .1
        .iter()
        .map(|s| ((s.position[0] - at[0]).powi(2) + (s.position[1] - at[1]).powi(2)).sqrt())
        .fold(0.0_f32, f32::max);
    assert!(spread > 0.3, "куски разлетелись: {spread}");
}

/// Попадание в ТЕХНИКУ играет hit_effect СТРОКИ техники, а НЕ патрона: {ДИЗ} `sub_5BA440` ветвь B читает имя из записи техники (`sub_537840` = tech+168; {ДАН} у 47/59 строк tech.txt колонка ПУСТА — дрон при попадании визуально молчит, у 12 — свои искры/дым).
/// Кровь и мясо — слот 0 `UsualHumanDriver` (`sub_584C60`) — ЖИВОЙ цели; смерть техники — взрыв `death_effect` (`VehicleDeathStrategy`). Звуковой столбец техники (`damage_sound`, напр. `tech/patrol_drone_d`) портом не проводится — долг.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shot_at_a_drone_plays_the_shooters_ammo_effect_and_never_blood() {
    let mut scene = real_level("h_house");
    let drone = scene
        .body_numbers()
        .find(|&number| {
            scene.world.entities.payload(number).is_some_and(|body| {
                body.death_strategy == crate::logic::death::DeathStrategy::Vehicle
            })
        })
        .expect("h_house ships patrol_drone/cyber_spider");
    let shooter = scene
        .body_numbers()
        .find(|&number| number != drone)
        .expect("на карте не одно тело");
    assert!(scene.debug_effect_systems().is_empty());

    let arrival = |target: usize| shoot_activity::PendingHit {
        arrive_at: 0.0,
        target: Some(target),
        point: [0.0; 3],
        outcome: attack::BulletResolved {
            roll: None,
            accuracy_percent: 100,
            distance: 0.0,
            hit: true,
            zone: None,
            damage: None,
            reaction: None,
        },
    };
    // Эффект попадания — ПАТРОНА стрелка (`sub_5BA440` читает оружие стрелка), а не строки техники-ЖЕРТВЫ: у дрона колонка пуста, и патрон всё равно играет; крови и мяса на технику нет.
    assert!(scene.body(drone).tech_hit_effect.is_empty());
    scene.apply_bullet_arrival(shooter, arrival(drone), "hit_small_sparks");
    let live = scene.debug_effect_systems();
    assert!(
        live.contains(&"hit_small_sparks"),
        "эффект патрона стрелка: {live:?}"
    );
    assert!(
        !live.contains(&effects::FRESH_MEAT) && !live.contains(&effects::HIT_LARGE_BLOOD),
        "кровь и мясо на технику не идут: {live:?}"
    );

    // Собственный `hit_effect` строки жертвы (у танка `hit_huge_g_explosion` — взрыв с декалью) на чужую пулю НЕ играет.
    scene.body_mut(drone).tech_hit_effect = "hit_large_sparks".to_owned();
    scene.apply_bullet_arrival(shooter, arrival(drone), "hit_small_sparks");
    assert!(
        !scene.debug_effect_systems().contains(&"hit_large_sparks"),
        "эффект строки жертвы не играет: {:?}",
        scene.debug_effect_systems()
    );
}

// Ранения: повреждатель `sub_584D60` заказывает ЖЕРТВЕ клип `Hurt` (код 4) или `Fall` (код 7, сумма физ. слотов урона более 40 — `damage::hit_reaction`) поверх текущего движения, тем же переводчиком `sub_545CF0`, что все коды деятельности.

/// Несмертельное попадание НАСТОЯЩИМ выстрелом (как `the_tracer_visual_follows_the_actually_hit_bystander`: реальные [`Self::fire_between`] и продвинутые часы): жертва получает заказ клипа `Hurt` с выбранным жребием вариантом. Стрелок — с лёгким ЗАРЯЖЕННЫМ оружием (сумма физ. слотов ≤ 40), код точно `Light` → `Hurt`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_survived_hit_orders_the_victims_hurt_clip() {
    let mut scene = real_h_house();
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut picked = None;
    'search: for &shooter in &numbers {
        let Some((slot, _)) =
            carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables)
        else {
            continue;
        };
        // Сумма ФИЗИЧЕСКИХ слотов оружия — та, что читает `damage::hit_reaction`: Flame и компания в неё не входят (`contributes_to_total`).
        let Some((weapon, ammo)) =
            GameScene::body_weapon(scene.body(shooter), &scene.level.item_tables)
        else {
            continue;
        };
        let total: i32 = damage::shot_slots(weapon, ammo)
            .iter()
            .map(|slot| {
                if damage::contributes_to_total(slot.damage_type) {
                    slot.amount
                } else {
                    0
                }
            })
            .sum();
        if total == 0 || total > 40 {
            continue;
        }
        // Патроны ЗАРЯЖАЮТСЯ явно: стрелок с пустым магазином пули не производит.
        assert!(carried::set_rounds(
            &mut scene.body_mut(shooter).inventory,
            slot,
            100
        ));
        for &victim in &numbers {
            // Жертва — человек с непустой ячейкой `Hurt` ТЕКУЩЕЙ стойки: пустая ячейка (приседные блоки, техника) жребия не крутит, вариант остаётся рендеру — деградация данных, не предмет проверки.
            let Some(placement) = scene.try_body(victim) else {
                continue;
            };
            if placement.health.is_none() || placement.is_vehicle {
                continue;
            }
            let has_hurt_cell = scene.body_pools(victim).is_some_and(|pools| {
                !pools
                    .for_stance(placement.stance)
                    .cell(Action::Hurt)
                    .is_empty()
            });
            if !has_hurt_cell {
                continue;
            }
            // Жертва переживёт любую пулю этой карты, стрелок заведомо попадает.
            scene.body_mut(victim).health = Some(crate::logic::health::Health {
                current: 500,
                max: 500,
            });
            scene.body_mut(shooter).current_mp = Some(500);
            scene.body_mut(shooter).fire_mode = accuracy::FireMode::Aimed;
            scene.body_mut(shooter).accuracy_bonus = 10_000;
            if scene.debug_fire_between(shooter, victim) {
                picked = Some((shooter, victim, total));
                break 'search;
            }
            scene.debug_finish_shot();
        }
    }
    let (_shooter, victim, _total) =
        picked.expect("h_house обязана предложить лёгкий ствол и живую цель");
    // Пули гибнут в геометрии уровня (стена ДО всяких бросков), поэтому, как в `the_tracer_visual_follows_the_actually_hit_bystander`: оба тела в «небо» на z+50, луч строго горизонтален и геометрию не встречает.
    let at = scene.body(_shooter).position;
    let sky = at[2] + 50.0;
    scene.body_mut(_shooter).position = [at[0], at[1], sky];
    scene.body_mut(victim).position = [at[0] + 6.0, at[1] + 2.0, sky];
    // Жертва переживёт любую пулю этой карты, стрелок заведомо попадает.
    scene.body_mut(victim).health = Some(crate::logic::health::Health {
        current: 500,
        max: 500,
    });
    scene.body_mut(_shooter).current_mp = Some(500);
    scene.body_mut(_shooter).fire_mode = accuracy::FireMode::Aimed;
    scene.body_mut(_shooter).accuracy_bonus = 10_000;
    assert!(scene.debug_fire_between(_shooter, victim), "выстрел начат");
    scene.debug_finish_shot();
    let dealt = 500 - scene.body(victim).health.expect("жертва жива").current;
    assert!(
        dealt > 0,
        "пуля со стопроцентной точностью обязана была попасть"
    );
    let drawn = scene
        .drawn_body(victim)
        .expect("жертва рисуется на h_house");
    let pushes = scene.take_character_pushes();
    let (action, clip) = pushes
        .actions
        .iter()
        .rev()
        .find_map(|&(index, action, clip)| (index == drawn).then_some((action, clip)))
        .unwrap_or_else(|| {
            panic!(
                "жертва {victim} получила заказ клипа ранения: {:?}",
                pushes.actions
            )
        });
    assert_eq!(action, Action::Hurt, "Light-код 4 — строка Hurt");
    assert!(
        clip.is_some(),
        "вариант клипа выбран жребием записи (KDR-34), а не оставлен рендеру"
    );
}

/// `reaction: Heavy` (код 7 — сумма физ. слотов более 40) заказывает строку `Fall`, а не `Hurt`. Прямой заказ [`Self::apply_bullet_arrival`] — та же дверь, которой `a_landed_shot_plays_its_hit_effect_on_arrival_and_not_at_the_pull` меряет визуал.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_heavy_reaction_orders_the_fall_clip_not_hurt() {
    let mut scene = real_level("h_sandbox");
    let target = scene
        .bodies()
        .find(|&(number, placement)| {
            placement.health.is_some_and(|health| health.current > 1)
                && scene.drawn_body(number).is_some()
        })
        .map(|(number, _)| number)
        .expect("на h_sandbox есть рисуемое тело с запасом HP");
    let shooter = scene
        .body_numbers()
        .find(|&number| number != target)
        .expect("на карте не одно тело");
    let mut bullet = cheat_bullet(target, 5);
    bullet.outcome.reaction = Some(crate::logic::damage::HitReaction::Heavy);
    scene.apply_bullet_arrival(shooter, bullet, "-");
    let drawn = scene
        .drawn_body(target)
        .expect("цель рисуется на h_sandbox");
    let pushes = scene.take_character_pushes();
    assert!(
        pushes.actions.iter().any(|&(index, action, clip)| {
            index == drawn && action == Action::Fall && clip.is_some()
        }),
        "код 7 — строка Fall: {:?}",
        pushes.actions
    );
}

/// Сквозная проводка: выстрел на настоящей карте пишет в трейс `acc=`, и число сходится с `accuracy::shot_accuracy` на ТЕХ ЖЕ данных оружия/патрона и дистанции из трейса (конус-константа 1.0 давала 100% везде ближе 17 юнитов, формула с `max_scatter`/`falloff_level` — нет).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_scene_shot_prices_accuracy_from_the_weapon_and_cartridge() {
    let mut scene = real_h_house();
    // Пара, чей выстрел заводится И ДОЛЕТАЕТ: стрелок с оружием в инвентаре, живая цель. «Завёлся» не значит «долетел»: выстрел сквозь стену стартует, пуля умирает в геометрии без `shot_hit`, а стенду сходимости нужна долетевшая — пара ищется по прилёту.
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut pair = None;
    'search: for shooter in numbers.iter().copied() {
        if carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables).is_none() {
            continue;
        }
        for target in numbers.iter().copied() {
            if shooter == target
                || scene
                    .try_body(target)
                    .is_none_or(|placement| placement.health.is_none())
            {
                continue;
            }
            let full = scene.body(target).health;
            scene.body_mut(shooter).current_mp = Some(5000);
            let fired = scene.fire_between(shooter, target);
            scene.debug_finish_shot();
            let arrived = scene
                .debug_drain_trace()
                .into_iter()
                .any(|event| event.kind == "shot_hit");
            // Пробный выстрел может убить цель; умершее тело с карты ушло.
            if scene.try_body(target).is_some() {
                scene.body_mut(target).health = full;
            }
            if fired && arrived {
                pair = Some((shooter, target));
                break 'search;
            }
        }
    }
    let (shooter, target) =
        pair.expect("h_house must offer one pair whose shot the factory accepts");
    // Ссылки-владельцы живут в таблицах, а не в теле: до мутаций снимаем имена записей и переищем по имени — те же строки, то же содержимое.
    let names = {
        let body = scene.body(shooter);
        let (weapon, ammo) = GameScene::body_weapon(body, &scene.level.item_tables)
            .expect("the shooter resolves a weapon record");
        (
            weapon.common.sys_name.clone(),
            ammo.map(|a| a.common.sys_name.clone()),
            body.accuracy.unwrap_or(0.0),
            body.stance == movepoints::Stance::Crouch,
            body.fire_mode,
        )
    };
    let inv = scene
        .level
        .unit_inv
        .expect("h_house ships unit_inv constants");
    // Копии записей: ссылки на таблицы сцены переживают мутации сцены только по значению.
    let weapon = scene
        .level
        .item_tables
        .weapons
        .get(names.0.as_str())
        .expect("the resolved weapon is a shipped row")
        .clone();
    let ammo = names.1.as_deref().map(|name| {
        scene
            .level
            .item_tables
            .ammunition
            .get(name)
            .expect("the resolved cartridge is a shipped row")
            .clone()
    });

    scene.debug_drain_trace();
    scene.body_mut(shooter).current_mp = Some(5000);
    assert!(scene.fire_between(shooter, target));
    scene.debug_finish_shot();
    let hit = scene
        .debug_drain_trace()
        .into_iter()
        .find(|event| event.kind == "shot_hit")
        .expect("the fired bullet must reach the arrival trace");
    let data = hit.data;

    // `acc=84% roll 0.731 dist=22.6 landed=true zone=Body hp=16 -> 4`
    let parse = |key: &str| {
        let start = data.find(key).expect("the trace line carries the key") + key.len();
        let rest = &data[start..];
        let end = rest
            .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-')
            .unwrap_or(rest.len());
        rest[..end].parse::<f32>().expect("a plain number")
    };
    let traced_acc = parse("acc=");
    let traced_dist = parse("dist=");

    let inputs = crate::logic::accuracy::ShotInputs {
        unit_accuracy: names.2,
        weapon_accuracy: weapon.basic_accuracy_percent as f32,
        falloff: attack::accuracy_falloff(ammo.as_ref()),
        distance: traced_dist,
        sitting: names.3,
        mode: names.4,
    };
    let expected = accuracy::shot_accuracy(&inv, inputs, attack::cone_angle_degrees(&weapon));
    assert_eq!(
        traced_acc as i32, expected,
        "the trace's acc must be the formula on the weapon's cone and the cartridge falloff \
             (trace: {data})"
    );
    // Содержательность: дистанция такова, что конус-константа 1.0 дала бы 100 (`radius = dist*tan(1°) < min_scatter`), а формула с данными — нет. Если пара встала слишком близко, тест ничего не доказывает — мерить, не подгонять.
    let as_old_port = accuracy::shot_accuracy(
        &inv,
        crate::logic::accuracy::ShotInputs {
            falloff: 1.0,
            ..inputs
        },
        1.0,
    );
    assert!(
        expected == 100 || as_old_port != expected,
        "at dist {traced_dist} the data-driven cone must differ from the 1.0-degree constant"
    );
    // Анти-регрессия: резолвер, вернувшийся к константам (конус 1.0°, falloff 1.0), дал бы в трейсе СТАРУЮ цену; на дистанции, где цены различны, это падение.
    if expected != as_old_port {
        assert_ne!(
            traced_acc as i32, as_old_port,
            "the trace shows the 1.0-degree-constant price -- the resolver stopped reading \
                 the weapon's cone and the cartridge falloff (trace: {data})"
        );
    }
}

/// Разрядка: заряженный ствол отдаёт журнал на курсор и остаётся ПУСТЫМ (`rounds == Some(0)`, а не «счёт не ведётся») и потому не стреляет; разрядка пустого ствола ничего не кладёт на курсор (стопки из нуля патронов в игре нет).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_unloaded_weapon_is_empty_and_unloading_an_empty_one_yields_nothing() {
    let mut scene = real_h_house();
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let shooter = numbers
        .iter()
        .copied()
        .find(|&body| {
            carried::armed_slot(&scene.body(body).inventory, &scene.level.item_tables).is_some()
        })
        .expect("h_house несёт вооружённое тело");
    let (slot, _) = carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables)
        .expect("найден по оружию");
    let ammo = scene
        .level
        .item_tables
        .ammunition
        .keys()
        .next()
        .expect("таблица патронов не пуста")
        .clone();
    if let Some(carried::Carried::Weapon {
        ammo: a, rounds, ..
    }) = scene.body_mut(shooter).inventory.slot_mut(slot)
    {
        *a = Some(ammo);
        *rounds = Some(5);
    }
    scene.inventory.held = None;
    assert!(scene.debug_unload_weapon(shooter).is_some());
    scene.inventory.held = None;
    let (_slot, loaded) =
        carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables)
            .expect("ствол на месте");
    assert_eq!(loaded, Some(0), "разряженный ствол пуст, а не «без счёта»");
    assert!(!shot::has_rounds(loaded));

    // Разрядка пустого: ничего на курсоре.
    assert!(scene.debug_unload_weapon(shooter).is_none());
    assert!(
        scene.inventory.held.is_none(),
        "нулевой стопки быть не должно"
    );
}

/// Гранатомёт: патрон с радиусом (`standart_grenade`, `damage_radius 5`) при прилёте взрывается по площади и ранит не только цель, но и тело рядом с ней. {ДИЗ} `sub_5BA080` → `DamagerImp` → `ParadiseExpMan` → `sub_401760`: обход всех сущностей по радиусу блока.
/// Раньше выстрел бил только цель прямым попаданием (а промах не бил никого), радиус патрона не читался нигде.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_grenade_launcher_shell_blasts_the_body_next_to_its_target() {
    let mut scene = real_h_house();
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut pair = None;
    'search: for shooter in numbers.iter().copied() {
        for target in numbers.iter().copied() {
            if shooter != target
                && scene.try_body(target).is_some_and(|b| b.health.is_some())
                && scene
                    .try_body(shooter)
                    .is_some_and(|b| b.strength.is_some())
                && r6_line(&scene, shooter, target).is_clear()
            {
                pair = Some((shooter, target));
                break 'search;
            }
        }
    }
    let (shooter, target) = pair.expect("h_house offers a clear line between two bodies");
    let bystander = numbers
        .iter()
        .copied()
        .find(|&n| {
            n != shooter && n != target && scene.try_body(n).is_some_and(|b| b.health.is_some())
        })
        .expect("h_house has a third body");
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(shooter).inventory.slot_count())
        .start;
    scene.body_mut(shooter).inventory.place(
        hands,
        carried::Carried::Weapon {
            weapon: "bull".to_owned(),
            ammo: Some("standart_grenade".to_owned()),
            rounds: Some(5),
        },
    );
    let at = scene.body(target).position;
    scene.body_mut(bystander).position = [at[0] + 1.5, at[1], at[2]];
    for body in [shooter, target, bystander] {
        scene.body_mut(body).health = Some(health::Health::full(100_000));
    }
    scene.body_mut(shooter).current_mp = Some(500);
    // Попадание наверняка: промах уводит снаряд по отклонённому лучу, и взрыв ляжет далеко от цели (отдельный тест).
    scene.body_mut(shooter).accuracy_bonus = 10_000;
    assert!(scene.fire_between(shooter, target), "the launcher fires");
    scene.debug_finish_shot();
    let lost = |scene: &GameScene, body: usize| {
        scene
            .try_body(body)
            .and_then(|b| b.health)
            .map_or(0, |h| h.max - h.current)
    };
    assert!(
        lost(&scene, bystander) > 0,
        "a shell blast reaches the neighbour of its target"
    );
    assert!(lost(&scene, target) > 0, "and the target itself");
    assert!(
        scene.debug_last_blast_point().is_some(),
        "the shell went off and recorded its blast point"
    );
}

/// Промах гранатомёта уводит точку взрыва: {ДИЗ} `sub_5BDCA0` гонит луч по направлению `sub_5BDF90` (прицел плюс отклонение в конусе `max_scatter`), а точка конца пути — куда луч упёрся (`sub_5208F0`, `sub_5BDE90`: `rec[0..2]`).
/// Раньше снаряд при промахе взрывался ровно в точке прицела. Здесь точность стрелка в минус (все снаряды мимо), серия выстрелов с фиксированным генератором сцены: взрыв обязан лежать на луче в пределах конуса и в большинстве выстрелов не в точке прицела.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_missed_shell_blasts_where_the_scattered_ray_ends_not_at_the_aim() {
    let mut scene = real_h_house();
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut pair = None;
    'search: for shooter in numbers.iter().copied() {
        for target in numbers.iter().copied() {
            if shooter != target
                && scene.try_body(target).is_some_and(|b| b.health.is_some())
                && scene
                    .try_body(shooter)
                    .is_some_and(|b| b.strength.is_some())
                && r6_line(&scene, shooter, target).is_clear()
            {
                pair = Some((shooter, target));
                break 'search;
            }
        }
    }
    let (shooter, target) = pair.expect("h_house offers a clear line between two bodies");
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(shooter).inventory.slot_count())
        .start;
    scene.body_mut(shooter).accuracy_bonus = -10_000;
    let mut away = 0;
    let shots = 24;
    for _ in 0..shots {
        scene.body_mut(shooter).inventory.place(
            hands,
            carried::Carried::Weapon {
                weapon: "bull".to_owned(),
                ammo: Some("standart_grenade".to_owned()),
                rounds: Some(5),
            },
        );
        for body in numbers.iter().copied() {
            if scene.try_body(body).is_some_and(|b| b.health.is_some()) {
                scene.body_mut(body).health = Some(health::Health::full(100_000));
            }
        }
        scene.body_mut(shooter).current_mp = Some(500);
        scene.inflight.last_blast = None;
        assert!(scene.fire_between(shooter, target), "the launcher fires");
        let barrel = GameScene::body_weapon(scene.body(shooter), &scene.level.item_tables)
            .expect("the shooter holds the launcher")
            .0
            .barrel;
        let muzzle = scene.bullet_muzzle(shooter, barrel);
        let aims = scene.aim_candidates(target);
        scene.debug_finish_shot();
        let blast = Vec3::from_array(scene.debug_last_blast_point().expect("the shell went off"));
        let nearest = aims
            .iter()
            .map(|aim| (blast - *aim).length())
            .fold(f32::MAX, f32::min);
        let best_angle = aims
            .iter()
            .map(|aim| (blast - muzzle).angle_between(*aim - muzzle).to_degrees())
            .fold(f32::MAX, f32::min);
        assert!(
            best_angle <= 10.5,
            "a missed shell stays inside the 10 degree cone of the aim, got {best_angle}"
        );
        away += i32::from(nearest > 0.05);
    }
    assert!(
        away * 2 > shots,
        "most missed shells land away from the aim point, only {away} of {shots} did"
    );
}

/// Что видно в воздухе, пока летит снаряд гранатомёта с данным патроном: по каждому материалу `tracer_*` — число кадров, максимум спрайтов, максимальный размер и цвет первого спрайта.
fn shell_trail_report(ammo: &str) -> Vec<(String, usize, usize, f32, [f32; 4])> {
    let mut scene = real_h_house();
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut pair = None;
    'search: for shooter in numbers.iter().copied() {
        for target in numbers.iter().copied() {
            if shooter != target
                && scene.try_body(target).is_some_and(|b| b.health.is_some())
                && scene
                    .try_body(shooter)
                    .is_some_and(|b| b.strength.is_some())
                && r6_line(&scene, shooter, target).is_clear()
            {
                pair = Some((shooter, target));
                break 'search;
            }
        }
    }
    let (shooter, target) = pair.expect("a clear line between two bodies");
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(shooter).inventory.slot_count())
        .start;
    scene.body_mut(shooter).inventory.place(
        hands,
        carried::Carried::Weapon {
            weapon: "bull".to_owned(),
            ammo: Some(ammo.to_owned()),
            rounds: Some(5),
        },
    );
    scene.body_mut(shooter).current_mp = Some(500);
    assert!(scene.fire_between(shooter, target));
    let mut report: Vec<(String, usize, usize, f32, [f32; 4])> = Vec::new();
    for _ in 0..600 {
        if scene.inflight.shot.is_none() {
            break;
        }
        let deadline = scene
            .inflight
            .shot
            .as_ref()
            .map_or(0.0, |s| s.activity.deadline());
        scene.world.clock_seconds = scene
            .world
            .clock_seconds
            .max(deadline.min(scene.world.clock_seconds + 1.0 / 30.0))
            + 1.0 / 30.0;
        scene.advance_active_shot(1.0 / 30.0);
        scene.take_shot_action();
        scene.debug_tick_effects(scene.world.clock_seconds);
        for (material, group) in scene.debug_effect_sprites(scene.world.clock_seconds) {
            if !material.starts_with("tracer_") || group.is_empty() {
                continue;
            }
            let size = group.iter().map(|s| s.size).fold(0.0, f32::max);
            match report.iter_mut().find(|row| row.0 == material) {
                Some(row) => {
                    row.1 += 1;
                    row.2 = row.2.max(group.len());
                    row.3 = row.3.max(size);
                }
                None => report.push((material, 1, group.len(), size, group[0].color)),
            }
        }
    }
    report
}

/// Хвост снаряда берётся из `trace_effect` ПАТРОНА ({ДИЗ} `ShootManager::init`, `sub_5BA9C0`: `UsualEffectPlayer +16`): серый, чёрный, голубой и белый патроны гранатомёта рисуют каждый свой материал дыма (`ammunition.txt` -> `3DEffects.txt` `trace_parabola_*`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn each_launcher_ammo_flies_its_own_smoke_tail() {
    for (ammo, material) in [
        ("standart_grenade", "tracer_gray_rocket_smoke"),
        ("amplified_grenade", "tracer_black_rocket_smoke"),
        ("plasma_grenade", "tracer_cyan_parabola_smoke"),
        ("shock_grenade", "tracer_white_parabola_smoke"),
    ] {
        let report = shell_trail_report(ammo);
        let materials: Vec<&str> = report.iter().map(|row| row.0.as_str()).collect();
        assert_eq!(
            materials,
            [material],
            "{ammo}: в воздухе ровно один дым, и он этого патрона"
        );
        assert!(report[0].1 > 3, "{ammo}: хвост виден несколько кадров");
    }
}

/// Ctrl-клик по ОБЪЕКТУ — выстрел в него ({ДИЗ sub_567BC0}: без цели-сущности `EntityShootManager` стреляет в точку/имя курсора той же фабрикой `sub_5AE2E0`). {ДАН} «Власть Закона», `suburb_1`: деревянная `inner_door_17` (`HitPoints 5`) к мэру стоит в `sscene_obj.txt` и руками не открывается; игроки её простреливают. Раньше [`GameScene::fire_at_cursor`] без тела под курсором молчал.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_ctrl_click_on_a_wooden_door_shoots_it_down() {
    let Some(base) = crate::test_support::paths::stock_dir()
        .filter(|dir| dir.join("Data").is_dir() && dir.join("PoLmis").is_dir())
    else {
        crate::testkit::skip::no_data("нет данных «Власти Закона» (KDR_STOCK_DIR) —");
        return;
    };
    install_triggerless_campaign();
    // Фаза 8 — та, на которой идёт захват мэра (`context(suburb_1,8)`): без неё на карте нет тел.
    let options = DebugOptions {
        phase: Some(8),
        ..DebugOptions::default()
    };
    let mut scene = GameScene::load_debug(
        Rc::new(Assets::new(base)),
        "suburb_1",
        &options,
        &SystemConfig::default(),
    )
    .expect("suburb_1 must load");
    let door = "inner_door_17";
    let (low, high) = scene
        .objects
        .level
        .iter()
        .find(|object| object.name.eq_ignore_ascii_case(door) && object.is_destructible())
        .and_then(|object| object.box_aabb())
        .expect("на suburb_1 есть разрушаемая inner_door_17 с box_size");
    let centre = [
        (low[0] + high[0]) / 2.0,
        (low[1] + high[1]) / 2.0,
        (low[2] + high[2]) / 2.0,
    ];
    // Стрелок — любое тело, поставленное на клетку двери ±2 гекса: ближняя чистая линия огня.
    let door_hex = scene.object_hex(door).expect("у двери есть гекс");
    let sealed = scene.world.sealed_grid.as_ref().expect("сетка");
    let (dx, dy) = sealed.coords(door_hex).expect("координаты");
    let stand = [
        (2i64, 0i64),
        (-2, 0),
        (0, 2),
        (0, -2),
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
    ]
    .iter()
    .filter_map(|(ox, oy)| {
        let x = usize::try_from(dx as i64 + ox).ok()?;
        let y = usize::try_from(dy as i64 + oy).ok()?;
        sealed.index(x, y)
    })
    .collect::<Vec<_>>();
    let shooter = scene
        .body_numbers()
        .collect::<Vec<_>>()
        .into_iter()
        .find(|&number| {
            let body = scene.body(number);
            !body.is_vehicle && GameScene::body_weapon(body, &scene.level.item_tables).is_some()
        })
        .expect("на suburb_1 есть вооружённый человек");
    assert!(scene.debug_set_body_team(shooter, crate::logic::registry::TEAM_PLAYER_SQUAD));
    assert!(scene.debug_select(shooter));
    {
        let body = scene.body_mut(shooter);
        body.current_mp = Some(500);
        body.fire_mode = crate::logic::accuracy::FireMode::Aimed;
    }
    let mut destroyed = false;
    for hex in stand {
        let centre_of_hex = scene.world.sealed_grid.as_ref().unwrap().hexes[hex].center;
        {
            let body = scene.body_mut(shooter);
            body.hex = hex;
            body.position = centre_of_hex;
        }
        assert!(scene.debug_set_cursor_named(door));
        if let Some(Pick::Named { point, .. }) = scene.cursor.pick.as_mut() {
            *point = centre;
        }
        if scene.fire_at_cursor() {
            scene.debug_finish_shot();
            destroyed = scene.objects.level.is_destroyed(door);
            if destroyed {
                break;
            }
        }
    }
    assert!(destroyed, "Ctrl-выстрел по створке разбил inner_door_17");
}
