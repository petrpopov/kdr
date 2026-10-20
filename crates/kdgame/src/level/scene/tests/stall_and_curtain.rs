//! Тесты диагностики зависшего хода (`STALL`), гранаты как активности и ввода под занавесом скрытого движения.

use super::*;

/// Гоняет сторожок по кадрам в 0,5 с (реальный кадр в 16 мс короче разрыва наблюдений) и возвращает моменты, когда он просил печатать.
fn reports_over(watch: &mut StallWatch, from: f64, to: f64, signature: Option<u64>) -> Vec<f64> {
    let mut printed = Vec::new();
    let mut now = from;
    while now <= to {
        if watch.observe(now, signature).is_some() {
            printed.push(now);
        }
        now += 0.5;
    }
    printed
}

/// Сторожок молчит до пяти секунд, говорит на пятой и повторяет не чаще раза в десять.
#[test]
fn the_stall_watch_speaks_after_five_seconds_and_repeats_every_ten() {
    let mut watch = StallWatch::default();
    assert!(reports_over(&mut watch, 100.0, 104.5, Some(7)).is_empty());
    assert_eq!(
        reports_over(&mut watch, 105.0, 135.0, Some(7)),
        vec![105.0, 115.0, 125.0, 135.0]
    );
}

/// Сдвиг подписи прогресса, ход игрока и пауза кадров (меню, фон) счёт начинают заново: зависанием это не считается.
#[test]
fn the_stall_watch_restarts_on_progress_on_the_players_turn_and_after_a_pause() {
    let mut watch = StallWatch::default();
    assert!(reports_over(&mut watch, 0.0, 4.5, Some(1)).is_empty());
    // Сдвинулось на 4,5 с: счёт заново.
    assert!(reports_over(&mut watch, 5.0, 9.0, Some(2)).is_empty());
    assert_eq!(reports_over(&mut watch, 9.5, 10.0, Some(2)), vec![10.0]);

    // Ход игрока: сторожить нечего, всё забыто.
    assert!(reports_over(&mut watch, 10.5, 30.0, None).is_empty());
    assert!(reports_over(&mut watch, 30.5, 34.5, Some(2)).is_empty());

    // Кадры не шли минуту (меню): первый кадр после — не зависание.
    assert!(watch.observe(100.0, Some(2)).is_none());
    assert!(reports_over(&mut watch, 100.5, 104.5, Some(2)).is_empty());
}

/// china_town: ход врага и мирных начался и стоит на месте; через пять секунд реального времени в лог идёт `kdr STALL` со всеми полями снимка.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_stalled_ai_turn_prints_one_stall_line_with_the_full_snapshot() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.debug_end_turn();
    for _ in 0..600 {
        if scene
            .current_turn_side()
            .is_some_and(|side| side != turn::Side::Player)
        {
            break;
        }
        scene.tick(std::time::Duration::from_millis(16), &mut ctx);
    }
    assert!(
        scene
            .current_turn_side()
            .is_some_and(|side| side != turn::Side::Player),
        "the turn must have passed to the AI sides for this test to test anything"
    );
    // Ход «завис»: кадров больше нет, подпись не меняется, идут только часы сторожка.
    let mut lines = Vec::new();
    let mut now = 1000.0;
    while now <= 1021.0 {
        lines.extend(scene.watch_non_player_turn(now).map(|line| (now, line)));
        now += 0.5;
    }
    let moments: Vec<f64> = lines.iter().map(|(at, _)| *at).collect();
    assert_eq!(
        moments,
        vec![1005.0, 1015.0],
        "one line at five seconds, then once per ten"
    );
    let line = &lines[0].1;
    for needle in [
        "kdrport STALL",
        "turn #",
        "holding",
        "guard frames",
        "holders:",
        "in flight:",
        "activity_in_flight=",
        "campaign_busy=",
        "queue:",
        "windows: say=",
        "movie=",
        "curtain: form=HiddenMovement curtain_up=",
        "hm_flag=",
        "gates=",
    ] {
        assert!(line.contains(needle), "STALL line lacks `{needle}`: {line}");
    }
    assert!(!line.contains('\n'), "one line, not a block: {line}");

    // Ход сдвинулся (сменилась подпись): сторожок снова молчит.
    scene.turn.counter += 1;
    assert_eq!(scene.watch_non_player_turn(1021.5), None);
}

/// Летящая граната — активность тела: игрок заперт, у ИИ «занято», владелец назван; после детонации всё свободно.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_grenade_in_flight_counts_as_the_throwers_activity() {
    let mut scene = real_h_house();
    let thrower = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && placement.strength.is_some()
                && placement.dexterity.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house places a player body with people.txt stats");
    let aim = {
        let at = scene.body(thrower).position;
        [at[0] + 1.0, at[1], at[2]]
    };
    let mut storage = crate::logic::death::Inventory::<carried::Carried>::new();
    storage.grow_to(27);
    storage.place(3, carried::Carried::Grenade("handy_grenade".to_owned()));
    scene.body_mut(thrower).inventory = storage;
    scene.body_mut(thrower).fast_access = false;
    scene.body_mut(thrower).fast_access_slot = None;
    scene.body_mut(thrower).health = Some(crate::logic::health::Health::full(100_000));

    assert!(
        !scene.activity_in_flight(),
        "nothing plays before the throw"
    );
    assert!(scene.debug_throw_between(thrower, aim), "the throw starts");
    assert!(
        scene.activity_in_flight(),
        "a ThrowActivity sits in the node slot like walk/turn/shot: input is locked until it ends"
    );
    assert!(scene.player_input_locked());
    assert_eq!(scene.activity_owner(), Some(thrower));
    assert!(scene.activity_of_body(thrower));
    assert!(
        scene.stall_snapshot().contains("grenade thrown by #"),
        "the STALL snapshot names the flying grenade and its owner"
    );

    scene.debug_finish_throw();
    assert!(
        !scene.activity_in_flight(),
        "after the detonation the slot is free again"
    );
}

/// Под занавесом скрытого движения клик (с дрожью мыши между нажатием и отпусканием) не доходит до тактики; без занавеса тот же клик ведёт тело.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_click_under_the_hidden_movement_curtain_never_reaches_the_tactical_layer() {
    let walks_after_click = |curtain: bool| -> bool {
        let mut scene = real_h_house();
        quiet_after_load();
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = silent_ctx(&sound, &text);
        scene.input.frame_size = (800, 600);
        scene.rig.tactical_cursor = true;
        let anchor = scene
            .squad_anchor_hex()
            .expect("h_house names exactly one player-team body");
        assert!(scene.debug_select_by_hex(anchor));
        let player = scene.world.selected.expect("the squad body is selected");
        let from_hex = scene.body(player).hex;
        let sealed = scene
            .world
            .sealed_grid
            .clone()
            .expect("h_house.grid sealed");
        let field = PassField::compute(&sealed, from_hex, |_| None);
        let hex_count = scene.world.grid.as_ref().expect("h_house.grid").hexes.len();
        let target = (0..hex_count)
            .filter(|&hex| hex != from_hex)
            .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
            .min()
            .expect("the squad hex has a walkable neighbour")
            .1;
        scene.debug_pin_combat_mode(Some(false));
        assert_eq!(scene.current_turn_side(), Some(turn::Side::Player));
        scene.input.cursor_screen = Some((400.0, 300.0));
        scene.debug_set_cursor_hex(Some(target));
        // Кадровая цепочка выбрала ходовой менеджер ДО занавеса: он и достался бы клику.
        scene.refresh_cursor_manager(800, 600);
        assert_eq!(scene.cursor.manager, CursorManager::Move);
        if curtain {
            scene.ui.forms.enter_hm(
                crate::logic::hidden_movement_screen::SIDE_ENEMY,
                &mut scene.ui.screens,
            );
            assert!(scene.ui.forms.curtain_up(scene.ui.screens));
        }
        scene.on_event(mouse_event(true), &mut ctx);
        scene.on_event(
            UiEvent::CursorPosition {
                physical: (401.0, 300.0),
            },
            &mut ctx,
        );
        scene.on_event(mouse_event(false), &mut ctx);
        scene.is_moving()
    };
    assert!(
        walks_after_click(false),
        "control: without the curtain the same click orders a walk"
    );
    assert!(
        !walks_after_click(true),
        "under the curtain GameForm is not ticked: the click must not reach the tactical layer"
    );
}
