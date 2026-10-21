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

/// Треугольники осевого ящика `low..high` — двенадцать, по два на грань.
pub(super) fn box_mesh(low: Vec3, high: Vec3) -> std::sync::Arc<[[Vec3; 3]]> {
    let corner = |x: bool, y: bool, z: bool| {
        Vec3::new(
            if x { high.x } else { low.x },
            if y { high.y } else { low.y },
            if z { high.z } else { low.z },
        )
    };
    let mut triangles = Vec::new();
    for axis in 0..3 {
        for side in [false, true] {
            let at = |u: bool, v: bool| match axis {
                0 => corner(side, u, v),
                1 => corner(u, side, v),
                _ => corner(u, v, side),
            };
            triangles.push([at(false, false), at(true, false), at(true, true)]);
            triangles.push([at(false, false), at(true, true), at(false, true)]);
        }
    }
    triangles.into()
}

/// Поза тела задаётся швом ([`GameScene::bullet_hit_mesh`]): безоконный прогон своей позы не знает.
fn pose_as_box(scene: &mut GameScene, body: usize, low: Vec3, high: Vec3) {
    scene
        .inflight
        .posed_mesh_seam
        .insert(body, box_mesh(low, high));
}

/// Габарит «танка» вокруг цели: ящик 4×4×2.5 с центром на её ногах — так ловит пулю нарисованная поза машины.
fn tank_box(scene: &mut GameScene, body: usize) {
    let at = Vec3::from_array(scene.body(body).position);
    pose_as_box(
        scene,
        body,
        at - Vec3::new(2.0, 2.0, 0.0),
        at + Vec3::new(2.0, 2.0, 2.5),
    );
}

/// Человеческая фигура ящиком 0.5×0.5×1.8 на ногах цели.
fn man_box(scene: &mut GameScene, body: usize) {
    let at = Vec3::from_array(scene.body(body).position);
    pose_as_box(
        scene,
        body,
        at - Vec3::new(0.25, 0.25, 0.0),
        at + Vec3::new(0.25, 0.25, 1.8),
    );
}

/// Концы трассеров одного спуска (`LineEffect`), снятые после него.
fn tracer_ends_of_pull(scene: &mut GameScene, shooter: usize, target: usize) -> Vec<Vec3> {
    let before = scene.audio.effects.debug_line_ends().len();
    pull_once(scene, shooter, target);
    scene
        .audio
        .effects
        .debug_line_ends()
        .iter()
        .skip(before)
        .map(|(_, to)| Vec3::from_array(*to))
        .collect()
}

/// Тело с позой ловит пулю ТРЕУГОЛЬНИКАМИ, а не цилиндром 0.5: луч в 0.3 м сбоку от ящика-фигуры шириной 0.5 (внутри старого цилиндра) — мимо. {ДИЗ 0x44A9C0} `RealEntity::trace` → `sub_4B29D0`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_ray_beside_the_shoulder_passes_a_posed_man_by() {
    let (mut scene, shooter, target) = sky_duel(10.0);
    man_box(&mut scene, target);
    let at = Vec3::from_array(scene.body(target).position);
    let muzzle = Vec3::from_array(scene.body(shooter).position) + Vec3::Z * 1.5;
    let bodies = scene.bullet_bodies(&[shooter]);
    let across = (at - muzzle).with_z(0.0).normalize().cross(Vec3::Z);
    let beside = at + Vec3::Z * 1.5 + across * 0.55;
    assert!(
        shot::line_of_fire(muzzle, beside + (beside - muzzle), None, &bodies).is_clear(),
        "луч в 0.3 м от плеча фигуры проходит мимо"
    );
    let centre = at + Vec3::Z * 1.5;
    assert!(
        matches!(
            shot::line_of_fire(muzzle, centre + (centre - muzzle), None, &bodies),
            shot::LineOfFire::BlockedByBody { id, .. } if id as usize == target
        ),
        "луч в грудь фигуры её ловит"
    );
}

/// Попадание идёт не точно в прицел: {ДИЗ 0x5BDF90} при удачном броске перебираются восемь кандидатов `full·k/8` в перемешанном порядке, берётся первый, чей широкий луч упёрся в цель (`0x5BE3E4`). Концы трассеров попаданий по фигуре расходятся.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn hits_land_on_different_points_of_the_target() {
    let (mut scene, shooter, target) = sky_duel(4.0);
    scene.body_mut(shooter).accuracy_bonus = 10_000;
    tank_box(&mut scene, target);
    let mut ends = Vec::new();
    for _ in 0..4 {
        ends.extend(tracer_ends_of_pull(&mut scene, shooter, target));
    }
    assert!(ends.len() >= 4, "трассеры попаданий: {ends:?}");
    let first = ends[0];
    assert!(
        ends.iter().any(|end| (*end - first).length() > 0.05),
        "все попадания в одну точку: {ends:?}"
    );
}

/// Удачный бросок не спасает пулю, чей луч не встретил ни одного треугольника цели: исход — трасса ({ДИЗ 0x5BDF90}: ни один кандидат не упёрся в цель — отклонение ноль, `0x5BE462..0x5BE478`; {ДИЗ 0x5BA080} ветвится по коду трассы). Поза цели отнесена на 5 м вбок — дальше любого кандидата.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_lucky_roll_whose_ray_meets_no_triangle_of_the_target_is_a_miss() {
    let (mut scene, shooter, target) = sky_duel(4.0);
    scene.body_mut(shooter).accuracy_bonus = 10_000;
    let at = Vec3::from_array(scene.body(target).position);
    let muzzle = Vec3::from_array(scene.body(shooter).position);
    let aside = (at - muzzle).with_z(0.0).normalize().cross(Vec3::Z) * 5.0;
    pose_as_box(
        &mut scene,
        target,
        at + aside - Vec3::new(0.25, 0.25, 0.0),
        at + aside + Vec3::new(0.25, 0.25, 1.8),
    );
    let (arrived, landed) = pull_once(&mut scene, shooter, target);
    assert!(arrived > 0, "пули долетели");
    assert_eq!(landed, 0, "луч прошёл мимо меша — промах");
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

/// {ДИЗ 0x5BDF90} подбор отклонения промаха по машине вплотную: кандидат, бьющий в цель, не годен, а бьют все восемь — остаётся запасное `full·rand`, и его луч снова в ящике машины. Кандидаты — объёмы сцены ([`GameScene::bullet_bodies`]): треугольники позы машины, а не цилиндр.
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
        .cloned()
        .expect("цель в списке объёмов");
    assert!(boxed.mesh.is_some(), "цель несёт меш шва");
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

/// Разрушенный объект не ловит ни ракету, ни линию огня. Жалоба владельца 2026-10-16 (лог 2026-10-16 16-47-32, cityhall фаза 3): танк четыре хода подряд бил залпом в пустое место у остановки и сдавал ход — там стоял `big_block_12`, разбитый пулей ещё на 64-й секунде. Линия огня (объектный проход по живым деталям) блока уже не видела, а трасса ракеты шла по слепку загрузки, где его грани остались.
/// {ДИЗ 0x5208F0} трасса пули — октодерево уровня (`vt+56`), затем объектный проход `sub_433960`; {ПСК sub_427D40} объект с поднятым байтом разрушения `+400` трассу не держит. Точки — из лога и кости `RTank_gun03` танка в `(45.0, 48.5)`: ракеты рвались на `(49.45, 37.09, 1.65)`.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_destroyed_block_stops_neither_the_rocket_nor_the_line_of_fire() {
    let mut scene = real_level("cityhall");
    let shooter = scene.body_numbers().next().expect("на cityhall есть тела");
    let muzzle = Vec3::new(45.06, 47.68, 2.10);
    let aim = Vec3::new(51.52, 32.08, 1.44);
    let block_at = Vec3::new(49.45, 37.09, 1.65);
    let line = |scene: &GameScene| {
        let trace = FireTrace::for_shot(&scene.level, &scene.objects, scene.world.clock_seconds);
        shot::line_of_fire(muzzle, aim, Some(&trace), &[])
    };
    let end = scene.bullet_trace_end(shooter, muzzle, aim - muzzle);
    assert!(
        (end.point - block_at).length() < 0.3,
        "стоящий блок ловит ракету в точке из лога: {:?}",
        end.point
    );
    assert!(
        matches!(line(&scene), shot::LineOfFire::BlockedByGeometry { .. }),
        "стоящий блок закрывает линию огня"
    );
    assert!(
        scene
            .destroy_object("big_block_12", "script", None)
            .is_some(),
        "big_block_12 разрушаем"
    );
    let end = scene.bullet_trace_end(shooter, muzzle, aim - muzzle);
    assert!(
        (end.point - muzzle).length() > (block_at - muzzle).length() + 1.0,
        "ракета прошла место разбитого блока: {:?}",
        end.point
    );
    assert!(
        line(&scene).is_clear(),
        "линия огня тоже свободна: {:?}",
        line(&scene)
    );
}

/// Взрыв меряет расстояние до ящика ПОЗЫ тела, а не до цилиндра человека у ног ({ДИЗ sub_401760 0x4017F0..0x401887}: мировой ящик сущности `entity+0x214..+0x22C`). {ДАН} Лог 2026-10-21 14-04-50, `c_road44`: девять снарядов `storm_tank` (радиус 2) рвутся на корпусе `battlemaster` в 3 м над его ногами — «0 bodies caught», робот без урона. Здесь корпус — ящик 4×4×4 над ногами цели, разрыв на его грани в 3.5 м над ногами (до старого цилиндра — больше 2 м).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shell_bursting_on_a_tall_hull_catches_the_hull() {
    let mut scene = real_h_house();
    quiet_after_load();
    let target = squad_body(&scene);
    let thrower = scene
        .body_numbers()
        .find(|&n| n != target && scene.body(n).health.is_some())
        .expect("второе живое тело");
    let feet = Vec3::from_array(scene.body(target).position);
    pose_as_box(
        &mut scene,
        target,
        feet - Vec3::new(2.0, 2.0, 0.0),
        feet + Vec3::new(2.0, 2.0, 4.0),
    );
    scene.body_mut(target).health = Some(crate::logic::health::Health::full(500));
    let burst = feet + Vec3::new(1.9, 0.0, 3.5);
    scene.debug_detonate_blast(
        thrower,
        burst.to_array(),
        2.0,
        [(1, 25.0), (0, 0.0), (0, 0.0)],
    );
    let hp = scene.body(target).health.map(|health| health.current);
    assert_eq!(
        hp,
        Some(475),
        "разрыв на корпусе бьёт корпус полной силой (дальность до ящика 0): ОЗ {hp:?}"
    );
}
