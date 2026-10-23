//! Тесты сцены: линия стрельбы, обрыв очереди, дуло по кости.

use super::*;

/// Строка отказа линии огня (`str_res["no_lof"]`) с именем стрелка — так её печатает лента.
fn no_lof_line(scene: &GameScene, shooter: usize) -> String {
    crate::data::str_res::format1(
        scene.level.strings.get("no_lof"),
        &scene.body(shooter).display_name,
    )
}

/// Дать телу ствол с полным магазином: у размещённых бойцов `h_house` оружие есть не у всех, а «патрон израсходован» должен быть наблюдаем.
fn lof_arm(scene: &mut GameScene, body: usize) {
    if GameScene::body_weapon(scene.body(body), &scene.level.item_tables).is_none() {
        let hands =
            crate::logic::death::Group::Hands.range(scene.body(body).inventory.slot_count());
        scene.body_mut(body).inventory.place(
            hands.start,
            carried::Carried::Weapon {
                weapon: "du".to_owned(),
                ammo: Some("standart_shell".to_owned()),
                rounds: Some(100),
            },
        );
        scene.body_mut(body).fast_access = false;
    }
    assert!(
        r6_load_magazine(scene, body, 100),
        "СТЕНД НЕ СОБРАЛСЯ: бойцу #{body} не зарядился магазин"
    );
}

/// Стенд «стена между стрелком и целью» на `h_house`: комната патрульного с ОДНОЙ дверью (hex 2567), игрок снаружи ({ДАН Spawn/h_house.txt: loris ss_p; tests/logic_grid.rs}). `from_player`: стреляет боец отряда в патрульного; иначе — патрульный в бойца.
/// Возвращает `(сцена, стрелок, цель)` с ОД 100 и полным магазином у стрелка.
fn lof_walled_stand(from_player: bool) -> (GameScene, usize, usize) {
    let mut scene = real_h_house();
    let patroller = scene
        .body_numbers()
        .find(|&n| {
            scene.body(n).subteam == "police"
                && scene.body(n).health.is_some()
                && !scene.body(n).is_vehicle
        })
        .expect("h_house seats a police-subteam patroller");
    let squad = scene
        .player_squad_people()
        .map(|(number, _)| number)
        .next()
        .expect("на h_house за игрока стоит Хакер");
    assert!(scene.debug_teleport_body(patroller, 2567));
    let (shooter, target) = if from_player {
        (squad, patroller)
    } else {
        (patroller, squad)
    };
    assert!(
        matches!(
            r6_line(&scene, shooter, target),
            shot::LineOfFire::BlockedByGeometry { .. }
        ),
        "стенд: между комнатой и игроком обязана быть стена -- иначе проверять нечего"
    );
    lof_arm(&mut scene, shooter);
    scene.body_mut(shooter).current_mp = Some(100);
    (scene, shooter, target)
}

/// 37: «нет линии стрельбы». Оригинал проверяет её на ПЕРВОЙ пуле очереди ({ПСК sub_5BA230}: `++rec[14] == 1` → `sub_5BDCA0` → `sub_5BDB10` → `sub_5B9540` → запрос геометрии `sub_521180` маской `130`): отказ ставит `mgr+76` — очередь обрывается, и `sub_5BA800` возвращает `0` ДО `AmmoDec`
/// ({ДИЗ 0x5BA8A1..0x5BA8C1}), анимация отдачи не играется (`sub_5BC260` ставит бит `4` и клип `13` только после `sub_5BA800 != 0`), а ОД платит `UpdateMPDrv` на хвосте активности ТОЛЬКО если бит `4` взведён (`sub_5BBE30`: `flags & 4 && flags & 2`). Для стороны игрока (`sub_516670 == 4`) `sub_5B9760` шлёт событие `19`
/// и строку `str_res["no_lof"]`. Краснеет на прежнем поведении: пуля «гибла в стене» с израсходованным патроном и ОД.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_player_shot_through_a_wall_is_refused_with_a_line_and_costs_nothing() {
    let (mut scene, shooter, target) = lof_walled_stand(true);
    let mag_before = r6_rounds_left(&scene, shooter);
    let mp_before = scene.body(shooter).current_mp;
    let hp_before = scene.body(target).health.as_ref().map(|h| h.current);
    let voices_before = scene.audio.sound.voice_log().len();
    let lines_before = scene.messages.lines.len();

    assert!(
        scene.debug_fire_between(shooter, target),
        "фабрика выстрел принимает: проверка линии живёт в активности, не в ней"
    );
    let played = scene.debug_finish_shot();

    assert_eq!(
        r6_rounds_left(&scene, shooter),
        mag_before,
        "патрон не списан"
    );
    assert_eq!(scene.body(shooter).current_mp, mp_before, "ОД не списаны");
    assert_eq!(
        scene.body(target).health.as_ref().map(|h| h.current),
        hp_before
    );
    assert!(
        !played
            .iter()
            .any(|&(_, action)| action == Action::ShootRecoil),
        "пуля не вылетела -- отдачи нет: {played:?}"
    );
    let new_lines = &scene.messages.lines[lines_before..];
    assert!(
        new_lines
            .iter()
            .any(|line| *line == no_lof_line(&scene, shooter)),
        "строка `no_lof` с именем стрелка обязана попасть в ленту: {new_lines:?}"
    );
    // Событие `19` ушло по шине сущности СТРЕЛКА (отправитель `sub_5B9760`: `sub_518BA0(стрелок, 0x13, 0)`). Саму реплику не меряем: её играет бросок `percent` строки банка и арбитраж приоритета — не детерминированно.
    assert!(
        scene
            .bus
            .log
            .iter()
            .any(|sent| sent.sender == Some(shooter) && sent.code == 19),
        "событие 19 не разослано: {:?}",
        scene.bus.log
    );
    let _ = voices_before;
}

/// То же у стрелка НЕ из отряда игрока: цепочка `sub_5BDCA0` зовёт `sub_5B9760` только при `sub_516670(стрелок) == 4`, поэтому ни строки, ни реплики; отказ и бесплатность те же.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_ai_shot_through_a_wall_is_refused_silently_and_costs_nothing() {
    let (mut scene, shooter, target) = lof_walled_stand(false);
    let mag_before = r6_rounds_left(&scene, shooter);
    let mp_before = scene.body(shooter).current_mp;
    let hp_before = scene.body(target).health.as_ref().map(|h| h.current);
    let voices_before = scene.audio.sound.voice_log().len();
    let lines_before = scene.messages.lines.len();

    assert!(scene.debug_fire_between(shooter, target));
    let played = scene.debug_finish_shot();

    assert_eq!(
        r6_rounds_left(&scene, shooter),
        mag_before,
        "патрон не списан"
    );
    assert_eq!(scene.body(shooter).current_mp, mp_before, "ОД не списаны");
    assert_eq!(
        scene.body(target).health.as_ref().map(|h| h.current),
        hp_before
    );
    assert!(!played
        .iter()
        .any(|&(_, action)| action == Action::ShootRecoil));
    assert_eq!(
        scene.messages.lines.len(),
        lines_before,
        "ленте сказать нечего"
    );
    assert_eq!(
        scene.audio.sound.voice_log().len(),
        voices_before,
        "реплики нет"
    );
    assert!(
        !scene.bus.log.iter().any(|sent| sent.code == 19),
        "ИИ-стрелку событие 19 не шлют"
    );
    assert!(
        !scene.ai_can_fire(shooter, target),
        "ИИ, получивший отказ линии, не стреляет в ту же стену снова и снова (ветка «нет линии огня» узла)"
    );
}

/// 7а: очередь, чьи пули не вылетают (цель упала посреди очереди — тела цели в реестре уже нет), не играет клип отдачи на каждой оставшейся пуле: в оригинале клип `13` ставится только после `sub_5BA800 != 0` ({ДИЗ 0x5BC26x}), безпульный проход лишь сжигает счётчик очереди.
/// Краснеет на прежнем поведении: `FireOne` ничего не делал, а `Play ANIM_FIRE` шёл всё равно — стрелок «отстреливал» хвост очереди в пустоту.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_burst_plays_no_recoil_for_bullets_that_cannot_leave_after_the_target_dropped() {
    let mut scene = real_h_house();
    let shooter = scene
        .player_squad_people()
        .map(|(number, _)| number)
        .next()
        .expect("на h_house за игрока стоит Хакер");
    let target = r6_enemy_people(&scene)
        .into_iter()
        .next()
        .expect("h_house ставит врага-человека");
    // Вплотную: линия заведомо чиста, стена ничего не решает.
    assert!(scene.debug_teleport_body_beside(target, shooter));
    assert!(
        r6_line(&scene, shooter, target).is_clear(),
        "стенд: линия вплотную обязана быть чистой"
    );
    // Оружие с очередью: у стартового пистолета `qty_in_auto_shot` равно единице.
    let burst_weapon = scene
        .level
        .item_tables
        .weapons
        .values()
        .filter(|weapon| weapon.qty_in_auto_shot >= 3)
        .map(|weapon| weapon.common.sys_name.clone())
        .min()
        .expect("в weapons.txt есть ствол с очередью");
    let hands = crate::logic::death::Group::Hands.range(scene.body(shooter).inventory.slot_count());
    scene.body_mut(shooter).inventory.place(
        hands.start,
        carried::Carried::Weapon {
            weapon: burst_weapon,
            ammo: Some("standart_shell".to_owned()),
            rounds: Some(100),
        },
    );
    scene.body_mut(shooter).fast_access = false;
    lof_arm(&mut scene, shooter);
    scene.body_mut(shooter).current_mp = Some(500);
    scene.body_mut(shooter).fire_mode = accuracy::FireMode::Autoshot;
    let (weapon, _) =
        GameScene::body_weapon(scene.body(shooter), &scene.level.item_tables).expect("ствол есть");
    let rounds = shot::rounds_per_pull(weapon, accuracy::FireMode::Autoshot, Some(100));
    assert!(
        rounds >= 3,
        "очередь из трёх и больше -- иначе нечего обрывать ({rounds})"
    );
    // Цель не умирает сама: убиваем руками ровно после первой отдачи.
    assert!(scene.debug_fire_between(shooter, target));
    let dt = 1.0 / 30.0;
    let mut recoils_before_kill = 0;
    let mut recoils_after_kill = 0;
    let mut killed = false;
    for _ in 0..4096 {
        let Some(shot) = scene.inflight.shot.as_ref() else {
            break;
        };
        let deadline = shot.activity.deadline();
        scene.world.clock_seconds = scene.world.clock_seconds.max(deadline) + dt;
        scene.advance_active_shot(dt);
        while let Some((_, action, _)) = scene.take_shot_action() {
            if action == Action::ShootRecoil {
                if killed {
                    recoils_after_kill += 1;
                } else {
                    recoils_before_kill += 1;
                }
            }
        }
        if !killed && recoils_before_kill >= 1 {
            scene.debug_kill_body(target, Some(shooter));
            killed = true;
        }
    }
    assert!(killed, "первая отдача так и не сыграла");
    assert_eq!(
        recoils_after_kill, 0,
        "пули, которым не в кого лететь, не играют отдачу (до убийства: {recoils_before_kill})"
    );
}

/// Очередь, у которой цель ушла за стену посреди очереди: `sub_5BA800` строит запись заново (`sub_5B9AA0` обнуляет `rec[14]`), поэтому `++rec[14] == 1` верно на КАЖДОЙ пуле, и КАЖДАЯ идёт через `sub_5BDCA0` → `sub_5BDB10` (линия огня). Помеха ставит `mgr+76`, `sub_5BA040` обнуляет остаток очереди: дальше патроны не списываются.
/// Краснеет на прежнем поведении: линию спрашивала только первая пуля, остальные «гибли в стене» с израсходованным патроном.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_burst_stops_when_the_target_steps_behind_a_wall_mid_queue() {
    let (mut scene, shooter, target) = lof_walled_stand(true);
    // Сначала цель вплотную (линия чиста), потом уйдёт обратно в комнату.
    assert!(scene.debug_teleport_body_beside(target, shooter));
    assert!(r6_line(&scene, shooter, target).is_clear());
    let burst_weapon = scene
        .level
        .item_tables
        .weapons
        .values()
        .filter(|weapon| weapon.qty_in_auto_shot >= 3)
        .map(|weapon| weapon.common.sys_name.clone())
        .min()
        .expect("в weapons.txt есть ствол с очередью");
    let hands = crate::logic::death::Group::Hands.range(scene.body(shooter).inventory.slot_count());
    scene.body_mut(shooter).inventory.place(
        hands.start,
        carried::Carried::Weapon {
            weapon: burst_weapon,
            ammo: Some("standart_shell".to_owned()),
            rounds: Some(100),
        },
    );
    scene.body_mut(shooter).fast_access = false;
    lof_arm(&mut scene, shooter);
    scene.body_mut(shooter).current_mp = Some(500);
    scene.body_mut(shooter).fire_mode = accuracy::FireMode::Autoshot;
    let (weapon, _) =
        GameScene::body_weapon(scene.body(shooter), &scene.level.item_tables).expect("ствол есть");
    let rounds = shot::rounds_per_pull(weapon, accuracy::FireMode::Autoshot, Some(100));
    assert!(
        rounds >= 3,
        "очередь короче трёх нечего обрывать ({rounds})"
    );
    let lines_before = scene.messages.lines.len();

    assert!(scene.debug_fire_between(shooter, target));
    let dt = 1.0 / 30.0;
    let mut recoils = 0;
    let mut stepped_away = false;
    for _ in 0..4096 {
        let Some(shot) = scene.inflight.shot.as_ref() else {
            break;
        };
        let deadline = shot.activity.deadline();
        scene.world.clock_seconds = scene.world.clock_seconds.max(deadline) + dt;
        scene.advance_active_shot(dt);
        while let Some((_, action, _)) = scene.take_shot_action() {
            if action == Action::ShootRecoil {
                recoils += 1;
            }
        }
        if !stepped_away && recoils >= 1 {
            assert!(scene.debug_teleport_body(target, 2567));
            assert!(matches!(
                r6_line(&scene, shooter, target),
                shot::LineOfFire::BlockedByGeometry { .. }
            ));
            stepped_away = true;
        }
    }
    assert!(stepped_away, "первая отдача так и не сыграла");
    let spent = 100 - r6_rounds_left(&scene, shooter).expect("магазин");
    assert!(
        spent < rounds,
        "после закрытия линии очередь обрывается: потрачено {spent} из {rounds}"
    );
    assert_eq!(
        spent, recoils,
        "патрон списан ровно за каждую вылетевшую пулю"
    );
    assert!(
        scene.messages.lines[lines_before..]
            .iter()
            .any(|line| *line == no_lof_line(&scene, shooter)),
        "помеха посреди очереди так же говорит `no_lof`"
    );
    assert!(
        scene.body(shooter).current_mp.is_some_and(|mp| mp < 500),
        "ОД платятся за вылетевшую пулю: возврат только когда не вылетело ничего"
    );
}

/// 6, безоконная половина: без позы тела (кости нет) пуля стартует с высоты глаз и целится в одну точку глаз цели — запасной путь явный, а не нулевой вектор оригинала (`sub_444CB0` обнуляет выход, когда кость не найдена).
/// Живая половина — `tests/gpu/level_muzzle.rs`: там кость есть, и дуло уходит из головы в руку.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn without_a_pose_the_muzzle_and_the_aim_fall_back_to_the_eye_height() {
    let mut scene = real_h_house();
    let shooter = scene
        .player_squad_people()
        .map(|(number, _)| number)
        .next()
        .expect("на h_house за игрока стоит Хакер");
    lof_arm(&mut scene, shooter);
    let body = scene.body(shooter);
    let eye = [
        body.position[0],
        body.position[1],
        vision::eye_height(body.position[2], body.stance == movepoints::Stance::Crouch),
    ];
    assert_eq!(scene.debug_bullet_muzzle(shooter), Some(eye));
    assert!(
        !scene.body(shooter).shot_bones.is_empty(),
        "люди несут `shot_bone` из people.txt"
    );
    assert_eq!(
        scene.debug_aim_candidates(shooter),
        vec![eye],
        "без позы у цели одна точка прицеливания -- глаза"
    );
}

/// Линия огня идёт через ЖИВЫЕ двери ({ДИЗ sub_5BDB10 → sub_521180}: статичное октодерево без створок плюс объектный проход по матрице): закрытая створка перекрывает выстрел, открытая — нет. Раньше трасса выстрела держала створки статично в проёме, и боец, стоящий вплотную к цели в открытом проёме (`freezone`, Job против `soldier_b`), получал «Помеха на линии стрельбы!»; ИИ не мог стрелять через проём так же.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_open_doorway_does_not_block_the_line_of_fire_but_a_closed_door_does() {
    let mut scene = real_level("freezone");
    let mut bodies = scene
        .body_numbers()
        .filter(|&n| scene.body(n).health.is_some() && !scene.body(n).is_vehicle);
    let shooter = bodies.next().expect("freezone seats two bodies");
    let target = bodies.next().expect("freezone seats two bodies");
    drop(bodies);
    // Позиции из лога игрока: Job у проёма, `soldier_b` в проёме вплотную (0.9 юнита).
    assert!(scene.debug_teleport_body(shooter, 1144));
    assert!(scene.debug_teleport_body(target, 1074));
    scene.body_mut(shooter).position = [16.00, 20.78, 0.40];
    scene.body_mut(target).position = [15.23, 21.19, 0.43];
    let muzzle = scene.bullet_muzzle(shooter, None);
    let aim = scene.aim_candidates(target)[0];
    let fire = |scene: &GameScene| {
        let trace = FireTrace::new(&scene.level, &scene.objects, scene.world.clock_seconds);
        shot::line_of_fire(muzzle, aim, Some(&trace), &[])
    };
    assert!(
        matches!(fire(&scene), shot::LineOfFire::BlockedByGeometry { .. }),
        "закрытая створка в проёме перекрывает выстрел"
    );
    for name in scene.debug_door_names() {
        scene.debug_force_door_open(&name);
    }
    assert!(
        fire(&scene).is_clear(),
        "открытая дверь не стена: выстрел идёт через проём, {:?}",
        fire(&scene)
    );
}

/// Прозрачное стекло (`transparent yes`) линию огня не закрывает, а пулю ловит: маски двух запросов оригинала разные.
/// {ДИЗ 0x5B958A} линия огня `sub_5B9540` спрашивает с маской `0x82`, {ДИЗ 0x5209AF..0x5209CA} пуля `sub_5208F0` — с `2`; объектный проход {ДИЗ 0x433C54..0x433C7A} пропускает объект, у которого флаги (`transparent` → `0x81`) пересекаются с маской: `0x81 & 0x82 != 0`, `0x81 & 2 == 0`.
/// ИИ стреляет через витрину, пуля бьёт стекло. Порт закрывал выстрел любым стеклом.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_transparent_window_lets_the_line_of_fire_through_but_stops_the_bullet() {
    use crate::logic::world_trace::RayCast;
    let scene = real_level("cityhall");
    let mut checked = 0;
    for object in scene
        .objects
        .level
        .iter()
        .filter(|object| object.transparent)
    {
        let Some((low, high)) = object.box_aabb() else {
            continue;
        };
        let centre = Vec3::from_array(low).lerp(Vec3::from_array(high), 0.5);
        let extent = Vec3::from_array(high) - Vec3::from_array(low);
        // Поперёк самой тонкой стороны ящика — сквозь лист стекла.
        let across = if extent.x <= extent.y {
            Vec3::X
        } else {
            Vec3::Y
        };
        let from = centre - across * 2.0;
        let to = centre + across * 2.0;
        let direction = (to - from).to_array();
        let clock = scene.world.clock_seconds;
        let Some(bullet) = FireTrace::for_projectile(&scene.level, &scene.objects, clock).cast_ray(
            from.to_array(),
            direction,
            1.0,
        ) else {
            continue;
        };
        // Только лист, в который луч упирается первым, без стены уровня перед ним.
        if (Vec3::from_array(bullet.point) - centre).length() > 0.5 {
            continue;
        }
        let shot = FireTrace::for_shot(&scene.level, &scene.objects, clock).cast_ray(
            from.to_array(),
            direction,
            1.0,
        );
        assert!(
            shot.is_none_or(|hit| hit.distance > bullet.distance + 1e-3),
            "{}: линия огня упёрлась в прозрачное стекло в {:?}",
            object.name,
            shot.map(|hit| hit.point)
        );
        checked += 1;
    }
    assert!(
        checked > 0,
        "на cityhall не нашлось прозрачного стекла поперёк луча"
    );
}

/// Курсор и клик выбирают тело ЗА открытой дверью: луч выбора идёт тем же составным запросом, что линия огня (статика без створок плюс живые двери, {ДИЗ sub_5208F0}), а не по статичной створке в проёме. Закрытая створка перехватывает луч, открытая — нет (`freezone`, `depot_s`: плоскость x ≈ 15.2).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_pick_ray_passes_an_open_door_and_stops_at_a_closed_one() {
    let mut scene = real_level("freezone");
    let target = scene
        .body_numbers()
        .find(|&n| scene.body(n).health.is_some() && !scene.body(n).is_vehicle)
        .expect("freezone seats a body");
    assert!(scene.debug_teleport_body(target, 1074));
    scene.body_mut(target).position = [14.30, 21.19, 0.43];
    let base = scene.body(target).position;
    let candidate = [BodyCandidate {
        id: target as u32,
        base,
        lying: false,
        posed: None,
        mesh: None,
    }];
    let origin = Vec3::new(17.0, 21.19, 2.2);
    let direction = (Vec3::new(base[0], base[1], 1.4) - origin).normalize();
    let pick_with = |scene: &GameScene| {
        let grid = scene.world.grid.as_ref().expect("freezone has a grid");
        let trace = FireTrace::new(&scene.level, &scene.objects, scene.world.clock_seconds);
        pick::pick_ray_world(
            origin,
            direction,
            grid,
            Some(&trace),
            &candidate,
            &[],
            100.0,
        )
    };
    let closed = pick_with(&scene);
    assert!(
        !matches!(closed, pick::Pick::Body { id, .. } if id as usize == target),
        "закрытая створка перехватывает луч: {closed:?}"
    );
    for name in scene.debug_door_names() {
        scene.debug_force_door_open(&name);
    }
    let opened = pick_with(&scene);
    assert!(
        matches!(opened, pick::Pick::Body { id, .. } if id as usize == target),
        "открытая дверь не перехватывает луч: {opened:?}"
    );
}

/// Прохожий между бойцом отряда и целью: линии огня он НЕ закрывает. `sub_5B9540` для стороны `4` шаг 2 (тела) пропускает целиком (`{ДИЗ 0x5B9642 cmp eax,4; je 0x5B9714}`), отказ `no_lof` бывает только от геометрии;
/// пуля летит точно по прицелу, и её трасса (`sub_5BDE90`, маска `128`) ловит первое тело на пути — прохожего. Краснеет на прежнем поведении: первая пуля молча отказывала по всем телам карты, патрон оставался, ОД сгорали, в ленте пусто (живая проверка `h_house`: Катрин трижды по controller_w через downpeople).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_bystander_between_a_squad_shooter_and_the_target_takes_the_bullet() {
    let mut scene = real_h_house();
    let target = scene
        .body_numbers()
        .find(|&n| {
            scene.body(n).subteam == "police"
                && scene.body(n).health.is_some()
                && !scene.body(n).is_vehicle
        })
        .expect("h_house seats a police-subteam patroller");
    let shooter = scene
        .player_squad_people()
        .map(|(number, _)| number)
        .next()
        .expect("на h_house за игрока стоит Хакер");
    let bystander = scene
        .bodies()
        .find(|&(number, placement)| {
            number != shooter
                && number != target
                && turn::side_of_team(&placement.team) == Some(turn::Side::Civilian)
        })
        .map(|(number, _)| number)
        .expect("h_house places a civilian");
    // Над картой геометрии нет: мешать может только тело. Прицел не по оси.
    let at = scene.body(shooter).position;
    let sky = at[2] + 50.0;
    scene.body_mut(shooter).position = [at[0], at[1], sky];
    scene.body_mut(bystander).position = [at[0] + 4.0, at[1] + 1.0, sky];
    scene.body_mut(target).position = [at[0] + 8.0, at[1] + 2.0, sky];
    lof_arm(&mut scene, shooter);
    scene.body_mut(shooter).current_mp = Some(100);
    // Точность за сотню: процент зажат в 100, попадание без броска — пуля идёт ровно по прицелу.
    scene.body_mut(shooter).accuracy = Some(1000.0);
    let mag_before = r6_rounds_left(&scene, shooter);
    let target_hp = scene.body(target).health.as_ref().map(|h| h.current);
    let bystander_hp = scene.body(bystander).health.as_ref().map(|h| h.current);
    let lines_before = scene.messages.lines.len();

    assert!(
        scene.debug_fire_between(shooter, target),
        "фабрика: стрелку отряда тела не мешают"
    );
    let played = scene.debug_finish_shot();

    assert!(
        r6_rounds_left(&scene, shooter) < mag_before,
        "пуля вылетела -- патрон списан"
    );
    assert!(
        played
            .iter()
            .any(|&(_, action)| action == Action::ShootRecoil),
        "пуля вылетела -- отдача играется: {played:?}"
    );
    assert!(
        scene.body(bystander).health.as_ref().map(|h| h.current) < bystander_hp,
        "пулю поймал прохожий"
    );
    assert_eq!(
        scene.body(target).health.as_ref().map(|h| h.current),
        target_hp,
        "до цели пуля не дошла"
    );
    assert!(
        !scene.messages.lines[lines_before..]
            .iter()
            .any(|line| *line == no_lof_line(&scene, shooter)),
        "отказа линии нет -- выстрел состоялся"
    );
}
