//! Тесты сцены: ходы, боевой режим, кампания.

use super::*;

/// Сам дефект, событиями: боец на стыке + `Enter` ⇒ вопрос «выйти на уровень?», и ход НЕ
/// передан. До правки этот тест падал на первом же `assert`: `Enter` уходил прямо в кольцо
/// ходов, вопроса не появлялось, и следующим ходил AI.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn ending_the_turn_on_a_crossing_hex_asks_to_leave_instead_of_passing_the_turn() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some((hex, mask)) = walk_the_party_onto_a_crossing(&mut scene) else {
        eprintln!("skip: h_house offered no reachable crossing hex");
        return;
    };
    // The whole party (one body here) shares the patch -- `sub_566740`'s AND accumulator.
    let masks = scene.party_joint_masks();
    assert_eq!(masks.len(), 1, "h_house's squad is exactly one body");
    assert_eq!(masks[0].1, hex);
    assert_eq!(
        transitions::shared_joint_mask(masks.iter().map(|&(_, _, mask)| mask)),
        Some(mask)
    );

    assert_eq!(
        scene.current_turn_side(),
        Some(turn::Side::Player),
        "the player must be up"
    );
    let before = scene.turn_counter;

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);

    assert!(
        scene.exit_question.is_some(),
        "`Enter` with the party on a crossing point must ASK, not hand the turn to the AI"
    );
    assert_eq!(
        scene.exit_question.as_ref().map(|pending| pending.slot),
        Some(1)
    );
    // ...and the turn really has not moved. Counted rather than read off the SIDE: h_house's
    // ring hands the player his own next turn (only one side has bodies once the walk has
    // ended combat), so `current_turn_side` reads `Player` either way and would pass a mutant
    // that ended the turn anyway.
    for _ in 0..8 {
        scene.pump_turn_ring();
    }
    assert_eq!(
        scene.turn_counter, before,
        "the exit REPLACES the turn pass (`sub_569F30` writes state 2 over the 4)"
    );
}

/// Первый человек ПОСЛЕ номера `after` — любой враг: обход смены боевого режима идёт по
/// возрастанию слота и НЕ сужает сторону (`[ДИЗ 0x5C39EB: push 0xff]`).
fn a_person_after(scene: &GameScene, after: usize) -> usize {
    scene
        .bodies()
        .find(|(number, placement)| {
            *number > after
                && placement.section == Section::People
                && !placement.is_vehicle
                && placement.health.is_some()
        })
        .map(|(number, _)| number)
        .expect("на h_house стоят люди-враги после отряда")
}

/// **`R9`: труп обрывает ВХОД в бой, и последующие тел своих очков не получают.**
///
/// `[ДИЗ 0x5C3A42: je 0x5C3A6B]` — прыжок на эпилог всей функции, причём ПОСЛЕ проверки
/// и ДО заливки MP самого трупа (`0x5C3A5C`).
///
/// ⛔ КРАСНЕЕТ на `continue`: тогда враг ПОСЛЕ трупа получил бы полный запас.
/// ⛔ КРАСНЕЕТ на `break`: обход вернул бы «дошёл до конца». У самого входа различие
/// `return`/`break` ненаблюдаемо (обе ветки уходят в один эпилог `0x5C3A6B`, хвоста у него
/// нет); итог перечисления несёт ПАРНЫЙ узел (`0x5C3B7A` → мимо хвоста `0x5C3D42`), и
/// перечисление у порта одно на оба — форма обязана совпадать.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_zero_hp_body_aborts_the_combat_enter_handout() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let squad = a_squad_body_of(&scene);
    let later = a_person_after(&scene, squad);
    scene.debug_pin_combat_mode(Some(false));
    // Труп — МЛАДШИЙ слот (отряд), наблюдаемый — СТАРШИЙ (враг). Порядок обхода — по
    // возрастанию номера, поэтому враг стоит ЗА трупом.
    scene.body_mut(squad).health = Some(health::Health {
        current: 0,
        max: scene.body(squad).health.map_or(0, |h| h.max),
    });
    scene.body_mut(later).current_mp = Some(0);
    let squad_mp_before = scene.body(squad).current_mp;

    scene.debug_pin_combat_mode(Some(true));

    assert_eq!(
        scene.body(later).current_mp,
        Some(0),
        "тело ПОСЛЕ трупа получило очки: обход продолжился после hp==0"
    );
    assert_eq!(
        scene.body(squad).current_mp,
        squad_mp_before,
        "сам труп получил очки: заливка стоит ДО проверки HP"
    );
    assert_eq!(
        scene.combat_enter_handout(),
        CombatFlipWalk::AbortedAtCorpse,
        "обход обязан сообщить досрочный возврат, а не «дошёл до конца»"
    );
}

/// **`R9`: труп обрывает ВЫХОД из боя до ВСЕХ записей текущего тела.**
///
/// `[ДИЗ 0x5C3B7A: je 0x5C3D4E]` — эпилог МИМО хвоста `0x5C3D42`; в итерации до обрыва не
/// доходит ни одна запись: ни MP (`0x5C3B98`), ни сброс пяти слотов (`0x5C3C60`), ни лечение
/// (`0x5C3CAA`).
///
/// ⛔ КРАСНЕЕТ на `continue` (враг после трупа вылечился бы) и на `break` (обход отчитался
/// бы «дошёл до конца»).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_zero_hp_body_aborts_the_combat_exit_recalc() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let squad = a_squad_body_of(&scene);
    let later = a_person_after(&scene, squad);
    scene.debug_pin_combat_mode(Some(true));
    scene.body_mut(squad).health = Some(health::Health {
        current: 0,
        max: scene.body(squad).health.map_or(0, |h| h.max),
    });
    scene.body_mut(later).current_mp = Some(0);
    scene.body_mut(later).health = Some(health::Health {
        current: 1,
        max: scene.body(later).health.map_or(0, |h| h.max),
    });
    scene.body_mut(later).stat_penalties.apply(3, false);

    scene.debug_pin_combat_mode(Some(false));

    assert_eq!(
        scene.body(later).current_mp,
        Some(0),
        "врагу после трупа залили очки"
    );
    assert_eq!(
        scene.body(later).health.map(|h| h.current),
        Some(1),
        "врага после трупа вылечили: обход продолжился после hp==0"
    );
    assert!(
        scene
            .body(later)
            .stat_penalties
            .slots()
            .iter()
            .any(|&slot| slot != 0),
        "у врага после трупа сбросили слоты ранений: обход продолжился"
    );
    assert_eq!(
        scene.combat_exit_recalc(),
        CombatFlipWalk::AbortedAtCorpse,
        "обход обязан сообщить досрочный возврат мимо хвоста функции"
    );
}

/// **`R9`: вторая половина `sub_5C3AE0` — выход из боя лечит ДО ПОЛНОГО и сбрасывает
/// пять слотов ранений.** Порядок на тело снят дизассемблером (док
/// [`Self::combat_exit_recalc`]); «лечение» — именно здоровье: цель `sub_516500` делит HP в
/// полоске (`sub_5697A0`) и значит «здоров полностью» (`sub_526B50`).
///
/// ⛔ КРАСНЕЕТ на реализации, которая переносит только половину MP (`KNOWN_DIVERGENCES`,
/// прежняя запись): раненый после боя остался бы раненым, слоты — ненулевыми.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn leaving_combat_heals_to_full_and_resets_the_wound_slots() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let squad = a_squad_body_of(&scene);
    let later = a_person_after(&scene, squad);
    scene.debug_pin_combat_mode(Some(true));
    let squad_max = scene.body(squad).health.map_or(0, |h| h.max);
    let squad_mp = scene.body(squad).movement.as_ref().map(|m| m.turn_start_mp);
    let later_max = scene.body(later).health.map_or(0, |h| h.max);
    scene.body_mut(squad).health = Some(health::Health {
        current: squad_max / 2,
        max: squad_max,
    });
    scene.body_mut(squad).current_mp = Some(0);
    scene.body_mut(squad).stat_penalties.apply(3, false);
    scene.body_mut(later).health = Some(health::Health {
        current: 1,
        max: later_max,
    });
    scene.body_mut(later).stat_penalties.apply(3, false);

    scene.debug_pin_combat_mode(Some(false));

    assert_eq!(
        scene.body(squad).health.map(|h| h.current),
        Some(squad_max),
        "боец вышел из боя раненым: лечение до полного не перенесено"
    );
    assert!(
        scene
            .body(squad)
            .stat_penalties
            .slots()
            .iter()
            .all(|&slot| slot == 0),
        "слоты ранений не сброшены выходом из боя"
    );
    assert_eq!(
        scene.body(squad).current_mp,
        squad_mp,
        "полный запас очков на выходе из боя пропал"
    );
    assert_eq!(
        scene.body(later).health.map(|h| h.current),
        Some(later_max),
        "лечение коснулось только отряда — а обход не сужает сторону"
    );
    assert_eq!(scene.combat_exit_recalc(), CombatFlipWalk::Completed);
}

/// «нет» ≙ `sub_569F30` оставляет уже записанное состояние `4`: карта не меняется, а ход всё
/// равно передаётся. «да» ≙ состояние `2`: сцена подменяется.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn no_passes_the_turn_and_yes_leaves_the_level() {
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

    // 1. «нет»
    let before = scene.turn_counter;
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    assert!(scene.exit_question.is_some());
    let command = click_interface(&mut scene, &mut ctx, NO_BUTTON.0, NO_BUTTON.1);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(scene.exit_question.is_none(), "«нет» closes the question");
    assert_eq!(scene.level_name, "h_house", "...and stays on the level");
    for _ in 0..8 {
        scene.pump_turn_ring();
    }
    assert!(
        scene.turn_counter > before,
        "«нет» still ends the turn -- `this[6] = 4` was written BEFORE the question"
    );

    // 2. «да» -- the player is up again (h_house's ring is one side), so the key is not
    // swallowed by `player_input_locked`.
    assert_eq!(scene.current_turn_side(), Some(turn::Side::Player));
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    assert!(scene.exit_question.is_some(), "asked again");
    let command = click_interface(&mut scene, &mut ctx, YES_BUTTON.0, YES_BUTTON.1);
    assert!(
        matches!(command, SceneCmd::Switch(SceneNode::Gpu(_))),
        "«да» must load the destination map -- the whole point of the live-run report"
    );
    assert!(scene.exit_question.is_none());
}

/// ⌨️ Тот же вопрос, но с клавиатуры — **[ДИЗ]** `sub_477370` (слот 37 vtable `0x687C24`):
/// `Y` ≙ `+0x60 := 1`, `N` ≙ `+0x60 := 0`. Живой прогон владельца 2026-08-16: «кнопки Да и Нет
/// должны также выбираться клавишами `y` и `n` — не реализовано».
///
/// Отдельный тест от `the_menu_question_answers_to_y_and_n` намеренно: вопрос
/// поднимается из ДВУХ мест, и проводка одного из них — ровно тот дефект, за который проект
/// платил аудитом («сделано, доказано, зовётся не отовсюду»).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_level_transition_question_answers_to_y_and_n() {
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

    // 1. «нет» с клавиатуры: карта та же, ход всё равно передан (`this[6] = 4` уже записано).
    let before = scene.turn_counter;
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    assert!(scene.exit_question.is_some());
    // ⛔ Сторож против «добавил удобство от себя»: в теле `sub_477370` ровно ДВА `cmp byte ptr`
    // по массиву клавиатуры, поэтому ни `Enter` (та самая клавиша, что вопрос и подняла), ни
    // `Esc`, ни `Space` не отвечают — они по-прежнему проглатываются модальным вопросом.
    for code in [
        KeyCode::Enter,
        KeyCode::Escape,
        KeyCode::Space,
        KeyCode::KeyL,
    ] {
        let command = scene.on_event(key_event(code, true), &mut ctx);
        assert!(
            matches!(command, SceneCmd::Continue),
            "{code:?} must be swallowed"
        );
        assert!(
            scene.exit_question.is_some(),
            "{code:?} must not answer the question"
        );
        assert_eq!(scene.level_name, "h_house");
    }
    let command = scene.on_event(key_event(KeyCode::KeyN, true), &mut ctx);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(scene.exit_question.is_none(), "`N` ≙ `+0x60 := 0`");
    assert_eq!(scene.level_name, "h_house", "...и уровень не покинут");
    for _ in 0..8 {
        scene.pump_turn_ring();
    }
    assert!(
        scene.turn_counter > before,
        "«нет» с клавиатуры обязано вести себя как «нет» мышью: ход передан"
    );

    // 2. «да» с клавиатуры уводит на карту назначения — то же, что клик по `yes`.
    assert_eq!(scene.current_turn_side(), Some(turn::Side::Player));
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    assert!(scene.exit_question.is_some(), "asked again");
    let command = scene.on_event(key_event(KeyCode::KeyY, true), &mut ctx);
    assert!(
        matches!(command, SceneCmd::Switch(SceneNode::Gpu(_))),
        "`Y` ≙ `+0x60 := 1` -> `sub_569F30` state 2: уйти на уровень"
    );
    assert!(scene.exit_question.is_none());
}

/// Сам дефект владельца, по правилу ОРИГИНАЛА: выстрел игрока в Лора включает враждебность
/// bar_guard'ов — и НИЧЕГО кроме.
///
/// * ровно ОДНА запись в журнале отношений — `alignment(bar_guard,player,enemy)`
///   (`_syndicate.act:4`); симметрия (`(B,A)`) живёт внутри [`alignment::Alignment::set_relation`],
///   как внутри двух вызовов `sub_577D30` у акта;
/// * `syndicate` остаётся нейтральным — **красно** наивному правилу «фракция жертвы становится
///   врагом»: `kill_lor` (`_syndicate.act:4`) трогает только bar_guard, а единственный
///   «охранный» триггер `syndicate_under_attack` (`lower.act:86`) мёртв — файл целиком в
///   `/* … */`, мод отключил старую кампанию (см. соседний тест про охрану). Живые пути
///   вражды с синдикатом: `kill_deny`, провалы `syndicate_6/8/9a`, квест Тома,
///   `trade_doshi_1a` (разговор с toshi);
/// * боевой режим НЕ меняется смертью Лора: на фазе 0 он и так включён (пять наёмников,
///   subteam `mercenaries` — враг игрока по `alignment.txt`; золотая строка
///   `combat_mode_at_load.tsv: freezone … 1`), и после смерти Лора он такой же —
///   [`Self::resync_combat_mode_silently`] его пересчитывает.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты freezone), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_player_side_kill_of_lor_enemies_the_syndicate_and_the_bar_guards() {
    let Some(mut scene) = kdr112_reach_freezone() else {
        return;
    };
    assert!(
        scene.combat_mode(),
        "СТЕНД: вход на freezone фазы 0 — в бою из-за наёмников, не из-за Лора"
    );
    let lor = kdr112_body(&scene, "lor");
    let killer = kdr112_body(&scene, "player");

    scene.debug_kill_body(lor, Some(killer));
    kdr112_run_frames(&mut scene, 12);

    // 2026-09-23 (переснятый контракт, docs/audit/recon-faction-relations-model.md):
    // движок sub_575330 пишет syndicate↔player САМ (имя жертвы — «syndicate», слот 3
    // контекста), скрипт kill_lor добавляет bar_guard↔player. Обе пары — ПОСТОЯННЫЕ.
    let overrides = kdr112_overrides();
    for faction in ["syndicate", "bar_guard"] {
        assert!(
            overrides.contains(&(
                faction.to_owned(),
                "player".to_owned(),
                alignment::Relation::Enemy
            )),
            "движок (syndicate) + акт kill_lor (bar_guard) — ровно эти две пары: {overrides:?}"
        );
    }
    assert_eq!(overrides.len(), 2, "никаких третьих: {overrides:?}");
    assert_eq!(
        scene.debug_relation("player", "syndicate"),
        alignment::Relation::Enemy,
        "живая таблица: Синдикат теперь враг — так у оригинала (снимок владельца 22.09)"
    );
    assert_eq!(
        scene.debug_relation("syndicate", "player"),
        alignment::Relation::Enemy
    );
    assert_eq!(
        scene.debug_relation("player", "bar_guard"),
        alignment::Relation::Enemy,
        "акт kill_lor добавил и охрану бара"
    );
    assert_eq!(
        scene.debug_relation("bar_guard", "player"),
        alignment::Relation::Enemy,
        "обратная строка переехала: писателя зовут дважды"
    );
    scene.resync_combat_mode_silently();
    assert!(
        scene.combat_mode(),
        "смерть Лора боевой режим не гасит и не зажигает: наёмники при своём"
    );
}

// Turn order and vision, wired through the scene.

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_fresh_level_load_self_starts_the_players_turn() {
    let Some(scene) = real_h_house() else {
        return;
    };
    assert_eq!(
        scene.current_turn_side(),
        Some(turn::Side::Player),
        "`Self::load` must self-start turn 1 the same way the original's own first frame does"
    );
}

/// The end-turn key no longer PASSES the turn -- it hands the interface's own "end turn" command to
/// the seated player, and `sub_557150`'s driver picks it up on the next frame
/// ([`GameScene::pump_turn_ring`]). Both halves are asserted here, because the gap between them
/// IS the change: the side must still be the player's immediately after the key, and only the
/// frame may move it.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn enter_asks_and_the_next_frame_passes_the_turn() {
    // Кольцо меряется на пустой очереди — иначе гейт хода держал бы его, пока
    // играет вступительная сцена кампании ([`install_triggerless_campaign`]).
    install_triggerless_campaign();
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let frame = std::time::Duration::from_millis(16);
    assert_eq!(scene.current_turn_side(), Some(turn::Side::Player));

    // M8 block 4, part C: `Enter`, not `N` -- `gs_tip_end_turn` reads «Передать ход (Enter)»
    // and `sub_56A420` tests `byte_70DBA4` (`DIK_RETURN`) beside `byte_70DC24`
    // (`DIK_NUMPADENTER`). `N` is the hero scroller now, which is what it is in the original.
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    assert_eq!(
        scene.current_turn_side(),
        Some(turn::Side::Player),
        "the key only asks -- nothing may move the turn before the driver's next frame"
    );
    scene.tick(frame, &mut ctx);
    assert_eq!(scene.current_turn_side(), Some(turn::Side::Enemy));

    // A computer side no longer finishes inside one frame -- it holds the turn while its
    // behaviour tree plays its bodies out (`turn_ring::ComputerPlayer`, `logic::ai_turn`). So
    // the ring is pumped until it comes back round, with a frame budget generous enough for a
    // whole enemy and civilian turn and small enough to fail rather than hang.
    //
    // Raised that budget from 4000 to 12000, and the reason is the milestone's whole
    // point: an AI walk is no longer fast-forwarded when the camera is not watching it, so a
    // side's turn now costs the frames its bodies actually spend walking. Measured on this very
    // level, both computer sides together take ~6160 frames of 16ms -- about a minute and a half
    // of game time for 21 enemies and the civilians. The budget is twice that: enough to be a
    // hang detector, not a stopwatch.
    let mut frames = 0;
    while scene.current_turn_side() != Some(turn::Side::Player) {
        scene.tick(frame, &mut ctx);
        frames += 1;
        assert!(
            frames < 12000,
            "the ring never came back to the player: stuck on {:?}",
            scene.current_turn_side()
        );
    }
    // Both computer sides really did play -- the ring did not skip straight past them.
    assert!(
        frames >= 2,
        "each computer side needs at least its own frame"
    );

    // ...and back on the player, the ring parks again until the key is pressed once more.
    scene.tick(frame, &mut ctx);
    assert_eq!(
        scene.current_turn_side(),
        Some(turn::Side::Player),
        "a human side must hold its turn until asked, however many frames run"
    );
}

/// The enemy side's turn is not a formality any more -- its bodies find the player
/// through `alignment.txt` and shoot at him.
///
/// This is the test the arithmetic ones cannot be: everything it needs (a faction graph, a
/// visible target, a loaded weapon, a resolved shot) comes from the shipped data through the
/// real scene, which is exactly where the M7.1 damage defect hid from 1100 green tests.
///
/// **The stage is a squad ARRIVING on a hostile map**, which is how the game delivers a player
/// body onto one: `police_dept`, whose own crossing point 1 has [ДАН] a phase-0 enemy standing
/// 4.4 units off the patch, and whose 43 hostile bodies are one faction (`police`) rather than
/// two that would rather fight each other.
///
/// `h_house` can no longer host this test, and the reason is the point of the 2026-08-18 fix:
/// a level load seats none of its empty-phase rows, so the `specops` group that used to open
/// fire is not there (it is `spawnz`'s -- `load_population`'s own doc). What remains are five
/// `controller`s and two drones, all at 21 units and further, on `patrol` labels that hold
/// them at their posts by design ([`a_patrolling_body_is_held_near_the_fight_by_its_own_reserve`]).
/// `china_town`, the map `h_house`'s exit 1 really leads to, is no good either for an unrelated
/// reason: its syndicate and police rows are hostile to EACH OTHER and spend their turns
/// shooting each other instead of the arrival.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_enemy_turn_shoots_the_player() {
    // На police_dept вступительный триггер `pol_bus_01_spawn` играет катсцену
    // трамвая с репликой, ждущей игрока, -- гейт хода держал бы кольцо весь её срок
    // ([`install_triggerless_campaign`]).
    install_triggerless_campaign();
    let Some(from) = real_h_house() else {
        return;
    };
    let base = game_dir();
    let mut scene = GameScene::load_arriving(
        Rc::new(Assets::new(base)),
        "police_dept",
        Incoming {
            squad: from.squad().clone(),
            landing_point: Some(1),
            camera_pose: None,
            rng: None,
            maps: None,
            purse: None,
            handbook: None,
        },
        &SystemConfig::default(),
        &mut ignore_load_progress,
    )
    .expect("china_town must load as an arrival destination");
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let frame = std::time::Duration::from_millis(16);

    let player_body = scene
        .bodies()
        .find(|(_, placement)| turn::side_of_team(&placement.team) == Some(turn::Side::Player))
        .map(|(number, _)| number)
        .expect("the carried squad must have landed as a player-side body");
    let before = scene
        .body(player_body)
        .health
        .expect("a person has an HP pool")
        .current;
    assert!(before > 0);

    // Hand the turn over and let the enemy side play itself out -- for as many rounds as it
    // takes the enemy to bring its weapon to bear. Eight rounds is a fight, not a stopwatch:
    // what is pinned is that the enemy side finds the player at all, not how quickly.
    let mut after = before;
    for _ in 0..8 {
        scene.debug_end_turn();
        assert_eq!(scene.current_turn_side(), Some(turn::Side::Enemy));
        // Raised this from 4000 for the same reason as
        // `enter_asks_and_the_next_frame_passes_the_turn`: the enemy side's walks are played at
        // normal speed now, so its turn costs real frames. See that test's own note for the
        // measurement.
        let mut frames = 0;
        while scene.current_turn_side() != Some(turn::Side::Player) {
            scene.tick(frame, &mut ctx);
            frames += 1;
            assert!(
                frames < 12000,
                "the ring never came back to the player: stuck on {:?}",
                scene.current_turn_side()
            );
        }
        // Сработавшая реакция группы («моя команда засекла врага») выводит по
        // игроку целый гарнизон, и за 8 ходов он теперь может погибнуть НАСМЕРТЬ -- номер
        // выбывшего тела снимается с карты (`forget_body_number`), и `body(1)` паникует бы.
        // «Тела нет» -- усиленная форма «в него попали»: бой засчитан.
        after = scene
            .try_body(player_body)
            .and_then(|placement| placement.health)
            .map_or(0, |health| health.current);
        if after < before {
            break;
        }
    }
    assert!(
        after < before,
        "the enemy side must have shot the player: {before} -> {after}"
    );
}

/// A body whose HP reached zero is out of the game -- it cannot be selected, cannot
/// fire, is not fired at and blocks no route.
///
/// Every one of those was broken until this test existed, and a live run proved it: a DEAD
/// player killed an enemy on the turn after his own death, having been handed a fresh 59 move
/// points by the turn-start refill.
///
/// # `R5f`: тело доводится НАСТОЯЩИМ путём гибели, и запись его переживает
///
/// ⛔ **Стратегия гибели здесь подменена на отказывающуюся нарочно**
/// (`[ДИЗ 0x582164: xor al,al]`, [`crate::logic::death::DeathStrategy::FeralCar`]). У
/// согласившейся стратегии `[ДИЗ 0x518C28..0x518C63]` смерть обнуляет слот реестра, и каждая
/// проверка ниже выродилась бы в тавтологию: тела нет — значит нечему ни выделяться, ни
/// ходить, ни стрелять, ни занимать клетку. Отказавшая запись оставляет
/// ([`crate::logic::death::DeathStrategy`], таблица ответов), и все проверки меряют РЕШЕНИЕ, а
/// не отсутствие записи.
///
/// **А пополнение очков хода до такого трупа ДОХОДИТ, и это перенос, а не недосмотр.**
/// `[ДИЗ 0x5573E1..0x5573EF]` у `sub_5573C0` между шагом итератора и `call 0x527570` нет ни
/// одной инструкции — ни чтения здоровья, ни чего-либо ещё. Отсюда красная мутация: верни
/// кто-нибудь в ветку игрока [`Self::begin_side_turn`] страховку `!is_gone()`, снятую задачей
/// `R5.5`, — и последняя проверка упадёт. Прежняя редакция этой половины сравнивала
/// `try_body(...).is_none()` до и после `begin_side_turn`, то есть не меряла ничего:
/// [`Self::bodies`] сам есть обход реестра, а `begin_side_turn` записей не заводит никогда.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_dead_body_is_out_of_the_game() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let player = scene
        .bodies()
        .find(|(_, placement)| turn::side_of_team(&placement.team) == Some(turn::Side::Player))
        .map(|(number, _)| number)
        .expect("h_house places a player body");
    let enemy = scene
        .bodies()
        .find(|(_, placement)| turn::side_of_team(&placement.team) == Some(turn::Side::Enemy))
        .map(|(number, _)| number)
        .expect("h_house places enemies");
    let dead_hex = scene.body(player).hex;

    // Alive first: everything below must be a CHANGE, not a property of the fixture.
    assert!(scene.try_select(player), "a living body selects");
    assert_eq!(scene.occupancy_by_hex()[dead_hex], Some(player as u32));
    assert!(scene
        .side_bodies(turn_ring::PLAYER_SIDE_CODE)
        .contains(&player));
    let full_turn_mp = scene
        .body(player)
        .movement
        .as_ref()
        .map(|movement| movement.turn_start_mp)
        .expect("у бойца отряда есть снимок движения");
    assert!(
        full_turn_mp > 0,
        "боец с нулевым запасом на ход не отличит пополнение от его отсутствия"
    );

    // Kill it -- НАСТОЯЩИМ путём гибели (`sub_518BC0`), но со стратегией, которая слот не
    // отдаёт: иначе записи не станет и мерить будет нечего.
    scene.debug_set_death_strategy(player, crate::logic::death::DeathStrategy::FeralCar);
    scene.body_mut(player).health = Some(health::Health {
        current: 0,
        max: 100,
    });
    scene.selected = None;
    scene.debug_kill_body(player, None);
    assert!(
        scene.try_body(player).is_some(),
        "стратегия ответила 0 -- запись обязана остаться, иначе проверки ниже тавтологичны"
    );

    assert!(scene.is_dead(player));
    assert!(!scene.try_select(player), "a corpse must not select");
    assert!(
        !scene.start_move_along(player, &[dead_hex], activity::MASK_MOVE_PLAYER),
        "a corpse must not walk -- a live run marched one across the map"
    );
    assert!(!scene.fire_between(player, enemy), "a corpse must not fire");
    assert!(
        !scene.fire_between(enemy, player),
        "a corpse is not a target"
    );
    assert_eq!(
        scene.occupancy_by_hex()[dead_hex],
        None,
        "a corpse must not block the route through its hex"
    );
    assert!(
        !scene
            .side_bodies(turn_ring::PLAYER_SIDE_CODE)
            .contains(&player),
        "a corpse must not hold its side's turn"
    );

    // Запас очков хода обнулил сам путь гибели (`Self::retire_dead_body`), а не тест.
    assert_eq!(
        scene.body(player).current_mp,
        Some(0),
        "путь гибели обязан обнулить запас очков хода"
    );

    // ...и пополнение начала хода до этого трупа ДОХОДИТ: страховки по здоровью у
    // `sub_5573C0` нет ни одной инструкции, а запись отказавшей стратегии лежит в реестре и
    // несёт младший байт `0x04`. КРАСНЕЕТ, если вернуть в ветку игрока снятое `!is_gone()`.
    scene.begin_side_turn(turn::Side::Player);
    assert_eq!(
        scene.body(player).current_mp,
        Some(full_turn_mp),
        "обход `(0x700, 4, 0x3B0000)` не выдал труп, оставшийся в реестре: в ветке игрока \
             завелась страховка по здоровью, которой у `sub_5573C0` нет"
    );
}

/// Review convention (`!repeat`, matching every other single-shot binding in
/// `Self::on_event`): an OS key-repeat event must not pass several turns for one held key.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_repeat_enter_event_does_not_advance_the_turn() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let before = scene.current_turn_side();
    scene.on_event(
        UiEvent::Key {
            code: KeyCode::Enter,
            state: UiElementState::Pressed,
            repeat: true,
        },
        &mut ctx,
    );
    assert_eq!(
        scene.current_turn_side(),
        before,
        "a repeat event must not pass the turn"
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn debug_end_turn_matches_the_enter_key() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    assert_eq!(scene.current_turn_side(), Some(turn::Side::Player));
    scene.debug_end_turn();
    assert_eq!(scene.current_turn_side(), Some(turn::Side::Enemy));
}

/// M11-fix, the second half of audit `docs/audit/m5-tactical.md` F2: a stance change is a
/// VISIBILITY event, because `StanceChangeDrv` inherits `SpectatorObserver`
/// (`classes/StanceChangeDrv.c`'s own class header).
///
/// This scene keeps exactly one thing cached off visibility -- [`GameScene::combat_mode`] --
/// so that is what a crouch has to re-derive. The flag is deliberately falsified before the
/// change and must come back agreeing with [`GameScene::recompute_combat_mode`] afterwards; a
/// `set_stance` that only invalidated the move-range overlay (its shape until this fix) leaves
/// the falsified value in place and fails here.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_stance_change_re_derives_the_visibility_flag_this_scene_caches() {
    let Some(mut scene) = real_level("h_house") else {
        return;
    };
    let expected = scene.recompute_combat_mode();
    // Deliberately stale, the way it would be after a crouch that changed who sees whom.
    scene.combat_mode = !expected;
    let mut changed_index = None;
    for index in scene.body_numbers().collect::<Vec<_>>() {
        if scene
            .set_stance(index, movepoints::Stance::Crouch)
            .is_some_and(|change| change.changed)
        {
            changed_index = Some(index);
            break;
        }
    }
    let index =
        changed_index.expect("h_house must hold at least one body that can afford to crouch");
    assert!(scene.body(index).stance.is_crouching());
    assert_eq!(
        scene.combat_mode, expected,
        "the crouch left `combat_mode` at the falsified value -- nothing re-derived it"
    );
}

/// The AIM turn is priced by the same seam as a sweep leg -- `sub_5AE170` is one function and
/// both `think*` callers go through it, so [`GameScene::queue_rotation`] is exercised on the
/// [`activity::MASK_ROTATE_AIM`] mask too rather than only on the sweep's.
///
/// A half turn, so the price is the shipped threshold's maximum (`pi / (pi/4)` = 4 MP) and a
/// wrong threshold could not hide behind a coincidence.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_aim_turn_is_priced_by_the_same_seam_as_a_sweep_leg() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let unit_inv = scene.unit_inv.expect("h_house must resolve unit_inv.txt");
    let body = scene
        .bodies()
        .find(|(_, placement)| placement.current_mp.is_some())
        .map(|(number, _)| number)
        .expect("h_house must place at least one body this port keeps an MP balance for");
    scene.body_mut(body).facing_degrees = 0.0;

    assert!(scene.queue_rotation(body, std::f32::consts::PI, activity::MASK_ROTATE_AIM));

    let rotation = scene.active_rotation.as_ref().expect("queued");
    assert!(rotation.billing_enabled, "MASK_ROTATE_AIM carries bit 0");
    assert_eq!(
        rotation.mp_reserve,
        i32::try_from(movepoints::turn_cost(0.0, std::f32::consts::PI, &unit_inv))
            .expect("a turn price fits an i32")
    );
    assert_eq!(
        rotation.mp_reserve, 4,
        "a 180-degree turn at the shipped 45-degree threshold is the 4 MP maximum"
    );
}

/// (глазные прогоны 09.09): `disappear` носителя БЕЗ продолжения (`spawnz`) —
/// экипаж ждёт новый корпус один прогон скриптовой очереди, и, не дождавшись, выбрасывается
/// видимо на клетки вокруг места носителя ([`GameScene::drop_stranded_respawn_crews`] ≙ путь
/// гибели `sub_5824F0` → `sub_598770`). У оригинала пассажиры остаются «в никуда» (разведка
/// `docs/audit/2026-09-09-kdr144-crew-of-vanishing-carrier.md` §1) — порт с переиспользованием
/// номеров себе этого позволить не может. Живой прогон до правки: трамвай уехал телепортом
/// (`_bus_turn.act`: `disappear`+`spawnz`), хакер остался запаркованным навсегда и «бежал от
/// точки посадки одними кружками выделения».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_vanishing_carrier_drops_its_crew_visible_beside_it() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    let beside = a_free_cell_beside(&scene, jeep, 0);
    let moru = a_player_mechanic(&mut scene, beside);
    assert!(scene.debug_board_carrier(jeep, moru));
    assert_eq!(scene.debug_body_carrier(moru), Some(jeep));
    assert_eq!(scene.drawn_body(moru), None, "фигура посаженного скрыта");
    let jeep_hex = scene.body(jeep).hex;
    let jeep_rings = scene.body(jeep).footprint_rings;

    use crate::logic::pol::world::ScriptWorld as _;
    assert_eq!(scene.disappear("jeep"), 1, "jeep обязан уйти с уровня");
    // Выброс — фолбэйком ПОСЛЕ дедлайна (2 с ≈ 120 тиков): ранние кадры экипаж просто ждёт.
    tick_china_town(&mut scene, 130);

    assert_eq!(
        scene.debug_body_carrier(moru),
        None,
        "экипаж не отцепился от исчезнувшей машины"
    );
    assert!(
        scene.drawn_body(moru).is_some(),
        "фигура пассажира обязана вернуться на карту (unpark при выбросе)"
    );
    // Клетка выброса — из облочки габарита носителя: |dx|/|dy| в пределах колец+2.
    let grid = scene.debug_grid().expect("china_town ships a grid");
    let (jx, jy) = grid.coords(jeep_hex).expect("hex джипа валиден");
    let (mx, my) = grid
        .coords(scene.body(moru).hex)
        .expect("клетка выброса валидна");
    let reach = i64::from(jeep_rings as i64 + 2);
    assert!(
        (mx as i64 - jx as i64).abs() <= reach && (my as i64 - jy as i64).abs() <= reach,
        "пассажир выброшен у места исчезнувшего носителя ({jx},{jy}), а не у точки посадки: \
             встал на ({mx},{my})"
    );
}

/// Второй проход `sub_5573C0` `[ДИЗ 0x55743E..0x5574B0]` на ходу игрока —
/// ЧУЖАЯ техника с вместимостью получает SET очков прототипа.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_player_turn_refills_foreign_cars_with_capacity() {
    // Строки `city_bus_02*` стоят в china_town.txt с ПУСТОЙ фазой — при загрузке их нет,
    // ставится только скриптом. Тот же приём, что в `tests/logic_carrier_wiring.rs`.
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::squad::roster::reset();
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::from_sources(
        vec![(
            "bus.act".to_owned(),
            b"strigger bus_refill = context(china_town,0) : spawnz(city_bus_02).\n".to_vec(),
        )],
    ));
    pin_level_rng("china_town");
    let assets = Rc::new(Assets::new(base));
    let mut scene = GameScene::load(assets, "china_town")
        .unwrap_or_else(|error| panic!("china_town must load: {error}"));
    tick_china_town(&mut scene, 12);
    crate::logic::squad::roster::reset();

    let bus = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "city_bus_02")
        .map(|(number, _)| number)
        .expect("акт поставил трамвай city_bus_02");
    let full = scene
        .body(bus)
        .movement
        .as_ref()
        .expect("у техники есть пул")
        .turn_start_mp;
    assert_eq!(full, 60, "tech.txt: city_bus_02 movepoints = 60");
    assert!(
        scene.body(bus).carrier_capacity > 0,
        "у автобуса capacity 12"
    );
    scene.debug_set_current_mp(bus, 1);

    // Круг ходов: Player -> (computer sides) -> Player. Второй Player ход запускает второй
    // проход.
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let frame = std::time::Duration::from_millis(16);
    scene.debug_end_turn();
    let mut frames = 0;
    while scene.current_turn_side() != Some(turn::Side::Player) {
        scene.tick(frame, &mut ctx);
        frames += 1;
        assert!(frames < 24000, "кольцо не вернулось к игроку");
    }
    assert_eq!(
        scene.body(bus).current_mp,
        Some(full),
        "чужая техника с capacity != 0 не дозаправлена началом хода игрока (второй проход)"
    );
}
