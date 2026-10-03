//! Тесты сцены: выстрелы и попадания.

use super::*;

/// 2026-08-14 ≙ `EntityShootManager` (`sub_5AE2E0`): `0x5AE327 push 1` / `0x5AE332 call
/// 0x516A10` — **the trigger fires the ACTIVE item, and refuses outright when that item is not
/// a weapon.**
///
/// Two things one test can pin and two mutants it kills:
/// * the active item is a grenade → no shot at all (not "shoot with the hands anyway");
/// * the active item is a weapon in the BACKPACK → the shot happens and the rounds leave THAT
///   magazine, while the gun in the hands keeps every round it had.
///
/// On `prison` rather than `h_house`: the search below needs a body whose hands hold a real
/// inventory weapon and whose backpack has room, and `h_house` at phase 0 arms only `player`
/// and five `controller`s (see
/// [`the_loader_resolves_a_prop_skin_for_every_carried_hand_holdable_item`]'s own doc).
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты prison), выведен из дефолтных прогонов; запускать явно --ignored"]
fn the_shot_comes_from_the_active_item_and_a_non_weapon_refuses_it() {
    let Some(mut scene) = real_level("prison") else {
        return;
    };
    // `R4a1`: перебор идёт по НОМЕРАМ тел, а не по длине списка с дырами.
    let numbers: Vec<usize> = scene.body_numbers().collect();
    // The same search the other shot tests use: any pair the factory accepts, from a body
    // holding a real inventory weapon.
    let mut pair = None;
    'search: for shooter in numbers.iter().copied() {
        if carried::armed_slot(&scene.body(shooter).inventory, &scene.item_tables).is_none() {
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
            scene.body_mut(shooter).current_mp = Some(500);
            let fired = scene.fire_between(shooter, target);
            scene.debug_finish_shot();
            // Формула стала настоящей, и выстрел может УБИТЬ цель — умершее тело
            // уходит с карты (`retire_dead_body`), а хвост теста читает `body(target)`. Пара
            // годится, только если цель пережила пробный выстрел.
            if fired && scene.try_body(target).is_some() {
                scene.body_mut(target).health = full;
                pair = Some((shooter, target));
                break 'search;
            }
        }
    }
    let (shooter, target) =
        pair.expect("prison must offer one shot from a body holding a real weapon");
    let (hands_slot, _) = carried::armed_slot(&scene.body(shooter).inventory, &scene.item_tables)
        .expect("the search only accepted a body with an inventory weapon");

    // A grenade and a SECOND weapon in the backpack, so "the hands" and "the active item" can
    // disagree.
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

    // 1. Active item = the grenade: no shot, and no round leaves the gun in the hands.
    //
    // Asserted on `sub_516A10(inv, 1)` itself rather than on `fire_between`'s boolean: with a
    // THROWABLE active item that entry point takes the throw branch instead
    // (`Self::throw_item_slot_of` ≙ `sub_516A10(inv, 772)`, see `fire_between`'s own comment),
    // so its answer says whether the grenade FLEW, not whether the gun fired. What this half
    // pins is that the gun cannot fire at all while the cursor stands on the grenade -- which
    // is what `0x5AE327 push 1` makes true -- and that the magazine below proves it.
    scene.body_mut(shooter).fast_access = true;
    scene.body_mut(shooter).fast_access_slot = Some(grenade_slot);
    scene.body_mut(shooter).current_mp = Some(500);
    let full = scene.body(target).health;
    assert!(
        GameScene::body_weapon(scene.body(shooter), &scene.item_tables).is_none(),
        "`sub_516A10(inv, 1)` answers nullptr for a grenade and `sub_5AE2E0` returns early"
    );
    scene.fire_between(shooter, target);
    scene.debug_finish_shot();
    // Контрольный выстрел теперь бьёт по-настоящему и может убить цель; умершее
    // тело уходит с карты, восстанавливать нечего.
    if scene.try_body(target).is_some() {
        scene.body_mut(target).health = full;
    }
    assert_eq!(
        carried::armed_slot(&scene.body(shooter).inventory, &scene.item_tables),
        Some((hands_slot, Some(100))),
        "a refused shot spends nothing"
    );

    // Контрольный бросок гранаты из ветки 1 теперь РЕАЛЬНО взрывается и может
    // убить цель — умершее тело уходит с карты. Для второй ветки нужна ЖИВАЯ цель с чистой
    // линией огня: перебираем, как это делает search-цикл, пробным выстрелом из того же
    // рюкзачного ствола.
    // Пробные выстрелы перевыбора идут из РЮКЗАЧНОГО ствола, чтобы не трогать магазин
    // в руках (его неизменность ветка проверяет ниже).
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
    // 2. Active item = the spare weapon in the BACKPACK: it fires, and it is that magazine
    // which is debited.
    scene.body_mut(shooter).fast_access_slot = Some(spare_slot);
    let (weapon, _ammo) = GameScene::body_weapon(scene.body(shooter), &scene.item_tables)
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

/// ≙ `sub_5BDF90`: подбор отклонения ПЕРВОЙ пули при ПРОМАХЕ. Два враждебных
/// соседа стоят вплотную к линии С ОБЕИХ СТОРОН — тогда любое ненулевое отклонение в конусе
/// заденет одного из них, и детерминированный исход проверяет само правило:
/// не-игрок получает задетого ВРАЖДЕБНОГО (никогда цель, никогда своего), игрок —
/// всегда «мимо всех» (кандидат, задевший хоть кого-то, стрелку отряда не годен,
/// `[ДИЗ 0x5BE402 cmp eax,4]`).
#[test]
fn a_first_bullet_miss_scatters_into_a_hostile_for_the_ai_and_past_everyone_for_the_player() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let enemy = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
                && placement.strength.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house places an enemy with stats");
    // Враждебность идёт по SUBTEAM (alignment.txt): «police» враждебна «player» — без этого
    // стрелок с пустой подгруппой не враждебен никому и задевающих кандидатов не бывает.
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
    // Соседи становятся «игроком»: цель и оба соседа — одна фракция, все враждебны стрелку.
    // И строкой, и СЛОВОМ — враждебность теперь читает слово записи
    // (`hostile_between_in`), строка остаётся вторым хозяином для остальных читателей.
    for body in [near_left, near_right] {
        scene.body_mut(body).team = squad::PLAYER_TEAM.to_owned();
        scene.entities.set_team(body, registry::TEAM_PLAYER_SQUAD);
    }
    let at = scene.body(enemy).position;
    let sky = at[2] + 50.0;
    scene.body_mut(enemy).position = [at[0], at[1], sky];
    // Прицел НЕ по оси (x+6, y+2): перпендикуляр движка (|d|²·eₓ − x·d) на строго осевом
    // направлении вырождается в ноль — как у оригинала, так и здесь; диагональ этого не даёт.
    // Сосед ПРЯМО НА ЛИНИИ, ближе цели: горизонтальный кандидат с малой долей конуса
    // упирается в него раньше цели. Конус трёхмерен — вертикальные кандидаты уходят над
    // цилиндрами, исход одной попытки не константа; сид генератора сцены фиксирован, и весь
    // тест детерминирован целиком.
    scene.body_mut(target).position = [at[0] + 6.0, at[1] + 2.0, sky];
    scene.body_mut(near_left).position = [at[0] + 3.0, at[1] + 1.0, sky];
    scene.body_mut(near_right).position = [at[0] + 3.1, at[1] + 1.15, sky];
    let muzzle = Vec3::new(at[0], at[1], sky + 1.8);
    let aim = Vec3::new(at[0] + 6.0, at[1] + 2.0, sky + 1.8);

    // ИИ: за 200 попыток задевание враждебного соседа обязано случиться, а цель и
    // не-враждебные — не задеваются НИКОГДА (гейты кандидата).
    let mut strays = 0;
    for _ in 0..200 {
        let stray = scatter_first_miss_in(
            &scene.entities,
            &mut scene.rng,
            &scene.alignment,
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

    // Игрок: всегда мимо — гейт `[ДИЗ 0x5BE402]` не пускает задевающих кандидатов вовсе.
    let civ_enemy_side = scene
        .bodies()
        .find(|&(number, placement)| {
            number != enemy && turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
        })
        .map(|(number, _)| number)
        .expect("h_house places a second enemy");
    scene.body_mut(target).position = [at[0] - 9.0, at[1], sky];
    scene.body_mut(near_left).position = [at[0] + 3.0, at[1], sky];
    // теперь стреляет «игрок» — перекрашиваем civilians в enemy для симметрии соседей
    for body in [near_left, near_right] {
        scene.body_mut(body).team = "enemy".to_owned();
    }
    scene.body_mut(civ_enemy_side).position = [at[0] - 9.0, at[1] - 3.0, sky];
    scene.entities.set_team(enemy, registry::TEAM_PLAYER_SQUAD);
    scene.body_mut(enemy).team = squad::PLAYER_TEAM.to_owned();
    for _ in 0..24 {
        assert_eq!(
            scatter_first_miss_in(
                &scene.entities,
                &mut scene.rng,
                &scene.alignment,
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

/// P7, приёмка «(а)»: очередь из ≥3 пуль, каждая гарантированно мимо цели.
/// Пока пуля летит, насос удаляет её из `in_flight`, поэтому прежний «детектор первой пули»
/// (`in_flight.is_empty()`) называл бы ВТОРУЮ пулю очереди первой и заново крутил жребий
/// направления KDR-28. Устойчивый счётчик (`sub_5BA230`'s `[edi+0x38]`) обязан дать РОВНО
/// ОДИН подбор на всю очередь.
///
/// Точность стрелка заведена глубоко в минус: `shot_accuracy` клампит её в 0, вероятность
/// `0.0 >= roll` не выполняется никогда (кроме невозможного `roll == 0.0`) — все пули
/// очереди промахиваются детерминированно.
#[test]
fn a_missed_burst_picks_its_scatter_direction_exactly_once() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // Стрелок с оружием, чей автог даёт ≥3 пуль, и любая живая цель.
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut pair = None;
    'search: for &shooter in &numbers {
        if carried::armed_slot(&scene.body(shooter).inventory, &scene.item_tables).is_none() {
            continue;
        }
        let Some((weapon, _ammo)) = GameScene::body_weapon(scene.body(shooter), &scene.item_tables)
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
    let slot = carried::armed_slot(&scene.body(shooter).inventory, &scene.item_tables)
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
    let (weapon, _ammo) = GameScene::body_weapon(scene.body(shooter), &scene.item_tables)
        .expect("стрелок при оружии");
    let rounds = shot::rounds_per_pull(weapon, accuracy::FireMode::Autoshot, Some(100));
    assert!(
        rounds >= 3,
        "предусловие поиска: очередь не короче трёх пуль"
    );

    assert!(scene.fire_between(shooter, target));
    // Прогон всей очереди с ручным продвижением часов — как [`Self::debug_finish_shot`].
    for _ in 0..4096 {
        let Some(shot) = scene.active_shot.as_ref() else {
            break;
        };
        let deadline = shot.activity.deadline();
        scene.clock_seconds = scene.clock_seconds.max(deadline) + 1.0 / 30.0;
        scene.advance_active_shot(1.0 / 30.0);
        scene.take_shot_action();
    }
    assert!(!scene.debug_shot_playing(), "очередь обязана доиграться");

    let (_slot, loaded) = carried::armed_slot(&scene.body(shooter).inventory, &scene.item_tables)
        .expect("стрелок при оружии");
    assert_eq!(
        loaded,
        Some(100 - rounds),
        "все {rounds} пуль очереди обязаны выстрелить"
    );
    assert_eq!(
        scene.debug_scatter_picks(),
        1,
        "подбор направления — ровно один на очередь, прилетевшие пули её не «опустошают»"
    );
}

/// P7, приёмка «(в)»: визуальный трассер идёт к ФАКТИЧЕСКОМУ концу трассы.
/// Первая пуля промахивается и задевает враждебного соседа — трассер обязан смотреть
/// В СОСЕДА, а не в исходную цель, как рисовало прежнее «дуло → aim до всякого подбора».
/// Задевание случайно (жребий конуса KDR-28), поэтому стреляем до первого задевания.
#[test]
fn the_tracer_visual_follows_the_actually_hit_bystander() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // Враждебный стрелок с LineEffect-трассером в патроне.
    let mut shooter = None;
    for number in scene.body_numbers().collect::<Vec<_>>() {
        let placement = scene.body(number);
        if turn::side_of_team(&placement.team) == Some(turn::Side::Player)
            || placement.strength.is_none()
        {
            continue;
        }
        let Some((slot, _)) = carried::armed_slot(&placement.inventory, &scene.item_tables) else {
            continue;
        };
        let Some((_weapon, ammo)) = GameScene::body_weapon(placement, &scene.item_tables) else {
            continue;
        };
        let Some(ammo) = ammo else {
            continue;
        };
        let trace = ammo.trace_effect.clone();
        let layers = scene.effect_table.effects(&trace);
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
    scene.entities.set_team(shooter, registry::TEAM_ENEMY);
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
        scene.entities.set_team(body, registry::TEAM_PLAYER_SQUAD);
    }
    let at = scene.body(shooter).position;
    let sky = at[2] + 50.0;
    // ВСЕ тела в небо (setup KDR-28): луч строго горизонтален на z+1.8, геометрия уровня
    // не вмешивается. Соседи — РЯДОМ с линией, но не на ней (сбоку на 0.62 > радиуса
    // наведения 0.5): центральный луч свободен (иначе пуля отказана целиком), а отклонённые
    // лучи конуса KDR-28 их достают при любой шипованной max_scatter (5..20°).
    scene.body_mut(shooter).position = [at[0], at[1], sky];
    scene.body_mut(target).position = [at[0] + 6.0, at[1] + 2.0, sky];
    scene.body_mut(near_left).position = [at[0] + 3.60, at[1] + 1.85, sky];
    scene.body_mut(near_right).position = [at[0] + 4.56, at[1] + 0.87, sky];
    // Все пули мимо цели. Режим огня оставляем телу его собственный — хватает ОДНОЙ пули.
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
            let Some(shot) = scene.active_shot.as_ref() else {
                break;
            };
            let deadline = shot.activity.deadline();
            scene.clock_seconds = scene.clock_seconds.max(deadline) + 1.0 / 30.0;
            scene.advance_active_shot(1.0 / 30.0);
            scene.take_shot_action();
            let Some(shot) = scene.active_shot.as_ref() else {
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
            .effects
            .debug_line_ends()
            .last()
            .copied()
            .expect("трассер LineEffect обязан родиться в менеджере эффектов");
        let from = scene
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

/// P7, приёмка «(б)»: время прилёта пули — АБСОЛЮТНОЕ время трассера
/// (`now + distance3d/VelFactor`, §6.1), а не «следующий продвинувший время тик», каким
/// оно было при `arrive_at: clock`. Поле записи `+0x4C` получает готовое значение: `now`
/// второй раз не прибавляется.
#[test]
fn a_bullets_arrival_is_its_tracer_flight_time() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // Любой стрелок с LineEffect-трассером в патроне и живая цель.
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut pair = None;
    'search: for &shooter in &numbers {
        let Some((slot, _)) =
            carried::armed_slot(&scene.body(shooter).inventory, &scene.item_tables)
        else {
            continue;
        };
        let Some((_weapon, ammo)) = GameScene::body_weapon(scene.body(shooter), &scene.item_tables)
        else {
            continue;
        };
        let Some(ammo) = ammo else {
            continue;
        };
        let trace = ammo.trace_effect.clone();
        if !crate::level::effects::playable(&trace)
            || !scene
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
        let Some(shot) = scene.active_shot.as_ref() else {
            break;
        };
        let deadline = shot.activity.deadline();
        scene.clock_seconds = scene.clock_seconds.max(deadline) + dt;
        scene.advance_active_shot(dt);
        scene.take_shot_action();
        let Some(shot) = scene.active_shot.as_ref() else {
            break;
        };
        if let Some(pending) = shot.activity.manager.in_flight.first() {
            // Ровно это показание часов прочёл advance: выстрел прозвучал в нём же.
            fire_clock = scene.clock_seconds;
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
    // Ожидание меряется РЕАЛЬНО нарисованным трассером: его `to` — фактический конец
    // трассы (при задетом соседе — сосед), его `from` — дуло.
    let (from, to) = scene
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
    let shot = scene.active_shot.as_ref().expect("пуля ещё летит");
    let velocity = scene
        .effect_table
        .effects(&shot.trace_effect)
        .iter()
        .filter(|layer| layer.class == "LineEffect")
        .filter_map(|layer| layer.param(3))
        .last()
        .expect("предусловие: LineEffect с VelFactor");
    let expected = fire_clock + distance / velocity;
    assert!(
        (record.arrive_at - expected).abs() < 1e-2,
        "now + dist/VelFactor: ждали {expected}, запись несёт {}",
        record.arrive_at
    );
}

/// P7, приёмка «(г)»: таймер действия меряет длительность РЕАЛЬНО выбранного
/// клипа, а не `pool.first()`. Шипленные ячейки одноклиповые или равной длины, поэтому
/// «варианты разной длины» ДЕЛАЮТСЯ: ячейке `Stay` стрелка подменяется пул из двух его же
/// реальных клипов (из `Shoot` — короткий, из `Stay` — длинный). Жребий settle
/// перекатывается каждым выстрелом (`Stay` ретриггерится), так что за ограниченное число
/// выстрелов ненулевой вариант обязан выпасть — и дедлайн обязан совпасть с ИМЕННО его
/// длительностью.
#[test]
fn the_action_timer_measures_the_clip_actually_selected() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut pair = None;
    'search: for &shooter in &numbers {
        if carried::armed_slot(&scene.body(shooter).inventory, &scene.item_tables).is_none() {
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

    // Подмена ячеек `Shoot`/`ShootRecoil`/`Stay` во ВСЕХ стойках: два реальных клипа
    // этого тела разной длины — короткий из ячейки `Shoot`, длинный из `Stay`. Живым
    // таймером (до конца активности) остаётся Recoil — он и несёт проверку.
    let short = Arc::clone(&scene.anim_action_pool(shooter, Action::Shoot)[0]);
    let long = Arc::clone(&scene.anim_action_pool(shooter, Action::Stay)[0]);
    assert_ne!(
        short.duration(),
        long.duration(),
        "предусловие: два клипа тела обязаны иметь разную длину"
    );
    let two_variants: Arc<[Arc<Clip>]> = Arc::from(vec![short, long]);
    let body = scene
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
            let Some(shot) = scene.active_shot.as_ref() else {
                break;
            };
            let deadline = shot.activity.deadline();
            scene.clock_seconds = scene.clock_seconds.max(deadline) + dt;
            let clock = scene.clock_seconds;
            scene.advance_active_shot(dt);
            if let Some((_index, action, clip)) = scene.take_shot_action() {
                let playing = scene
                    .debug_body_playing(shooter)
                    .expect("заказ движения пишется реестром");
                assert_eq!(playing.action(), action, "запись и заказ согласны");
                assert_eq!(playing.clip(), clip, "один вариант в заказе и в записи");
                if let Some(clip) = clip {
                    // `ANIM_RETURN` (Walk) — единственный заказ с sets_deadline: false
                    // (`fstp st(0)`): его ответ оригинал выбрасывает.
                    if action != Action::Walk {
                        let expected = clock + scene.anim_seconds_for_clip(shooter, action, clip);
                        if let Some(shot) = scene.active_shot.as_ref() {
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

/// Вторая половина правила: НЕ-игрок сквозь ВРАЖДЕБНОГО тела стреляет свободно
/// (`sub_5767A0` ответил «враг»), а сквозь СВОЕГО / НЕЙТРАЛА — отказ.
#[test]
fn an_ai_shot_through_a_hostile_body_is_allowed_and_through_a_friend_is_not() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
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

    // Враждебное тело на линии (игрок для врага) — выстрелу не мешает: KDR-113 снял
    // вопрос линии с `ai_can_fire`, правило живёт в кандидатах [`Self::line_bodies_for_shot`].
    scene.body_mut(hostile_blocker).position = [at[0] + 3.0, at[1], sky];
    assert!(
        r6_line(&scene, shooter, target).is_clear(),
        "враждебный задетый не отказывает: sub_5767A0 ответил «враг»"
    );

    // Своё тело на линии — отказ, стрелять нельзя.
    scene.body_mut(hostile_blocker).position = [at[0] - 9.0, at[1], sky];
    scene.body_mut(friendly_blocker).position = [at[0] + 3.0, at[1], sky];
    assert!(
        !r6_line(&scene, shooter, target).is_clear(),
        "невраждебный задетый отказывает выстрел не-игрока"
    );
}

/// M11-fix wave 3: `fire_between` DISPATCHES on what is in the hands -- a body holding a
/// grenade throws it instead of shooting, which is the branch `sub_5B6E20` makes on
/// `sub_4FB390(item)` and the only way the AI reaches a throw at all.
///
/// Asserted on the effect rather than on the call: a shot only touches the target, a blast
/// touches everyone in radius -- including the thrower, whom a shot can never hurt.
#[test]
fn a_body_holding_a_grenade_throws_it_instead_of_firing() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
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
    // Whatever weapon the spawn row gave this body is REPLACED, so the branch is the only
    // reason a throw could happen.
    scene
        .body_mut(thrower)
        .inventory
        .place(hands, carried::Carried::Grenade("handy_grenade".to_owned()));

    // `R4c`: запас, которого взрыв не выберет, — иначе метатель гибнет, смерть снимает его
    // запись (`[ДИЗ 0x518C28..0x518C63]`), и спрашивать его здоровье после броска не у кого.
    // Меряется здесь ветка «бросок вместо выстрела», а не смертельность гранаты.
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

/// M11-fix, the other half of audit `docs/audit/m6-combat.md` F6: the SHOT SITE really computes
/// the flag, rather than handing the resolver a constant.
///
/// The finding being fixed was not "the formula is wrong" -- `damage::armour_multiplier` was
/// always right -- but "`fire_between` writes `from_rear: false` literally". The only way to
/// tell those apart from a test is to see what the resolver was given, which is what
/// [`GameScene::debug_last_shot_from_rear`] exists for.
///
/// One resolvable shot is found on a shipped level, and then fired TWICE with nothing changed
/// but the target's own `facing_degrees` -- once turned along the line of fire (shot in the
/// back), once turned into it (shot in the face). The recorded flag must follow. A hardcoded
/// `false` fails the first assertion, a hardcoded `true` the second, and a version that read
/// the SHOOTER's facing instead of the target's fails one of them too, since only the target
/// is turned.
#[test]
fn the_shot_site_computes_the_rear_flag_from_the_targets_own_live_facing() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // `R4a1`: перебор идёт по НОМЕРАМ тел, а не по длине списка с дырами.
    let numbers: Vec<usize> = scene.body_numbers().collect();
    // Any pair whose shot the resolver actually accepts (line of fire clear, weapon in hand).
    // MP and HP are restored around every probe so the search cannot exhaust or kill anybody.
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
            scene.last_shot_from_rear = None;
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
    // `facing_from_heading` is `forward`'s exact inverse (`logic::facing`'s own round-trip
    // test), so this is the facing of a body looking exactly ALONG the incoming shot -- its
    // back to the shooter.
    let mut fire_with_target_facing = |heading: glam::Vec2| {
        let full = scene
            .body(target)
            .health
            .map(|health| health::Health::full(health.max));
        scene.body_mut(target).health = full;
        scene.body_mut(target).facing_degrees = facing::facing_from_heading(heading).to_degrees();
        scene.body_mut(shooter).current_mp = Some(500);
        scene.last_shot_from_rear = None;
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

/// F4: a shot really takes rounds out of the magazine, and an empty magazine really refuses.
///
/// The expected debit is computed from the weapon's own columns through
/// [`crate::logic::shot::rounds_per_pull`] -- an independent source from the scene wiring under
/// test -- and the magazine is loaded with far more than one pull needs, so an implementation
/// that always debited `1` fails whenever the weapon's `qty_in_aim_shot` is not `1`. The
/// empty-magazine half cannot be satisfied by a lucky number: it asserts the whole call is
/// refused.
#[test]
fn a_shot_spends_the_pulls_rounds_and_an_empty_magazine_refuses_to_fire() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // `R4a1`: перебор идёт по НОМЕРАМ тел, а не по длине списка с дырами.
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut pair = None;
    'search: for shooter in numbers.iter().copied() {
        if carried::armed_slot(&scene.body(shooter).inventory, &scene.item_tables).is_none() {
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
    let (slot, _) = carried::armed_slot(&scene.body(shooter).inventory, &scene.item_tables)
        .expect("the search only accepted a body with an inventory weapon");
    let (weapon, _ammo) = GameScene::body_weapon(scene.body(shooter), &scene.item_tables)
        .expect("the same body resolves a weapon record");
    let mode = scene.body(shooter).fire_mode;
    let expected = shot::rounds_per_pull(weapon, mode, Some(100));

    // A full magazine, written directly so the count is exact whatever the spawn spelled.
    assert!(carried::set_rounds(
        &mut scene.body_mut(shooter).inventory,
        slot,
        100
    ));
    scene.body_mut(shooter).current_mp = Some(500);
    let full = scene.body(target).health;
    assert!(scene.fire_between(shooter, target));
    // M13 (P1-16): `fire_between` now only STARTS the pull -- the rounds leave the magazine one
    // per bullet, inside `ShootActivity`'s state 13, so the pull has to be played out.
    scene.debug_finish_shot();
    scene.body_mut(target).health = full;
    assert_eq!(
        carried::armed_slot(&scene.body(shooter).inventory, &scene.item_tables),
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

/// **M13 (P1-16): the acceptance criterion of this whole milestone.**
///
/// The user's report, 2026-08-09: *«хакера на каком-то ходу застрелили, но непонятно кто, потому
/// что анимации стрельбы нету»*. This test is the one that would have failed then and passes
/// now: a body that fires must ASK for the `Shoot` row as its weapon comes up and for the
/// `Shoot Recoil` row **once per bullet**, on a shipped level with shipped data.
///
/// Three separate things are pinned, because three different bugs could produce a still body:
///
/// 1. the pull OUTLIVES the call that started it (`fire_between` is a factory now, not a
///    resolver) -- a port that still resolved everything in one frame fails here;
/// 2. the exact clip sequence `sub_5BC260` plays: anim `12` (`Shoot`), then anim `13`
///    (`ShootRecoil`) once per round of `shot::rounds_per_pull`, then anim `1` (`Walk`) and
///    anim `2` (`Stay`) -- the codes read off the disassembled `sub_545CF0` table;
/// 3. that those two rows RESOLVE CLIPS in the shipped `species/*.txt` for this body. Without
///    that last check a green result here would only prove the port asks for something the data
///    might not have, which `docs/06-spec-driven-porting.md` counts as no proof at all.
#[test]
fn a_shooting_body_asks_for_the_shoot_and_recoil_rows_once_per_bullet() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // `R4a1`: перебор идёт по НОМЕРАМ тел, а не по длине списка с дырами.
    let numbers: Vec<usize> = scene.body_numbers().collect();
    // Any pair whose shot the factory accepts, from a body with a real inventory weapon (so the
    // magazine, and therefore the round count, is under this test's control).
    let mut pair = None;
    'search: for shooter in numbers.iter().copied() {
        if carried::armed_slot(&scene.body(shooter).inventory, &scene.item_tables).is_none() {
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
    let (slot, _) = carried::armed_slot(&scene.body(shooter).inventory, &scene.item_tables)
        .expect("the search only accepted a body with an inventory weapon");
    assert!(carried::set_rounds(
        &mut scene.body_mut(shooter).inventory,
        slot,
        100
    ));
    let (weapon, _ammo) = GameScene::body_weapon(scene.body(shooter), &scene.item_tables)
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
    // (1) The pull is an OBJECT now. Before M13 this call had already resolved everything.
    assert!(
        scene.debug_shot_playing(),
        "the shot must outlive the call that started it -- that is the whole milestone"
    );
    let played = scene.debug_finish_shot();
    scene.body_mut(target).health = full;
    assert!(!scene.debug_shot_playing(), "and it must finish");

    // (2) Every request goes to the SHOOTER, and the sequence is the engine's own.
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

    // (3) ...and the shipped data really has those clips for this body, so what was asked for
    // can actually be drawn.
    assert!(
        scene.debug_action_clip_count(shooter, Action::Shoot) > 0,
        "the species matrix must resolve a Shoot clip for the body this test picked"
    );
    assert!(
        scene.debug_action_clip_count(shooter, Action::ShootRecoil) > 0,
        "...and a Shoot Recoil clip -- if this ever fails, MEASURE the cell, do not invent one"
    );
}

/// F3: a wound raises the body's stat penalty in the running game, and a medikit lowers it.
///
/// The expected penalty is `sub_526B50`'s own `delta / 5` computed here from the health the
/// scene actually lost, not read back out of [`crate::logic::treatment`], so a wiring that
/// called `apply` with the WRONG SIGN (the confusion `after_health_change` exists to prevent)
/// fails: it would floor every slot at zero instead.
#[test]
fn a_wound_raises_the_stat_penalty_and_a_medikit_lowers_it() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // `R4a1`: перебор идёт по НОМЕРАМ тел, а не по длине списка с дырами.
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
                // M13 (P1-16): the damage lands when the BULLET does, not when the trigger is
                // pulled -- play the pull out before reading the pool.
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

    // Now heal it, with a kit of KNOWN strength. Whichever body the search landed on may
    // already be carrying one (`specops_1` on h_house carries an `advanced_medikit`), so its
    // own kits are taken out first -- the expected numbers below are the shipped
    // `standart_medikit` row's and must not silently become some other row's.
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
    // Аудит §2.4: лечение берёт АКТИВНУЮ аптечку (`sub_516A10(info, 32)` ==
    // слот рук; раньше здесь был рюкзак и всёинвентарный `medikit_slot`), поэтому аптечка
    // кладётся В РУКИ, а не в рюкзак. Руки у вооружённого тела заняты стволом — освобождаем.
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
    assert_eq!(
        carried::medikit_slot(&scene.body(body).inventory),
        Some((slot, Some(18))),
        "the debited charge is written back into the item, not thrown away"
    );
    // Healing repairs the penalty through the same engine, so every slot fell.
    let after = *scene.body(body).stat_penalties.slots();
    assert!(
        after.iter().all(|slot| *slot < expected_step) || expected_step == 0,
        "healing must LOWER the penalty ({expected_step} before, {after:?} after) -- a wiring \
             that passed the health delta through unflipped would raise it instead"
    );
}

#[test]
fn an_assault_grenadier_throws_at_a_cluster_instead_of_shooting() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let (assault, victim, _witness) = seat_assault_grenadier(&mut scene);
    // Цепочка кадра thinkAttack: гранатная ветка (`5A5B10:375-381`) ставит гранату в руки
    // ([`Self::ai_arm_grenade`]), и СЛЕДУЮЩИЙ fire уходит в ThrowActivity — активный
    // предмет класса 4 идёт путём `sub_5B6E20` -> `sub_5AE600`, а не ствольным.
    assert!(
        scene.ai_arm_grenade(assault, victim),
        "двое вплотную — гейт `sub_5B7900`+`sub_5B4310` обязан пропустить бросок"
    );
    assert!(
        AiWorld::fire(&mut scene, assault, victim),
        "fire with a grenade in the hands must throw"
    );
    assert!(
        scene
            .debug_active_throw()
            .is_some_and(|(thrower, _)| thrower == assault),
        "the grenade must be in flight -- ShootActivity must not have started instead"
    );
    // Доигрываем полёт: граната ушла из подсумка.
    scene.debug_finish_throw();
    assert!(
        !scene
            .body(assault)
            .inventory
            .iter_items()
            .any(|(_, item)| matches!(item, carried::Carried::Grenade(_))),
        "the thrown grenade must have left the inventory"
    );
    let _ = victim;
}

/// Огненная граната поджигает ДИСК клиньев, а не один очаг — `fiery_grenade`
/// (range 4 ⇒ `budget = (int)(4·0.8+1) = 3` клиньев) зажигает RiskSite'ы, каждая горящая
/// клетка отвечает `amount`-ом flame-пары (10.0) через `cell+0x2C`, и гаснет в свои
/// [`effects::GROUND_FLAME_TURNS`] ходов (пошаговый тик), очистив всё поле.
///
/// Точка броска — ПРОБНАЯ открытая клетка: диск огня не кладётся на рёбра стоимостью
/// от 80 ([ДИЗ] предикат `sub_55AB90`), так что бросок «куда попало» мог бы честно дать
/// ноль клиньев в замурованном кармане. Проба выбирает клетку, где диск точно ложится.
#[test]
/// Глазная доводка 10.09 (владелец): «с Ctrl зажатым в оригинале можно кинуть гранату
/// в рандомное место». Голая земля под Attack-курсором + метательный активный предмет =
/// бросок В ТОЧКУ курсора, а не отказ «no body under the cursor».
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

/// Глазная доводка 10.09 (gr3.log: «кинул зажигательную в боевика — не умер»): дуга
/// обязана КОСНУТЬСЯ пола в точке прицела (первое касание), а докат после отскока —
/// физика оригинала (`scripts/grenade.txt`: затухание 0.6, порог 2.0) и может унести
/// гранату на ~3 юнита. Прежде логический z клетки был ниже виденного пола, и дуга
/// «прокусывала» его у порога цели.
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
    // Первое касание пола: первый узел, опустившийся до z виденного пола (~0.11) ПОСЛЕ
    // снижения с высоты глаз, — узел сразу за первым «отскоком вверх».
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

/// Параметры обломков — формулы ctor `sub_4EE760`,
/// дочитанные до инструкций.
///
/// * масштаб — `(random(ScaleFactor)·0.8 + ScaleFactor·0.2)·объём^¼` в double
///   (`0x4EEF04..0x4EEF5B`), НЕ `1+rand`;
/// * скорость — X/Y: величина `U[Min..Max]` с ОТДЕЛЬНЫМ броском знака
///   (`0x4EECB8`/`0x4EED02`), Z — только положительная (`0x4EED33` дальше знака
///   не читает);
/// * старт-углы — `U[0..2π]` (`0x40C90FDB`), не `U[0..π]`;
/// * расход RNG — 15 бросков вещественного потока на обломок (позиция 3,
///   скорость 5, спин 3, углы 3, масштаб 1);
/// * граница жизни — `age >= lifetime` ([ДИЗ] `0x4EF265` `comiss`+`jb`), на
///   равенстве обломок исчезает.
#[test]
fn debris_pieces_follow_the_ctor_sub_4ee760_formulas_and_rng_budget() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    assert_eq!(scene.clock_seconds, 0.0, "свежая сцена: birth = 0");
    // Куб 1×1×1: r = объём^¼ = 1, слои дают int(Density)+3 = 53/153/53 обломков
    // (Density 50/150/50, кап 384 не достигнут).
    let aabb = ([2.0, 2.0, 2.0], [3.0, 3.0, 3.0]);
    // Расход RNG: ровно 15 вещественных бросков на обломок (позиция 3,
    // скорость 5, спин 3, углы 3, масштаб 1). Клон до спавна догоняет состояние
    // за столько шагов, сколько спавн потратил.
    let mut probe = scene.rng;
    let spawned =
        scene.debug_spawn_debris_flight(objects::CrushType::Wood, [2.5, 2.5, 3.5], aabb, None);
    assert_eq!(spawned, 259, "int(Density·1)+3 на каждый из трёх слоёв");
    for _ in 0..15 * spawned {
        let _ = probe.next_f32();
    }
    assert_eq!(
        probe, scene.rng,
        "расход вещества != 15·N; probe={probe:?}, rng={:?}",
        scene.rng
    );
    let pieces = &scene.debris;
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
        // Масштаб слоя: [0.2·SF·r, SF·r) при r = 1; 50+ бросков не садятся на
        // границы (min-бросок < 0.125 и max-бросок > 0.75 в выборке).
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
        // Старт-углы в полном обороте: выборка из 50+ накрывает больше 3π/2
        // (при старом `rand·π` разброс не превысил бы 180°).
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
    // Граница жизни: на age == lifetime слой уже НЕ жив ([ДИЗ] 0x4EF265 `jb`).
    scene.debug_advance_destruction(7.0);
    assert_eq!(
        scene.debris.len(),
        counts[0] + counts[2],
        "на 7.0 слой 2 умер на равенстве, слои 1/10 и 3/12 живы"
    );
    scene.debug_advance_destruction(3.0); // age = 10.0 ровно
    assert_eq!(scene.debris.len(), counts[2], "слой 1 умер на age == 10");
    scene.debug_advance_destruction(2.0); // age = 12.0 ровно
    assert!(scene.debris.is_empty(), "слой 3 умер на age == 12");
}

/// Стекло — вход ПУЛИ (прилёт без цели в AABB) и вход СКРИПТА
/// (`destruct(имя)`, DestructAct 0x630D10: radius 0 ⇒ безусловно). china_town ставит
/// 85 стеклянных записей; обе записи ломаются одноразово, прилёт мимо всех коробок
/// ничего не меняет.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_point_shot_arrival_and_a_script_destruct_break_glass_on_china_town() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    // (а) Скриптовый destruct по имени -- первая стеклянная запись карты.
    let glass = scene
        .level_objects
        .iter()
        .find(|object| object.crush_type == objects::CrushType::Glass && object.is_destructible())
        .expect("china_town ставит стекло")
        .clone();
    crate::logic::pol::world::ScriptWorld::destruct(&mut scene, &glass.name);
    assert!(
        scene.level_objects.is_destroyed(&glass.name),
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
        .level_objects
        .iter()
        .position(|object| object.name == glass.name)
        .expect("размещение найдено");
    for &draw_index in scene
        .object_draws
        .get(&placement_index)
        .into_iter()
        .flatten()
    {
        assert!(scene.prepared.draws[draw_index].indices.is_empty());
    }
    // Скриптовый destruct БЕЗ точки удара тоже даёт осколки — треугольники
    // меша (dir = 0,0,1), каждый отдельным дроу `shard:{имя}:{i}` в слепке уровня.
    let shards = scene.debug_shard_pushes();
    assert!(
        !shards.is_empty(),
        "разбитое стекло оставило осколки-треугольники"
    );
    assert!(
        scene
            .prepared
            .draws
            .iter()
            .any(|draw| draw.name.starts_with(&format!("shard:{}:", glass.name))),
        "осколкам заведены свои дроу в слепке"
    );

    // (б) Пуля: прилёт БЕЗ цели внутрь AABB ЦЕЛОГО стекла (с ненулевым
    // габаритом -- бывают и нулевые компоненты) -- разрушение безусловное.
    let target = scene
        .level_objects
        .iter()
        .find(|object| {
            object.crush_type == objects::CrushType::Glass
                && object.is_destructible()
                && !scene.level_objects.is_destroyed(&object.name)
                && object
                    .box_size
                    .is_some_and(|size| size.iter().all(|axis| axis.abs() > f32::EPSILON))
        })
        .expect("есть целое стекло с полным габаритом")
        .clone();
    let centre = target.box_centre().expect("box_size есть");
    let destroyed_before = scene
        .level_objects
        .iter()
        .filter(|object| scene.level_objects.is_destroyed(&object.name))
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
    assert!(scene.level_objects.is_destroyed(&target.name));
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
            .level_objects
            .iter()
            .filter(|object| scene.level_objects.is_destroyed(&object.name))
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
    // LifeTime слоя (3.5 сек) убирает осколки В ПОЛЁТЕ — и они же двигались
    // до того (тик sub_4D1570: sub-шаг меняет матрицы).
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

/// «исход 4»: пуля видит меш объекта. Выстрел В ТОЧКУ сквозь целое стекло:
/// стекло разрушается точкой ПЕРЕСЕЧЕНИЯ (не прицела), прилёт за стекло не летит —
/// разрушено ровно одно, и это стекло.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_point_shot_through_intact_glass_breaks_the_glass_and_nothing_else() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    // Стекло с полным габаритом и СВОИМИ дроу: по чему трассировать, то и ловить.
    // Габарит кандидата не должен пересекаться с ЧУЖИМ destructible-габаритом —
    // иначе прилёт пули в точку пересечения поймает и соседа, а проверка требует
    // ровно одно разрушение.
    let glass = scene
        .level_objects
        .iter()
        .enumerate()
        .find(|(_, object)| {
            object.crush_type == objects::CrushType::Glass
                && object.is_destructible()
                && !scene.level_objects.is_destroyed(&object.name)
                && object
                    .box_size
                    .is_some_and(|size| size.iter().all(|axis| axis.abs() > 0.2))
                && object.box_aabb().is_some_and(|own| {
                    scene.level_objects.iter().all(|other| {
                        other.name == object.name
                            || !other.is_destructible()
                            || scene.level_objects.is_destroyed(&other.name)
                            || !other.box_aabb().is_some_and(|(low, high)| {
                                // Пересечение AABB по всем осям; касающиеся коробки
                                // (общая грань, зазор < 1e-3) тоже считаются — прилёт
                                // пули в точку на грани ловит соседа включительно.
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
    // Разрушение ИМЕННОЕ (одно имя — один флаг), счёт по УНИКАЛЬНЫМ именам: у
    // china_town есть дубликаты записей (light03×2) с общим флагом.
    let destroyed_before: usize = scene
        .level_objects
        .iter()
        .filter(|object| scene.level_objects.is_destroyed(&object.name))
        .map(|object| object.name.clone())
        .collect::<BTreeSet<_>>()
        .len();
    assert!(
        scene.debug_shoot_at_point(shooter, aim),
        "выстрел в точку состоялся (линия огня чиста)"
    );
    scene.debug_finish_shot();
    assert!(
        scene.level_objects.is_destroyed(&glass.1.name),
        "стекло разрушено пулей «исходом 4»"
    );
    let destroyed_names: BTreeSet<String> = scene
        .level_objects
        .iter()
        .filter(|object| scene.level_objects.is_destroyed(&object.name))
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

/// Реальный корпус: **попадание пули ПО ЖИВОМУ ТЕЛУ играет эффект в момент ПРИЛЁТА**,
/// и играет тот, что назвала колонка `hit_effect` — но по ЗАКОНУ НАБОРА ДВУХТОЧЕЧНОЙ
/// перегрузки `sub_49BF30` ([`effects::PlayRoute::TwoPoint`], контракт крови): фонтаны
/// крови (26) и декали (31) в наборе ЖИВУТ, а линии трассеров (1), дым/огонь (12/14) и
/// искры (4) — нет. Прежняя редакция гнала попадание через выстрельный набор `sub_49F010`
/// — кровь при попадании не рисовалась вовсе (симптом владельца).
///
/// `hit_small_blood` — кровавый патрон, слой `ShootSmokeEffect` (26): порождается.
/// `trace_small_line_orange` (`LineEffect`, 1) из этого пути НЕ порождается — трассером
/// заведует отдельный вызов `sub_5BA690`. `hit_huge_g_explosion_fire` порождает из своего
/// состава ТОЛЬКО декаль (31), дым/огонь/вспышки молчат.
#[test]
fn a_landed_shot_plays_its_hit_effect_on_arrival_and_not_at_the_pull() {
    let Some(mut scene) = real_level("h_sandbox") else {
        return;
    };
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
    // `hit: true, damage: None, reaction: None` — попадание «без последствий», чтобы
    // проверять ИМЕННО маршрут эффекта. Имя системы — второй аргумент
    // [`Self::apply_bullet_arrival`] (колонка `hit_effect` патрона).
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
    assert!(
        live.contains(&effects::FRESH_MEAT) && live.contains(&effects::HIT_LARGE_BLOOD),
        "тот же слот 0 повреждателя даёт свежее мясо и фонтан: {live:?}"
    );

    // Линия-трассер (1) из набора `sub_49BF30` выпадает: трассер — отдельный вызов.
    let mut quiet_tracer = real_level("h_sandbox").expect("уровень уже грузился");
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
    let mut mark_only = real_level("h_sandbox").expect("уровень уже грузился");
    mark_only.apply_bullet_arrival(shooter, arrival(target), "hit_huge_g_explosion_fire");
    let materials: Vec<String> = mark_only
        .debug_effect_sprites(mark_only.clock_seconds)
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

    // ...а промах не играет ничего: `sub_5B9D60` на кодах 0/1 отдаёт пустую строку.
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
    let mut quiet = real_level("h_sandbox").expect("уровень уже грузился");
    quiet.apply_bullet_arrival(shooter, miss(target), "trace_small_line_orange");
    assert!(
        quiet.debug_effect_systems().is_empty(),
        "промах визуала не даёт"
    );
}

/// Разведка 26.09 (глазная проверка владельца «кровь у дронов»): попадание в
/// ТЕХНИКУ играет hit_effect СТРОКИ техники, а НЕ патрона — [ДИЗ] `sub_5BA440` ветвь B
/// читает имя из записи техники (`sub_537840` = tech+168; [ДАН] у 47/59 строк tech.txt
/// колонка ПУСТА — дрон при попадании визуально молчит, у 12 — свои искры/дым). Кровь
/// и мясо — слот 0 `UsualHumanDriver` (`sub_584C60`) — ЖИВОЙ цели; смерть техники --
/// взрыв `death_effect` (`VehicleDeathStrategy`, уже в порте). Звуковой столбец
/// техники (`damage_sound`, напр. `tech/patrol_drone_d`) портом не проводится -- долг.
#[test]
fn a_shot_at_a_drone_plays_the_tech_rows_own_effect_and_never_blood() {
    let Some(mut scene) = real_level("h_house") else {
        return;
    };
    let drone = scene
        .body_numbers()
        .find(|&number| {
            scene.entities.payload(number).is_some_and(|body| {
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
    // patrol_drone/cyber_spider: tech_hit_effect ПУСТ -- даже кровавый патрон не даёт
    // НИ эффекта попадания, НИ мяса, НИ фонтана.
    assert!(scene.body(drone).tech_hit_effect.is_empty());
    scene.apply_bullet_arrival(shooter, arrival(drone), "hit_small_blood");
    assert!(
        scene.debug_effect_systems().is_empty(),
        "техника с пустой колонкой молчит: {:?}",
        scene.debug_effect_systems()
    );

    // Строка со СВОИМ эффектом (guard_drone: hit_small_smoke; в тесте -- подмена):
    // играет ОН, а не эффект патрона; кровь по-прежнему нет.
    scene.body_mut(drone).tech_hit_effect = "hit_large_sparks".to_owned();
    scene.apply_bullet_arrival(shooter, arrival(drone), "hit_small_blood");
    let live = scene.debug_effect_systems();
    assert!(
        live.contains(&"hit_large_sparks"),
        "эффект строки техники: {live:?}"
    );
    assert!(
        !live.contains(&"hit_small_blood")
            && !live.contains(&effects::FRESH_MEAT)
            && !live.contains(&effects::HIT_LARGE_BLOOD),
        "патронный эффект и кровь на технику не идут: {live:?}"
    );
}

// Ранения (симптом владельца «когда в персонажа попадают — есть анимация ранений,
// фигурка качается; у нас стоит без движения»): повреждатель `sub_584D60` заказывает
// ЖЕРТВЕ клип `Hurt` (код 4) или `Fall` (код 7, сумма физ. слотов урона более 40 —
// `damage::hit_reaction`) поверх текущего движения, тем же переводчиком `sub_545CF0`,
// что и все коды деятельности.

/// Несмертельное попадание НАСТОЯЩИМ выстрелом (модель
/// `the_tracer_visual_follows_the_actually_hit_bystander` — реальные [`Self::fire_between`]
/// и продвинутые часы, без повторения пути наведения): жертва получает заказ клипа
/// `Hurt` с выбранным жребием вариантом. Стрелок ищется с лёгким ЗАРЯЖЕННЫМ оружием
/// (сумма физ. слотов ≤ 40), чтобы код был точно `Light` → `Hurt`.
#[test]
fn a_survived_hit_orders_the_victims_hurt_clip() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut picked = None;
    'search: for &shooter in &numbers {
        let Some((slot, _)) =
            carried::armed_slot(&scene.body(shooter).inventory, &scene.item_tables)
        else {
            continue;
        };
        // Сумма ФИЗИЧЕСКИХ слотов оружия — та, что читает `damage::hit_reaction`: Flame и
        // компания в неё не входят (`contributes_to_total`).
        let Some((weapon, ammo)) = GameScene::body_weapon(scene.body(shooter), &scene.item_tables)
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
        // Патроны ЗАРЯЖАЮТСЯ явно: стрелок с пустым магазином пули не производит вовсе.
        assert!(carried::set_rounds(
            &mut scene.body_mut(shooter).inventory,
            slot,
            100
        ));
        for &victim in &numbers {
            // Жертва — человек с непустой ячейкой `Hurt` ТЕКУЩЕЙ стойки: пустая ячейка
            // (приседные блоки, техника) по закону KDR-34 не крутит жребий, и вариант
            // остаётся рендеру — это деградация данных, не предмет этой проверки.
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
    // Пули охотно гибнут в геометрии уровня (стена ДО всяких бросков), поэтому
    // паре — setup KDR-28 из `the_tracer_visual_follows_the_actually_hit_bystander`:
    // оба тела в «небо» на z+50, луч строго горизонтален и геометрию не встречает.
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

/// `reaction: Heavy` (код 7 — сумма физ. слотов более 40) заказывает строку `Fall`, а не
/// `Hurt`. Прямой заказ [`Self::apply_bullet_arrival`] — та же дверь, которой тест
/// `a_landed_shot_plays_its_hit_effect_on_arrival_and_not_at_the_pull` меряет визуал.
#[test]
fn a_heavy_reaction_orders_the_fall_clip_not_hurt() {
    let Some(mut scene) = real_level("h_sandbox") else {
        return;
    };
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

// Отладочные читы оконного режима. Спека --
// docs/superpowers/specs/2026-09-04-kdr75-window-cheats.md. Клавиши жмутся СОБЫТИЯМИ
// (тот же ввод, что у окна); швы зовутся напрямую только там, где меряется счётчик.

/// Пуля, отнимающая ровно `lost` ОЗ, -- тот вход, который читает god-зажим
/// [`GameScene::apply_bullet_arrival`] (у реальной пули урон собирают слоты блока).
fn cheat_bullet(target: usize, lost: i32) -> shoot_activity::PendingHit {
    use crate::logic::damage::{BlockOutcome, SlotOutcome};
    use crate::logic::items::DamageType;
    shoot_activity::PendingHit {
        arrive_at: 0.0,
        target: Some(target),
        // Точка прилёта у попадающей пули не читается: тело съедает пулю раньше.
        point: [0.0; 3],
        outcome: attack::BulletResolved {
            roll: None,
            accuracy_percent: 100,
            distance: 0.0,
            hit: true,
            zone: None,
            damage: Some(BlockOutcome {
                slots: [
                    SlotOutcome {
                        damage_type: DamageType::Strike,
                        base: lost,
                        scaled: lost,
                        outcome: crate::logic::damage::DamageOutcome::Health(lost),
                        counted: lost,
                    },
                    SlotOutcome {
                        damage_type: DamageType::None,
                        base: 0,
                        scaled: 0,
                        outcome: crate::logic::damage::DamageOutcome::Health(0),
                        counted: 0,
                    },
                    SlotOutcome {
                        damage_type: DamageType::None,
                        base: 0,
                        scaled: 0,
                        outcome: crate::logic::damage::DamageOutcome::Health(0),
                        counted: 0,
                    },
                ],
                health_lost: lost,
                total: lost,
            }),
            reaction: None,
        },
    }
}

#[test]
fn without_cheats_the_bullet_wounds_and_the_god_key_shields_only_while_on() {
    let Some(mut scene) = real_level("h_sandbox") else {
        return;
    };
    let fighter = squad_body(&scene);
    let before = scene
        .body(fighter)
        .health
        .expect("у бойца есть пул ОЗ")
        .current;

    // Регресс обычного пути: без читов пуля отнимает ОЗ по-настоящему.
    scene.apply_bullet_arrival(0, cheat_bullet(fighter, 1), "");
    let wounded = scene.body(fighter).health.expect("боец жив").current;
    assert_eq!(wounded, before - 1, "без читов урон проходит");

    // `Q`: неуязвимость ВКЛ -- урон считается честно, зажим стоит на итоге.
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);
    scene.on_event(key_event(KeyCode::KeyQ, true), &mut ctx);
    assert!(
        scene.god_teams.contains(squad::PLAYER_TEAM),
        "нажатие Q обязано взвести дверь sandbox god"
    );
    scene.apply_bullet_arrival(0, cheat_bullet(fighter, before), "");
    let health = scene.body(fighter).health.expect("бог не снимает тело");
    assert_eq!(health.current, 1, "защищённое тело не падает ниже 1 ОЗ");

    // `Q` ещё раз: выкл -- снова раним до смерти. Смерть СНИМАЕТ тело из списка
    // (`R4c`), поэтому наблюдаем её снятием записи, а не чтением пула.
    scene.on_event(key_event(KeyCode::KeyQ, true), &mut ctx);
    assert!(
        !scene.god_teams.contains(squad::PLAYER_TEAM),
        "повторное Q обязано снять неуязвимость"
    );
    scene.apply_bullet_arrival(0, cheat_bullet(fighter, 1), "");
    assert!(
        scene.is_gone(fighter),
        "после выключения чита смертельная пуля добивает"
    );
}

#[test]
fn the_health_key_sets_999_over_the_native_max_and_touches_living_squad_only() {
    let Some(mut scene) = real_level("h_sandbox") else {
        return;
    };
    let fighter = squad_body(&scene);
    scene.debug_set_body_health(fighter, 3);
    let enemy = scene
        .body_numbers()
        .find(|&number| {
            scene
                .try_body(number)
                .is_some_and(|body| body.team == "enemy" && body.health.is_some())
        })
        .expect("h_sandbox сажает сторону enemy");
    let enemy_before = scene.body(enemy).health.expect("у врага есть ОЗ");
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);

    scene.on_event(key_event(KeyCode::KeyA, true), &mut ctx);

    let health = scene.body(fighter).health.expect("пул на месте");
    assert_eq!(health.current, CHEAT_HP, "A обязана поставить 999");
    assert_eq!(
        health.max, CHEAT_HP,
        "потолок поднимается вместе с запасом: иначе первая же пуля зажимает 999 обратно к родному максимуму (живой лог 05.09: hp 999 -> 20)"
    );
    // Запас держится: пуля честно отнимает и НЕ зажимается к родному потолку.
    scene.apply_bullet_arrival(0, cheat_bullet(fighter, 9), "");
    let health = scene.body(fighter).health.expect("боец жив");
    assert_eq!(
        health.current,
        CHEAT_HP - 9,
        "урон виден на фоне запаса, запас не сгорает"
    );
    assert_eq!(
        scene.body(enemy).health.expect("враг жив"),
        enemy_before,
        "чужая сторона не тронута"
    );
}

/// Сквозная проводка — выстрел на настоящей карте пишет в трейс `acc=`, и это
/// число сходится с `accuracy::shot_accuracy` на ТЕХ ЖЕ данных оружия/патрона и дистанции
/// из трейса. Красное ДО падало: конус-константа 1.0 давала 100% везде ближе 17 юнитов,
/// формула с `max_scatter`/`falloff_level` — нет.
#[test]
fn a_scene_shot_prices_accuracy_from_the_weapon_and_cartridge() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // Пара, чей выстрел заводится по-настоящему И ДОЛЕТАЕТ: стрелок с оружием в инвентаре,
    // живая цель. «завёлся» больше не значит «долетел» — выстрел сквозь стену
    // теперь стартует, а его пуля умирает в геометрии без события `shot_hit`; стенду
    // сходимости формулы нужна именно долетевшая пуля, так что пара ищется по прилёту.
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut pair = None;
    'search: for shooter in numbers.iter().copied() {
        if carried::armed_slot(&scene.body(shooter).inventory, &scene.item_tables).is_none() {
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
    // Владельцы-ссылки живут в таблицах, а не в теле, поэтому до мутаций снимаем имена
    // записей, а записи переищем по имени — те же строки таблиц, то же содержимое.
    let names = {
        let body = scene.body(shooter);
        let (weapon, ammo) = GameScene::body_weapon(body, &scene.item_tables)
            .expect("the shooter resolves a weapon record");
        (
            weapon.common.sys_name.clone(),
            ammo.map(|a| a.common.sys_name.clone()),
            body.accuracy.unwrap_or(0.0),
            body.stance == movepoints::Stance::Crouch,
            body.fire_mode,
        )
    };
    let inv = scene.unit_inv.expect("h_house ships unit_inv constants");
    // Копии записей: ссылки на таблицы сцены переживают мутации сцены только по значению.
    let weapon = scene
        .item_tables
        .weapons
        .get(names.0.as_str())
        .expect("the resolved weapon is a shipped row")
        .clone();
    let ammo = names.1.as_deref().map(|name| {
        scene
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
    // Содержательность: дистанция выстрела такова, что конус-константа 1.0 дала бы 100
    // (`radius = dist*tan(1°) < min_scatter`), а формула с данными — нет. Если пара встала
    // слишком близко, тест ничего не доказывает — мерить, а не подгонять.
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
    // И анти-регрессия: резолвер, вернувшийся к константам (конус 1.0°, falloff 1.0), дал бы
    // в трейсе СТАРУЮ цену -- на дистанции, где цены различны, это падение.
    if expected != as_old_port {
        assert_ne!(
            traced_acc as i32, as_old_port,
            "the trace shows the 1.0-degree-constant price -- the resolver stopped reading \
                 the weapon's cone and the cartridge falloff (trace: {data})"
        );
    }
}
