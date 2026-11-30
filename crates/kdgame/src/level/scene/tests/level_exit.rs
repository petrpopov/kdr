//! Тесты сцены: выход отряда и смена уровня.

use super::*;
use crate::logic::placement::PopulationPlacement;

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_exit_question_warns_when_a_hacked_robot_cannot_cross_into_the_next_episode() {
    use crate::logic::pol::runtime::{self, PolRuntime};

    runtime::install(PolRuntime::from_sources(vec![(
        "__sys.act".to_owned(),
        b"strigger go_highcity = context(lift_temp,0) : movie(episode2,lift).".to_vec(),
    )]));
    let mut scene = real_level("cityhall");
    let robot = scene
        .bodies()
        .find(|(_, body)| body.is_robot && !body.is_gone())
        .expect("на карте есть робот")
        .0;
    assert!(scene.debug_set_body_team(robot, registry::TEAM_PLAYER_SQUAD));
    let cell = |scene: &GameScene, slot| {
        CrossingPoints::from_grid(scene.world.grid.as_ref().unwrap()).hexes(slot)[0]
    };
    crate::core::yolo::set_thread_flag(crate::core::config::CARRY_ROBOTS_KEY, Some(true));
    assert!(scene.debug_teleport_body(robot, cell(&scene, 4)));
    let cross_episode = scene.exit_confirmation(4, "Верхний город");
    assert!(scene.debug_teleport_body(robot, cell(&scene, 1)));
    let same_episode = scene.exit_confirmation(1, "Красные фонари");
    crate::core::yolo::set_thread_flag(crate::core::config::CARRY_ROBOTS_KEY, None);

    assert!(
        cross_episode.contains("При смене эпизода техника не переедет"),
        "{cross_episode}"
    );
    assert!(
        !same_episode.contains("техника не переедет"),
        "{same_episode}"
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_tight_exit_collects_the_whole_party_in_batches_not_just_the_first_batch() {
    let assets = Rc::new(Assets::new(game_dir()));
    install_triggerless_campaign();
    let mut scene = GameScene::load(assets, "energy").expect("energy");
    let party: Vec<_> = scene
        .bodies()
        .filter(|(_, body)| body.section == Section::People && !body.is_gone())
        .map(|(number, _)| number)
        .take(7)
        .collect();
    assert_eq!(party.len(), 7);
    for &number in &party {
        assert!(scene.debug_set_body_team(number, registry::TEAM_PLAYER_SQUAD));
    }
    let grid = scene.world.sealed_grid.as_mut().unwrap().door_edges_mut();
    let cells = CrossingPoints::from_grid(grid).hexes(2).to_vec();
    assert_eq!(cells.len(), 6);
    // Модовая карта: края площадки закрыты. Не подменяем данные Joint,
    // чтобы и Enter, и сбор видели тот же самый шипнутый выход.
    for (at, hex) in grid.hexes.iter_mut().enumerate() {
        if !cells.contains(&at) {
            hex.costs.fill(100);
        }
    }
    let outside = scene.body(party[6]).hex;
    assert!(!cells.contains(&outside));
    for (&number, &cell) in party.iter().zip(&cells) {
        assert!(scene.debug_teleport_body(number, cell));
    }
    scene.request_end_turn();
    assert!(
        !scene.debug_exit_question_pending(),
        "седьмой ещё не подходил"
    );
    assert_eq!(scene.debug_exit_hexes()[1].1, cells);
    assert!(scene.debug_teleport_body(party[0], outside));
    scene.request_end_turn();
    assert!(
        !scene.debug_exit_question_pending(),
        "не подошедший всё ещё вне зоны"
    );
    assert!(scene.debug_teleport_body(party[6], cells[0]));
    scene.request_end_turn();
    assert!(scene.debug_exit_question_pending(), "все семь уже подошли");
}

/// Файл НЕ переводит угол сам. У приехавшего бойца нет строки расстановки: угол ему даёт жребий внутри `logic::squad::land` (`{ДИЗ 0x51098A…0x5109F6}`: один бросок вещественного потока × 2π), и в `PlacedCharacter::facing_degrees` он приходит ГОТОВЫМ, в градусах, `[0°, 360°]`. Повторный перевод превратил бы готовое число в час циферблата (`facing_degrees_from_clock_hour`) — диапазон `[-540, -210]`; два диапазона не пересекаются, проверка ловит подмену при любом выпавшем жребии.
/// Само выпавшее число непредсказуемо (`Incoming::rng` = `None`, генератор от часов); равенство «угол = бросок × 2π» сторожит `a_landed_bodys_facing_is_a_full_turn_draw_and_not_the_no_direction_default` в `logic::squad`. Корпусный гейт `tests/logic_population.rs` подмены не видит: он грузит уровни БЕЗ приехавшего отряда, и сдвинутый вниз по потоку перевод всё равно дал бы допустимый `[-540, -210]`. Путь отряда различает два замысла, поэтому проверка здесь, на настоящем уровне, через приватный загрузчик прибытия.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_carried_squad_member_arrives_on_a_finished_angle_this_file_does_not_convert() {
    let base = game_dir();
    if !base.is_dir() {
        panic!("KDR game dir unavailable ({})", base.display());
    }
    let assets = Rc::new(Assets::new(base));
    // Настоящий отряд с одного уровня, прибытие на другой — как делает `go_through_exit`.
    let source = GameScene::load(Rc::clone(&assets), "h_house").expect("h_house must load");
    let squad = source.squad().clone();
    assert!(
        !squad.is_empty(),
        "h_house must supply a player squad for this test to mean anything"
    );
    let arrived = GameScene::open(
        assets,
        LoadRequest::new(LevelSource::Name("prison"))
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
    .expect("prison must load with an incoming squad");

    let landed: Vec<&PopulationPlacement> = arrived
        .bodies()
        .filter(|(_, placement)| placement.record == 0)
        .map(|(_, placement)| placement)
        .collect();
    assert!(
        !landed.is_empty(),
        "the carried squad must actually be among the arrival's placements (record 0 is \
             `squad::land`'s own marker)"
    );
    for placement in landed {
        // Сначала УЗКАЯ проверка: она называет поломку. Широкая идёт следом, иначе (диапазоны не пересекаются) она срабатывала бы первой и точное сообщение не увидел бы никто.
        assert!(
            !(-540.0..=-210.0).contains(&placement.facing_degrees),
            "приехавшее тело {:?} пришло с углом {} — это диапазон `facing_degrees_from_clock\
                 _hour`, то есть этот файл перевёл уже готовый угол ещё раз",
            placement.sys_name,
            placement.facing_degrees
        );
        assert!(
            (0.0..=360.0).contains(&placement.facing_degrees),
            "приехавшее тело {:?} пришло с углом {} — жребий на полный оборот даёт только \
                 `[0, 360]` (верх закрыт: `Lehmer::next_f32` замкнут на `1.0`)",
            placement.sys_name,
            placement.facing_degrees
        );
    }
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_slot_h_house_does_not_use_stays_on_h_house() {
    let mut scene = real_h_house();
    let pose_before = scene.camera().pose();
    // h_house занимает только слоты 1..=3 (факт корпуса, `debug_flags.rs`); слот 4 = `none`.
    assert!(matches!(scene.go_through_exit(4, None), SceneCmd::Redraw));
    assert_eq!(
        scene.level.name, "h_house",
        "a `NoExit` slot must not switch levels"
    );
    assert_eq!(
        scene.camera().pose(),
        pose_before,
        "a `NoExit` slot must not touch the camera either"
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn exit_1_switches_the_scene_away_from_h_house() {
    let mut scene = real_h_house();
    // Выход 1 h_house = china_town закреплён корпусным гейтом `tests/logic_transitions.rs`; здесь проверяется лишь, что клавишная склейка совершает смену сцены (`SceneCmd::Switch(...)` снаружи `GameScene` непрозрачен, см. `go_through_exit`).
    assert!(matches!(
        scene.go_through_exit(1, None),
        SceneCmd::Switch(SceneNode::Gpu(_))
    ));
}

/// Числа диагноза: ход кончается на гексе `783`, его `Joint` = `0x1` = точка перехода `1`, а `exit_1` у `h_house` = `china_town` — «Китайский квартал». Всё читается из шипнутых данных, не из памяти.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn h_houses_nearest_reachable_crossing_is_slot_1_to_china_town() {
    let mut scene = real_h_house();
    let Some((hex, mask)) = walk_the_party_onto_a_crossing(&mut scene) else {
        panic!("h_house offered no reachable crossing hex");
    };
    assert_eq!(
        (hex, mask),
        (783, 0x1),
        "the body stopped on hex {hex}, whose Joint mask is {mask:#x} -- either the walk did \
             not reach the crossing patch, or the pathfinder now prefers a different one"
    );
    assert_eq!(
        transitions::slots_of_mask(mask).collect::<Vec<_>>(),
        [1],
        "bit 0 of the mask is crossing point 1"
    );
    assert_eq!(
        scene.party_exit(),
        Some((1, "Китайский квартал".to_owned())),
        "h_house's `exit_1` is `china_town`, and the question names its LevelName"
    );
}

/// Обратная сторона границы: тот же `Enter`, тот же боец, но НЕ на стыке — ход передаётся как раньше, вопроса нет (без теста прошло бы «спрашивать всегда»).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn ending_the_turn_off_a_crossing_hex_passes_the_turn_as_it_always_did() {
    let mut scene = real_h_house();
    quiet_after_load();
    // Прямо со спавна: h_house сажает отряд не на стык.
    let masks = scene.party_joint_masks();
    assert!(
        masks.iter().all(|&(_, _, mask)| mask == 0),
        "h_house's spawn must not already be on a crossing patch: {masks:?}"
    );
    assert_eq!(scene.party_exit(), None);

    let mut ctx = crate::testkit::ctx();
    scene.input.frame_size = (800, 600);
    let before = scene.turn.counter;
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    assert!(scene.questions.exit.is_none(), "nothing to ask about");
    for _ in 0..8 {
        scene.pump_turn_ring();
    }
    assert!(
        scene.turn.counter > before,
        "off a crossing point `Enter` must still end the turn ({before} -> {})",
        scene.turn.counter
    );
}

/// Проход ①: пустой отряд не уходит с уровня — `{ДИЗ 0x566746: push 0x3b0000; push 4; push 0x700}`; с обходом делают одно — сравнивают начало с концом. Без первого прохода накопитель `-1` при пустом отряде остаётся `-1`, [`transitions::shared_joint_mask`] отвечает `None`, и разницы не видно; когда же на стыке остаётся ТЕХНИКА отряда (проход ④ даёт маску), первый проход — единственное, что отличает «уйти некому» от «уйти можно».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_empty_party_cannot_leave_even_with_a_vehicle_on_the_crossing() {
    let mut scene = real_h_house();
    let Some((hex, mask)) = walk_the_party_onto_a_crossing(&mut scene) else {
        panic!("h_house offered no reachable crossing hex");
    };
    assert_ne!(mask, 0, "боец обязан стоять на стыке");
    assert!(
        scene.party_exit().is_some(),
        "пока отряд есть -- выйти можно"
    );

    // Машину — на тот же стык и в отряд: маска перехода у прохода ④ есть. Столбец `type` подменяем нарочно: `patrol_drone` — `robot`, а проход ④ пускает только `tech` (`sub_517340`).
    let vehicle = a_vehicle_of(&scene).expect("на h_house стоят patrol_drone");
    scene.body_mut(vehicle).hex = hex;
    scene.body_mut(vehicle).is_tech = true;
    scene
        .world
        .entities
        .set_team(vehicle, registry::TEAM_PLAYER_SQUAD);
    assert!(scene.party_is_not_empty());
    assert!(scene.party_exit().is_some());

    // Распускаем отряд ЛЮДЕЙ — тем же переходом `4 -> 8`, что делает `sub_589E10`.
    let people: Vec<usize> = scene
        .world
        .entities
        .walk(
            registry::KIND_PEOPLE,
            u32::from(registry::TEAM_PLAYER_SQUAD),
            registry::ANY_PLACE,
        )
        .map(|(number, _)| number)
        .collect();
    for number in people {
        scene
            .world
            .entities
            .set_team(number, registry::TEAM_CIVILIAN);
    }
    // Маска вида прохода ① — `0x700`, не `0x100`: техника отряда сама по себе «отряд не пуст», поэтому машину тоже отпускаем.
    scene
        .world
        .entities
        .set_team(vehicle, registry::TEAM_CIVILIAN);
    assert!(!scene.party_is_not_empty());
    assert_eq!(
        scene.party_exit(),
        None,
        "пустой отряд ушёл с уровня: первого прохода нет"
    );
}

/// Проход ②: боец в ЧУЖОЙ машине запирает отряд на карте — `{ДИЗ 0x566786}` третья маска `0x20000`, `{ДИЗ 0x566803: jne 0x5669aa}` отказ. Без второго прохода пассажир под маской `0x10000` не выдаётся вовсе (третий проход его не видит), и отряд ушёл бы, оставив бойца во вражеской машине.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_squad_member_inside_a_foreign_carrier_locks_the_party_on_the_level() {
    let mut scene = real_h_house();
    let Some((_hex, mask)) = walk_the_party_onto_a_crossing(&mut scene) else {
        panic!("h_house offered no reachable crossing hex");
    };
    assert_ne!(mask, 0);
    assert!(scene.party_exit().is_some());

    // Второй боец — враг, принятый в отряд (`sub_5287F0(e, 4)`) и посаженный в машину, ОСТАВШУЮСЯ вражеской.
    let vehicle = a_vehicle_of(&scene).expect("на h_house стоят patrol_drone");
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
    scene.seat_passenger(recruit, Some(vehicle));
    assert_eq!(
        scene
            .world
            .entities
            .entry(vehicle)
            .expect("машина в реестре")
            .word()
            .team(),
        registry::TEAM_ENEMY,
        "машина обязана остаться чужой -- в этом весь предмет проверки"
    );

    assert!(!scene.party_carriers_are_ours());
    assert_eq!(
        scene.party_exit(),
        None,
        "отряд ушёл, бросив бойца в чужой машине: второго прохода нет"
    );

    // Машина стала нашей — выход снова открыт: тот же проход, другая сторона.
    scene
        .world
        .entities
        .set_team(vehicle, registry::TEAM_PLAYER_SQUAD);
    scene.body_mut(vehicle).is_tech = false;
    assert!(scene.party_carriers_are_ours());
    assert!(
        scene.party_exit().is_some(),
        "свой носитель выход не запирает"
    );
}

/// Проходы ② и ③ различаются ТОЛЬКО третьей маской, слить их нельзя: `{ДИЗ 0x566786}` `(0x100, 4, 0x20000)` против `{ДИЗ 0x566814}` `(0x100, 4, 0x10000)`. Сидящий в машине в проход ③ не попадает, поэтому клетка, где он числится, в накопитель маски не входит. Слитая реализация взяла бы у пассажира маску клетки под ним (он далеко от стыка, маска `0`), накопитель обнулился бы и выход закрылся.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_seated_squad_member_contributes_no_hex_mask_because_pass_three_is_narrower() {
    let mut scene = real_h_house();
    let Some((hex, mask)) = walk_the_party_onto_a_crossing(&mut scene) else {
        panic!("h_house offered no reachable crossing hex");
    };
    assert_ne!(mask, 0);

    // Носитель НАШ (проход ② доволен) и НЕ «техника» (проход ④ его не берёт), стоит далеко от стыка; пассажир — второй боец, числящийся на клетке без маски перехода.
    let vehicle = a_vehicle_of(&scene).expect("на h_house стоят patrol_drone");
    scene
        .world
        .entities
        .set_team(vehicle, registry::TEAM_PLAYER_SQUAD);
    scene.body_mut(vehicle).is_tech = false;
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
    assert_ne!(scene.body(recruit).hex, hex, "враг стоит не на стыке");
    scene
        .world
        .entities
        .set_team(recruit, registry::TEAM_PLAYER_SQUAD);
    scene.seat_passenger(recruit, Some(vehicle));

    let masks = scene.party_joint_masks();
    assert!(
        masks.iter().all(|&(number, _, _)| number != recruit),
        "пассажир попал в проход ③: маски различаются не только третьей маской -- {masks:?}"
    );
    assert_eq!(
        scene.party_exit().map(|(slot, _)| slot),
        transitions::slots_of_mask(mask).next(),
        "накопитель маски испортился: в него вошла клетка сидящего"
    );
}

/// Строка расстановки не ставит того, кто УЖЕ в отряде: ≙ `DoNotSpawnTeammateRule`, первое из пяти
/// правил уровневой загрузки (`{ДИЗ 0x50C4C0:127}` `sub_50BC40(rule, 256, 4)`;
/// [`crate::logic::spawn_runtime::SpawnRules`]). ⛔ Замер владельца: Джоб в команде на `china_town`,
/// отряд на `h_house` и обратно — на карте стояла ВТОРАЯ копия Джоба (говорить можно, в отряд
/// нельзя). Мутация: убрать проверку `teammates` из `quantity_for` — Джобов двое.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_teammates_own_spawn_row_places_nobody_when_he_comes_back_with_the_squad() {
    let mut from = real_h_house();
    // Отряд из двух: свой боец и «завербованный» Джоб — ровно то, с чем владелец вернулся на
    // `china_town`. Джоб на этой карте есть в таблице расстановки, и без правила его строка
    // поставила бы вторую копию.
    let mut squad = from.carried_squad();
    squad.members.push(crate::logic::squad::SquadMember {
        person: "job".to_owned(),
        label: String::new(),
        items: Vec::new(),
        gait: movepoints::Gait::Walk,
        stance: movepoints::Stance::SimpleStand,
        body: None,
    });
    let incoming = Incoming {
        combat_flag: None,
        squad,
        landing_point: Some(3),
        camera_pose: None,
        rng: None,
        maps: None,
        purse: None,
        handbook: None,
    };
    // Тела не возятся: боец приезжает СВОИМ телом из живого реестра, поэтому `from` сдаёт реестр держателю до постройки сцены назначения (как настоящий переход в `arrive_through_exit`).
    from.stow_entities_for_arrival();
    let next = GameScene::open(
        from.level.assets.clone(),
        LoadRequest::new(LevelSource::Name("china_town"))
            .incoming(incoming)
            .config(&SystemConfig::default())
            .progress(&mut ignore_load_progress),
    )
    .expect("china_town must load");

    let jobs: Vec<usize> = next
        .bodies()
        .filter(|(_, placement)| placement.sys_name == "job")
        .map(|(index, _)| index)
        .collect();
    assert_eq!(
        jobs.len(),
        1,
        "Джоб на карте обязан быть ОДИН -- приехавший с отрядом; вторую копию ставила его \
             собственная строка расстановки"
    );
    assert_eq!(
        next.body(jobs[0]).team,
        squad::PLAYER_TEAM,
        "и это именно член отряда, а не житель карты"
    );
}

// Реестр живёт весь запуск: заход сносит чужих, отряд переезжает теми же телами с теми же номерами. Пять тестов ниже держат по одной особенности; мутации, на которых они краснеют, названы в их доках.

/// Снос №2: на карте назначения нет НИЧЕГО с прежней карты, кроме отряда. Эталон — свежая загрузка той же карты: население таблицы детерминировано (строки × `game.type`, не жребий), поэтому занятые слоты у прибытия = население назначения + отряд.
/// Мутация: убрать из [`level_enter_sweep`] снос `erase_matching(0x700, 0xFFFFFFFB, 0x3B0000)` — люди и техника `h_house` переедут, счётчик вырастет ровно на них.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_arrival_leaves_no_bodies_of_the_map_the_party_left() {
    let mut from = real_h_house();
    let squad_len = from.squad().len();
    assert!(squad_len > 0, "h_house supplies a squad for this test");
    let Some(arrived) = from.arrive_at_named_level("china_town", None) else {
        panic!("china_town must load as a named-level destination");
    };
    let virgin = real_level("china_town");
    assert_eq!(
        arrived.entities().occupied(),
        virgin.entities().occupied() + squad_len,
        "реестр прибытия = население новой карты + отряд: чужие прошлой карты обязаны \
             быть снесены, а не переехать"
    );
}

/// Снос №3: `(0xFFFFFEFF, 0xFF, 0x3B0000)` убирает всех не-людей ЛЮБОЙ стороны, включая технику игрока (взломанную машину оригинал на новую карту не везёт). {ДАН} `armored_vechicle` — `type = tech` (не робот), робот-проход его не берёт: краснота обязана маске `0xFFFFFEFF`.
/// Мутация: маска `(0x700, 0xFFFFFFFB, 0x3B0000)` — «взломанная» машина (сторона переписана в `4`) переедет; спутник-проверка «отряд жив» не даёт списать краснуту на полную стёрку.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_arrival_kills_non_people_of_any_side_even_the_player_side() {
    let Some((mut scene, bus)) = r6_h_house_with_a_bus() else {
        return;
    };
    let squad_len = scene.squad().len();
    assert_eq!(
        scene.entities().entry(bus).map(|entry| entry.word().kind()),
        Some(KIND_VEHICLE),
        "помощник обязан дать технику"
    );
    // Взлом: слово записи переписывается на месте, номер и вид остаются (`Registry::set_team`).
    scene.world.entities.set_team(bus, TEAM_PLAYER_SQUAD);
    let Some(arrived) = scene.arrive_at_named_level("china_town", None) else {
        panic!("china_town must load as a named-level destination");
    };
    // Население САМОЙ china_town несёт свою технику — узкая проверка именно стороны `4`.
    let player_vehicles: Vec<usize> = arrived
        .entities()
        .walk(KIND_VEHICLE, u32::from(TEAM_PLAYER_SQUAD), ANY_PLACE)
        .map(|(number, _)| number)
        .collect();
    assert!(
        player_vehicles.is_empty(),
        "техника стороны 4 обязана умереть со сноса №3 -- уехали номера: {player_vehicles:?}"
    );
    assert_eq!(
        arrived
            .entities()
            .walk(KIND_PEOPLE, u32::from(TEAM_PLAYER_SQUAD), ANY_PLACE)
            .count(),
        squad_len,
        "спутник: сам отряд при этом обязан переехать целиком"
    );
}

/// «Лор снова жив»: та же петля, что у торговцев выше, но на `freezone` со строкой `lor` (`quantity = 1`, `Scripts/Spawn/freezone.txt`): убит игроком в фазе 0, ушёл, вернулся — Лора в ростере НЕТ. Отдельная проверка, потому что строка отличается одним: `quantity = 1` (при `killed = 1` формула даёт ровно `0`, без «гарантированного хвоста» `floor`).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_killed_lor_does_not_resurrect_on_freezone() {
    kdr44_reset();
    let mut freezone = real_level("freezone");
    let lor = freezone
        .bodies()
        .find_map(|(number, placement)| (placement.sys_name == "lor").then_some(number))
        .expect("Лор обязан стоять на первом заходе (строка phase 0.1.2.3)");
    assert_eq!(
        freezone
            .bodies()
            .filter(|(_, placement)| placement.sys_name == "lor")
            .count(),
        1,
        "СТЕНД НЕ СОБРАЛСЯ: строка lor ставит одно тело"
    );
    freezone.debug_kill_body(lor, None);
    assert_eq!(kdr44_count(&freezone, "lor"), 0, "убранное тело ушло");
    let mut china = freezone
        .arrive_at_named_level("china_town", None)
        .expect("china_town must load as a named-level destination");
    let freezone_again = china
        .arrive_at_named_level("freezone", None)
        .expect("freezone must load as a named-level destination");
    assert_eq!(
        kdr44_count(&freezone_again, "lor"),
        0,
        "killed = 1 вычтен формулой: alive = 1 - 1 = 0, хвоста floor(1*0.5) = 0 нет"
    );
}

/// Убитый именной НЕ воскресает после смены фазы. Поле поколения синглтона (`0x710E8C`) у оригинала пишет только событие 4 спавнера (`sub_579DA0`), и оно СПИТ: в вещдоке levels.dat `lor` со счётчиком 1 и поколением 0 жив ПОСЛЕ `phase(1)` (смерть Мотти) — сравнение `[0x57910F]` всегда совпадает, счётчики вечны. Прежняя проверка (`a_phase_change_resurrects_the_dead_lor`) читала спящий код как живой, опровергнуто артефактом.
/// Стенд: freezone фазы 0, строка `lor` (`quantity = 1`, `phase 0.1.2.3` — ставит и на фазе 1) → убить → фаза 1 (акт `phase(N)`, как `-phase`-оверрайд после `enter_level`) → обычные ПЕРЕХОДЫ (arrive, не новая игра — та чистит счётчики отдельно) → `lor` в ростере НЕТ: `killed = 1` вычтен формулой без поколений.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_killed_named_enemy_stays_dead_across_a_phase_change() {
    kdr44_reset();
    let mut freezone = real_level("freezone");
    let lor = freezone
        .bodies()
        .find_map(|(number, placement)| (placement.sys_name == "lor").then_some(number))
        .expect("Лор обязан стоять на первом заходе");
    freezone.debug_kill_body(lor, None);
    assert_eq!(kdr44_count(&freezone, "lor"), 0, "убранное тело ушло");
    // Фаза 0 → 1 тем же входом, что акт `phase(N)` (`sub_54BFD0`): прямая запись в синглтон, БЕЗ новой игры.
    crate::logic::campaign::with(|campaign| campaign.set_phase(1));
    let mut china = freezone
        .arrive_at_named_level("china_town", None)
        .expect("china_town must load as a named-level destination");
    let freezone_phase1 = china
        .arrive_at_named_level("freezone", None)
        .expect("freezone must load as a named-level destination");
    assert_eq!(
        kdr44_count(&freezone_phase1, "lor"),
        0,
        "поколение — константа спящего события 4 [ВЕЩ]: счётчик Лора пережил phase(1), \
             строка вычтена дочиста (killed = 1, quantity = 1)"
    );
}

/// Шаг 4 перед сносами: боец в машине слезает ДО её смерти. Порядок несущий: слот 5 (`sub_5814D0`) отцепляет только при живой стратегии экипажа (`{ДИЗ 0x51592B}`), а она умирает вместе с машиной; после сносов отцеплять было бы нечем.
/// Мутации: (а) убрать высадку из [`level_enter_sweep`]; (б) перенести ПОСЛЕ сносов. Боец застревает пассажиром СНЕСЁННОЙ машины: бит места остаётся `0x20000`, «носитель» указывает на пустой слот — краснеют обе половины.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_squad_member_aboard_a_vehicle_alights_before_the_sweeps() {
    let Some((mut scene, bus)) = r6_h_house_with_a_bus() else {
        return;
    };
    let member = squad_body(&scene);
    scene.world.entities.set_team(bus, TEAM_PLAYER_SQUAD);
    assert!(
        scene.debug_board_carrier(bus, member),
        "посадка обязана пройти: сторона машины взломана в отряд"
    );
    assert_eq!(
        scene.entities().payload(member).map(Body::carrier),
        Some(Some(bus)),
        "посадка состоялась: боец сидит в машине"
    );
    let Some(arrived) = scene.arrive_at_named_level("china_town", None) else {
        panic!("china_town must load as a named-level destination");
    };
    let word = arrived
        .entities()
        .entry(member)
        .map(|entry| entry.word())
        .expect("боец обязан переехать своим же слотом");
    assert_eq!(
        word.place(),
        PLACE_ON_MAP,
        "высадка обязана вернуть бит «сама на карте»: пассажиром через карту не ездят"
    );
    assert_eq!(
        arrived.entities().payload(member).map(Body::carrier),
        Some(None),
        "слот 5 обязан отцепить бойца: носитель на новую карту не едет"
    );
    // Сама машина не переезжает: техники стороны `4` на прибытии нет (своя техника china_town стороне `4` не принадлежит).
    assert!(
        arrived
            .entities()
            .walk(KIND_VEHICLE, u32::from(TEAM_PLAYER_SQUAD), ANY_PLACE)
            .next()
            .is_none(),
        "и сама машина при этом не переезжает: техники стороны 4 на прибытии нет"
    );
}

/// Те же номера: тело бойца остаётся в СВОЁМ слоте — `{ДИЗ 0x5107C0}` записи не пересоздаёт, номер лежит в сущности с регистрации. Мутация: в [`seat_bodies`] игнорировать `preassigned` и всегда `add` — отряд займёт первые дырки чужого диапазона, номера уедут.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_squad_keeps_its_entity_numbers_across_the_crossing() {
    let mut from = real_h_house();
    let slots_before: Vec<Option<usize>> = from
        .squad()
        .members
        .iter()
        .map(|member| member.body)
        .collect();
    assert!(
        slots_before.iter().all(Option::is_some),
        "у отряда на прощание должны быть номера тел: {slots_before:?}"
    );
    let Some(arrived) = from.arrive_at_named_level("china_town", None) else {
        panic!("china_town must load as a named-level destination");
    };
    let slots_after: Vec<Option<usize>> = arrived
        .squad()
        .members
        .iter()
        .map(|member| member.body)
        .collect();
    assert_eq!(
        slots_after, slots_before,
        "номера сущностей переживают карту -- тела те же, записи те же"
    );
    for number in slots_after.iter().flatten() {
        assert_eq!(
            arrived
                .entities()
                .entry(*number)
                .map(|entry| entry.word().team()),
            Some(TEAM_PLAYER_SQUAD),
            "в переехавшем слоте лежит именно тело отряда, а не новый жилец"
        );
    }
}

/// Сколько тел с этим `sys_name` стоит на карте.
fn kdr112_count(scene: &GameScene, sys_name: &str) -> usize {
    scene
        .bodies()
        .filter(|(_, placement)| placement.sys_name == sys_name)
        .count()
}

/// Убийство Лора делает Синдикат врагом НАВСЕГДА, и повторный вход на свободную зону фазы 2 — В БОЮ: строка `soldier` (`0.1.2.3`) спавнится и на фазе 2, подкоманда `syndicate` враждебна. Лор остаётся МЁРТВЫМ: счётчики убитых вечны — подписка поколения спит ({ВЕЩ} `kills.rs`; чтение `{ДИЗ 0x57910F}` как сверки поколений опровергнуто живым прогоном, событие 4 не приходит). Враждебность bar_guard'ов и синдиката партию переживает: у оригинала менеджер `sub_576080()` держит состояние, здесь — журнал [`crate::logic::campaign::Campaign::alignment_overrides`] + replay на входе.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_phase_two_reentry_brings_lor_back_with_syndicate_now_hostile() {
    let Some(mut scene) = kdr112_reach_freezone() else {
        return;
    };
    let lor = kdr112_body(&scene, "lor");
    let killer = kdr112_body(&scene, "player");
    scene.debug_kill_body(lor, Some(killer));
    kdr112_run_frames(&mut scene, 12);
    // `dead_stream`: `phase(2)` + `alignment(bar_guard,player,enemy)` — второй сработавший в прогоне шаг.
    crate::logic::campaign::with(|campaign| campaign.set_phase(2));

    let Some(mut house) = scene.arrive_at_named_level("h_house", None) else {
        panic!("h_house must load back");
    };
    let Some(freezone) = house.arrive_at_named_level("freezone", None) else {
        panic!("freezone must load again");
    };

    assert_eq!(
        freezone.debug_relation("player", "bar_guard"),
        alignment::Relation::Enemy,
        "отношение пережило уровень и смену фазы: replay положил его поверх свежего \
             alignment.txt"
    );
    assert_eq!(
        freezone.debug_relation("player", "syndicate"),
        alignment::Relation::Enemy,
        "и синдикат тоже враг: вражда убийства пережила уровень и смену фазы"
    );
    assert!(
        freezone.combat_mode(),
        "повторный вход в свободную зону на фазе 2 — В БОЮ: солдаты syndicate (строка \
             `0.1.2.3`) спавятся и враждебны"
    );
    // Счётчики убитых ВЕЧНЫ: подписка поколения спит ({ВЕЩ} `kills.rs`: у всех записей живого прогона `generation = 0`, `lor` оставался мёртвым и ПОСЛЕ `phase(1)`). Ожидание «лор воскрес» кодировало опровергнутую гипотезу `{ДИЗ 0x57910F}`.
    assert_eq!(
        kdr112_count(&freezone, "lor"),
        0,
        "лор на фазе 2 НЕ воскрес: счётчики убитых вечны, подписка поколения спит ([ВЕЩ] \
             24.09 в kills.rs)"
    );
}

/// Перезаход: оверрайды реплеятся ТИХО ([`GameScene::replay_alignment_overrides`] ≙ глобальному менеджеру оригинала, держащему состояние) — отношение на месте, лента отношений пуста.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn replaying_alignment_overrides_on_reentry_keeps_the_relation_feed_empty() {
    let Some(mut scene) = kdr112_reach_freezone() else {
        return;
    };
    let lor = kdr112_body(&scene, "lor");
    let killer = kdr112_body(&scene, "player");
    scene.debug_kill_body(lor, Some(killer));
    kdr112_run_frames(&mut scene, 12);
    assert_eq!(
        scene.debug_relation("player", "bar_guard"),
        alignment::Relation::Enemy
    );

    let Some(mut house) = scene.arrive_at_named_level("h_house", None) else {
        panic!("h_house must load back");
    };
    let Some(freezone) = house.arrive_at_named_level("freezone", None) else {
        panic!("freezone must load again");
    };
    assert_eq!(
        freezone.debug_relation("player", "bar_guard"),
        alignment::Relation::Enemy,
        "оверрайд реплеен поверх свежего alignment.txt"
    );
    assert!(
        kdr112_relation_lines(freezone.debug_messages()).is_empty(),
        "тихий resync не пишет строки: {:?}",
        kdr112_relation_lines(freezone.debug_messages())
    );
}

/// Отряд `real_h_house` (ровно одно тело `player`, `logic::squad` и `tests/logic_squad.rs`) приезжает на точку перехода 3 `china_town`: у её `Scripts/Spawn/china_town.txt` НОЛЬ строк `team == "player"`, так что совпадение позиции — только перевезённый отряд, не совпадение с ростером. Зовётся приватный [`GameScene::open`] напрямую: `SceneCmd` из `go_through_exit` снаружи непрозрачен (см. `exit_1_switches_the_scene_away_from_h_house`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_carried_squad_actually_renders_on_the_destinations_crossing_point() {
    let from = real_h_house();
    assert_eq!(
        from.squad().len(),
        1,
        "h_house names exactly one player-team body"
    );

    let incoming = Incoming {
        combat_flag: None,
        squad: {
            // Тела НЕ везутся: номера `body` обнулены, места бойцам собирает таблица карты (реестр при этом живой, поэтому сброс явный).
            let mut squad = from.squad().clone();
            for member in &mut squad.members {
                member.body = None;
            }
            squad
        },
        landing_point: Some(3),
        camera_pose: None,
        rng: None,
        maps: None,
        purse: None,
        handbook: None,
    };
    let next = GameScene::open(
        from.level.assets.clone(),
        LoadRequest::new(LevelSource::Name("china_town"))
            .incoming(incoming)
            .config(&SystemConfig::default())
            .progress(&mut ignore_load_progress),
    )
    .expect("china_town must load");
    assert_eq!(
        next.squad().len(),
        1,
        "the squad carries through unchanged, not re-formed from china_town's own table"
    );

    // Центры гексов точки перехода 3, пересчитанные независимо (как в тесте h_house/china_town в `tests/logic_transitions.rs`).
    let grid = next
        .world
        .grid
        .as_ref()
        .expect("china_town.grid must have loaded");
    let landing_hexes = CrossingPoints::from_grid(grid).hexes(3).to_vec();
    assert!(
        !landing_hexes.is_empty(),
        "china_town must have crossing point 3"
    );
    let landing_positions: Vec<[f32; 3]> = landing_hexes
        .iter()
        .map(|&index| grid.hexes[index].center)
        .collect();

    let squad_rendered = next
        .prepared()
        .characters
        .iter()
        .any(|character| landing_positions.contains(&character.position));
    assert!(
        squad_rendered,
        "no rendered body sits on china_town's crossing-3 patch -- the squad did not land"
    );
}

/// Вторая половина «без дублей»: назначение со СВОЕЙ строкой `team == "player"` должно её ПОДАВИТЬ при приезде отряда, чтобы перевезённый боец занял её место, а не добавился. {ДАН} строка `team == "player"` на всём корпусе — только у четырёх карт; на `cybercenter`/`prison` все (`player`/`tony`/`job`, `jerom`/`tony`/`job`) с ПУСТОЙ ячейкой фазы, то есть принадлежат `spawnz` и загрузкой уровня не сажаются (`load_population`). Остаются `h_house` и её копия `h_sandbox`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn arriving_at_a_level_with_its_own_player_row_does_not_double_the_squad() {
    let from = real_h_house();
    let base = game_dir();
    let assets = Rc::new(Assets::new(base));
    let fresh = GameScene::load(assets.clone(), "h_house").expect("h_house must load stand-alone");
    assert!(
        !fresh.squad().is_empty(),
        "h_house's own `player` row must form a squad on a fresh load, or this test has \
             nothing to suppress"
    );

    // Любая точка перехода, объявленная в сетке h_house первой: спрашиваем у сетки, а не зашиваем (площадке посадки нужна лишь настоящая).
    let grid = fresh
        .world
        .grid
        .as_ref()
        .expect("h_house.grid must have loaded");
    let crossings = CrossingPoints::from_grid(grid);
    let landing_point = (1..=8)
        .find(|&point| !crossings.hexes(point).is_empty())
        .expect("h_house must declare at least one crossing point");

    let incoming = Incoming {
        combat_flag: None,
        squad: {
            // Тела НЕ везутся: номера обнулены, места собирает таблица карты.
            let mut squad = from.squad().clone();
            for member in &mut squad.members {
                member.body = None;
            }
            squad
        },
        landing_point: Some(landing_point),
        camera_pose: None,
        rng: None,
        maps: None,
        purse: None,
        handbook: None,
    };
    let arrived = GameScene::open(
        assets,
        LoadRequest::new(LevelSource::Name("h_house"))
            .incoming(incoming)
            .config(&SystemConfig::default())
            .progress(&mut ignore_load_progress),
    )
    .expect("h_house must load as an arrival destination");

    assert_eq!(
        arrived.prepared().characters.len(),
        fresh.prepared().characters.len(),
        "arriving must not add the carried squad ON TOP OF h_house's own team==player row \
             (player) -- the two carried/local single bodies must trade places, not add up"
    );

    // Та же развилка глазами ОБЩЕГО СПИСКА СУЩНОСТЕЙ — здесь, потому что приезд отряда единственный путь, на котором младший байт слова становится `0x04` (тело таблицы карты выбрасывается фильтром «свой»), и потому что `open` — ровно то, что зовёт настоящий переход ([`Self::arrive_through_exit`]).
    let entries: Vec<(usize, u32)> = arrived
        .entities()
        .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
        .map(|(slot, entry)| (slot, entry.word().raw()))
        .collect();
    assert_eq!(
        entries.len(),
        arrived.bodies().count(),
        "в реестре не столько записей, сколько тел"
    );
    // Приехавший боец идёт ПЕРВЫМ и держит слот 1: отряд лежит в реестре ещё до прохода расстановки, заход его не пересоздаёт.
    let (first_slot, first_word) = entries[0];
    assert_eq!(first_slot, 1);
    assert_eq!(
        (first_word & 0xFF) as u8,
        registry::TEAM_PLAYER_SQUAD,
        "приехавший боец обязан получить младший байт 0x04"
    );
    assert_eq!(first_word & 0x700, registry::KIND_PEOPLE);
    // У остальных сторона СВОЯ — по колонке `team` таблицы расстановки; `0x04` из таблицы не приходит ни к кому (собственную строку `player` карты выбросил фильтр «свой»).
    assert!(
        entries[1..]
            .iter()
            .all(|&(_, word)| (word & 0xFF) as u8 != registry::TEAM_PLAYER_SQUAD),
        "тело из таблицы расстановки получило младший байт отряда"
    );
    // Собственная строка `player` карты выброшена фильтром «свой» — записи в реестре у неё нет, номера ОСТАЛЬНЫХ тел идут подряд с единицы без дыр (номер слота И ЕСТЬ номер тела).
    let slots: Vec<usize> = entries.iter().map(|&(slot, _)| slot).collect();
    assert_eq!(
        slots,
        (1..=arrived.bodies().count()).collect::<Vec<_>>(),
        "номера тел обязаны идти подряд с единицы, без дыр и сдвигов"
    );
}

// Конец игры: гейт хода (`sub_510260`) и модальное окно поражения (режим 2).

/// ≙ `PoL::LooseGameAct` (`0x6332F0`): флаг «игра кончена» (`*(sub_5C3960()+18) = 1`), HUD спрятан, открыто модальное окно опций В РЕЖИМЕ 2 (`Screens::show(7)` + `setMode(2)`: видны только `ok`/`cancel`, панель `SaveLoad`). Тик под флагом не двигает ни часы, ни кольцо: ветка флага `sub_46B900` (`0x46bb21: test al,al; jne 0x46bb2c`) кадр уровня не зовёт.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_loose_game_raises_the_flag_opens_mode_2_and_freezes_the_level() {
    let mut scene = real_h_house();
    use crate::shell::options_screen::OptionsMode;
    let mut ctx = crate::testkit::ctx();
    let frame = Duration::from_millis(16);
    scene.set_clock_seconds(0.0);

    crate::logic::pol::world::ScriptWorld::end_game(&mut scene, false);
    assert_eq!(
        scene.debug_game_ended(),
        Some(false),
        "флаг «игра кончена» поднят поражением"
    );
    assert!(
        scene.shell.options.is_some(),
        "поражение открывает модальное окно опций"
    );
    assert_eq!(
        scene.debug_options_mode(),
        Some(OptionsMode::LoadOnly),
        "и это режим 2 -- «загрузись или уходи»"
    );

    // Ввод в уровень мёртв: Enter (сдача хода) до мира не доходит — под модальным экраном менеджер ввода уровня не тикается.
    scene.turn.autoturn = true;
    let frozen_turns = scene.turn.counter;
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    for _ in 0..4 {
        assert!(matches!(scene.tick(frame, &mut ctx), SceneCmd::Redraw));
    }
    assert_eq!(scene.world.clock_seconds, 0.0, "часы под флагом стоят");
    assert_eq!(
        scene.turn.counter, frozen_turns,
        "кольцо ходов под флагом стоит"
    );
}

/// `cancel` режима 2 = уход в главное меню. `{ДИЗ}` `cancel` → `controller->slot1()` = `OptionsDlg::onDone` (`sub_5500F0`); окно поражения поднято с параметром 1 (`sub_6332F0` → `sub_550AC0(mgr, 1)`), и при ненулевом параметре `onDone` зовёт `sub_481A70`: родитель `GameScreen` сносит его (`->vt[12](GameScreen)`), как на «да» вопроса `exit`. Прежнее «окно закрылось, уровень замер без управления» — выдумка порта: игрок оставался перед мёртвой картой (живая проверка владельца 2026-10-09).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_mode_2_cancel_tears_the_level_down_to_the_main_menu() {
    let mut scene = real_h_house();
    let mut ctx = crate::testkit::ctx();
    crate::logic::pol::world::ScriptWorld::end_game(&mut scene, false);

    let (bx, by) = options_button_centre(&mut scene, "cancel");

    let command = click_interface(&mut scene, &mut ctx, bx, by);
    assert!(
        matches!(command, SceneCmd::Switch(_)),
        "`cancel` режима 2 обязан снести уровень уходом в главное меню, а не оставить замершую карту"
    );
}

/// `ok` режима 2 («загрузись или уходи») = «грузить выбранный слот» ([`OptionsOutcome::LoadSlot`]): с выбором уровень СНОСИТСЯ и строится заново из сейва — смена сцены идёт ПРЯМО из отпускания кнопки (как «да» в вопросе выхода). Без выбора — отказ на панели, уровень жив.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_mode_2_ok_loads_the_selected_slot_and_tears_the_level_down() {
    let mut scene = real_h_house();
    let mut ctx = crate::testkit::ctx();
    // Сейв лежит ДО поражения: окно обязано само прочитать строки слотов при открытии (режим 2 стартует на панели, кнопки `load` в нём нет). Сейв — в обычной строке 2: строки 0/1 быстрые. Кампания без триггеров, чтобы сборка не тащила вступительную сцену.
    install_triggerless_campaign();
    let mut data = crate::logic::saves::SaveData::empty_body();
    data.header.level = String::from("h_house");
    let dir = std::env::temp_dir().join(format!("kdr-mode2-ok-{}", std::process::id()));
    // Каталога `saves` намеренно нет заранее: запись обязана создать его сама.
    let saves = dir.join("saves");
    scene.debug_set_saves_dir(saves.clone());
    crate::logic::saves::save_to_file(
        crate::logic::saves::slot_path(&saves, crate::logic::saves::SaveSlot::Two),
        &data,
    )
    .expect("write save2");
    crate::logic::pol::world::ScriptWorld::end_game(&mut scene, false);
    scene.set_clock_seconds(0.0);

    // При открытии выбрана верхняя строка ({ДИЗ} `sub_47D1A0`: `+156 = 0`) — пустая быстрая строка с дефисами: `ok` молча отказывает (`sub_47E850`), сцена не сменилась, сообщения нет.
    let (bx, by) = options_button_centre(&mut scene, "ok");
    let command = click_interface(&mut scene, &mut ctx, bx, by);
    assert!(
        !matches!(command, SceneCmd::Switch(_)),
        "`ok` на пустой быстрой строке обязан отказать, а не сносить уровень"
    );
    assert_eq!(
        scene
            .shell
            .options
            .as_ref()
            .and_then(crate::shell::options_screen::OptionsScreenView::saveload_error),
        None,
        "отказ оригинала молчит"
    );

    // С выбранным слотом: клик по строке 2 выбирает её, только если окно само прочитало каталог (строки не подкладываются руками); сцена сносится лоадом.
    let [l, t, r, b] = scene
        .debug_save_slot_rect(2, 800, 600)
        .expect("строка save2");
    click_interface(&mut scene, &mut ctx, (l + r) / 2, (t + b) / 2);
    let (bx, by) = options_button_centre(&mut scene, "ok");
    let command = click_interface(&mut scene, &mut ctx, bx, by);
    assert!(
        matches!(command, SceneCmd::Switch(_)),
        "`ok` режима 2 с выбранным слотом обязан снести уровень лоадом"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `Esc` ПОД окном режима 2 — тот же снос уровня уходом в главное меню
/// (разведка: «`Esc` → снос `GameScreen` → главное меню»), а не «закрыть и вернуться» —
/// возвращаться некуда, игра кончена. В режиме 1 `Esc` по-прежнему просто закрывает окно.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_mode_2_escape_tears_the_level_down_while_mode_1_escape_still_closes() {
    let mut scene = real_h_house();
    let mut ctx = crate::testkit::ctx();

    // Режим 1: `Esc` закрывает меню, уровень живёт (прежнее поведение, не тронуто).
    scene.open_ingame_menu();
    let command = scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(
        scene.shell.options.is_none(),
        "режим 1: `Esc` просто закрывает окно"
    );

    // Режим 2: `Esc` сносит уровень.
    crate::logic::pol::world::ScriptWorld::end_game(&mut scene, false);
    let command = scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(
        matches!(command, SceneCmd::Switch(_)),
        "режим 2: `Esc` обязан увести в главное меню"
    );
}

/// ≙ `PoL::WinGameAct`, такт 2 (`0x630BCB` флаг + `sub_47B240(…, off_6F28AC)`):
/// победа поднимает тот же флаг и уводит на `CreditsMenu` -- тоже отложенной сменой сцены,
/// потому что зовётся изнутри тика очереди актов.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_win_game_raises_the_flag_and_defers_a_switch_to_the_credits_menu() {
    let mut scene = real_h_house();
    let mut ctx = crate::testkit::ctx();
    crate::logic::pol::world::ScriptWorld::end_game(&mut scene, true);
    assert_eq!(
        scene.debug_game_ended(),
        Some(true),
        "флаг «игра кончена» поднят победой"
    );
    assert!(
        scene.shell.options.is_none(),
        "победа не открывает окно поражения -- она уходит на экран титров"
    );
    assert_eq!(
        scene.debug_pending_menu(),
        Some("CreditsMenu"),
        "`off_6F28AC` = `CreditsMenu` (recon-menu-graph)"
    );
    let command = scene.tick(Duration::from_millis(16), &mut ctx);
    assert!(
        matches!(command, SceneCmd::Switch(_)),
        "победа обязана сменить сцену в хвосте тика"
    );
}

/// ⛔ Залипший модификатор: модальный вопрос «выйти на уровень?» съедает ВСЕ клавиши, `Esc`
/// включительно ([`GameScene::pump_exit_question`], `_ => Some(SceneCmd::Continue)`); пока защёлка
/// `Shift` стояла НИЖЕ него, отпускание при открытом вопросе не доходило до [`PressedKeys::set`] —
/// флаг оставался `true` (ломало вращение камеры стрелками и `Shift`+колесо). Обе стороны границы:
/// до отпускания `true` (иначе тест доказывал бы пустоту), после — `false`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shift_release_under_the_exit_question_does_not_stick() {
    let mut scene = real_h_house();
    quiet_after_load();
    if walk_the_party_onto_a_crossing(&mut scene).is_none() {
        panic!("h_house offered no reachable crossing hex");
    }
    let mut ctx = crate::testkit::ctx();
    scene.input.frame_size = (800, 600);

    scene.on_event(key_event(KeyCode::ShiftLeft, true), &mut ctx);
    assert!(scene.input.pressed.shift, "`Shift` down latches");
    assert!(
        scene.input.held_keys.shift,
        "...in both arrays the port keeps"
    );

    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    assert!(
        scene.questions.exit.is_some(),
        "the party is on a crossing point, so `Enter` asks"
    );

    // Отпускание ПОД открытым вопросом — именно то событие, которое пропадало.
    let swallowed = scene.on_event(key_event(KeyCode::ShiftLeft, false), &mut ctx);
    assert!(
        matches!(swallowed, SceneCmd::Continue),
        "the question still swallows the key -- the latch is what moved, not the modality"
    );
    assert!(
        !scene.input.pressed.shift,
        "a release the modal swallowed must still clear the modifier"
    );
    assert!(!scene.input.held_keys.shift);

    // Вопрос закрыт «нет»: уровень тот же, модификатор не залип.
    click_interface(&mut scene, &mut ctx, NO_BUTTON.0, NO_BUTTON.1);
    assert!(scene.questions.exit.is_none());
    assert_eq!(scene.level.name, "h_house");
    assert!(!scene.input.pressed.shift);
}

/// Многочленный отряд (парный тест к [`key_n_selects_the_first_squad_member_and_a_single_member_squad_wraps_to_itself`]). Отряд ПРИЕЗЖАЕТ, а не формируется таблицей назначения: {ДАН} у двух карт с тремя строками `team == "player"` (`prison`, `cybercenter`, `crate::logic::squad`) все эти строки с ПУСТОЙ ячейкой фазы, уровень не сажает ни одну — это цели `spawnz(player)`/`spawnz(tony)` актов `cybr_tony_act`/`prison_*_act` (`load_population`). Многочленный отряд приходит так, как игра его доставляет, — через [`Incoming`] ([`GameScene::go_through_exit`]); имена — три `cybercenter`, чьи тела на этой карте настоящие.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn multi_member_squads_key_n_cycle_wraps_after_the_last_one() {
    let base = game_dir();
    if !base.is_dir() {
        panic!("KDR game dir unavailable ({})", base.display());
    }
    let member = |person: &str| crate::logic::squad::SquadMember {
        person: person.to_owned(),
        label: "p_p".to_owned(),
        items: Vec::new(),
        gait: movepoints::Gait::Walk,
        stance: movepoints::Stance::SimpleStand,
        body: None,
    };
    let incoming = Incoming {
        combat_flag: None,
        squad: Squad {
            members: vec![member("player"), member("tony"), member("job")],
        },
        landing_point: Some(1),
        camera_pose: None,
        rng: None,
        maps: None,
        purse: None,
        handbook: None,
    };
    let mut scene = GameScene::open(
        Rc::new(Assets::new(base)),
        LoadRequest::new(LevelSource::Name("cybercenter"))
            .incoming(incoming)
            .config(&SystemConfig::default())
            .progress(&mut ignore_load_progress),
    )
    .expect("cybercenter must load as an arrival destination");
    quiet_after_load();
    let member_count = scene
        .bodies()
        .filter(|(_, placement)| placement.team == squad::PLAYER_TEAM)
        .count();
    assert!(
        member_count >= 2,
        "the carried squad must reach cybercenter as selectable bodies ({member_count} found)"
    );
    let mut ctx = crate::testkit::ctx();
    let mut seen = Vec::new();
    for _ in 0..member_count {
        scene.on_event(key_event(KeyCode::KeyN, true), &mut ctx);
        seen.push(scene.selected().expect("`N` must always land on a body"));
    }
    assert_eq!(
        seen.len(),
        seen.iter().collect::<BTreeSet<_>>().len(),
        "one full cycle must visit {member_count} DISTINCT members, not repeat one: {seen:?}"
    );
    scene.on_event(key_event(KeyCode::KeyN, true), &mut ctx);
    assert_eq!(
        scene.selected(),
        Some(seen[0]),
        "one more Tab past the last member must wrap back to the first"
    );
}

/// Камера ОДНА на весь запуск и переезжает вместе с отрядом: у оригинала камеры «на карту» нет — `GraphPipe+60` собирается один раз в конструкторе `Shell` и там же получает стартовую позу (`sub_4B0FD0`, два вызывающих, оба конструкторы), поэтому на второй карте «глазом», от которого поиск `sub_4939E0` отсчитывает сторону, служит поза с первой.
/// Тест ведёт НАСТОЯЩИЙ переход (`arrive_through_exit`, как «да» на вопросе о выходе) и требует двух вещей: прибывшая камера стоит НЕ в стартовой позе движка (иначе карта завелась бы «с нуля»); сторона отсчитана целыми шагами по `22.5°` от азимута «из бойца на точку, где камера осталась на прошлой карте» — то есть поиск взял приехавший глаз. Второе не украшение: без него тест позеленел бы от «камера куда-то делась» — рамка по точке входа тоже не совпадала со стартовой позой.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_camera_rides_to_the_next_map_instead_of_starting_it_over() {
    let mut scene = real_h_house();
    // Камеру уводим ЗАМЕТНО в сторону: приехавшую позу нельзя спутать ни со стартовой позой движка, ни с позой захода на `h_house`.
    scene.rig.camera.place_at(CameraPose {
        position: glam::Vec3::new(-40.0, 60.0, 25.0),
        yaw_radians: 1.0,
        pitch_radians: -0.5,
    });
    let left_at = scene.rig.camera.pose();

    let arrived = scene
        .arrive_through_exit(1, None)
        .expect("h_house's exit 1 leads to china_town, which ships a map");
    assert_eq!(arrived.level.name, "china_town");

    let eye = arrived.camera().position();
    assert!(
        eye.distance(Camera::ENGINE_START_POSE.position) > 1.0,
        "прибывшая камера села в стартовую позу движка -- поза с прошлой карты не доехала"
    );

    let index = arrived
        .selected()
        .expect("china_town enters with a squad member selected");
    let hero = glam::Vec3::from_array(
        arrived
            .debug_body_world_position(index)
            .expect("у выделенного тела есть место"),
    );
    let to_camera = eye - hero;
    let to_left_at = left_at.position - hero;
    let step = camera_focus::AZIMUTH_STEP_RADIANS;
    let delta = to_camera.y.atan2(to_camera.x) - to_left_at.y.atan2(to_left_at.x);
    let steps = (delta / step).round();
    let residue = (delta - steps * step).abs();
    assert!(
        residue < 1.0e-3,
        "камера встала на азимуте, не отсчитанном от приехавшего глаза: остаток {residue} рад \
             (шаг {step}, кандидат #{steps})"
    );
}

/// Баг «отряд не лечится при смене карты» (`bugs-handwritten.md` п. 73): уход с боевой карты на МИРНУЮ лечит весь отряд. Флаг боя (`+16` синглтона `sub_5C3240`) переживает переход, громкий пересчёт после расстановки даёт `1 → 0`, и `sub_5C3AE0` лечит. Краснеет на реализации, которая на входе тихо пересчитывает флаг заново: `0 → 0`, лечения нет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn leaving_a_combat_map_for_a_peaceful_one_heals_the_arriving_squad() {
    let mut scene = real_h_house();
    assert!(
        scene.combat_mode(),
        "h_house грузится в бою (замер оригинала)"
    );
    let squad: Vec<usize> = scene
        .world
        .entities
        .walk(
            registry::KIND_PEOPLE,
            u32::from(registry::TEAM_PLAYER_SQUAD),
            registry::ANY_PLACE,
        )
        .map(|(number, _)| number)
        .collect();
    assert!(!squad.is_empty());
    let mut maxima = Vec::new();
    for &number in &squad {
        let max = scene.body(number).health.map_or(0, |h| h.max);
        assert!(scene.debug_set_body_health(number, 1.max(max / 3)));
        maxima.push(max);
    }
    let arrived = scene
        .arrive_at_named_level("suburbia", None)
        .expect("suburbia must be shipped");
    // Мирная по `oracle/gold/combat_mode_at_load.tsv` (враждебных размещений 0).
    assert!(!arrived.combat_mode(), "suburbia мирная -- врагов нет");
    for (&number, &max) in squad.iter().zip(&maxima) {
        assert_eq!(
            arrived.body(number).health.map(|h| h.current),
            Some(max),
            "боец #{number} пришёл на мирную карту раненым: лечение при смене карты не сработало"
        );
    }
}

/// Уход с боевой карты на карту С ВРАГАМИ не лечит. `{ВЫВ}` факт владельца (живая проверка 2026-10-09, лог `kdr_2026-10-09_04-43-32`: china_town в бою → h_house, хакер с 15 из 20 вылечился до максимума, «так не должно быть, если карта не мирная»). Краснеет на прежней реализации, где выход из боя считался во время удаления тел старой карты, ещё до расстановки новой.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn leaving_a_combat_map_for_a_hostile_one_does_not_heal_the_arriving_squad() {
    let mut scene = real_h_house();
    assert!(scene.combat_mode(), "h_house грузится в бою");
    let squad = a_squad_body_of(&scene);
    let max = scene.body(squad).health.map_or(0, |h| h.max);
    let wounded = 1.max(max / 3);
    assert!(scene.debug_set_body_health(squad, wounded));
    let arrived = scene
        .arrive_at_named_level("china_town", None)
        .expect("china_town must be shipped");
    assert!(arrived.combat_mode(), "на china_town есть враги -- бой");
    assert_eq!(
        arrived.body(squad).health.map(|h| h.current),
        Some(wounded),
        "новая карта не мирная: выхода из боя нет, лечить нельзя"
    );
}

/// Обратная сторона: уходят с карты, где флаг боя уже опущен (`0`), — сносить чужих сколько угодно, ребра `1 → 0` нет, лечения нет (без теста прошло бы «лечить на любом переходе»).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn leaving_a_peaceful_map_does_not_heal_the_arriving_squad() {
    let mut scene = real_h_house();
    let squad = a_squad_body_of(&scene);
    let max = scene.body(squad).health.map_or(0, |h| h.max);
    let wounded = 1.max(max / 3);
    // Флаг роняется ДО ранения: само закрепление `false` — честный выход из боя и вылечило бы бойца.
    scene.debug_pin_combat_mode(Some(false));
    assert!(scene.debug_set_body_health(squad, wounded));
    let arrived = scene
        .arrive_at_named_level("lift", None)
        .expect("lift must be shipped");
    assert_eq!(
        arrived.body(squad).health.map(|h| h.current),
        Some(wounded),
        "флаг боя позади был опущен: перехода 1 -> 0 нет, лечить нечего"
    );
}

// Имя слота: игрок называет сейв сам (`SaveLoad.txt` `edit`, `edit_length 18`).

/// Открыть меню, панель записи и выбрать строку `row` (с дрожью мыши между нажатием и отпусканием).
fn open_the_save_panel_on_row(
    scene: &mut GameScene,
    ctx: &mut SceneCtx<'_>,
    saves: &std::path::Path,
    row: usize,
) {
    scene.debug_set_saves_dir(saves.to_path_buf());
    scene.open_ingame_menu();
    let (bx, by) = options_button_centre(scene, "save");
    click_interface(scene, ctx, bx, by);
    let [l, t, r, b] = scene
        .shell
        .options
        .as_mut()
        .expect("меню открыто")
        .slot_row_rect(row, 800, 600)
        .expect("строка слота");
    let (x, y) = ((l + r) / 2, (t + b) / 2);
    scene.input.frame_size = (800, 600);
    scene.on_event(cursor_event(x, y), ctx);
    scene.on_event(mouse_event(true), ctx);
    scene.on_event(cursor_event(x + 1, y), ctx);
    scene.on_event(mouse_event(false), ctx);
    // Щелчок только выбирает; поле имени открывает `Enter` (по отпусканию, {ДИЗ} `sub_47F760`).
    scene.on_event(key_event(KeyCode::Enter, true), ctx);
    scene.on_event(key_event(KeyCode::Enter, false), ctx);
}

/// Повторный выбор строки на уже открытой панели и `Enter`.
fn open_the_save_panel_row_again(scene: &mut GameScene, ctx: &mut SceneCtx<'_>, row: usize) {
    let [l, t, r, b] = scene
        .shell
        .options
        .as_mut()
        .expect("меню открыто")
        .slot_row_rect(row, 800, 600)
        .expect("строка слота");
    let (x, y) = ((l + r) / 2, (t + b) / 2);
    scene.on_event(cursor_event(x, y), ctx);
    scene.on_event(mouse_event(true), ctx);
    scene.on_event(cursor_event(x + 1, y), ctx);
    scene.on_event(mouse_event(false), ctx);
    scene.on_event(key_event(KeyCode::Enter, true), ctx);
    scene.on_event(key_event(KeyCode::Enter, false), ctx);
}

fn cursor_event(x: i32, y: i32) -> UiEvent {
    UiEvent::CursorPosition {
        physical: (f64::from(x), f64::from(y)),
    }
}

fn type_into_the_slot_name(scene: &mut GameScene, ctx: &mut SceneCtx<'_>, text: &str) {
    scene.on_event(UiEvent::Text(text.to_owned()), ctx);
}

/// Игрок набирает имя слота и жмёт `ok`: сейв ложится в выбранный слот с ЭТИМ именем, строка списка показывает его, а не авто-подпись «save0 — уровень — дата», что не влезала в строку.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_player_names_the_slot_and_the_name_is_stored_and_listed() {
    let mut scene = real_h_house();
    install_triggerless_campaign();
    let mut ctx = crate::testkit::ctx();
    let dir = std::env::temp_dir().join(format!("kdr-slot-name-{}", std::process::id()));
    let saves = dir.join("saves");
    open_the_save_panel_on_row(&mut scene, &mut ctx, &saves, 3);
    type_into_the_slot_name(&mut scene, &mut ctx, "Мой слот");
    assert_eq!(
        scene
            .shell
            .options
            .as_ref()
            .and_then(crate::shell::options_screen::OptionsScreenView::save_edit),
        Some((String::from("Мой слот"), 8))
    );
    let (bx, by) = options_button_centre(&mut scene, "ok");
    click_interface(&mut scene, &mut ctx, bx, by);
    assert!(
        scene.shell.options.is_none(),
        "запись закрывает меню ({{ДИЗ}} `sub_47FA60`: `+160 = 2`, `controller->slot1()`)"
    );

    let path = crate::logic::saves::slot_path(&saves, crate::logic::saves::SaveSlot::Three);
    let data = crate::logic::saves::load_from_file(&path).expect("сейв записан в слот 3");
    assert_eq!(data.header.description, "Мой слот");
    let rows = crate::logic::saves::slot_rows(&saves, &scene.level.assets);
    assert_eq!(rows[3].caption, "Мой слот");
    assert!(
        rows[3].stamp.len() == "15:02 05/10/26".len(),
        "время записи в формате оригинала: {:?}",
        rows[3].stamp
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Имя длиннее строки обрезается набором на восемнадцатом знаке (`edit_length 18`), пустое имя — отказ без записи.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_slot_name_is_capped_at_the_edit_length_and_an_empty_name_is_refused() {
    let mut scene = real_h_house();
    install_triggerless_campaign();
    let mut ctx = crate::testkit::ctx();
    let dir = std::env::temp_dir().join(format!("kdr-slot-cap-{}", std::process::id()));
    let saves = dir.join("saves");
    open_the_save_panel_on_row(&mut scene, &mut ctx, &saves, 2);
    let path = crate::logic::saves::slot_path(&saves, crate::logic::saves::SaveSlot::Two);

    let (bx, by) = options_button_centre(&mut scene, "ok");
    click_interface(&mut scene, &mut ctx, bx, by);
    assert!(!path.is_file(), "пустое имя — записи нет");
    assert_eq!(
        scene
            .shell
            .options
            .as_ref()
            .and_then(crate::shell::options_screen::OptionsScreenView::saveload_error),
        None,
        "отказ оригинала молчит (`sub_47E850` → `return 0`)"
    );
    assert!(scene.shell.options.is_some(), "меню осталось");

    // `ok` спрятал поле; щелчок по строке сбрасывает флаг стратегии, `Enter` открывает поле снова.
    open_the_save_panel_row_again(&mut scene, &mut ctx, 2);
    type_into_the_slot_name(
        &mut scene,
        &mut ctx,
        "Очень длинное название слота, не влезающее",
    );
    // Забой — по отпусканию ({ДИЗ} `sub_460BE0` читает массив отпусканий).
    scene.on_event(key_event(KeyCode::Backspace, true), &mut ctx);
    scene.on_event(key_event(KeyCode::Backspace, false), &mut ctx);
    let (bx, by) = options_button_centre(&mut scene, "ok");
    click_interface(&mut scene, &mut ctx, bx, by);
    let data = crate::logic::saves::load_from_file(&path).expect("сейв записан");
    assert_eq!(
        data.header.description.chars().count(),
        17,
        "восемнадцать знаков набора минус забой: {:?}",
        data.header.description
    );
    assert_eq!(data.header.description, "Очень длинное наз");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Сейв ОДНОЙ клавиатурой, как в оригинале: стрелки выбирают строку, `Enter` открывает поле имени, набор, `Enter` пишет — и меню закрывается ({ДИЗ} `sub_47FC00` → `sub_47F760` → `Edit` `sub_460BE0` → `sub_47F4D0` → `sub_47FA60`). Нажатия без отпусканий ничего не делают.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_save_is_made_with_the_keyboard_alone_and_closes_the_menu() {
    let mut scene = real_h_house();
    install_triggerless_campaign();
    let mut ctx = crate::testkit::ctx();
    let dir = std::env::temp_dir().join(format!("kdr-slot-keys-{}", std::process::id()));
    let saves = dir.join("saves");
    scene.debug_set_saves_dir(saves.clone());
    scene.open_ingame_menu();
    let (bx, by) = options_button_centre(&mut scene, "save");
    click_interface(&mut scene, &mut ctx, bx, by);
    // Только нажатия — выбор стоит на верхней строке.
    for _ in 0..5 {
        scene.on_event(key_event(KeyCode::ArrowDown, true), &mut ctx);
    }
    assert_eq!(
        scene
            .shell
            .options
            .as_ref()
            .map(crate::shell::options_screen::OptionsScreenView::selected_save_row),
        Some(0)
    );
    for _ in 0..5 {
        scene.on_event(key_event(KeyCode::ArrowDown, false), &mut ctx);
    }
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    scene.on_event(key_event(KeyCode::Enter, false), &mut ctx);
    type_into_the_slot_name(&mut scene, &mut ctx, "Клавиатура");
    scene.on_event(key_event(KeyCode::NumpadEnter, true), &mut ctx);
    assert!(scene.shell.options.is_some(), "нажатие Enter ещё не пишет");
    scene.on_event(key_event(KeyCode::NumpadEnter, false), &mut ctx);
    assert!(scene.shell.options.is_none(), "запись закрыла меню");
    let path = crate::logic::saves::slot_path(&saves, crate::logic::saves::SaveSlot::Five);
    let data = crate::logic::saves::load_from_file(&path).expect("сейв записан в строку 5");
    assert_eq!(data.header.description, "Клавиатура");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Двойной щелчок по строке в стратегии загрузки сносит уровень загрузкой; одиночный — только выбирает. Щелчки с дрожью мыши.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_double_click_on_a_row_loads_it_from_the_ingame_menu() {
    let mut scene = real_h_house();
    install_triggerless_campaign();
    let mut ctx = crate::testkit::ctx();
    let dir = std::env::temp_dir().join(format!("kdr-slot-double-{}", std::process::id()));
    let saves = dir.join("saves");
    let mut data = crate::logic::saves::SaveData::empty_body();
    data.header.level = String::from("h_house");
    crate::logic::saves::save_to_file(
        crate::logic::saves::slot_path(&saves, crate::logic::saves::SaveSlot::Four),
        &data,
    )
    .expect("write save4");
    scene.debug_set_saves_dir(saves.clone());
    scene.open_ingame_menu();
    let (x, y) = options_button_centre(&mut scene, "load");
    click_interface(&mut scene, &mut ctx, x, y);
    let [l, t, r, b] = scene
        .shell
        .options
        .as_mut()
        .expect("меню открыто")
        .slot_row_rect(4, 800, 600)
        .expect("строка 4");
    let (x, y) = ((l + r) / 2, (t + b) / 2);
    let jitter_click = |scene: &mut GameScene, ctx: &mut SceneCtx<'_>| {
        scene.on_event(cursor_event(x, y), ctx);
        let down = scene.on_event(mouse_event(true), ctx);
        scene.on_event(cursor_event(x + 1, y), ctx);
        let up = scene.on_event(mouse_event(false), ctx);
        matches!(down, SceneCmd::Switch(_)) || matches!(up, SceneCmd::Switch(_))
    };
    assert!(
        !jitter_click(&mut scene, &mut ctx),
        "одиночный только выбирает"
    );
    assert!(
        jitter_click(&mut scene, &mut ctx),
        "второй щелчок сразу за первым — двойной, грузит"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
