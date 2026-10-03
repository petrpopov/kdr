//! Тесты сцены: выход отряда и смена уровня.

use super::*;

/// **Этот файл не имеет права переводить угол сам.** У приехавшего бойца нет строки
/// расстановки: с `U5` угол ему даёт жребий внутри `logic::squad::land`
/// (`[ДИЗ 0x51098A…0x5109F6]`: один бросок вещественного потока × 2π), и в
/// `PlacedCharacter::facing_degrees` он приходит уже ГОТОВЫМ, в градусах, в пределах круга
/// `[0°, 360°]`. Если этот файл когда-нибудь снова переведёт угол (форма, жившая тут до
/// `docs/bugs/2026-08-04-walking-sideways.md`), готовое число попадёт в
/// `facing_degrees_from_clock_hour` и превратится в час циферблата — диапазон `[-540, -210]`.
/// Два диапазона не пересекаются, поэтому проверка ловит подмену независимо от того, что
/// именно выпало жребию.
///
/// ⚠️ Само выпавшее число здесь непредсказуемо и проверять его нечем: `Incoming::rng` тут
/// `None`, значит генератор заводится от часов (`Lehmer::at_wall_clock`). Точное равенство
/// «угол = бросок × 2π» сторожит `logic::squad`'s собственная
/// `a_landed_bodys_facing_is_a_full_turn_draw_and_not_the_no_direction_default`, где поток
/// известен.
///
/// `tests/logic_population.rs`'s corpus gate cannot see this: it only loads levels WITHOUT an
/// incoming squad, so every body it checks came from a real `direction` cell and a
/// conversion moved back downstream would still land its bodies in the legal `[-540, -210]`.
/// The squad path is the one that tells the two designs apart, which is why the check lives
/// here, on a real shipped level, going through the private arrival loader.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_carried_squad_member_arrives_on_a_finished_angle_this_file_does_not_convert() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    let assets = Rc::new(Assets::new(base));
    // Form a real squad off one shipped level, then arrive on another with it in hand --
    // exactly what `go_through_exit` does.
    let source = GameScene::load(Rc::clone(&assets), "h_house").expect("h_house must load");
    let squad = source.squad().clone();
    assert!(
        !squad.is_empty(),
        "h_house must supply a player squad for this test to mean anything"
    );
    let arrived = GameScene::load_arriving(
        assets,
        "prison",
        Incoming {
            squad,
            landing_point: None,
            camera_pose: None,
            rng: None,
            maps: None,
            purse: None,
            handbook: None,
        },
        &SystemConfig::default(),
        &mut ignore_load_progress,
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
        // Сначала УЗКАЯ проверка: она называет конкретную поломку. Широкая идёт следом —
        // иначе диапазоны не пересекаются, широкая срабатывает первой, и точного сообщения
        // читатель не увидит никогда.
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
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let pose_before = scene.camera().pose();
    // h_house only occupies slots 1..=3 (`debug_flags.rs`'s own corpus fact); slot 4 is `none`.
    assert!(matches!(scene.go_through_exit(4, None), SceneCmd::Redraw));
    assert_eq!(
        scene.level_name, "h_house",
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
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // `resolve_exit`'s own corpus gate (`tests/logic_transitions.rs`) independently pins
    // h_house's exit 1 to china_town; here the only thing under test is that the key-driven
    // glue actually performs a scene switch rather than staying, which -- being a
    // `SceneCmd::Switch(SceneNode::Gpu(Box<dyn GpuScene>))` -- is deliberately opaque to any
    // further inspection from outside `GameScene` (see `go_through_exit`'s own doc comment).
    assert!(matches!(
        scene.go_through_exit(1, None),
        SceneCmd::Switch(SceneNode::Gpu(_))
    ));
}

/// The exact numbers the diagnosis rests on, and the reason a mutant cannot survive: the walk
/// ends on hex `783`, whose `Joint` is `0x1`, which is crossing point `1`, and `h_house`'s
/// `exit_1` is `china_town` — «Китайский квартал». Every one of those is read off the shipped
/// data here rather than asserted from memory.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn h_houses_nearest_reachable_crossing_is_slot_1_to_china_town() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some((hex, mask)) = walk_the_party_onto_a_crossing(&mut scene) else {
        eprintln!("skip: h_house offered no reachable crossing hex");
        return;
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

/// Обратная сторона границы: тот же `Enter`, тот же боец, но НЕ на стыке — ход обязан
/// передаться как раньше, и никакого вопроса. Без этого теста «спрашивать всегда» прошло бы.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn ending_the_turn_off_a_crossing_hex_passes_the_turn_as_it_always_did() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // Прямо со спавна: h_house сажает отряд не на стык.
    let masks = scene.party_joint_masks();
    assert!(
        masks.iter().all(|&(_, _, mask)| mask == 0),
        "h_house's spawn must not already be on a crossing patch: {masks:?}"
    );
    assert_eq!(scene.party_exit(), None);

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);
    let before = scene.turn_counter;
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    assert!(scene.exit_question.is_none(), "nothing to ask about");
    for _ in 0..8 {
        scene.pump_turn_ring();
    }
    assert!(
        scene.turn_counter > before,
        "off a crossing point `Enter` must still end the turn ({before} -> {})",
        scene.turn_counter
    );
}

/// **`N2.5`, проход ①: пустой отряд не уходит с уровня** — `[ДИЗ 0x566746: push 0x3b0000;
/// push 4; push 0x700]`, и всё, что с этим обходом делают, — сравнивают начало с концом.
///
/// ⛔ КРАСНЕЕТ на реализации без первого прохода: накопитель `-1` при пустом отряде так и
/// остаётся `-1`, [`transitions::shared_joint_mask`] отвечает `None` — и разницы не видно. А
/// вот когда на стыке остаётся ТЕХНИКА отряда (проход ④ маску даёт), первый проход становится
/// единственным, что отличает «уйти некому» от «уйти можно».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_empty_party_cannot_leave_even_with_a_vehicle_on_the_crossing() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some((hex, mask)) = walk_the_party_onto_a_crossing(&mut scene) else {
        eprintln!("skip: h_house offered no reachable crossing hex");
        return;
    };
    assert_ne!(mask, 0, "боец обязан стоять на стыке");
    assert!(
        scene.party_exit().is_some(),
        "пока отряд есть -- выйти можно"
    );

    // Машину ставим на тот же стык и записываем её в отряд — маска перехода у прохода ④ теперь
    // есть. Столбец `type` подменяем нарочно: `patrol_drone` это `robot`, а проход ④ пускает
    // только `tech` (`sub_517340`).
    let vehicle = a_vehicle_of(&scene).expect("на h_house стоят patrol_drone");
    scene.body_mut(vehicle).hex = hex;
    scene.body_mut(vehicle).is_tech = true;
    scene
        .entities
        .set_team(vehicle, registry::TEAM_PLAYER_SQUAD);
    assert!(scene.party_is_not_empty());
    assert!(scene.party_exit().is_some());

    // А теперь распускаем отряд ЛЮДЕЙ — тем же переходом `4 -> 8`, что делает `sub_589E10`.
    let people: Vec<usize> = scene
        .entities
        .walk(
            registry::KIND_PEOPLE,
            u32::from(registry::TEAM_PLAYER_SQUAD),
            registry::ANY_PLACE,
        )
        .map(|(number, _)| number)
        .collect();
    for number in people {
        scene.entities.set_team(number, registry::TEAM_CIVILIAN);
    }
    // ⚠️ Маска вида прохода ① — `0x700`, а не `0x100`: техника отряда сама по себе «отряд не
    // пуст». Поэтому машину тоже отпускаем.
    scene.entities.set_team(vehicle, registry::TEAM_CIVILIAN);
    assert!(!scene.party_is_not_empty());
    assert_eq!(
        scene.party_exit(),
        None,
        "пустой отряд ушёл с уровня: первого прохода нет"
    );
}

/// **`N2.5`, проход ②: боец, сидящий в ЧУЖОЙ машине, запирает отряд на карте** —
/// `[ДИЗ 0x566786]` третья маска `0x20000`, `[ДИЗ 0x566803: jne 0x5669aa]` отказ.
///
/// ⛔ КРАСНЕЕТ, если второй проход выкинуть: пассажир под маской `0x10000` не выдаётся вовсе
/// (третий проход его не видит), и отряд ушёл бы, оставив бойца во вражеской машине.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_squad_member_inside_a_foreign_carrier_locks_the_party_on_the_level() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some((_hex, mask)) = walk_the_party_onto_a_crossing(&mut scene) else {
        eprintln!("skip: h_house offered no reachable crossing hex");
        return;
    };
    assert_ne!(mask, 0);
    assert!(scene.party_exit().is_some());

    // Второй боец отряда — врагом, которого приняли (`sub_5287F0(e, 4)`), и посадили в машину,
    // ОСТАВШУЮСЯ вражеской.
    let vehicle = a_vehicle_of(&scene).expect("на h_house стоят patrol_drone");
    let recruit = scene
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
        .entities
        .set_team(recruit, registry::TEAM_PLAYER_SQUAD);
    scene.seat_passenger(recruit, Some(vehicle));
    assert_eq!(
        scene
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

    // А стоит машине стать нашей — и выход снова открыт. Это тот же проход, другая сторона.
    scene
        .entities
        .set_team(vehicle, registry::TEAM_PLAYER_SQUAD);
    scene.body_mut(vehicle).is_tech = false;
    assert!(scene.party_carriers_are_ours());
    assert!(
        scene.party_exit().is_some(),
        "свой носитель выход не запирает"
    );
}

/// **`N2.5`, проходы ② и ③ различаются ТОЛЬКО третьей маской, и слить их нельзя.**
///
/// `[ДИЗ 0x566786]` `(0x100, 4, 0x20000)` против `[ДИЗ 0x566814]` `(0x100, 4, 0x10000)`.
/// Сидящий в машине боец в проход ③ НЕ попадает, поэтому клетка, на которой он числится,
/// в накопитель маски не входит.
///
/// ⛔ КРАСНЕЕТ на слитой реализации: та взяла бы у пассажира маску клетки под ним (а он
/// числится далеко от стыка, маска `0`), накопитель обнулился бы, и выход закрылся.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_seated_squad_member_contributes_no_hex_mask_because_pass_three_is_narrower() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some((hex, mask)) = walk_the_party_onto_a_crossing(&mut scene) else {
        eprintln!("skip: h_house offered no reachable crossing hex");
        return;
    };
    assert_ne!(mask, 0);

    // Носитель — НАШ (проход ② доволен) и НЕ «техника» (проход ④ его не берёт), стоит далеко
    // от стыка; пассажир — второй боец отряда, числящийся на клетке без маски перехода.
    let vehicle = a_vehicle_of(&scene).expect("на h_house стоят patrol_drone");
    scene
        .entities
        .set_team(vehicle, registry::TEAM_PLAYER_SQUAD);
    scene.body_mut(vehicle).is_tech = false;
    let recruit = scene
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

/// Строка расстановки не ставит того, кто УЖЕ в отряде.
///
/// ≙ `DoNotSpawnTeammateRule`, первое из пяти правил уровневой загрузки
/// (`[ДИЗ 0x50C4C0:127]` `sub_50BC40(rule, 256, 4)`; разбор — в доке
/// [`crate::logic::spawn_runtime::SpawnRules`]).
///
/// ⛔ **Замер владельца 2026-08-29**: взять Джоба в команду на `china_town`, увести отряд на
/// `h_house` и вернуться — на карте стояла ВТОРАЯ копия Джоба, с которой можно говорить, но
/// нельзя взять в отряд.
///
/// Мутация: убрать проверку `teammates` из `quantity_for` — Джобов становится двое.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_teammates_own_spawn_row_places_nobody_when_he_comes_back_with_the_squad() {
    let Some(mut from) = real_h_house() else {
        return;
    };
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
        squad,
        landing_point: Some(3),
        camera_pose: None,
        rng: None,
        maps: None,
        purse: None,
        handbook: None,
    };
    // `R8`: тела не возятся — боец приезжает СВОИМ телом из живого реестра, поэтому
    // `from` сдаёт его держателю до постройки сцены назначения (тот же шаг, что делает
    // настоящий переход в `arrive_through_exit`).
    from.stow_entities_for_arrival();
    let next = GameScene::load_arriving(
        from.assets.clone(),
        "china_town",
        incoming,
        &SystemConfig::default(),
        &mut ignore_load_progress,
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

// `R8`: реестр живёт весь запуск — заход сносит чужих, отряд переезжает теми же телами
// с теми же номерами. Пять тестов ниже держат по одной перенесённой особенности каждая;
// мутации, на которых они обязаны краснеть, названы в доке каждого.

/// `R8`, снос №2: на карте назначения нет НИЧЕГО с карты, с которой ушли, кроме отряда.
///
/// Эталон — свежая загрузка той же карты назначения: население таблицы детерминировано
/// (количество строк × `game.type`, не жребий), поэтому число занятых слотов у прибытия —
/// это «население назначения + отряд», и никак иначе.
///
/// ⛔ **Мутация:** убрать из [`level_enter_sweep`] снос
/// `erase_matching(0x700, 0xFFFFFFFB, 0x3B0000)` — люди и техника `h_house` переедут вместе с
/// отрядом, и счётчик вырастет ровно на них.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn the_arrival_leaves_no_bodies_of_the_map_the_party_left() {
    let Some(mut from) = real_h_house() else {
        return;
    };
    let squad_len = from.squad().len();
    assert!(squad_len > 0, "h_house supplies a squad for this test");
    let Some(arrived) = from.arrive_at_named_level("china_town", None) else {
        panic!("china_town must load as a named-level destination");
    };
    let Some(virgin) = real_level("china_town") else {
        return;
    };
    assert_eq!(
        arrived.entities().occupied(),
        virgin.entities().occupied() + squad_len,
        "реестр прибытия = население новой карты + отряд: чужие прошлой карты обязаны \
             быть снесены, а не переехать"
    );
}

/// `R8`, снос №3: `(0xFFFFFEFF, 0xFF, 0x3B0000)` убирает ВСЮ не-людей ЛЮБОЙ стороны —
/// включая технику стороны игрока (взломанную машину оригинал на новую карту не везёт).
///
/// `[ДАН]` `armored_vechicle` — `type = tech` (не робот), поэтому робот-проход его не берёт:
/// краснота здесь обязана именно маске `0xFFFFFEFF`.
///
/// ⛔ **Мутация:** заменить маску на `(0x700, 0xFFFFFFFB, 0x3B0000)` — «взломанная» машина
/// (сторона переписана в `4`) переедет, а спутник-проверка «отряд жив» не даст объяснить
/// красноту полной стёркой.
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
    scene.entities.set_team(bus, TEAM_PLAYER_SQUAD);
    let Some(arrived) = scene.arrive_at_named_level("china_town", None) else {
        panic!("china_town must load as a named-level destination");
    };
    // ⛔ Население САМОЙ china_town несёт свою технику — узкая проверка именно стороны `4`.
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

/// Живой дефект владельца 2026-09: «Лор снова жив». Та же петля, что у торговцев
/// выше, но на `freezone` со строкой `lor` (`quantity = 1`, `Scripts/Spawn/freezone.txt`):
/// убит игроком в той же фазе 0, ушёл, вернулся — Лора в ростере НЕТ. У торговца это уже
/// покрыто; отдельная проверка стоит потому, что живой прогон показывал возврат Лора, а
/// отличие строки одно — `quantity = 1` (при `killed = 1` формула даёт ровно `0`, без
/// «гарантированного хвоста» `floor`).
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты freezone), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_killed_lor_does_not_resurrect_on_freezone() {
    kdr44_reset();
    let mut freezone = real_level("freezone").expect("freezone must load");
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

/// **Баг владельца #6a (2026-09-23, вещдок levels.dat): убитый именной НЕ воскресает
/// после смены фазы.** У оригинала поле поколения синглтона (`0x710E8C`) пишет только
/// событие 4 спавнера (`sub_579DA0`) — и оно СПИТ: в файле-вещдоке `lor` со счётчиком 1
/// и поколением 0 жив ПОСЛЕ `phase(1)` (смерть Мотти), значит сравнение `[0x57910F]`
/// всегда совпадает и счётчики вечны (`docs/audit/2026-09-24-map-state-doors-and-
/// phase-reseed.md` §1). Прежняя проверка (`a_phase_change_resurrects_the_dead_lor`)
/// утверждала обратное — чтение спящего кода как живого, опровергнуто артефактом.
///
/// Стенд повторяет путь владельца: freezone фазы 0, строка `lor` (`quantity = 1`,
/// `phase 0.1.2.3` — ставит и на фазе 1) → убить → фаза кампании становится 1 (тот же
/// акт `phase(N)`, что `-phase`-оверрайд применяет ПОСЛЕ `enter_level`) → обычные
/// ПЕРЕХОДЫ (arrive, не новая игра — стёрка новой игры счётчики чистит отдельно) → в
/// ростере `lor` НЕТ: `killed = 1` вычтен формулой без всяких поколений.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты freezone), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_killed_named_enemy_stays_dead_across_a_phase_change() {
    kdr44_reset();
    let mut freezone = real_level("freezone").expect("freezone must load");
    let lor = freezone
        .bodies()
        .find_map(|(number, placement)| (placement.sys_name == "lor").then_some(number))
        .expect("Лор обязан стоять на первом заходе");
    freezone.debug_kill_body(lor, None);
    assert_eq!(kdr44_count(&freezone, "lor"), 0, "убранное тело ушло");
    // Фаза 0 -> 1 тем же входом, каким её двигает акт `phase(N)` живой кампании
    // (`sub_54BFD0`): прямая запись в синглтон, БЕЗ новой игры.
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

/// `R8`, шаг 4 перед сносами: боец, сидящий в машине, слезает ДО того, как машина умрёт.
///
/// Порядок несущий, и не эстетикой: слот 5 (`sub_5814D0`) отцепляет только при живой
/// стратегии экипажа (`[ДИЗ 0x51592B]`), а стратегия умирает вместе с машиной. Перенеси
/// высадку за сносы — и отцеплять было бы уже нечем.
///
/// ⛔ **Мутации:** (а) убрать высадку из [`level_enter_sweep`] вовсе; (б) перенести её ПОСЛЕ
/// сносов. В обоих случаях боец застревает пассажиром СНЕСЁННОЙ машины: бит места остаётся
/// `0x20000`, а «носитель» указывает на пустой слот — обе половины проверки краснеют.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_squad_member_aboard_a_vehicle_alights_before_the_sweeps() {
    let Some((mut scene, bus)) = r6_h_house_with_a_bus() else {
        return;
    };
    let member = squad_body(&scene);
    scene.entities.set_team(bus, TEAM_PLAYER_SQUAD);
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
    // Сама машина не переезжает: в технике стороны `4` на прибытии пусто (своя техника
    // china_town остаётся, она стороне `4` не принадлежит).
    assert!(
        arrived
            .entities()
            .walk(KIND_VEHICLE, u32::from(TEAM_PLAYER_SQUAD), ANY_PLACE)
            .next()
            .is_none(),
        "и сама машина при этом не переезжает: техники стороны 4 на прибытии нет"
    );
}

/// `R8`, те же номера: тело бойца остаётся в СВОЁМ слоте — `[ДИЗ 0x5107C0]` записи
/// не пересоздаёт, номер лежит в самой сущности с момента регистрации.
///
/// ⛔ **Мутация:** в [`seat_bodies`] игнорировать `preassigned` и всегда `add` — приехавший
/// отряд займёт первые дырки чужого диапазона, номера уедут.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn the_squad_keeps_its_entity_numbers_across_the_crossing() {
    let Some(mut from) = real_h_house() else {
        return;
    };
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

/// Точное наблюдение владельца, ПЕРЕОСМЫСЛЕННОЕ после переснятия контракта:
/// «повторный вход мирным» был артефактом старого резолва — syndicate↔player оставался
/// neutral. Теперь убийство Лора делает Синдикат врагом НАВСЕГДА, и повторный вход на
/// свободную зону фазы 2 — В БОЮ: строка `soldier` (`0.1.2.3`) спавится и на фазе 2, а её
/// подкоманда `syndicate` теперь враждебна. Лор ОСТАЁТСЯ МЁРТВЫМ: счётчики убитых вечны —
/// подписка поколения спит ([ВЕЩ] 24.09, `kills.rs`; прежнее чтение `[ДИЗ 0x57910F]` о
/// сверке поколений опровергнуто живым прогоном: событие 4 не приходит вовсе).
/// Враждебность bar_guard'ов и синдиката партию пережила: у оригинала
/// менеджер `sub_576080()` просто держит состояние, здесь — журнал
/// [`crate::logic::campaign::Campaign::alignment_overrides`] + replay на входе.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты freezone), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_phase_two_reentry_brings_lor_back_with_syndicate_now_hostile() {
    let Some(mut scene) = kdr112_reach_freezone() else {
        return;
    };
    let lor = kdr112_body(&scene, "lor");
    let killer = kdr112_body(&scene, "player");
    scene.debug_kill_body(lor, Some(killer));
    kdr112_run_frames(&mut scene, 12);
    // `dead_stream`: `phase(2)` + `alignment(bar_guard,player,enemy)` — второй уже
    // сработавший в прогоне владельца шаг.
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
    // Правка 2026-09-28: счётчики убитых ВЕЧНЫ — подписка поколения спит
    // ([ВЕЩ] 24.09, `kills.rs`: у всех записей живого прогона `generation = 0`,
    // `lor` со счётчиком оставался мёртвым и ПОСЛЕ `phase(1)`; событие 4 не
    // приходит вовсе). Прежнее ожидание «лор воскрес» кодировало опровергнутую
    // гипотезу `[ДИЗ 0x57910F]` о сравнении поколений.
    assert_eq!(
        kdr112_count(&freezone, "lor"),
        0,
        "лор на фазе 2 НЕ воскрес: счётчики убитых вечны, подписка поколения спит ([ВЕЩ] \
             24.09 в kills.rs)"
    );
}

/// Перезаход на уровень: оверрайды реплеятся ТИХО
/// ([`GameScene::replay_alignment_overrides`] ≙ глобального менеджера оригинала,
/// который просто держит состояние) — отношение на месте, лента отношений пуста.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты freezone), выведен из дефолтных прогонов; запускать явно --ignored"]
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

/// M4 (party transfer): the squad `real_h_house` forms (exactly its one `player` body, per
/// `logic::squad`'s own doc and `tests/logic_squad.rs`'s corpus measurement) actually arrives on
/// `china_town`'s crossing point 3 -- a level whose OWN `Scripts/Spawn/china_town.txt` ships
/// ZERO `team == "player"` rows (measured directly, `grep -c player china_town.txt` on the
/// shipped corpus), so this position match can only be the carried squad, not a coincidence with
/// china_town's own roster. Exercises the private [`GameScene::load_arriving`] directly rather
/// than through `go_through_exit`'s opaque `SceneCmd`, which -- deliberately, see
/// `exit_1_switches_the_scene_away_from_h_house`'s own comment -- cannot be inspected from
/// outside `GameScene` at all.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_carried_squad_actually_renders_on_the_destinations_crossing_point() {
    let Some(from) = real_h_house() else {
        return;
    };
    assert_eq!(
        from.squad().len(),
        1,
        "h_house names exactly one player-team body"
    );

    let incoming = Incoming {
        squad: {
            // ⛔ `R8`: прежний смысл `carried_bodies: Vec::new()` — «тела НЕ везутся». Реестр
            // при этом всё равно живой, поэтому тела сбрасываются ЯВНО: номера `body`
            // обнулены, и места бойцам собирает таблица карты.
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
    let next = GameScene::load_arriving(
        from.assets.clone(),
        "china_town",
        incoming,
        &SystemConfig::default(),
        &mut ignore_load_progress,
    )
    .expect("china_town must load");
    assert_eq!(
        next.squad().len(),
        1,
        "the squad carries through unchanged, not re-formed from china_town's own table"
    );

    // Independently recomputed crossing-3 hex centers, the same technique
    // `tests/logic_transitions.rs`'s own h_house/china_town test uses.
    let grid = next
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

/// The other half of "no duplicates": a destination that ships its OWN `team == "player"` row
/// must SUPPRESS it when a squad arrives, so the carried member takes its place instead of
/// adding to it -- which a "forgot to filter this level's own `team == player` rows"
/// regression would not.
///
/// The destination is `h_house`, and it has to be: [ДАН] the whole shipped corpus carries a
/// `team == "player"` row on four maps only, and on `cybercenter`/`prison` every one of them
/// (`player`/`tony`/`job`, `jerom`/`tony`/`job`) has an EMPTY phase cell, i.e. belongs to
/// `spawnz` and is never seated by a level load at all (`load_population`'s own doc). That
/// leaves `h_house` and its sandbox copy `h_sandbox` as the only maps where a load-time player
/// row exists to be suppressed. This test used to use `prison`, back when the loader's extra
/// `phase == -1` pass seated `jerom` at load.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn arriving_at_a_level_with_its_own_player_row_does_not_double_the_squad() {
    let Some(from) = real_h_house() else {
        return;
    };
    let base = game_dir();
    let assets = Rc::new(Assets::new(base));
    let fresh = GameScene::load(assets.clone(), "h_house").expect("h_house must load stand-alone");
    assert!(
        !fresh.squad().is_empty(),
        "h_house's own `player` row must form a squad on a fresh load, or this test has \
             nothing to suppress"
    );

    // Whichever crossing point h_house's own grid declares first -- asked of the grid rather
    // than hardcoded, since the landing patch only has to be a real one.
    let grid = fresh.grid.as_ref().expect("h_house.grid must have loaded");
    let crossings = CrossingPoints::from_grid(grid);
    let landing_point = (1..=8)
        .find(|&point| !crossings.hexes(point).is_empty())
        .expect("h_house must declare at least one crossing point");

    let incoming = Incoming {
        squad: {
            // ⛔ `R8`: тела НЕ везутся — номера обнулены, как при прежнем
            // `carried_bodies: Vec::new()`; места собирает таблица карты.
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
    let arrived = GameScene::load_arriving(
        assets,
        "h_house",
        incoming,
        &SystemConfig::default(),
        &mut ignore_load_progress,
    )
    .expect("h_house must load as an arrival destination");

    assert_eq!(
        arrived.prepared().characters.len(),
        fresh.prepared().characters.len(),
        "arriving must not add the carried squad ON TOP OF h_house's own team==player row \
             (player) -- the two carried/local single bodies must trade places, not add up"
    );

    // R3: та же развилка глазами ОБЩЕГО СПИСКА СУЩНОСТЕЙ. Проверяется здесь, а не в
    // отдельном файле, потому что приезд отряда — единственный путь, на котором младший байт
    // слова становится `0x04`, а тело таблицы карты выбрасывается фильтром «свой»; и
    // потому что `load_arriving` — это ровно то, что зовёт настоящий переход между картами
    // (`Self::arrive_through_exit`), а не отдельная тестовая дверь.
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
    // Приехавший боец идёт ПЕРВЫМ и держит слот 1: у движка отряд лежит в реестре ещё до
    // прохода расстановки, потому что заход на карту его не пересоздаёт.
    let (first_slot, first_word) = entries[0];
    assert_eq!(first_slot, 1);
    assert_eq!(
        (first_word & 0xFF) as u8,
        registry::TEAM_PLAYER_SQUAD,
        "приехавший боец обязан получить младший байт 0x04"
    );
    assert_eq!(first_word & 0x700, registry::KIND_PEOPLE);
    // `R5b`: у остальных сторона СВОЯ — по колонке `team` таблицы расстановки, — а `0x04`
    // из таблицы не приходит ни к кому: собственную строку `player` этой карты выбросил
    // фильтр «свой». До `R5b` здесь стояло `== TEAM_CREATED`: тогда порт байт не раздавал, и
    // умолчание конструктора несли все.
    assert!(
        entries[1..]
            .iter()
            .all(|&(_, word)| (word & 0xFF) as u8 != registry::TEAM_PLAYER_SQUAD),
        "тело из таблицы расстановки получило младший байт отряда"
    );
    // `R4a1`: собственная строка `player` этой карты выброшена фильтром «свой» — значит и
    // записи в реестре у неё нет, а номера ОСТАЛЬНЫХ тел идут подряд с единицы и без дыр.
    // Раньше это же свойство проверялось нагрузкой записи; нагрузки больше нет, потому что
    // номер слота И ЕСТЬ номер тела.
    let slots: Vec<usize> = entries.iter().map(|&(slot, _)| slot).collect();
    assert_eq!(
        slots,
        (1..=arrived.bodies().count()).collect::<Vec<_>>(),
        "номера тел обязаны идти подряд с единицы, без дыр и сдвигов"
    );
}

// Конец игры: гейт хода (sub_510260) и модальное окно поражения (режим 2).

/// Прямоугольники кнопок режима 2 — та же таблица `OptionsScreen.txt` и тот же оффсет
/// `(164, 90)`, что у [`BACK_BUTTON`]/[`EXIT_BUTTON`]: `ok` и `back` делят один регион
/// `118,378,209,416`, `cancel` и `exit` — `265,378,357,416`. Выписаны отдельно, чтобы правка
/// таблицы или оффсета вспыхнула здесь, а не молча увела клик.
const MODE2_OK_BUTTON: (i32, i32) = (164 + 163, 90 + 397);

const MODE2_CANCEL_BUTTON: (i32, i32) = (164 + 311, 90 + 397);

/// ≙ `PoL::LooseGameAct` (`0x6332F0`): флаг «игра кончена»
/// (`*(sub_5C3960()+18) = 1`), HUD спрятан и открыто модальное окно опций В РЕЖИМЕ 2
/// (`Screens::show(7)` + `setMode(2)`: видны только `ok`/`cancel`, вкладок нет, панель
/// `SaveLoad`). Тик под флагом не двигает ни часы, ни кольцо — ветка флага `sub_46B900`
/// (`0x46bb21: test al,al; jne 0x46bb2c`) кадр уровня не зовёт вовсе.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_loose_game_raises_the_flag_opens_mode_2_and_freezes_the_level() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    use crate::shell::options_screen::OptionsMode;
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let frame = Duration::from_millis(16);
    scene.set_clock_seconds(0.0);

    crate::logic::pol::world::ScriptWorld::end_game(&mut scene, false);
    assert_eq!(
        scene.debug_game_ended(),
        Some(false),
        "флаг «игра кончена» поднят поражением"
    );
    assert!(
        scene.options.is_some(),
        "поражение открывает модальное окно опций"
    );
    assert_eq!(
        scene.debug_options_mode(),
        Some(OptionsMode::LoadOnly),
        "и это режим 2 -- «загрузись или уходи»"
    );

    // Ввод в уровень мёртв: Enter (сдача хода) под окном не доходит до мира -- как у
    // оригинала, где под модальным экраном менеджер ввода уровня не тикается.
    scene.autoturn = true;
    let frozen_turns = scene.turn_counter;
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    for _ in 0..4 {
        assert!(matches!(scene.tick(frame, &mut ctx), SceneCmd::Redraw));
    }
    assert_eq!(scene.clock_seconds, 0.0, "часы под флагом стоят");
    assert_eq!(
        scene.turn_counter, frozen_turns,
        "кольцо ходов под флагом стоит"
    );
}

/// `cancel` режима 2: окно закрывается, а уровень остаётся замершим -- флаг
/// «игра кончена» никуда не уходит, часы и кольцо стоят, `M`/`Esc` меню снова не открывают.
/// ⚠️ Это то место, где наивный порт «окно закрылось -- играем дальше» расходится с
/// оригиналом: `sub_46B900` читает флаг КАЖДЫЙ кадр независимо от окна.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_mode_2_cancel_closes_the_window_and_the_level_stays_frozen() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let frame = Duration::from_millis(16);
    scene.set_clock_seconds(0.0);
    crate::logic::pol::world::ScriptWorld::end_game(&mut scene, false);

    let command = click_interface(
        &mut scene,
        &mut ctx,
        MODE2_CANCEL_BUTTON.0,
        MODE2_CANCEL_BUTTON.1,
    );
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(scene.options.is_none(), "`cancel` режима 2 закрывает окно");
    assert_eq!(
        scene.debug_game_ended(),
        Some(false),
        "флаг при закрытии окна НЕ снимается"
    );

    // Уровень замер: ни часы, ни кольцо.
    scene.autoturn = true;
    let frozen_turns = scene.turn_counter;
    for _ in 0..4 {
        scene.tick(frame, &mut ctx);
    }
    assert_eq!(scene.clock_seconds, 0.0);
    assert_eq!(scene.turn_counter, frozen_turns);

    // И ввод мёртв по-настоящему: `M` не открывает меню, `Esc` не уводит с уровня.
    scene.on_event(key_event(KeyCode::KeyM, true), &mut ctx);
    assert!(
        scene.options.is_none(),
        "после поражения меню не открывается"
    );
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(scene.options.is_none());
    assert_eq!(scene.debug_game_ended(), Some(false));
}

/// `ok` режима 2 («загрузись или уходи») — это «грузить выбранный
/// слот» ([`OptionsOutcome::LoadSlot`]): с выбранным слотом уровень СНОСИТСЯ и строится
/// заново из сейва — смена сцены приходит ПРЯМО из отпускания кнопки (тот же приём, что
/// у «да» в вопросе выхода). Без выбора — отказ на панели, уровень жив.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_mode_2_ok_loads_the_selected_slot_and_tears_the_level_down() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    crate::logic::pol::world::ScriptWorld::end_game(&mut scene, false);
    scene.set_clock_seconds(0.0);

    // Без выбора: `ok` отказывает (≙ `sub_47E850` «пустое имя»), сцены не сменилось.
    let command = click_interface(&mut scene, &mut ctx, MODE2_OK_BUTTON.0, MODE2_OK_BUTTON.1);
    assert!(
        !matches!(command, SceneCmd::Switch(_)),
        "`ok` без выбранного слота обязан отказать, а не сносить уровень"
    );
    let error = scene
        .options
        .as_ref()
        .and_then(crate::shell::options_screen::OptionsScreenView::saveload_error)
        .expect("отказ обязан остаться на панели");
    assert_eq!(error, "Слот не выбран.");

    // С выбранным слотом: минимальный (волна-1-стиль, куски сцен — `None`) сейв
    // `h_house` в save0 → сцена сносится лоадом. Кампания — без триггеров, чтобы
    // свежая сборка не тащила длинную вступительную сцену.
    install_triggerless_campaign();
    let data = crate::logic::saves::SaveData {
        header: crate::logic::saves::SaveHeader {
            magic: crate::logic::saves::SAVE_MAGIC,
            format_version: crate::logic::saves::SAVE_FORMAT_VERSION,
            level: String::from("h_house"),
            episode: 0,
            phase: 0,
            unix_time: 0,
        },
        campaign: None,
        pol: None,
        purse: None,
        handbook: None,
        levels_visited: None,
        entities: None,
        kills: None,
        doors: None,
        camera: None,
        depot: None,
        turn_current: None,
        squad: None,
        rng: None,
        ground: None,
        hacked_vehicles: None,
        door_phases: None,
    };
    let dir = std::env::temp_dir().join(format!("kdr-mode2-ok-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("saves")).expect("saves dir");
    scene.debug_set_saves_dir(dir.clone());
    crate::logic::saves::save_to_file(
        crate::logic::saves::slot_path(&dir, crate::logic::saves::SaveSlot::Zero),
        &data,
    )
    .expect("write save0");
    if let Some(view) = scene.options.as_mut() {
        let rows = crate::logic::saves::slot_rows(&dir, &scene.assets);
        view.refresh_save_slots(rows.to_vec());
        let [l, t, r, b] = view.slot_row_rect(0, 800, 600).expect("строка save0");
        click_interface(&mut scene, &mut ctx, (l + r) / 2, (t + b) / 2);
    }
    let command = click_interface(&mut scene, &mut ctx, MODE2_OK_BUTTON.0, MODE2_OK_BUTTON.1);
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
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);

    // Режим 1: `Esc` закрывает меню, уровень живёт (прежнее поведение, не тронуто).
    scene.open_ingame_menu();
    let command = scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(
        scene.options.is_none(),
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
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    crate::logic::pol::world::ScriptWorld::end_game(&mut scene, true);
    assert_eq!(
        scene.debug_game_ended(),
        Some(true),
        "флаг «игра кончена» поднят победой"
    );
    assert!(
        scene.options.is_none(),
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

/// ⛔ **Залипший модификатор — отдельный дефект, найденный по следам бага 1**.
///
/// Модальный вопрос «выйти на уровень?» съедает ВСЕ клавиши, `Esc` включительно
/// ([`GameScene::pump_exit_question`]'s `_ => Some(SceneCmd::Continue)`). Пока защёлка
/// `Shift`а стояла НИЖЕ него, отпускание, случившееся при открытом вопросе, не доходило до
/// [`PressedKeys::set`] вовсе — и флаг оставался `true` навсегда. Сегодня это ломает вращение
/// камеры стрелками и `Shift`+колесо; вчера ломало ещё и цифры.
///
/// Обе стороны границы: до отпускания флаг обязан быть `true` (иначе тест доказывал бы
/// пустоту), после — `false`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shift_release_under_the_exit_question_does_not_stick() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    if walk_the_party_onto_a_crossing(&mut scene).is_none() {
        eprintln!("skip: h_house offered no reachable crossing hex");
        return;
    }
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);

    scene.on_event(key_event(KeyCode::ShiftLeft, true), &mut ctx);
    assert!(scene.pressed.shift, "`Shift` down latches");
    assert!(scene.held_keys.shift, "...in both arrays the port keeps");

    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    assert!(
        scene.exit_question.is_some(),
        "the party is on a crossing point, so `Enter` asks"
    );

    // Отпускание ПОД открытым вопросом -- именно то событие, которое пропадало.
    let swallowed = scene.on_event(key_event(KeyCode::ShiftLeft, false), &mut ctx);
    assert!(
        matches!(swallowed, SceneCmd::Continue),
        "the question still swallows the key -- the latch is what moved, not the modality"
    );
    assert!(
        !scene.pressed.shift,
        "a release the modal swallowed must still clear the modifier"
    );
    assert!(!scene.held_keys.shift);

    // Вопрос закрыт «нет» -- уровень тот же, а модификатор не залип.
    click_interface(&mut scene, &mut ctx, NO_BUTTON.0, NO_BUTTON.1);
    assert!(scene.exit_question.is_none());
    assert_eq!(scene.level_name, "h_house");
    assert!(!scene.pressed.shift);
}

/// [`key_n_selects_the_first_squad_member_and_a_single_member_squad_wraps_to_itself`]'s own doc:
/// the multi-member case.
///
/// The squad ARRIVES rather than being formed from the destination's own table, and it has to:
/// [ДАН] the two maps shipping three `team == "player"` rows each (`prison`, `cybercenter`,
/// `crate::logic::squad`'s own module doc) carry every one of those rows with an EMPTY phase
/// cell, so a level load seats none of them -- they are `spawnz(player)`/`spawnz(tony)` targets
/// belonging to `cybr_tony_act`/`prison_*_act` (`load_population`'s own doc). A multi-member
/// squad therefore reaches a map exactly the way the game delivers one: carried in through
/// [`Incoming`], the same path [`GameScene::go_through_exit`] takes. The names are
/// `cybercenter`'s own three, so the bodies are the ones that map really holds.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn multi_member_squads_key_n_cycle_wraps_after_the_last_one() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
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
    let mut scene = GameScene::load_arriving(
        Rc::new(Assets::new(base)),
        "cybercenter",
        incoming,
        &SystemConfig::default(),
        &mut ignore_load_progress,
    )
    .expect("cybercenter must load as an arrival destination");
    let member_count = scene
        .bodies()
        .filter(|(_, placement)| placement.team == squad::PLAYER_TEAM)
        .count();
    assert!(
        member_count >= 2,
        "the carried squad must reach cybercenter as selectable bodies ({member_count} found)"
    );
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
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

/// **L7-б (владелец, 2026-08-20): камера ОДНА на весь запуск и переезжает вместе с отрядом.**
///
/// У оригинала камеры «на карту» не бывает: объект `GraphPipe+60` собирается один раз в
/// конструкторе `Shell`, а стартовую позу (`sub_4B0FD0`) получает там же — у неё ровно два
/// вызывающих, и оба конструкторы.
/// Значит на второй карте «глазом», от которого поиск `sub_4939E0` отсчитывает сторону, служит
/// поза, оставшаяся от первой.
///
/// Тест ведёт НАСТОЯЩИЙ переход (`arrive_through_exit`, то же, что делает «да» на вопросе о
/// выходе) и требует двух вещей сразу:
///
/// * прибывшая камера стоит НЕ в стартовой позе движка — иначе карта завелась бы «с нуля»;
/// * сторона, с которой она встала, отсчитана целыми шагами по `22.5°` от азимута «из бойца на
///   ту точку, где камера осталась на прошлой карте» — то есть поиск действительно взял
///   приехавший глаз, а не что-нибудь своё.
///
/// ⛔ Второе утверждение — не украшение. Без него тест был бы зелёным и от простого «камера
/// куда-то делась»: рамка по точке входа, которую L7-б убрал, тоже не совпадала со стартовой
/// позой.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_camera_rides_to_the_next_map_instead_of_starting_it_over() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // Камеру уводим ЗАМЕТНО в сторону, чтобы приехавшую позу нельзя было спутать ни со
    // стартовой позой движка, ни с позой захода на `h_house`.
    scene.camera.place_at(CameraPose {
        position: glam::Vec3::new(-40.0, 60.0, 25.0),
        yaw_radians: 1.0,
        pitch_radians: -0.5,
    });
    let left_at = scene.camera.pose();

    let arrived = scene
        .arrive_through_exit(1, None)
        .expect("h_house's exit 1 leads to china_town, which ships a map");
    assert_eq!(arrived.level_name, "china_town");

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
