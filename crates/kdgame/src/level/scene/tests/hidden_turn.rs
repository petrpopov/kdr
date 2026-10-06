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
    play_the_ai_turn(&mut scene, |scene, events| {
        for event in events.iter().filter(|event| event.kind == "walk_start") {
            let Some(body) = event.actor else { continue };
            walks += 1;
            let seen = scene.sighting.drawn_marks.contains(&body);
            if !seen && scene.movement.active.iter().any(|walk| walk.index == body) {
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
