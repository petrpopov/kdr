//! Тесты хода ИИ в тумане войны: как быстро он идёт, куда смотрит камера, что рисуется.
//!
//! Устройство оригинала — `docs/spec-ai-turn-fog.md`: мувер `sub_4507D0` проходит путь за кадр, если тело не нарисовано или мир не рисуется; камера (`sub_52AA30`) берёт только нарисованное тело; занавес опускается насосом форм СЛЕДУЮЩЕГО кадра.

use super::*;

const FRAME: std::time::Duration = std::time::Duration::from_millis(16);

/// Сдаёт ход и крутит кадры по 16 мс, пока ход не вернётся игроку. После каждого кадра зовёт `after_frame` с событиями трассы этого кадра; ответ — число кадров.
fn play_the_ai_turn(
    scene: &mut GameScene,
    mut after_frame: impl FnMut(&mut GameScene, &[TraceEvent]),
) -> usize {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.debug_end_turn();
    scene.debug_drain_trace();
    let mut left_player = scene.current_turn_side() != Some(turn::Side::Player);
    let mut frames = 0;
    while frames < 30_000 {
        scene.tick(FRAME, &mut ctx);
        frames += 1;
        let events = scene.debug_drain_trace();
        after_frame(scene, &events);
        if scene.current_turn_side() != Some(turn::Side::Player) {
            left_player = true;
        } else if left_player {
            break;
        }
    }
    frames
}

/// Все ли галочки скрытого движения включены, как в поставляемой установке: слово `0x3FF00` (десять битов, [`hidden_movement::checkboxes`]).
fn the_default_checkboxes_are_on(scene: &GameScene) {
    assert_eq!(
        scene.turn.hidden_movement_checkboxes, 0x3FF00,
        "тест меряет поставляемые умолчания"
    );
}

/// china_town, враги и мирные, в начале игры отряда на карте нет и никого не видно: ход ИИ проходит за секунды даже при поставляемых галочках — `sub_4507D0` проходит путь невидимого тела за кадр, камера невидимого не берёт (`sub_52AA30`). Прежний порт крутил ход в реальном времени (~6500 кадров по 16 мс, 105 с), пока не включал «догоняющие» шаги, которых у оригинала нет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_ai_turn_nobody_sees_plays_in_seconds_at_the_default_checkboxes() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    the_default_checkboxes_are_on(&scene);
    let frames = play_the_ai_turn(&mut scene, |_, _| {});
    eprintln!("MEASURE default checkboxes: {frames} frames");
    assert!(
        frames < 300,
        "ход ИИ, в котором никого не видно, занял {frames} кадров по 16 мс (оригинал: секунды)"
    );
}

/// Каждая ходьба невидимого тела кончается в том же кадре, где началась: мувер проходит весь остаток пути за кадр (`sub_450130`), когда тело не нарисовано ({ДИЗ 0x450841..0x450872}).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_walk_of_an_unseen_body_ends_in_the_frame_it_starts() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let mut walks = 0;
    let mut survivors = Vec::new();
    // Очередь реакции (`ReactionDrv`, `sub_5BFE50`) ест кадр мувера ДО продвижения: если на конец прошлого кадра реакторы ещё стреляли в ходока, в этом кадре не двигается никто, и начатая в нём ходьба законно ждёт следующего — по `dt` она не идёт. На china_town так бывает, когда дрон замечает синдикат посреди пути и тут же переснимает ход.
    let mut reaction_pending = false;
    play_the_ai_turn(&mut scene, |scene, events| {
        let reaction_held_the_mover = reaction_pending;
        reaction_pending = scene.movement.reaction.is_some();
        for event in events.iter().filter(|event| event.kind == "walk_start") {
            let Some(body) = event.actor else { continue };
            walks += 1;
            let seen = scene.sighting.drawn_marks.contains(&body);
            if !seen
                && !reaction_held_the_mover
                && scene.movement.active.iter().any(|walk| walk.index == body)
            {
                survivors.push(body);
            }
        }
    });
    assert!(
        walks > 10,
        "china_town должна дать десятки ходьб ИИ (получено {walks})"
    );
    assert!(
        survivors.is_empty(),
        "ходьба невидимых тел {survivors:?} пережила кадр старта — идёт по `dt`, а не за кадр"
    );
}

/// Камера не летит к невидимым: за весь ход ИИ ни одного наведения на тело, которое туман скрывает (`sub_52AA30`: невидимое тело камеру не трогает, `0x52AAEF`). На china_town отряда нет вовсе, так что наведений не должно быть никаких. Прежний порт гнал камеру к КАЖДОМУ ходоку (`camera=follows`, 224 раза в живом логе).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_camera_never_flies_to_a_body_the_fog_hides() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let mut focuses = Vec::new();
    let mut requests = 0;
    play_the_ai_turn(&mut scene, |_, events| {
        for event in events {
            match event.kind.as_str() {
                "camera_focus" => focuses.push(event.target),
                "camera_curtain" => requests += 1,
                _ => {}
            }
        }
    });
    assert!(
        focuses.is_empty() && requests == 0,
        "камера наводилась на невидимых: {focuses:?}, просьб к занавесу: {requests}"
    );
}

/// Мерцания нет: пока ходит ИИ, в наборе «нарисовано» нет ни одного тела, которого не видит ни один боец отряда. Прежняя камера вставляла цель в этот набор, а кадровое наблюдение тут же стирало её — тело мигало.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_body_nobody_sees_is_never_in_the_drawn_set_during_the_ai_turn() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let mut offenders = Vec::new();
    play_the_ai_turn(&mut scene, |scene, _| {
        if scene.current_turn_side() == Some(turn::Side::Player) {
            return;
        }
        let squad: Vec<usize> = scene
            .bodies()
            .filter(|(_, placement)| placement.team == squad::PLAYER_TEAM)
            .map(|(index, _)| index)
            .collect();
        for &marked in &scene.sighting.drawn_marks {
            let seen = squad.iter().any(|&member| {
                scene
                    .visible_bodies(member)
                    .is_some_and(|seen| seen.contains(&marked))
            });
            if !seen {
                offenders.push(marked);
            }
        }
    });
    assert!(
        offenders.is_empty(),
        "нарисованными помечены тела, которых никто не видит: {offenders:?}"
    );
}

/// Ставит `body` (ИИ, нарисованное) на путь `distance` гексов и запускает ходьбу ИИ так, как её строит узел: слово `MASK_MOVE`, камера по маске хода компьютера. `None` — не нашлось маршрута.
fn start_a_drawn_ai_walk(scene: &mut GameScene, distance_at_least: u32) -> Option<usize> {
    let sealed = scene.world.sealed_grid.clone()?;
    let (body, start_hex) = scene
        .bodies()
        .find(|(_, placement)| {
            placement.section == Section::People
                && placement.movement.is_some()
                && placement.walk_speed.is_some()
                && placement.team != squad::PLAYER_TEAM
                && turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
        })
        .map(|(index, placement)| (index, placement.hex))?;
    let field = crate::logic::path::PassField::compute(&sealed, start_hex, |_| None);
    let target_hex = (0..sealed.hexes.len())
        .filter(|&hex| field.distance(hex).is_some_and(|d| d <= 8))
        .max_by_key(|&hex| (field.distance(hex), hex))?;
    if field.distance(target_hex)? < distance_at_least {
        return None;
    }
    let route = field.path_to(&sealed, target_hex)?;
    scene.turn.camera_mask = hidden_movement::CameraMask::for_computer_turn(0x3FF00);
    scene.sighting.drawn_marks.insert(body);
    scene.start_ai_move(body, &route).then_some(body)
}

/// Порядок кадра: активность ВИДИМОГО тела построена при поднятом занавесе — в этом кадре мир не рисуется, и мувер проходит путь мгновенно (камера лишь просит занавес); в следующем кадре насос форм опускает занавес и мир рисуется ({ДИЗ 0x403879, 0x403894, 0x5571B0..0x5571DD}).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_drawn_body_that_starts_walking_under_a_raised_curtain_walks_at_once_and_the_curtain_falls_next_frame(
) {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    // Ход компьютера уже идёт: занавес поднят, мир не рисуется.
    scene.ui.forms.enter_hm(2, &mut scene.ui.screens);
    assert!(!scene.world_is_drawn(), "занавес поднят");
    let Some(body) = start_a_drawn_ai_walk(&mut scene, 3) else {
        eprintln!("skip: china_town offered no AI walk");
        return;
    };
    assert!(scene.movement.active.iter().any(|walk| walk.index == body));

    scene.debug_drain_trace();
    scene.tick(FRAME, &mut ctx);
    assert!(
        !scene.movement.active.iter().any(|walk| walk.index == body),
        "кадр постройки: мир ещё не рисуется, ходьба проходит мгновенно"
    );
    assert!(
        !scene.world_is_drawn(),
        "в кадре постройки занавес ещё поднят: просьба камеры исполнится насосом следующего кадра"
    );
    let events = scene.debug_drain_trace();
    assert!(
        events
            .iter()
            .any(|event| event.kind == "camera_curtain" && event.data.contains("taking=true")),
        "камера нарисованного тела просит занавес вниз в кадре первого Update: {events:?}"
    );
    scene.tick(FRAME, &mut ctx);
    assert!(
        scene.world_is_drawn(),
        "следующий кадр: насос форм опустил занавес, мир рисуется"
    );
}

/// Живая ходьба: занавес уже опущен (предыдущий take), тело нарисовано — ходьба длится много кадров, а камера наводится на тело каждые 0,2 с.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_drawn_body_walks_in_real_time_under_a_lowered_curtain_with_the_camera_following() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.ui.forms.enter_hm(2, &mut scene.ui.screens);
    // Предыдущая показанная активность: форма просит мир, насос его даёт.
    scene.ui.forms.set_camera_take(true);
    scene.tick(FRAME, &mut ctx);
    assert!(scene.world_is_drawn(), "занавес опущен предыдущим take");
    let Some(body) = start_a_drawn_ai_walk(&mut scene, 4) else {
        eprintln!("skip: china_town offered no AI walk");
        return;
    };
    scene.debug_drain_trace();
    let mut frames = 0;
    let mut focus_times = Vec::new();
    while scene.movement.active.iter().any(|walk| walk.index == body) && frames < 3000 {
        scene.tick(FRAME, &mut ctx);
        frames += 1;
        for event in scene.debug_drain_trace() {
            if event.kind == "camera_focus" && event.target == Some(body) {
                focus_times.push(event.seconds);
            }
        }
    }
    assert!(
        frames > 20,
        "нарисованная ходьба под опущенным занавесом идёт по `dt`, а прошла за {frames} кадров"
    );
    assert!(
        focus_times.len() >= 3,
        "камера обязана наводиться на идущее тело: {focus_times:?}"
    );
    for pair in focus_times.windows(2) {
        let gap = pair[1] - pair[0];
        assert!(
            (0.19..0.25).contains(&gap),
            "наведения идут раз в 0.2 с, а между {pair:?} {gap}"
        );
    }
}

/// Стенд боя: отряд из h_house приезжает на police_dept, где враг стоит у площадки (так игра доставляет тело игрока; та же сборка, что у `an_enemy_turn_shoots_the_player`). Вступительная катсцена выключена.
pub(super) fn police_dept_with_squad() -> GameScene {
    install_triggerless_campaign();
    pin_level_rng("police_dept");
    let from = real_h_house();
    let base = game_dir();
    GameScene::open(
        Rc::new(Assets::new(base)),
        LoadRequest::new(LevelSource::Name("police_dept"))
            .incoming(Incoming {
                combat_flag: None,
                squad: from.squad().clone(),
                landing_point: Some(1),
                camera_pose: None,
                rng: None,
                maps: None,
                purse: None,
                handbook: None,
            })
            .config(&SystemConfig::default())
            .progress(&mut ignore_load_progress),
    )
    .expect("police_dept must load as an arrival destination")
}

/// Выстрел из тумана (сценарий «враг в тумане стреляет по бойцу»): цель — боец отряда, он нарисован всегда, так что камера берёт ЦЕЛЬ (`sub_52AD60`, `{ДИЗ 0x52AD91}`) и просит занавес; пока идёт выстрел, стрелок остаётся скрытым туманом (не нарисован), а пули летят с трассером (полёт > 0) — «стрельба из пустоты».
/// Прежний порт опускал занавес в кадре постройки без проверки видимости, а при невидимой цели камера всё равно ехала.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shot_from_the_fog_shows_the_target_and_the_tracers_but_not_the_shooter() {
    let mut scene = police_dept_with_squad();
    let squad: Vec<usize> = scene
        .bodies()
        .filter(|(_, placement)| placement.team == squad::PLAYER_TEAM)
        .map(|(index, _)| index)
        .collect();
    assert!(!squad.is_empty(), "стенд обязан доставить отряд");
    // Тест про камеру и туман, а не про урон: боец приезжает с 3 hp, и стоит сдвинуться жребию стороны ИИ (машины `patroltech` тоже тянут генератор, когда выбирают точку), как первая же очередь убивает его до выстрела из тумана.
    for &body in &squad {
        scene.body_mut(body).health = Some(crate::logic::health::Health {
            current: 99_999,
            max: 99_999,
        });
    }

    /// Выстрел, который тест ведёт кадр за кадром.
    struct Tracked {
        shooter: usize,
        target: usize,
        asked_for_the_world: bool,
        world_shown: bool,
        flew: bool,
        shooter_drawn: bool,
        take_on_target: bool,
    }
    let mut tracked: Option<Tracked> = None;
    let mut finished: Vec<(Tracked, bool)> = Vec::new();
    for _round in 0..8 {
        play_the_ai_turn(&mut scene, |scene, events| {
            for event in events {
                match event.kind.as_str() {
                    "shot_start" => {
                        let (Some(shooter), Some(target)) = (event.actor, event.target) else {
                            continue;
                        };
                        // Интересен выстрел, где стрелок скрыт, а цель — боец отряда.
                        if tracked.is_none()
                            && squad.contains(&target)
                            && scene.fog_hides_body(shooter)
                        {
                            tracked = Some(Tracked {
                                shooter,
                                target,
                                asked_for_the_world: false,
                                world_shown: false,
                                flew: false,
                                shooter_drawn: false,
                                take_on_target: false,
                            });
                        }
                    }
                    "camera_curtain" => {
                        if let Some(shot) = tracked.as_mut() {
                            if event.actor == Some(shot.target)
                                && event.target == Some(shot.shooter)
                                && event.data.contains("taking=true")
                            {
                                shot.asked_for_the_world = true;
                            }
                        }
                    }
                    "shot_done" => {
                        if let Some(shot) =
                            tracked.take_if(|shot| Some(shot.shooter) == event.actor)
                        {
                            let fired = event.data.contains("fired=true");
                            finished.push((shot, fired));
                        }
                    }
                    _ => {}
                }
            }
            if let Some(shot) = tracked.as_mut() {
                shot.take_on_target |= scene
                    .rig
                    .takes
                    .iter()
                    .any(|take| take.target() == shot.target && take.owner() == shot.shooter);
                shot.shooter_drawn |= !scene.fog_hides_body(shot.shooter);
                shot.world_shown |= scene.world_is_drawn();
                let clock = scene.world.clock_seconds;
                if scene.world_is_drawn()
                    && scene.inflight.shot.as_ref().is_some_and(|active| {
                        active
                            .activity
                            .manager
                            .in_flight
                            .iter()
                            .any(|hit| hit.arrive_at > clock + 0.001)
                    })
                {
                    shot.flew = true;
                }
            }
        });
        if finished.iter().any(|(_, fired)| *fired) {
            break;
        }
    }
    let Some((shot, _)) = finished.iter().find(|(_, fired)| *fired) else {
        panic!(
            "враг из тумана ни разу не выстрелил по отряду: {} выстрелов без попыток",
            finished.len()
        );
    };
    assert!(
        shot.take_on_target,
        "камера выстрела обязана взять ЦЕЛЬ ({}): стрелок ({}) не нарисован",
        shot.target, shot.shooter
    );
    assert!(
        shot.asked_for_the_world,
        "цель нарисована — take просит занавес вниз"
    );
    assert!(shot.world_shown, "мир показан на время выстрела");
    assert!(
        !shot.shooter_drawn,
        "стрелок из тумана не рисуется ни в одном кадре выстрела"
    );
    assert!(
        shot.flew,
        "пуля при показанном мире летит (трассер, полёт > 0)"
    );
}

/// Невидимый враг идёт мгновенно (занавес поднят), и `OpponentViewDrv` (враг увидел бойца) останавливает ходьбу на первом гексе обзора в том же кадре ({ДИЗ 0x450169} `controller.slot3` внутри цикла `sub_450130`, цепочка драйверов на каждом гексе).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_unseen_enemys_instant_walk_stops_on_the_first_hex_where_it_sees_the_squad() {
    let mut scene = police_dept_with_squad();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let sealed = scene
        .world
        .sealed_grid
        .clone()
        .expect("police_dept has a hex grid");
    let squad_body = scene
        .bodies()
        .find(|(_, placement)| placement.team == squad::PLAYER_TEAM)
        .map(|(index, _)| index)
        .expect("the squad arrived");
    let goal = scene.body(squad_body).hex;
    scene.turn.camera_mask = hidden_movement::CameraMask::for_computer_turn(0x3FF00);
    scene.ui.forms.enter_hm(2, &mut scene.ui.screens);
    assert!(!scene.world_is_drawn(), "занавес поднят: мир не рисуется");

    let enemies: Vec<(usize, usize)> = scene
        .bodies()
        .filter(|(_, placement)| {
            placement.section == Section::People
                && placement.movement.is_some()
                && placement.walk_speed.is_some()
                && turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
        })
        .map(|(index, placement)| (index, placement.hex))
        .collect();
    let mut proven = 0;
    for (enemy, start) in enemies {
        if !scene.fog_hides_body(enemy) {
            continue;
        }
        let field = crate::logic::path::PassField::compute(&sealed, start, |_| None);
        let Some(route) = field.path_to(&sealed, goal) else {
            continue;
        };
        // До бойца, не вплотную: гекс перед ним.
        let route: Vec<usize> = route.iter().copied().filter(|&hex| hex != goal).collect();
        if route.len() < 6 {
            continue;
        }
        scene.sighting.drawn_marks.remove(&enemy);
        if !scene.start_ai_move(enemy, &route) {
            continue;
        }
        scene.tick(FRAME, &mut ctx);
        assert!(
            !scene.movement.active.iter().any(|walk| walk.index == enemy),
            "ходьба невидимого тела кончилась в кадре старта"
        );
        let stopped_at = scene.body(enemy).hex;
        let sees_squad = scene
            .visible_bodies(enemy)
            .is_some_and(|seen| seen.contains(&squad_body));
        if stopped_at != *route.last().expect("route is not empty") && sees_squad {
            // Остановился на гексе, где увидел бойца: флаг «нарисован» сидит ровно на том, видит ли его отряд там, где он встал.
            assert_eq!(
                scene.sighting.drawn_marks.contains(&enemy),
                scene.squad_sees_body(enemy),
                "флаг тумана следует за видимостью на гексе остановки"
            );
            proven += 1;
            break;
        }
    }
    assert!(
        proven > 0,
        "нашёлся ли хоть один враг, чей мгновенный путь к бойцу оборвался на первом гексе обзора?"
    );
}

/// Видимость пересчитывается на КАЖДОМ гексе мгновенного прохода (`UpdateVisMapDrv`, бит `2` слова ходьбы, {ДИЗ 0x450169}): невидимый враг, пересёкший обзор бойца посреди пути и ушедший из него, оставляет след — его уже ВИДЕЛИ (память «замечен», значок врага), хотя в начале и в конце кадра отряд его не видит. Кадровое наблюдение по конечной позиции этого не поймало бы.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_unseen_walker_that_crosses_the_squads_view_mid_walk_is_noticed_on_the_entry_hex() {
    let mut scene = police_dept_with_squad();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let sealed = scene
        .world
        .sealed_grid
        .clone()
        .expect("police_dept has a hex grid");
    let squad_hex = scene
        .bodies()
        .find(|(_, placement)| placement.team == squad::PLAYER_TEAM)
        .map(|(_, placement)| placement.hex)
        .expect("the squad arrived");
    scene.turn.camera_mask = hidden_movement::CameraMask::for_computer_turn(0x3FF00);
    scene.ui.forms.enter_hm(2, &mut scene.ui.screens);

    let enemies: Vec<(usize, usize, [f32; 3])> = scene
        .bodies()
        .filter(|(_, placement)| {
            placement.section == Section::People
                && placement.movement.is_some()
                && placement.walk_speed.is_some()
                && turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
        })
        .map(|(index, placement)| (index, placement.hex, placement.position))
        .collect();
    let mut found = None;
    'search: for (enemy, start, start_position) in enemies {
        if scene.squad_sees_body(enemy) {
            continue;
        }
        let field = crate::logic::path::PassField::compute(&sealed, start, |_| None);
        // Цели «за бойцом»: точка на продолжении линии враг → боец, на разном удалении.
        let squad_center = sealed.hexes[squad_hex].center;
        let enemy_center = sealed.hexes[start].center;
        for beyond in [0.2f32, 0.5, 0.8, 1.1, 1.5] {
            let aim = [
                squad_center[0] + (squad_center[0] - enemy_center[0]) * beyond,
                squad_center[1] + (squad_center[1] - enemy_center[1]) * beyond,
            ];
            let Some(goal) = sealed.world_to_hex(aim[0], aim[1]) else {
                continue;
            };
            if field.distance(goal).is_none() {
                continue;
            }
            let Some(route) = field.path_to(&sealed, goal) else {
                continue;
            };
            // Какие гексы маршрута отряд видит: тело ставится на гекс и спрашивается обзор.
            let mut seen = Vec::new();
            for &hex in &route {
                let center = sealed.hexes[hex].center;
                let placement = scene.body_mut(enemy);
                placement.hex = hex;
                placement.position = center;
                seen.push(scene.squad_sees_body(enemy));
            }
            let placement = scene.body_mut(enemy);
            placement.hex = start;
            placement.position = start_position;
            let first = seen.iter().position(|&flag| flag);
            let last = seen.iter().rposition(|&flag| flag);
            if let (Some(first), Some(last)) = (first, last) {
                if first > 0 && last + 1 < seen.len() && !seen[seen.len() - 1] {
                    found = Some((enemy, route));
                    break 'search;
                }
            }
        }
    }
    let Some((enemy, route)) = found else {
        panic!("на police_dept нет невидимого врага с путём сквозь обзор отряда");
    };
    assert!(!scene.sighting.ever_seen.contains(&enemy));
    assert!(scene.fog_hides_body(enemy));
    assert!(
        scene.start_move_along(enemy, &route, activity::MASK_MOVE_SCRIPT),
        "скриптовая ходьба (не прерывается замеченным врагом) стартует"
    );
    scene.tick(FRAME, &mut ctx);
    assert!(
        !scene.movement.active.iter().any(|walk| walk.index == enemy),
        "путь пройден за кадр"
    );
    assert!(
        scene.sighting.ever_seen.contains(&enemy),
        "враг пересёк обзор отряда мгновенным путём: на гексе входа он стал замеченным"
    );
    assert!(
        scene.sighting.enemy_icon_roster.contains(&enemy),
        "и его значок зажёгся в том же кадре"
    );
}

/// Ставит повороту первого ИИ-тела с ходом на 150 градусов от текущего курса; `(тело, цель)`.
fn queue_a_big_ai_turn(scene: &mut GameScene) -> (usize, f32) {
    let body = scene
        .bodies()
        .find(|(_, placement)| {
            placement.section == Section::People
                && turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
        })
        .map(|(index, _)| index)
        .expect("china_town places AI people");
    let target = scene.body(body).facing_degrees.to_radians() + 150.0f32.to_radians();
    assert!(scene.queue_rotation(body, target, activity::MASK_ROTATE_AIM));
    (body, target)
}

/// Поворот на месте мгновенен у ненарисованного тела и под занавесом — курс ставится сразу, конец = `now` ({ДИЗ 0x4492B9..0x4492DA} `sub_4492B0`: `+0x249`, `+0x248`, `byte_70BC94`); видимого при опущенном занавесе — по `step_turn`, как раньше.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_turn_in_place_is_instant_for_an_unseen_body_and_under_the_curtain_but_animated_for_a_seen_one()
{
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    // 1. Невидимое тело, мир рисуется: за один тик.
    assert!(scene.world_is_drawn());
    let (body, _) = queue_a_big_ai_turn(&mut scene);
    assert!(scene.fog_hides_body(body));
    scene.advance_active_rotation(1.0 / 60.0);
    assert!(
        scene.turn.active_rotation.is_none(),
        "невидимое тело разворачивается за один тик"
    );

    // 2. Нарисованное тело, мир рисуется: идёт по `dt`.
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let (body, _) = queue_a_big_ai_turn(&mut scene);
    scene.sighting.drawn_marks.insert(body);
    scene.advance_active_rotation(1.0 / 60.0);
    assert!(
        scene.turn.active_rotation.is_some(),
        "нарисованное тело при мире на экране поворачивается по `step_turn`, не мгновенно"
    );
    let mut ticks = 1;
    while scene.turn.active_rotation.is_some() && ticks < 10_000 {
        scene.advance_active_rotation(1.0 / 60.0);
        ticks += 1;
    }
    assert!(ticks > 5, "поворот на 150 градусов занял {ticks} тиков");

    // 3. Нарисованное тело под занавесом: мгновенно.
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    scene.ui.forms.enter_hm(2, &mut scene.ui.screens);
    let (body, _) = queue_a_big_ai_turn(&mut scene);
    scene.sighting.drawn_marks.insert(body);
    scene.advance_active_rotation(1.0 / 60.0);
    assert!(
        scene.turn.active_rotation.is_none(),
        "под занавесом (`byte_70BC94 == 0`) поворот видимого тела тоже мгновенен"
    );
}

/// Видимое (нарисованное), но внеэкранное тело поворачивается мгновенно, как невидимое: `+0x248` (`sub_4AF970`, ящик тела против пирамиды камеры) обнулён, а `sub_4492B0` читает его вместе с `+0x249` и `byte_70BC94`. Тот же поворот при камере НАД телом идёт по `step_turn`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_turn_of_a_drawn_body_outside_the_camera_frustum_is_instant() {
    for (pitch, instant) in [(-89.0, false), (80.0, true)] {
        let Some(mut scene) = china_town_for_vehicles() else {
            return;
        };
        let (body, _) = queue_a_big_ai_turn(&mut scene);
        scene.sighting.drawn_marks.insert(body);
        scene.input.frame_size = (1280, 720);
        let at = scene.body(body).position;
        scene.set_camera_pose([at[0], at[1], at[2] + 20.0, 0.0, pitch]);
        assert_eq!(scene.body_in_frame(body), !instant, "pitch {pitch}");
        scene.advance_active_rotation(1.0 / 60.0);
        assert_eq!(
            scene.turn.active_rotation.is_none(),
            instant,
            "камера под углом {pitch}: поворот видимого тела {}",
            if instant {
                "мгновенен"
            } else {
                "идёт по кадрам"
            }
        );
    }
}

/// Опускает занавес предыдущим take и возвращает кадровый контекст сцены: мир рисуется.
fn lower_the_curtain(scene: &mut GameScene, ctx: &mut SceneCtx<'_>) {
    scene.ui.forms.enter_hm(2, &mut scene.ui.screens);
    scene.ui.forms.set_camera_take(true);
    scene.tick(FRAME, ctx);
    assert!(scene.world_is_drawn(), "занавес опущен");
}

/// Сколько секунд после конца ходьбы тела `body` его активность ещё «занята» (хвост объектов слежения), считая кадрами по 16 мс; `None` — конец ходьбы не наступил за отведённое.
fn seconds_the_activity_lingers_after_the_walk(
    scene: &mut GameScene,
    ctx: &mut SceneCtx<'_>,
    body: usize,
    mut every_frame: impl FnMut(&mut GameScene),
) -> Option<f32> {
    let mut frames = 0;
    while scene.movement.active.iter().any(|walk| walk.index == body) {
        scene.tick(FRAME, ctx);
        every_frame(scene);
        frames += 1;
        if frames > 6000 {
            return None;
        }
    }
    let ended_at = scene.world.clock_seconds;
    let mut guard = 0;
    while scene.activity_of_body(body) && guard < 1000 {
        scene.tick(FRAME, ctx);
        every_frame(scene);
        guard += 1;
    }
    Some(scene.world.clock_seconds - ended_at)
}

/// `DamageTake` (бит маски `0x80`, слот 3, `sub_52A970`/`sub_52FE20`): смерть НАРИСОВАННОГО тела, пришедшая до первого `Update` обёртки, наводит камеру на место смерти (один раз), просит мир и держит активность ещё 0,3 с после её конца (`[0x685650]`). Без события активность отпускается в первом же кадре.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_death_of_a_drawn_body_before_the_first_update_focuses_once_and_holds_the_activity_a_third_of_a_second(
) {
    let run = |kill: bool| -> (f32, Vec<String>) {
        let Some(mut scene) = china_town_for_vehicles() else {
            return (0.0, Vec::new());
        };
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = silent_ctx(&sound, &text);
        // Занавес поднят: ходьба невидимого тела пройдёт за кадр. Маска `0x80`: только обёртка `DamageTake`, объекта слежения нет.
        scene.ui.forms.enter_hm(2, &mut scene.ui.screens);
        let Some(walker) = start_a_drawn_ai_walk(&mut scene, 4) else {
            return (0.0, Vec::new());
        };
        scene.sighting.drawn_marks.remove(&walker);
        scene.turn.camera_mask = hidden_movement::CameraMask(0x80);
        scene.rig.takes.clear();
        scene.rig.damage_takes.clear();
        scene.build_damage_take(walker);
        if kill {
            let victim = scene
                .bodies()
                .map(|(index, _)| index)
                .find(|&index| index != walker && !scene.is_gone(index))
                .expect("china_town has other bodies");
            scene.sighting.drawn_marks.insert(victim);
            scene.body_mut(victim).health = Some(crate::logic::health::Health {
                current: 0,
                max: 10,
            });
            scene.retire_dead_body(victim, false, None);
        }
        scene.debug_drain_trace();
        scene.tick(FRAME, &mut ctx);
        let first_frame: Vec<String> = scene
            .debug_drain_trace()
            .into_iter()
            .filter(|event| event.kind.starts_with("camera_"))
            .map(|event| format!("{} {}", event.kind, event.data))
            .collect();
        let lingered =
            seconds_the_activity_lingers_after_the_walk(&mut scene, &mut ctx, walker, |_| {})
                .expect("the walk ends");
        (lingered, first_frame)
    };
    let (calm, calm_events) = run(false);
    let (after_death, death_events) = run(true);
    assert!(
        calm_events.is_empty(),
        "без событий камера молчит: {calm_events:?}"
    );
    assert!(
        calm < 0.05,
        "без событий активность отпускается сразу: {calm} с"
    );
    assert!(
        death_events
            .iter()
            .any(|event| event.starts_with("camera_focus")),
        "смерть до первого Update наводит камеру: {death_events:?}"
    );
    assert!(
        death_events
            .iter()
            .any(|event| event.starts_with("camera_curtain") && event.contains("taking=true")),
        "и просит мир: {death_events:?}"
    );
    assert!(
        (0.25..0.4).contains(&after_death),
        "смерть держит активность 0,3 с: {after_death} с"
    );
}

/// Видимая смерть того, за кем следит камера, держит активность 3 с и возвращает занавес на границе (`sub_52FF50`, `[0x682AB8]`); смерть невидимого тела (take на него не строится) ничего не держит.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_visible_death_of_the_followed_body_holds_the_activity_for_three_seconds() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    lower_the_curtain(&mut scene, &mut ctx);
    let Some(walker) = start_a_drawn_ai_walk(&mut scene, 4) else {
        eprintln!("skip: china_town offered no AI walk");
        return;
    };
    scene.debug_drain_trace();
    for _ in 0..10 {
        scene.tick(FRAME, &mut ctx);
        scene.sighting.drawn_marks.insert(walker);
    }
    assert!(scene
        .movement
        .active
        .iter()
        .any(|walk| walk.index == walker));
    scene.body_mut(walker).health = Some(crate::logic::health::Health {
        current: 0,
        max: 10,
    });
    scene.retire_dead_body(walker, false, None);
    let mut released_at = None;
    let lingered =
        seconds_the_activity_lingers_after_the_walk(&mut scene, &mut ctx, walker, |scene| {
            scene.sighting.drawn_marks.insert(walker);
            for event in scene.debug_drain_trace() {
                if event.kind == "camera_curtain" && event.data.contains("taking=false") {
                    released_at.get_or_insert(event.seconds);
                }
            }
        })
        .expect("the walk ends with the death");
    assert!(
        (2.9..3.4).contains(&lingered),
        "видимая смерть держит активность 3 с: {lingered} с"
    );
    assert!(
        released_at.is_some(),
        "на границе 3 с take возвращает занавес"
    );
}

/// `armed4` — {ДИЗ 0x52AB84..0x52ABA9}: сторона 4, человек и `sub_516650(...) != 0`, а `sub_516650` — текущее состояние ПАНИКИ бойца (его читают `PanicPlayerImp` и `sub_5AD0F0` с ключами `aiu_*_panic`). Паникующий боец отряда показывается камерой БЕЗ маски: на ходу игрока (маска `0`) его ходьба, поворот и выстрел получают take; спокойный боец и любой враг (хоть в шоке) — нет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_panicking_squad_body_is_shown_without_the_mask_and_a_calm_or_hostile_one_is_not() {
    use crate::logic::ai_turn::AiWorld;
    let mut scene = police_dept_with_squad();
    // Ход игрока: маска пуста.
    scene.debug_set_camera_mask(hidden_movement::CameraMask::for_player_turn());
    let member = scene
        .bodies()
        .find(|(_, placement)| placement.team == squad::PLAYER_TEAM)
        .map(|(index, _)| index)
        .expect("the squad arrived");
    let enemy = scene
        .bodies()
        .find(|(index, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Enemy) && !scene.is_gone(*index)
        })
        .map(|(index, _)| index)
        .expect("police_dept has enemies");
    scene.sighting.drawn_marks.insert(enemy);

    // Спокойный: ничего не показывается.
    assert!(!scene.armed4(member));
    assert!(!scene.shows_move_of(member));
    assert!(!scene.shows_rotate_of(member));
    assert_eq!(scene.shot_camera_watched(member, Some(enemy)), None);
    assert_eq!(scene.throw_camera_watched(member, Some(enemy)), None);

    // Паника (шок по флагу, без броска) — боец «вооружён»: показ без маски.
    AiWorld::force_shock(&mut scene, member);
    assert_ne!(scene.body(member).panic.state(), panic::PanicState::Normal);
    assert!(scene.armed4(member));
    assert!(
        scene.shows_move_of(member),
        "слот 3: armed4 заменяет гейт `0x2`"
    );
    assert!(
        scene.shows_rotate_of(member),
        "слот 4: armed4 заменяет гейт `0x10`"
    );
    assert_eq!(
        scene.shot_camera_watched(member, Some(enemy)),
        Some(member),
        "слот 7: take на САМОГО стрелка, маска не спрашивается"
    );
    assert_eq!(
        scene.throw_camera_watched(member, Some(enemy)),
        Some(enemy),
        "слот 8: armed4 заменяет только гейт `0x8`, take остаётся на цели"
    );

    // Враг в шоке — не сторона 4.
    AiWorld::force_shock(&mut scene, enemy);
    assert!(!scene.armed4(enemy));
    assert!(!scene.shows_move_of(enemy), "маска ходa игрока пуста");
}

/// Длительность заставки хода ИИ на china_town в начале игры: ход считается кадрами (одно тело за кадр, ходьба и повороты мгновенны под занавесом), а кадры оригинала ограничены `sub_4AF4A0` (около 140 кадров/с при пустом кадре; при вертикальной синхронизации полноэкранного Flip — 60). Число кадров порта фиксируется диапазоном, секунды — прогоном кадров через ограничитель.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_curtain_of_an_unseen_ai_turn_lasts_as_many_seconds_as_the_original_frame_limiter_gives() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let frames = play_the_ai_turn(&mut scene, |_, _| {});
    // Нижняя граница была 200 при дронах, бивших с места через полкарты: с дальностью машины (`sub_5283B0`, код `4`) пять их выстрелов из шестнадцати ушли, ход стал 188 кадров (2026-10-09).
    // Затем 145: штурмовики и патруль больше не берут цель из доклада группы (`callers sub_5B4AC0` — только `Fixed`/`FixedTech`), и шесть выстрелов `syndicate` по дрону за 26–54 единиц с точностью 0% ушли (2026-10-09).
    assert!(
        (130..=300).contains(&frames),
        "ход ИИ без видимых: {frames} кадров (ожидалось 130..300: 57 тел, ~2-4 кадра на тело)"
    );
    let mut limiter = skin_ui::frame_limiter::FrameLimiter::new();
    let mut clock = 0.0_f64;
    for _ in 0..frames {
        clock += limiter.end_frame(clock).as_secs_f64();
    }
    eprintln!("MEASURE curtain: {frames} frames, {clock:.2} s under the original limiter");
    assert!(
        (0.9..=2.4).contains(&clock),
        "заставка по ограничителю оригинала: {clock:.2} с (ожидалось 0.9..2.4 с для {frames} кадров)"
    );
}

/// Реплика, открытая скриптом посреди хода ИИ при опущенном занавесе (`syndicate_wipe_out` на metro ВЗ: последнего бойца Синдиката убил чужой), по закрытии возвращает занавес, а не оставляет пустую рамку `DialogScreen`.
/// {ПСК sub_45D720} хвост окна восстанавливает видимость братьев маской, открывателей не зовёт: занавес — такой же брат, как прочие, и флаги мира он при возврате не трогает. Прежний порт возвращал экран общим открывателем, тот не находил `HiddenMovementScreen` среди рамок и отказывал — окно без портрета висело до конца хода.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_line_said_during_a_shown_ai_turn_gives_the_screen_back_to_the_curtain() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    lower_the_curtain(&mut scene, &mut ctx);
    let curtain = crate::logic::screens::GameScreenState::HiddenMovement;
    assert_eq!(scene.ui.screens.current(), curtain);
    let speaker = scene
        .body_numbers()
        .find(|&index| !scene.is_gone(index))
        .expect("на china_town есть тела");
    let sys_name = scene.body(speaker).sys_name.clone();
    assert!(scene.show_say_window(
        &sys_name,
        "no_such_key",
        crate::logic::say::SayOwner::Act,
        Some(speaker),
    ));
    assert_eq!(
        scene.ui.screens.current(),
        crate::logic::screens::GameScreenState::Dialog
    );
    assert!(scene.close_say_window());
    scene.finish_say_window();
    assert_eq!(
        scene.ui.screens.current(),
        curtain,
        "закрытая реплика вернула экран занавеса"
    );
    assert!(scene.world_is_drawn(), "возврат занавеса мир не гасит");
}
