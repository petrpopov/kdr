//! YOLO «Не показывать бой ИИ с ИИ» (`port.yolo.hide_ai_brawl`).
//!
//! Стенд: police_dept с отрядом (как у `hidden_turn`), крестоносец (`crusader`) и полицейский (`police`) поставлены рядом с бойцом так, что он видит обоих; фракции враждуют друг с другом, крестоносцы отряду нейтральны. Тогда ходьба и выстрел крестоносца по полицейскому — бой ИИ с ИИ на виду у отряда.

use super::*;
use crate::core::config::YOLO_HIDE_AI_BRAWL_KEY;

const FRAME: std::time::Duration = std::time::Duration::from_millis(16);

/// Стенд боя ИИ с ИИ: номера тел.
struct Stage {
    scene: GameScene,
    squad: usize,
    crusader: usize,
    police: usize,
}

/// Гексы, до которых от `from` не больше `max` шагов, по возрастанию (шаги, номер).
fn hexes_around(scene: &GameScene, from: usize, min: u32, max: u32) -> Vec<usize> {
    let sealed = scene.world.sealed_grid.clone().expect("сетка карты");
    let field = crate::logic::path::PassField::compute(&sealed, from, |_| None);
    let mut hexes: Vec<(u32, usize)> = (0..sealed.hexes.len())
        .filter_map(|hex| field.distance(hex).map(|d| (d, hex)))
        .filter(|&(d, _)| (min..=max).contains(&d))
        .collect();
    hexes.sort_unstable();
    hexes.into_iter().map(|(_, hex)| hex).collect()
}

/// Свободен ли гекс от тел.
fn hex_free(scene: &GameScene, hex: usize) -> bool {
    !scene.bodies().any(|(_, placement)| placement.hex == hex)
}

/// police_dept: боец с запасом здоровья, крестоносец «aaron» и полицейский рядом с ним, в двух-трёх клетках от бойца; все трое видят друг друга.
fn brawl_stage(crusader_hostile_to_squad: bool) -> Stage {
    let mut scene = super::hidden_turn::police_dept_with_squad();
    let squad = a_squad_body_of(&scene);
    scene.body_mut(squad).health = Some(crate::logic::health::Health {
        current: 99_999,
        max: 99_999,
    });
    let find = |scene: &GameScene, sys_name: &str| {
        scene
            .bodies()
            .find(|(_, placement)| placement.sys_name == sys_name)
            .map(|(index, _)| index)
            .unwrap_or_else(|| panic!("на police_dept есть {sys_name}"))
    };
    let crusader = find(&scene, "aaron");
    let police = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "police" && placement.subteam == "police")
        .map(|(index, _)| index)
        .expect("на police_dept есть полицейский");
    scene.debug_set_relation("crusader", "police", alignment::Relation::Enemy);
    scene.debug_set_relation("police", "crusader", alignment::Relation::Enemy);
    let to_squad = if crusader_hostile_to_squad {
        alignment::Relation::Enemy
    } else {
        alignment::Relation::Neutral
    };
    scene.debug_set_relation("crusader", alignment::PLAYER_FACTION, to_squad);
    scene.debug_set_relation(alignment::PLAYER_FACTION, "crusader", to_squad);
    let squad_hex = scene.body(squad).hex;
    let crusader_hex = hexes_around(&scene, squad_hex, 3, 3)
        .into_iter()
        .find(|&hex| hex_free(&scene, hex))
        .expect("свободная клетка в трёх шагах от бойца");
    assert!(scene.debug_teleport_body(crusader, crusader_hex));
    let police_hex = hexes_around(&scene, crusader_hex, 2, 2)
        .into_iter()
        .find(|&hex| hex_free(&scene, hex) && hexes_around(&scene, squad_hex, 2, 4).contains(&hex))
        .expect("свободная клетка рядом с крестоносцем и бойцом");
    assert!(scene.debug_teleport_body(police, police_hex));
    scene.debug_face_toward(squad, crusader);
    scene.debug_face_toward(crusader, police);
    scene.debug_face_toward(police, crusader);
    scene.observe_squad_sight();
    // Камера как на ходу компьютера при поставляемых галочках скрытого движения (на ходу игрока маска 0 и камера не смотрит ничего).
    scene.turn.camera_mask = hidden_movement::CameraMask::for_computer_turn(0x3FF00);
    assert!(
        !scene.fog_hides_body(crusader) && !scene.fog_hides_body(police),
        "стенд: боец видит обоих"
    );
    assert!(
        scene.sees_any_matching(crusader, |other| other == police),
        "стенд: крестоносец видит полицейского"
    );
    assert!(
        scene.hostile_between(crusader, police),
        "стенд: крестоносец враждебен полиции"
    );
    Stage {
        scene,
        squad,
        crusader,
        police,
    }
}

/// Маршрут ходьбы `body` на `steps` клеток (дальняя достижимая клетка не дальше `steps`).
fn route_of(scene: &GameScene, body: usize, steps: u32) -> Vec<usize> {
    let sealed = scene.world.sealed_grid.clone().expect("сетка карты");
    let start = scene.body(body).hex;
    let field = crate::logic::path::PassField::compute(&sealed, start, |_| None);
    let target = (0..sealed.hexes.len())
        .filter(|&hex| hex_free(scene, hex) && field.distance(hex) == Some(steps))
        .min()
        .expect("клетка на нужном расстоянии");
    field.path_to(&sealed, target).expect("маршрут")
}

/// Крутит кадры, пока у `body` есть активность или хвост камеры; ответ — число кадров.
fn frames_until_idle(scene: &mut GameScene, body: usize) -> usize {
    let mut ctx = crate::testkit::ctx();
    let mut frames = 0;
    while scene.activity_of_body(body) && frames < 5000 {
        scene.tick(FRAME, &mut ctx);
        frames += 1;
    }
    frames
}

/// Ходьба крестоносца, который видит только полицию: с галкой — за кадр и без камеры, без галки — в реальном времени (стенд не вырожден).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn with_the_option_an_ai_walk_against_ai_ends_at_once_and_without_the_camera() {
    for option in [false, true] {
        set_test_flag(YOLO_HIDE_AI_BRAWL_KEY, Some(option));
        let Stage {
            mut scene,
            crusader,
            ..
        } = brawl_stage(false);
        let route = route_of(&scene, crusader, 5);
        scene.debug_drain_trace();
        assert!(scene.start_ai_move(crusader, &route), "ходьба начата");
        let follows = scene
            .movement
            .active
            .iter()
            .any(|walk| walk.index == crusader && walk.camera_follows);
        let frames = frames_until_idle(&mut scene, crusader);
        let focused = scene
            .debug_drain_trace()
            .iter()
            .any(|event| event.kind == "camera_focus" && event.target == Some(crusader));
        eprintln!("MEASURE walk option={option}: {frames} frames, camera={follows}/{focused}");
        if option {
            assert!(
                frames <= 2,
                "с галкой ходьба ИИ против ИИ проходит мгновенно, а шла {frames} кадров"
            );
            assert!(!follows && !focused, "с галкой камера за ходьбой не следит");
        } else {
            assert!(
                frames > 20,
                "без галки видимая ходьба идёт в реальном времени, а прошла за {frames} кадров"
            );
        }
    }
    set_test_flag(YOLO_HIDE_AI_BRAWL_KEY, None);
}

/// Выстрел крестоносца по полицейскому: с галкой — несколько кадров и без камеры, без галки — клипы в реальном времени.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn with_the_option_an_ai_shot_at_ai_ends_at_once_and_without_the_camera() {
    let mut measured = Vec::new();
    for option in [false, true] {
        set_test_flag(YOLO_HIDE_AI_BRAWL_KEY, Some(option));
        let Stage {
            mut scene,
            crusader,
            police,
            ..
        } = brawl_stage(false);
        scene.debug_set_current_mp(crusader, 999);
        assert!(scene.fire_between(crusader, police), "выстрел начат");
        let watched = scene
            .inflight
            .shot
            .as_ref()
            .is_some_and(|shot| shot.watched.is_some());
        let frames = frames_until_idle(&mut scene, crusader);
        eprintln!("MEASURE shot option={option}: {frames} frames, watched={watched}");
        assert_eq!(watched, !option, "камера смотрит выстрел только без галки");
        measured.push(frames);
    }
    set_test_flag(YOLO_HIDE_AI_BRAWL_KEY, None);
    let (off, on) = (measured[0], measured[1]);
    assert!(
        off > 20,
        "без галки выстрел виден и идёт по клипам: {off} кадров"
    );
    assert!(
        on <= 8,
        "с галкой выстрел ИИ по ИИ проходит за кадры, а шёл {on} (без галки {off})"
    );
}

/// Мир уже открыт камерой другого действия: скрытый залп всё равно не заказывает эффекты.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn ai_brawl_shot_presentation_is_hidden_even_when_the_world_is_drawn() {
    for option in [false, true] {
        set_test_flag(YOLO_HIDE_AI_BRAWL_KEY, Some(option));
        let Stage {
            mut scene,
            crusader,
            police,
            ..
        } = brawl_stage(false);
        scene.audio.effects.clear();
        scene.debug_set_current_mp(crusader, 999);
        assert!(scene.fire_between(crusader, police));
        let mut presented = false;
        // Тикаем саму активность, не форму скрытого движения: карта остаётся открыта.
        for _ in 0..300 {
            assert!(scene.world_is_drawn(), "стенд: карта открыта");
            scene.world.clock_seconds += FRAME.as_secs_f32();
            scene.advance_active_shot(FRAME.as_secs_f32());
            presented |= scene.take_shot_action().is_some() || !scene.audio.effects.is_empty();
            if scene.inflight.shot.is_none() {
                break;
            }
        }
        let trace = scene.debug_drain_trace();
        assert!(trace.iter().any(|event| event.kind == "shot_hit"));
        assert!(trace.iter().any(|event| event.kind == "shot_done"));
        assert_eq!(presented, !option, "показ залпа на открытой карте");
    }
    set_test_flag(YOLO_HIDE_AI_BRAWL_KEY, None);
}

/// Бросок рассчитывает посадку и взрыв, но не показывает клип, полёт и взрыв ИИ вне отряда.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn ai_brawl_grenade_presentation_is_hidden_even_when_the_world_is_drawn() {
    for option in [false, true] {
        set_test_flag(YOLO_HIDE_AI_BRAWL_KEY, Some(option));
        let Stage {
            mut scene,
            crusader,
            police,
            ..
        } = brawl_stage(false);
        let squad: Vec<_> = scene
            .body_numbers()
            .filter(|&body| scene.in_squad_word(body))
            .collect();
        for body in squad {
            scene.body_mut(body).position[0] += 100.0;
        }
        scene.audio.effects.clear();
        scene.debug_set_current_mp(crusader, 999);
        let hands = crate::logic::death::Group::Hands
            .range(scene.body(crusader).inventory.slot_count())
            .start;
        scene
            .body_mut(crusader)
            .inventory
            .place(hands, carried::Carried::Grenade("handy_grenade".to_owned()));
        assert!(scene.fire_between(crusader, police));
        assert_eq!(scene.inflight.throws[0].brawl_hidden, option);
        let mut presented = false;
        for _ in 0..600 {
            assert!(scene.world_is_drawn(), "стенд: карта открыта");
            scene.world.clock_seconds += FRAME.as_secs_f32();
            scene.advance_active_throw(FRAME.as_secs_f32());
            presented |= scene.take_throw_action().is_some()
                || !scene.grenade_flight_sprites().is_empty()
                || !scene.audio.effects.is_empty();
            if scene.inflight.throws.is_empty() {
                break;
            }
        }
        assert!(
            scene.inflight.last_flight.is_some(),
            "физика броска посчитана"
        );
        assert!(scene.inflight.last_blast.is_some(), "граната взорвалась");
        assert_eq!(presented, !option, "показ броска на открытой карте");
    }
    set_test_flag(YOLO_HIDE_AI_BRAWL_KEY, None);
}

/// Доворот перед атакой знает её цель, даже если проверка для бесцельной ходьбы отвечает «нет».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_ai_aim_turn_uses_its_attack_target_instead_of_the_walk_category() {
    set_test_flag(YOLO_HIDE_AI_BRAWL_KEY, Some(true));
    let Stage {
        mut scene,
        squad,
        crusader,
        police,
    } = brawl_stage(true);
    scene.debug_face_toward(crusader, squad);
    assert!(!scene.ai_brawl_hidden_walk(crusader));
    scene.debug_drain_trace();
    assert!(scene.start_ai_turn(crusader, police));
    scene.advance_camera_take();
    let trace = scene.debug_drain_trace();
    assert!(trace.iter().any(|event| event.kind == "ai_brawl_hidden"));
    assert!(!trace.iter().any(|event| event.kind == "camera_focus"));

    assert!(scene.start_ai_turn(crusader, squad));
    assert!(!scene
        .debug_drain_trace()
        .iter()
        .any(|event| event.kind == "ai_brawl_hidden"));
    set_test_flag(YOLO_HIDE_AI_BRAWL_KEY, None);
}

/// Действия против отряда показываются и с галкой: крестоносец, враждебный отряду и видящий бойца, идёт и стреляет в реальном времени, камера следит.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn with_the_option_actions_against_the_squad_are_still_shown() {
    set_test_flag(YOLO_HIDE_AI_BRAWL_KEY, Some(true));
    // Ходьба: среди тех, кого видит крестоносец, есть боец отряда.
    let Stage {
        mut scene,
        squad,
        crusader,
        ..
    } = brawl_stage(true);
    scene.debug_face_toward(crusader, squad);
    assert!(
        scene.sees_any_matching(crusader, |other| other == squad),
        "стенд: крестоносец видит бойца"
    );
    let route = route_of(&scene, crusader, 5);
    assert!(scene.start_ai_move(crusader, &route));
    let walk_frames = frames_until_idle(&mut scene, crusader);
    // Выстрел по бойцу.
    let Stage {
        mut scene,
        squad,
        crusader,
        ..
    } = brawl_stage(true);
    scene.debug_face_toward(crusader, squad);
    scene.debug_set_current_mp(crusader, 999);
    assert!(
        scene.fire_between(crusader, squad),
        "выстрел по бойцу начат"
    );
    let watched = scene
        .inflight
        .shot
        .as_ref()
        .is_some_and(|shot| shot.watched.is_some());
    let shot_frames = frames_until_idle(&mut scene, crusader);
    set_test_flag(YOLO_HIDE_AI_BRAWL_KEY, None);
    eprintln!("MEASURE against the squad: walk {walk_frames}, shot {shot_frames} frames");
    assert!(
        walk_frames > 20,
        "ходьба врага, видящего отряд, показывается: {walk_frames} кадров"
    );
    assert!(watched, "камера смотрит выстрел по бойцу");
    assert!(
        shot_frames > 20,
        "выстрел по бойцу показывается: {shot_frames} кадров"
    );
}

/// Сдаёт ход и крутит кадры, пока он не вернётся игроку; ответ — число кадров и число скрытых галкой действий.
fn play_ai_turn(scene: &mut GameScene) -> (usize, usize) {
    let mut ctx = crate::testkit::ctx();
    scene.debug_end_turn();
    scene.debug_drain_trace();
    let mut left_player = scene.current_turn_side() != Some(turn::Side::Player);
    let mut frames = 0;
    let mut hidden = 0;
    while frames < 40_000 {
        scene.tick(FRAME, &mut ctx);
        frames += 1;
        hidden += scene
            .debug_drain_trace()
            .iter()
            .filter(|event| event.kind == "ai_brawl_hidden")
            .count();
        if scene.current_turn_side() != Some(turn::Side::Player) {
            left_player = true;
        } else if left_player {
            break;
        }
    }
    (frames, hidden)
}

/// Два хода ИИ на стенде боя ИИ с ИИ: с галкой бой скрыт хоть раз и ходы короче. Исход с галкой может отличаться от показанного:
/// у движка он сам зависит от времени (пуля очереди вылетает до или после прилёта предыдущей; ответный выстрел отряда идёт параллельно
/// с ходьбой ИИ) — тот же исход, что у невидимых тел. Решение владельца 2026-10-20: так и оставить (KNOWN_DIVERGENCES.md).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn with_the_option_ai_turns_with_a_brawl_are_shorter() {
    let mut runs = Vec::new();
    for option in [false, true] {
        set_test_flag(YOLO_HIDE_AI_BRAWL_KEY, Some(option));
        let Stage {
            mut scene,
            crusader,
            police,
            ..
        } = brawl_stage(false);
        // Ещё по бойцу каждой стороны рядом, чтобы бой был и шёл не одним выстрелом.
        let second_crusader = scene
            .bodies()
            .find(|(_, placement)| placement.sys_name == "rocky")
            .map(|(index, _)| index)
            .expect("rocky");
        let near = scene.body(crusader).hex;
        let spot = hexes_around(&scene, near, 1, 1)
            .into_iter()
            .find(|&hex| hex_free(&scene, hex))
            .expect("клетка рядом");
        assert!(scene.debug_teleport_body(second_crusader, spot));
        scene.debug_face_toward(second_crusader, police);
        scene.observe_squad_sight();
        let mut total = (0, 0);
        for _ in 0..2 {
            let (frames, hidden) = play_ai_turn(&mut scene);
            total = (total.0 + frames, total.1 + hidden);
        }
        eprintln!(
            "MEASURE turns option={option}: {} frames, {} hidden actions",
            total.0, total.1
        );
        runs.push(total);
    }
    set_test_flag(YOLO_HIDE_AI_BRAWL_KEY, None);
    let (off_frames, off_hidden) = &runs[0];
    let (on_frames, on_hidden) = &runs[1];
    assert_eq!(*off_hidden, 0, "без галки ничего не скрыто");
    assert!(
        *on_hidden > 0,
        "с галкой бой ИИ с ИИ на стенде скрыт хоть раз"
    );
    assert!(
        on_frames < off_frames,
        "с галкой ходы короче: {on_frames} против {off_frames} кадров"
    );
}
