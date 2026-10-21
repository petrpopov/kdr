//! Тесты сцены: реплики банка `Scripts/species/sounds.txt`, которые шлёт шина сущности (коды 41, 42, 48, 49, 50, 52) и болтовня `random sound`.

use super::*;

/// Коды, которые тело получило по своей шине, и дошёл ли каждый до озвучки тела.
fn heard(scene: &mut GameScene) -> Vec<(Option<usize>, u16, bool)> {
    scene
        .debug_drain_bus_log()
        .into_iter()
        .filter(|entry| entry.bus == BusKind::Entity)
        .map(|entry| {
            (
                entry.sender,
                entry.code,
                entry.delivered.contains(&ObserverId::HUMAN_SOUND_STRATEGY),
            )
        })
        .collect()
}

/// Боец игрока со звуковой схемой, у которой есть строка `row`.
fn player_body_with(scene: &GameScene, row: &str) -> usize {
    scene
        .body_numbers()
        .find(|index| {
            let placement = scene.body(*index);
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && scene.voices.schemes.cue(&placement.sys_name, row).is_some()
        })
        .unwrap_or_else(|| panic!("h_house ставит бойца игрока со строкой `{row}`"))
}

/// Выделение рукой игрока (клик, цифра, значок) шлёт код 41 выбранному и он доходит до озвучки; программное выделение молчит.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn selecting_a_fighter_by_hand_sends_the_selection_event_but_a_programmatic_select_does_not() {
    let mut scene = real_h_house();
    let body = player_body_with(&scene, sound::EVENT_SELECTION);
    let _ = heard(&mut scene);

    scene.select(body);
    assert!(
        !heard(&mut scene)
            .iter()
            .any(|(_, code, _)| *code == EntityEvent::SELECTED.raw()),
        "`sub_56B0E0(тело, 0)` кода 0x29 не шлёт"
    );

    assert!(scene.try_select_by_player(body));
    let sent = heard(&mut scene);
    assert!(
        sent.contains(&(Some(body), EntityEvent::SELECTED.raw(), true)),
        "выбранный не получил код 41 или озвучка тела его не приняла: {sent:?}"
    );
}

/// Клик курсором атаки шлёт код 42 выделенному, пока в руке нет метательного.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_click_with_the_attack_cursor_sends_the_attack_order_event() {
    let mut scene = real_h_house();
    let body = player_body_with(&scene, sound::EVENT_ATTACK_COMMAND);
    scene.world.selected = Some(body);
    scene.cursor.manager = CursorManager::Attack;
    scene.cursor.pick_dirty = false;
    let _ = heard(&mut scene);

    scene.handle_tactical_click();

    let sent = heard(&mut scene);
    assert!(
        sent.contains(&(Some(body), EntityEvent::ATTACK_ORDERED.raw(), true)),
        "выделенный не получил код 42: {sent:?}"
    );
}

/// Ключ подошёл: действующий получает 49 и говорит `open succeed` (строка на 100%); без ключа тот же замок даёт 48 и `open failed`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn opening_a_locked_door_says_succeed_with_the_key_and_failed_without_it() {
    for with_key in [true, false] {
        crate::logic::door_memory::reset_for_tests();
        let mut scene = real_level("freezone");
        scene.set_possess_any(true);
        assert!(select_a_body_with_wisdom(&mut scene) > 0, "нужно тело");
        let actor = scene.world.selected.expect("выделено тело");
        let cells = scene.objects.doors.cells().cells("depot01").to_vec();
        let beside = a_hex_beside(&scene, &cells);
        assert!(scene.debug_teleport_body(actor, beside));
        assert!(scene.debug_set_wisdom(actor, 10));
        if with_key {
            assert!(scene.debug_put_in_backpack(
                actor,
                carried::Carried::Key("electronic_key_1".to_owned())
            ));
        }
        let hex = scene.object_hex("depot01").expect("depot01");
        let _ = heard(&mut scene);
        let log_before = scene.audio.sound.voice_log().len();

        let (landed, _) = scene.apply_object_use("depot01", actor, hex);

        let sent = heard(&mut scene);
        let (code, row) = if with_key {
            (EntityEvent::OPEN_SUCCEED, sound::EVENT_OPEN_SUCCEED)
        } else {
            (EntityEvent::OPEN_FAILED, sound::EVENT_OPEN_FAILED)
        };
        assert_eq!(landed, with_key, "ключ решает, открылась ли дверь");
        assert!(
            sent.contains(&(Some(actor), code.raw(), true)),
            "with_key={with_key}: действующий не получил код {}: {sent:?}",
            code.raw()
        );
        let sys_name = scene.body(actor).sys_name.clone();
        let Some(cue) = scene.voices.schemes.cue(&sys_name, row) else {
            continue;
        };
        // Обе строки у героя — 100%: реплика обязана быть запрошена.
        if cue.percent == 100 {
            assert!(
                scene.audio.sound.voice_log().len() > log_before,
                "with_key={with_key}: реплика `{row}` не запрошена"
            );
        }
    }
}

/// Поднялся уровень: владелец опыта получает код 50 и говорит `levelup`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_new_level_sends_the_levelup_event_to_the_owner_of_the_experience() {
    let mut scene = real_h_house();
    let body = player_body_with(&scene, sound::EVENT_LEVELUP);
    let _ = heard(&mut scene);
    let before = scene.audio.sound.voice_log().len();

    scene.debug_give_experience(body, 1_000_000);

    let sent = heard(&mut scene);
    assert!(
        sent.contains(&(Some(body), EntityEvent::LEVELED_UP.raw(), true)),
        "владелец опыта не получил код 50: {sent:?}"
    );
    let sys_name = scene.body(body).sys_name.clone();
    let names = scene
        .voices
        .schemes
        .cue(&sys_name, sound::EVENT_LEVELUP)
        .expect("строка levelup")
        .names;
    let said = &scene.audio.sound.voice_log()[before..];
    assert!(
        said.iter().any(|variant| names
            .iter()
            .any(|name| *variant == sound::unit_variant_path(name))),
        "реплика `levelup` героя не запрошена: {said:?}"
    );
}

/// Бросок `plasma_bomb` шлёт метателю код 52 и он говорит `using plasma grenade`; обычная граната кода не шлёт.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn throwing_a_plasma_bomb_sends_the_plasma_event_but_a_plain_grenade_does_not() {
    for (grenade, expect) in [("plasma_bomb", true), ("handy_grenade", false)] {
        let mut scene = real_h_house();
        let thrower = player_body_with(&scene, sound::EVENT_USING_PLASMA_GRENADE);
        let hands = crate::logic::death::Group::Hands
            .range(scene.body(thrower).inventory.slot_count())
            .start;
        scene
            .body_mut(thrower)
            .inventory
            .place(hands, carried::Carried::Grenade(grenade.to_owned()));
        let from = scene.body(thrower).position;
        let aim = [from[0] + 3.0, from[1] + 3.0, from[2]];
        let _ = heard(&mut scene);
        let before = scene.audio.sound.voice_log().len();

        assert!(scene.debug_throw_between(thrower, aim), "бросок начат");
        scene.debug_finish_throw();

        let sent = heard(&mut scene);
        let got = sent.contains(&(Some(thrower), EntityEvent::PLASMA_BOMB_THROWN.raw(), true));
        assert_eq!(got, expect, "{grenade}: код 52: {sent:?}");
        if expect {
            assert!(
                scene.audio.sound.voice_log().len() > before,
                "реплика `using plasma grenade` не запрошена"
            );
        }
    }
}

/// Пустой банк: `Voices` без данных игры — для проверок автомата промахов.
fn bare_voices() -> Voices {
    Voices {
        vis_memory: std::collections::BTreeMap::new(),
        shoot_state: std::collections::BTreeMap::new(),
        schemes: sound::SoundSchemes::default(),
        logic_sounds: crate::logic::logic_sounds::LogicSounds::default(),
        chatter_rng: crate::logic::rng::CrtRand::new(1),
        chatter_pools: std::collections::BTreeMap::new(),
        pending_sightings: std::collections::VecDeque::new(),
    }
}

/// Автомат промахов `sub_583B20`: старт каждой активности гасит биты «снова та же цель» и «попал», счётчик живёт. Четыре подряд выстрела по одной цели без попаданий — третий засчитанный промах (первый выстрел цель лишь записывает) и «critical miss»; одно попадание в середине счётчик обнуляет, и бит «попал» не переживает следующий выстрел.
#[test]
fn a_run_of_misses_ends_in_a_critical_miss_and_a_hit_does_not_stick() {
    let (shooter, target) = (1, 2);
    let run = |voices: &mut Voices, hit: bool| {
        voices.begin_shot(shooter);
        voices.record_shot_target(shooter, target);
        if hit {
            voices.record_explosion_hit(shooter, Some(target));
        }
        voices.finish_shot(shooter)
    };

    let mut voices = bare_voices();
    let results: Vec<bool> = (0..4).map(|_| run(&mut voices, false)).collect();
    assert_eq!(
        results,
        [false, false, false, true],
        "четыре промаха подряд"
    );

    // Выстрел 1 записывает цель, 2 попал, 3-5 промахи: «попал» выстрела 2 не должен липнуть к выстрелу 3.
    let mut voices = bare_voices();
    let results: Vec<bool> = [false, true, false, false, false]
        .into_iter()
        .map(|hit| run(&mut voices, hit))
        .collect();
    assert_eq!(results, [false, false, false, false, true]);
}

/// Выстрел в точку (цель `0`) обнуляет счётчик промахов, как ветка «иная цель» `sub_5833B0`.
#[test]
fn a_shot_at_a_point_resets_the_miss_streak() {
    let mut voices = bare_voices();
    for _ in 0..3 {
        voices.begin_shot(1);
        voices.record_shot_target(1, 2);
        voices.finish_shot(1);
    }
    voices.begin_shot(1);
    voices.record_shot_at_point(1);
    voices.finish_shot(1);
    voices.begin_shot(1);
    voices.record_shot_target(1, 2);
    assert!(
        !voices.finish_shot(1),
        "после выстрела в точку цель записывается заново"
    );
}

/// Болтовня `random sound` героя: в игре нарисованное тело со схемой, где в ячейке `2d:` есть имена и период после `=`, рано или поздно просит голос; период берётся из данных.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_hero_eventually_chatters_from_the_random_sound_pool() {
    let mut scene = real_h_house();
    let body = player_body_with(&scene, sound::EVENT_RANDOM_SOUND);
    let scheme = scene.body(body).sys_name.to_ascii_lowercase();
    let cue = scene
        .voices
        .schemes
        .cue_with_key(&scheme, sound::EVENT_RANDOM_SOUND, "2d:")
        .expect("у героя есть `random sound 2d:`");
    assert!(cue.percent > 0, "после `=` стоит период");
    let before = scene.audio.sound.voice_log().len();

    // Настоящим кадром ([`GpuScene::tick`]): проверяется и то, что кадр тик зовёт. Часы прыгают по 5 с; за десять периодов тик обязан сработать.
    let mut ctx = crate::testkit::ctx();
    // Вступительная сцена держит болтовню (окно реплики/сценка), поэтому проверка идёт в первые кадры, пока она не началась: первый тик назначает дедлайн, второй — через десять периодов — обязан сработать.
    for clock in [5.0, cue.percent as f32 * 10.0] {
        scene.set_clock_seconds(clock);
        scene.tick(Duration::from_millis(1), &mut ctx);
    }
    let said = &scene.audio.sound.voice_log()[before..];
    assert!(
        said.iter().any(|variant| cue
            .names
            .iter()
            .any(|name| *variant == sound::unit_variant_path(name))),
        "за десять периодов болтовня героя не прозвучала: {said:?}"
    );
    let gaps = said.len();
    assert!(gaps <= 1, "два тика — не больше одной фразы: {gaps}");
}

/// Новая игра на h_house: за всю вступительную сцену хакер заговаривает болтовнёй `random sound` не больше раза (период 600 с), а сцена доигрывает до конца.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_intro_scene_runs_to_its_end_and_the_hacker_chatters_at_most_once() {
    let mut scene = real_h_house();
    let mut ctx = crate::testkit::ctx();
    let frame = Duration::from_millis(16);
    let mut finished = false;
    for _ in 0..4000 {
        scene.tick(frame, &mut ctx);
        if scene.say_line().is_some() {
            scene.on_event(key_event(KeyCode::Space, true), &mut ctx);
        }
        if crate::logic::pol::runtime::peek(|c| c.queue().is_empty()).unwrap_or(true) {
            finished = true;
            break;
        }
    }
    assert!(finished, "вступительная сцена не дошла до конца");
    // Ещё минута кадров уже после сцены: болтовня не повторяется.
    for _ in 0..3750 {
        scene.tick(frame, &mut ctx);
    }
    let chatter = scene
        .audio
        .sound
        .voice_log()
        .iter()
        .filter(|variant| variant.contains("/rs_"))
        .count();
    assert!(chatter <= 1, "болтовня хакера повторяется: {chatter} раз");
}

/// {ВЫВ} замер владельца: при входе на карту болтовни `random sound` нет — первые минуты кадров тихо (период хакера 600 с).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn nobody_chatters_right_after_entering_the_level() {
    let mut scene = real_h_house();
    let mut ctx = crate::testkit::ctx();
    let before = scene.audio.sound.voice_log().len();
    let start = scene.world.clock_seconds;
    for step in 1..=120 {
        scene.set_clock_seconds(start + step as f32);
        scene.tick(Duration::from_millis(1), &mut ctx);
    }
    let said = scene.audio.sound.voice_log()[before..]
        .iter()
        .filter(|variant| variant.contains("/rs_"))
        .count();
    assert_eq!(said, 0, "болтовня сразу после входа на карту");
}

/// {ВЫВ} замер владельца, china_town (вход с h_house): Джоб и Мору вне отряда не болтают вовсе, хакер — не раньше полупериода.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn on_china_town_only_the_squad_chatters_and_not_at_entry() {
    let mut scene = real_level("china_town");
    install_triggerless_campaign();
    let mut ctx = crate::testkit::ctx();
    let before = scene.audio.sound.voice_log().len();
    let start = scene.world.clock_seconds;
    let mut first_hacker = None;
    for step in 1..=1300 {
        scene.set_clock_seconds(start + step as f32);
        scene.tick(Duration::from_millis(1), &mut ctx);
        if first_hacker.is_none()
            && scene.audio.sound.voice_log()[before..]
                .iter()
                .any(|variant| variant.contains("hacker/rs_"))
        {
            first_hacker = Some(step);
        }
    }
    let said = &scene.audio.sound.voice_log()[before..];
    assert!(
        !said
            .iter()
            .any(|v| v.contains("job/rs_") || v.contains("moru/rs_")),
        "не члены отряда болтают: {said:?}"
    );
    if let Some(step) = first_hacker {
        assert!(step >= 299, "хакер заговорил сразу: шаг {step}");
    }
}

/// Все пары «боец отряда видит бойца не отряда» на уровне проходят `vis_snd_player_notices` одним кадром.
fn all_squad_sightings_in_one_frame(scene: &mut GameScene) {
    let squad: Vec<usize> = scene
        .bodies()
        .filter(|(_, placement)| placement.team == squad::PLAYER_TEAM)
        .map(|(index, _)| index)
        .collect();
    let others: Vec<usize> = scene
        .bodies()
        .filter(|(_, placement)| placement.team != squad::PLAYER_TEAM)
        .map(|(index, _)| index)
        .collect();
    for observer in &squad {
        for entity in &others {
            scene.vis_snd_player_notices(*observer, &[*entity], &[*entity]);
        }
    }
}

/// {ВЫВ} факт владельца: «замечен враг» нескольких героев, возникший в одном кадре, не звучит разом, а по одной реплике за кадр насоса (в бою следующая ждёт конца предыдущей); память «уже отреагированных» заводится сразу, при входе на карту реплики не глушатся.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn simultaneous_enemy_sightings_sound_one_after_another() {
    let mut scene = real_h_house();
    // h_house ставит одного героя: недостающих «героев» берём из любых тел со строкой банка.
    let speakers: Vec<usize> = scene
        .body_numbers()
        .filter(|index| {
            let placement = scene.body(*index);
            scene
                .voices
                .schemes
                .cue(&placement.sys_name, sound::EVENT_ENEMY_SIGHTED)
                .is_some()
        })
        .take(4)
        .collect();
    assert!(speakers.len() > 1, "на карте несколько тел со строкой");
    let before = scene.audio.sound.voice_log().len();
    all_squad_sightings_in_one_frame(&mut scene);
    for body in &speakers {
        let line = two_d_voice(sound::EVENT_ENEMY_SIGHTED);
        scene.voices.pending_sightings.push_back((*body, line));
    }
    assert_eq!(
        scene.audio.sound.voice_log().len(),
        before,
        "в кадре обнаружения никто не говорит разом"
    );
    assert!(!scene.voices.vis_memory.is_empty(), "память заведена сразу");
    let waiting = scene.voices.pending_sightings.len();
    let mut spoke = 0;
    for _ in 0..waiting {
        let log = scene.audio.sound.voice_log().len();
        scene.pump_sighting_voices();
        let now = scene.audio.sound.voice_log().len();
        assert!(
            now - log <= 1,
            "за кадр насоса звучит не больше одной реплики"
        );
        spoke += now - log;
    }
    assert!(scene.voices.pending_sightings.is_empty(), "очередь выбрана");
    assert!(spoke > 0, "реплики при входе на карту звучат");
}

/// Нарисованное тело не из отряда со строкой `lazy` в своей схеме и номер его рисуемого тела.
fn lazy_voiced_npc(scene: &GameScene) -> (usize, usize) {
    scene
        .body_numbers()
        .filter(|&index| scene.body(index).team != squad::PLAYER_TEAM)
        .find_map(|index| {
            let drawn = scene.drawn_body(index)?;
            scene
                .voices
                .schemes
                .cue(&scene.body(index).sys_name, sound::EVENT_LAZY)
                .map(|_| (index, drawn))
        })
        .expect("на h_house стоит нарисованный не наш с репликой `lazy`")
}

/// `{ПСК sub_448B40}` бит `1`: переход тела `Stay -> Lazy` играет строку `lazy` его схемы; кубик ведёт процент клетки, поэтому перебор повторов.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_visible_body_entering_lazy_speaks_its_lazy_line() {
    let mut scene = real_h_house();
    let (body, drawn) = lazy_voiced_npc(&scene);
    scene.sighting.drawn_marks.insert(body);
    let before = scene.debug_voice_log().len();
    for _ in 0..400 {
        scene.play_lazy_voices(&[drawn]);
        if scene.debug_voice_log().len() > before {
            break;
        }
    }
    assert!(
        scene.debug_voice_log().len() > before,
        "тело, ушедшее в `Lazy` на глазах, должно сказать строку `lazy`: {:?}",
        scene.debug_voice_log()
    );
}

/// Спрятанное туманом тело (`+585 == 0`) на `Stay -> Lazy` молчит: `sub_448B40` зовёт `sub_444510` только при `+585 != 0`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_fogged_body_entering_lazy_stays_silent() {
    let mut scene = real_h_house();
    let (body, drawn) = lazy_voiced_npc(&scene);
    scene.sighting.drawn_marks.remove(&body);
    assert!(scene.fog_hides_body(body), "тест берёт скрытое тело");
    let before = scene.debug_voice_log().len();
    for _ in 0..400 {
        scene.play_lazy_voices(&[drawn]);
    }
    assert_eq!(scene.debug_voice_log().len(), before);
}

/// Волна врагов не копит у одного бойца очередь «замечен враг»: у тела в очереди не больше одной реплики видимости, сильнее по приоритету («treatment») вытесняет слабую ({ДИЗ sub_444510}: занятое тело новую реплику теряет, а не откладывает). Факт владельца: Бик-22 на `plaza_1` ВЗ повторял «это я твоя смерть» каждые 2–3 с — по реплике на каждого из 35 боевиков волны.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_wave_of_enemies_queues_one_sighting_line_per_fighter() {
    let mut scene = real_h_house();
    all_squad_sightings_in_one_frame(&mut scene);
    let mut seen = std::collections::BTreeMap::new();
    for (body, _) in &scene.voices.pending_sightings {
        *seen.entry(*body).or_insert(0) += 1;
    }
    assert!(
        seen.values().all(|&count| count == 1),
        "одна реплика на бойца: {seen:?}"
    );

    let body = squad_body(&scene);
    scene.voices.pending_sightings.clear();
    for _ in 0..35 {
        scene.queue_sighting_voice(body, two_d_voice(sound::EVENT_ENEMY_SIGHTED));
    }
    assert_eq!(
        scene.voices.pending_sightings.len(),
        1,
        "35 врагов — одна реплика"
    );
    let scheme = scene.body(body).sys_name.clone();
    let stronger = sound::VoiceLine {
        row: sound::EVENT_TREATMENT,
        subkey: sound::treatment_subkey(100),
        flat: true,
    };
    if scene.voices.schemes.priority(sound::EVENT_TREATMENT)
        > scene.voices.schemes.priority(sound::EVENT_ENEMY_SIGHTED)
    {
        scene.queue_sighting_voice(body, stronger);
        assert_eq!(
            scene.voices.pending_sightings[0].1.row,
            sound::EVENT_TREATMENT,
            "{scheme}: treatment вытесняет enemy sighted"
        );
    }
    assert_eq!(scene.voices.pending_sightings.len(), 1);
}
