//! Исход пули решает ТРАССА отклонённого луча, а не бросок точности. Жалоба владельца 2026-10-16 (лог 2026-10-15 23-55-22, cityhall): Джоб с 3.7 единиц стрелял очередями по танку и попадал в ~28% пуль, хотя трассеры летели в танк.
//!
//! {ДИЗ 0x5BDF90} бросок (`var_25`, `0x5BE01C comiss`/`0x5BE026`) остаётся локальным: функция возвращает только ВЕКТОР (`0x5BE4A9..0x5BE4B2` пишут `[arg_0]`). {ДИЗ 0x5BDCA0} вектор уходит в трассу `sub_5BDE90` (`0x5BDE7D`), маска `0x80` (`0x5BDEC6`); исход — код трассы `rec+0x50`, по которому ветвится `sub_5BA080` (`0x5BA0C9 cmp eax,5`), код `3` (тело `rec+0x3C`) — урон через слот `+0x14` без всякого броска (`0x5BA11F..0x5BA142`).
//! Промах, все восемь кандидатов которого упёрлись в цель, уходит запасным отклонением `full·rand` (`0x5BE47A`), и трасса этого направления ЛОВИТ цель: вплотную промахов не бывает.

use super::*;

/// Враждебный стрелок с LineEffect-трассером в патроне и цель — игрок, оба подняты в небо (геометрия уровня не вмешивается), цель в `distance` по горизонтали. Точность стрелка — в ноль: бросок промахивается всегда.
fn sky_duel(distance: f32) -> (GameScene, usize, usize) {
    let mut scene = real_h_house();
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
        let Some((_weapon, Some(ammo))) =
            GameScene::body_weapon(placement, &scene.level.item_tables)
        else {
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
    scene.body_mut(shooter).team = "enemy".to_owned();
    scene.world.entities.set_team(shooter, registry::TEAM_ENEMY);
    let target = scene
        .bodies()
        .find(|(_, placement)| turn::side_of_team(&placement.team) == Some(turn::Side::Player))
        .map(|(number, _)| number)
        .expect("h_house places the player");
    let at = scene.body(shooter).position;
    let sky = at[2] + 50.0;
    scene.body_mut(shooter).position = [at[0], at[1], sky];
    // Не по оси: перпендикуляр движка на осевом направлении вырождается в ноль.
    let dir = Vec3::new(3.0, 1.0, 0.0).normalize() * distance;
    scene.body_mut(target).position = [at[0] + dir.x, at[1] + dir.y, sky];
    scene.body_mut(shooter).accuracy_bonus = -10_000;
    (scene, shooter, target)
}

/// Один спуск до конца: события `shot_hit` по цели — `(сколько пуль долетело, сколько из них попало)`.
fn pull_once(scene: &mut GameScene, shooter: usize, target: usize) -> (usize, usize) {
    if let Some(health) = scene
        .try_body(target)
        .and_then(|placement| placement.health)
    {
        scene.body_mut(target).health = Some(crate::logic::health::Health {
            current: health.max,
            max: health.max,
        });
    }
    scene.body_mut(shooter).current_mp = Some(500);
    scene.debug_drain_trace();
    assert!(scene.fire_between(shooter, target), "выстрел принят");
    scene.debug_finish_shot();
    let arrivals: Vec<_> = scene
        .debug_drain_trace()
        .into_iter()
        .filter(|event| event.kind == "shot_hit" && event.target == Some(target))
        .collect();
    let landed = arrivals
        .iter()
        .filter(|event| event.data.contains("landed=true"))
        .count();
    (arrivals.len(), landed)
}

/// Габарит «танка» вокруг цели: ящик 4×4×2.5 с центром на её ногах — так ловит пулю нарисованная поза машины ([`GameScene::bullet_posed_box`]); безоконный прогон позы не знает, ящик задаётся швом.
fn tank_box(scene: &mut GameScene, body: usize) {
    let at = scene.body(body).position;
    scene.inflight.posed_box_seam.insert(
        body,
        (
            [at[0] - 2.0, at[1] - 2.0, at[2]],
            [at[0] + 2.0, at[1] + 2.0, at[2] + 2.5],
        ),
    );
}

/// Жалоба владельца: Джоб с 3.7 единиц по танку. Цель в 3.5 единицах (конус уже шире порога `max_scatter` — точность не 100%), объём цели — ящик машины, точность стрелка в нуле: КАЖДАЯ пуля ранит цель — все восемь кандидатов упираются в ящик, запасное отклонение тоже, трасса пишет исход «тело». Прежде порт решал исход броском и не попадал ни разу.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_bullet_at_a_tank_from_close_range_lands_whatever_the_accuracy_roll_says() {
    let (mut scene, shooter, target) = sky_duel(3.5);
    tank_box(&mut scene, target);
    let (mut arrived, mut landed) = (0, 0);
    for _ in 0..6 {
        let (a, l) = pull_once(&mut scene, shooter, target);
        arrived += a;
        landed += l;
    }
    assert!(arrived >= 6, "пули долетели: {arrived}");
    assert_eq!(
        landed, arrived,
        "вплотную к машине исход решает трасса: попало {landed} из {arrived}"
    );
}

/// Тот же выстрел по ЧЕЛОВЕКУ (цилиндр 0.5): конус в 3.5 единицах шире тела, часть отклонённых лучей уходит мимо — промахи остаются. Без этого контроля «всё попадает» могло бы значить «бросок выключен».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_same_shot_at_a_man_still_misses_sometimes() {
    let (mut scene, shooter, target) = sky_duel(3.5);
    let (mut arrived, mut landed) = (0, 0);
    for _ in 0..12 {
        let (a, l) = pull_once(&mut scene, shooter, target);
        arrived += a;
        landed += l;
    }
    assert!(arrived >= 12, "пули долетели: {arrived}");
    assert!(
        landed < arrived,
        "по человеку промахи бывают: {landed} из {arrived}"
    );
}

/// {ДИЗ 0x5BDF90} подбор отклонения промаха по машине вплотную: кандидат, бьющий в цель, не годен, а бьют все восемь — остаётся запасное `full·rand`, и его луч снова в ящике машины. Кандидаты — объёмы сцены ([`GameScene::bullet_bodies`]): ящик позы машины, а не цилиндр.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_miss_at_a_boxed_target_falls_back_to_a_ray_that_still_meets_the_box() {
    let (mut scene, shooter, target) = sky_duel(3.5);
    tank_box(&mut scene, target);
    let muzzle = Vec3::from_array(scene.body(shooter).position) + Vec3::Z * 1.8;
    let aim = Vec3::from_array(scene.body(target).position) + Vec3::Z * 1.6;
    let candidates = scene.bullet_bodies(&[shooter]);
    let boxed = candidates
        .iter()
        .find(|candidate| candidate.id as usize == target)
        .copied()
        .expect("цель в списке объёмов");
    assert!(boxed.posed.is_some(), "цель несёт ящик шва");
    for _ in 0..50 {
        let scattered = scatter_miss_in(
            &scene.world.entities,
            &mut scene.world.rng,
            &scene.world.alignment,
            &candidates,
            shooter,
            target,
            muzzle,
            aim,
            11.0,
        );
        assert_eq!(scattered.victim, None, "цель кандидатом промаха не бывает");
        let offset = scattered
            .offset
            .expect("прицел не вдоль оси X — направление определено");
        let ray = (aim - muzzle + offset).normalize();
        assert!(
            crate::logic::pick::body_ray_distance(&boxed, muzzle, ray).is_some(),
            "запасное отклонение по-прежнему в ящике машины: {offset:?}"
        );
    }
}

/// С 10 единиц промах остаётся промахом (запасное отклонение уводит луч за тело), а ТРАССЕР идёт по отклонённому лучу — к концу трассы, а не в точку прицела.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_far_miss_draws_its_tracer_along_the_deviated_ray() {
    let (mut scene, shooter, target) = sky_duel(10.0);
    let aim = {
        let placement = scene.body(target);
        Vec3::new(
            placement.position[0],
            placement.position[1],
            vision::eye_height(
                placement.position[2],
                placement.stance == movepoints::Stance::Crouch,
            ),
        )
    };
    let mut misses = 0;
    for _ in 0..6 {
        let before = scene.audio.effects.debug_line_ends().len();
        let (arrived, landed) = pull_once(&mut scene, shooter, target);
        if landed != 0 || arrived == 0 {
            continue;
        }
        let ends = scene.audio.effects.debug_line_ends();
        for (_from, to) in ends.iter().skip(before) {
            let to = Vec3::from_array(*to);
            // Ничего не задевший луч кончается на дальности трассы (`sub_5208F0`: 50 вдоль луча), а не в точке прицела.
            assert!(
                (to - aim).length() > 0.3,
                "трассер промаха упирается в прицел {aim:?}: {to:?}"
            );
            misses += 1;
        }
    }
    assert!(misses > 0, "за шесть спусков ни одного промаха с трассером");
}
