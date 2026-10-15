//! Тесты сцены: ходы, боевой режим, кампания.

use super::*;

/// Боец на стыке + `Enter` ⇒ вопрос «выйти на уровень?», и ход НЕ передан (раньше `Enter` уходил прямо в кольцо ходов, вопроса не появлялось, ходил следующим AI).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn ending_the_turn_on_a_crossing_hex_asks_to_leave_instead_of_passing_the_turn() {
    let mut scene = real_h_house();
    quiet_after_load();
    let Some((hex, mask)) = walk_the_party_onto_a_crossing(&mut scene) else {
        eprintln!("skip: h_house offered no reachable crossing hex");
        return;
    };
    // Вся партия (здесь одно тело) делит площадку — аккумулятор `sub_566740` по И.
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
    let before = scene.turn.counter;

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);

    assert!(
        scene.questions.exit.is_some(),
        "`Enter` with the party on a crossing point must ASK, not hand the turn to the AI"
    );
    assert_eq!(
        scene.questions.exit.as_ref().map(|pending| pending.slot),
        Some(1)
    );
    // Ход действительно не сдвинулся: считается, а не читается по СТОРОНЕ — кольцо h_house возвращает игроку его же ход (после ходьбы, кончившей бой, тела только у одной стороны), `current_turn_side` в обоих случаях `Player` и пропустил бы мутанта, всё равно кончающего ход.
    for _ in 0..8 {
        scene.pump_turn_ring();
    }
    assert_eq!(
        scene.turn.counter, before,
        "the exit REPLACES the turn pass (`sub_569F30` writes state 2 over the 4)"
    );
}

/// Первый человек ПОСЛЕ номера `after` — любой враг: обход смены боевого режима идёт по возрастанию слота и НЕ сужает сторону (`{ДИЗ 0x5C39EB: push 0xff}`).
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

/// Труп обрывает ВХОД в бой, и последующие тела своих очков не получают: `{ДИЗ 0x5C3A42: je 0x5C3A6B}` — прыжок на эпилог всей функции, ПОСЛЕ проверки и ДО заливки MP самого трупа (`0x5C3A5C`). Краснеет на `continue` (враг после трупа получил бы полный запас) и на `break` (обход вернул бы «дошёл до конца»). У входа `return`/`break` ненаблюдаемы (обе ветки в один эпилог `0x5C3A6B`, хвоста нет); итог перечисления несёт ПАРНЫЙ узел (`0x5C3B7A` → мимо хвоста `0x5C3D42`), перечисление у порта одно на оба — форма обязана совпадать.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_zero_hp_body_aborts_the_combat_enter_handout() {
    let mut scene = real_h_house();
    let squad = a_squad_body_of(&scene);
    let later = a_person_after(&scene, squad);
    scene.debug_pin_combat_mode(Some(false));
    // Труп — МЛАДШИЙ слот (отряд), наблюдаемый — СТАРШИЙ (враг): обход по возрастанию номера, враг стоит ЗА трупом.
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

/// Труп обрывает ВЫХОД из боя до ВСЕХ записей текущего тела: `{ДИЗ 0x5C3B7A: je 0x5C3D4E}` — эпилог МИМО хвоста `0x5C3D42`; до обрыва не доходит ни одна запись: ни MP (`0x5C3B98`), ни сброс пяти слотов (`0x5C3C60`), ни лечение (`0x5C3CAA`). Краснеет на `continue` (враг после трупа вылечился бы) и на `break` (обход отчитался бы «дошёл до конца»).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_zero_hp_body_aborts_the_combat_exit_recalc() {
    let mut scene = real_h_house();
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

/// Вторая половина `sub_5C3AE0`: выход из боя лечит ДО ПОЛНОГО и сбрасывает пять слотов ранений. Порядок на тело снят дизассемблером ([`Self::combat_exit_recalc`]); «лечение» — именно здоровье: цель `sub_516500` делит HP в полоске (`sub_5697A0`) и значит «здоров полностью» (`sub_526B50`). Краснеет на реализации, переносящей только MP: раненый после боя остался бы раненым, слоты ненулевыми.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn leaving_combat_heals_to_full_and_resets_the_wound_slots() {
    let mut scene = real_h_house();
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

/// «Нет» ≙ `sub_569F30` оставляет записанное состояние `4`: карта не меняется, ход всё равно передаётся. «Да» ≙ состояние `2`: сцена подменяется.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn no_passes_the_turn_and_yes_leaves_the_level() {
    let mut scene = real_h_house();
    quiet_after_load();
    if walk_the_party_onto_a_crossing(&mut scene).is_none() {
        eprintln!("skip: h_house offered no reachable crossing hex");
        return;
    }
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);

    // 1. «нет»
    let before = scene.turn.counter;
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    assert!(scene.questions.exit.is_some());
    let command = click_interface(&mut scene, &mut ctx, NO_BUTTON.0, NO_BUTTON.1);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(scene.questions.exit.is_none(), "«нет» closes the question");
    assert_eq!(scene.level.name, "h_house", "...and stays on the level");
    for _ in 0..8 {
        scene.pump_turn_ring();
    }
    assert!(
        scene.turn.counter > before,
        "«нет» still ends the turn -- `this[6] = 4` was written BEFORE the question"
    );

    // 2. «да»: игрок снова ходит (кольцо h_house — одна сторона), так что клавиша не проглочена `player_input_locked`.
    assert_eq!(scene.current_turn_side(), Some(turn::Side::Player));
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    assert!(scene.questions.exit.is_some(), "asked again");
    let command = click_interface(&mut scene, &mut ctx, YES_BUTTON.0, YES_BUTTON.1);
    assert!(
        matches!(command, SceneCmd::Switch(SceneNode::Gpu(_))),
        "«да» must load the destination map -- the whole point of the live-run report"
    );
    assert!(scene.questions.exit.is_none());
}

/// Тот же вопрос с клавиатуры — {ДИЗ} `sub_477370` (слот 37 vtable `0x687C24`): `Y` ≙ `+0x60 := 1`, `N` ≙ `+0x60 := 0` («кнопки Да и Нет должны выбираться клавишами `y` и `n`»). Отдельный тест от `the_menu_question_answers_to_y_and_n` намеренно: вопрос поднимается из ДВУХ мест, и проводка одного — дефект «сделано, доказано, зовётся не отовсюду».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_level_transition_question_answers_to_y_and_n() {
    let mut scene = real_h_house();
    quiet_after_load();
    if walk_the_party_onto_a_crossing(&mut scene).is_none() {
        eprintln!("skip: h_house offered no reachable crossing hex");
        return;
    }
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);

    // 1. «нет» с клавиатуры: карта та же, ход передан (`this[6] = 4` уже записано).
    let before = scene.turn.counter;
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    assert!(scene.questions.exit.is_some());
    // Сторож против «добавил удобство от себя»: в теле `sub_477370` ровно ДВА `cmp byte ptr` по массиву клавиатуры, поэтому ни `Enter` (клавиша, поднявшая вопрос), ни `Esc`, ни `Space` не отвечают — модальный вопрос их проглатывает.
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
            scene.questions.exit.is_some(),
            "{code:?} must not answer the question"
        );
        assert_eq!(scene.level.name, "h_house");
    }
    let command = scene.on_event(key_event(KeyCode::KeyN, true), &mut ctx);
    assert!(matches!(command, SceneCmd::Redraw));
    assert!(scene.questions.exit.is_none(), "`N` ≙ `+0x60 := 0`");
    assert_eq!(scene.level.name, "h_house", "...и уровень не покинут");
    for _ in 0..8 {
        scene.pump_turn_ring();
    }
    assert!(
        scene.turn.counter > before,
        "«нет» с клавиатуры обязано вести себя как «нет» мышью: ход передан"
    );

    // 2. «да» с клавиатуры уводит на карту назначения — то же, что клик по `yes`.
    assert_eq!(scene.current_turn_side(), Some(turn::Side::Player));
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    assert!(scene.questions.exit.is_some(), "asked again");
    let command = scene.on_event(key_event(KeyCode::KeyY, true), &mut ctx);
    assert!(
        matches!(command, SceneCmd::Switch(SceneNode::Gpu(_))),
        "`Y` ≙ `+0x60 := 1` -> `sub_569F30` state 2: уйти на уровень"
    );
    assert!(scene.questions.exit.is_none());
}

/// Выстрел игрока в Лора включает враждебность bar_guard'ов по правилу ОРИГИНАЛА — и НИЧЕГО кроме:
/// * ровно ОДНА запись в журнале отношений — `alignment(bar_guard,player,enemy)` (`_syndicate.act:4`); симметрия живёт внутри [`alignment::Alignment::set_relation`], как внутри двух вызовов `sub_577D30` у акта;
/// * `syndicate` остаётся нейтральным — красно наивному правилу «фракция жертвы становится врагом»: `kill_lor` трогает только bar_guard, а единственный «охранный» триггер `syndicate_under_attack` (`lower.act:86`) мёртв — файл целиком в `/* … */`, мод отключил старую кампанию. Живые пути вражды с синдикатом: `kill_deny`, провалы `syndicate_6/8/9a`, квест Тома, `trade_doshi_1a`;
/// * боевой режим смертью Лора НЕ меняется: на фазе 0 он включён (пять наёмников, subteam `mercenaries` — враг игрока по `alignment.txt`; золотая строка `combat_mode_at_load.tsv: freezone … 1`), после смерти такой же ([`Self::resync_combat_mode_silently`]).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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

    // Движок `sub_575330` пишет syndicate↔player САМ (имя жертвы — «syndicate», слот 3 контекста), скрипт kill_lor добавляет bar_guard↔player. Обе пары ПОСТОЯННЫЕ.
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
    // Третья — провал `talk(lor)` (`sub_628310`) у квестов с `failons`: player→syndicate.
    assert_eq!(
        overrides.len(),
        3,
        "две пары + провал talk(lor): {overrides:?}"
    );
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

// Порядок ходов и видимость через сцену.

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_fresh_level_load_self_starts_the_players_turn() {
    let scene = real_h_house();
    assert_eq!(
        scene.current_turn_side(),
        Some(turn::Side::Player),
        "`Self::load` must self-start turn 1 the same way the original's own first frame does"
    );
}

/// Клавиша конца хода больше не ПЕРЕДАЁТ ход: она отдаёт «end turn» интерфейса посаженному игроку, и драйвер `sub_557150` подхватывает его на следующем кадре ([`GameScene::pump_turn_ring`]). Проверяются обе половины, потому что разрыв между ними и есть изменение: сразу после клавиши сторона всё ещё игрока, сдвинуть её может только кадр.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn enter_asks_and_the_next_frame_passes_the_turn() {
    // Кольцо меряется на пустой очереди: иначе гейт хода держал бы его, пока играет вступительная сцена ([`install_triggerless_campaign`]).
    install_triggerless_campaign();
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let frame = std::time::Duration::from_millis(16);
    assert_eq!(scene.current_turn_side(), Some(turn::Side::Player));

    // `Enter`, а не `N`: `gs_tip_end_turn` читает «Передать ход (Enter)», и `sub_56A420` проверяет `byte_70DBA4` (`DIK_RETURN`) рядом с `byte_70DC24` (`DIK_NUMPADENTER`). `N` теперь — скроллер героев, как у оригинала.
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    assert_eq!(
        scene.current_turn_side(),
        Some(turn::Side::Player),
        "the key only asks -- nothing may move the turn before the driver's next frame"
    );
    scene.tick(frame, &mut ctx);
    assert_eq!(scene.current_turn_side(), Some(turn::Side::Enemy));

    // Компьютерная сторона не кончает за один кадр: держит ход, пока дерево поведения отыгрывает тела (`turn_ring::ComputerPlayer`, `logic::ai_turn`). Кольцо качается, пока не вернётся к игроку, с запасом кадров на целый ход врага и гражданских — достаточным, чтобы упасть, а не зависнуть. Запас поднят с 4000 до 12000: ИИ-ходьба больше не перематывается, когда камера не смотрит, ход стороны стоит кадров, которые тела тратят на ходьбу; на этом уровне обе компьютерные стороны вместе ~6160 кадров по 16 мс (~полторы минуты игрового времени на 21 врага и гражданских). Запас вдвое больше: детектор зависания, а не секундомер.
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
    // Обе компьютерные стороны отыграли: кольцо не проскочило мимо них.
    assert!(
        frames >= 2,
        "each computer side needs at least its own frame"
    );

    // Назад на игроке: кольцо паркуется, пока клавишу не нажмут снова.
    scene.tick(frame, &mut ctx);
    assert_eq!(
        scene.current_turn_side(),
        Some(turn::Side::Player),
        "a human side must hold its turn until asked, however many frames run"
    );
}

/// Ход вражеской стороны не формальность: её тела находят игрока по `alignment.txt` и стреляют. Арифметические тесты таким быть не могут: всё нужное (граф фракций, видимая цель, заряженное оружие, решённый выстрел) приходит из шипнутых данных через настоящую сцену — там и пряталось дефектное уменьшение урона от 1100 зелёных тестов.
/// Стенд — отряд, ПРИЕЗЖАЮЩИЙ на враждебную карту (так игра доставляет тело игрока): `police_dept`, чья точка перехода 1 имеет {ДАН} врага фазы 0 в 4.4 юнитах от площадки, а 43 враждебных тела — одна фракция (`police`), а не две, предпочитающие драться друг с другом. `h_house` не годится: загрузка уровня не сажает строки с пустой фазой, группа `specops` (она открывала огонь) принадлежит `spawnz` (`load_population`); остаются пять `controller` и два дрона на 21+ юнитов, на `patrol`-метках, держащих их на постах ([`a_patrolling_body_is_held_near_the_fight_by_its_own_reserve`]). `china_town` (куда ведёт exit 1 `h_house`) тоже не годится: её синдикат и полиция враждебны ДРУГ ДРУГУ и тратят ходы на стрельбу друг в друга.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_enemy_turn_shoots_the_player() {
    // На police_dept вступительный триггер `pol_bus_01_spawn` играет катсцену трамвая с репликой, ждущей игрока, и гейт хода держал бы кольцо весь её срок ([`install_triggerless_campaign`]).
    install_triggerless_campaign();
    let from = real_h_house();
    let base = game_dir();
    let mut scene = GameScene::open(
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

    // Ход отдаётся, враждебная сторона отыгрывает себя — столько раундов, сколько нужно, чтобы вывести оружие на цель. Восемь раундов — бой, не секундомер: закреплено, что вражеская сторона ВООБЩЕ находит игрока, а не как быстро.
    let mut after = before;
    for _ in 0..8 {
        scene.debug_end_turn();
        assert_eq!(scene.current_turn_side(), Some(turn::Side::Enemy));
        // Запас поднят с 4000 по той же причине, что в `enter_asks_and_the_next_frame_passes_the_turn` (ходьба врага идёт с нормальной скоростью, ход стоит реальных кадров; замер — там).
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
        // Реакция группы («моя команда засекла врага») выводит против игрока целый гарнизон, и за 8 ходов он может погибнуть НАСМЕРТЬ: номер выбывшего тела снимается с карты (`forget_body_number`), и `body(1)` паниковал бы. «Тела нет» — усиленная форма «в него попали»: бой засчитан.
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

/// Тело с нулевым HP выбыло из игры: не выделяется, не стреляет, по нему не стреляют, маршрут не блокирует (раньше нет, и мёртвый игрок убивал врага на следующем ходу, получив от пополнения начала хода свежие 59 очков).
/// Тело доводится НАСТОЯЩИМ путём гибели, запись переживает: стратегия гибели подменена на отказывающуюся нарочно (`{ДИЗ 0x582164: xor al,al}`, [`crate::logic::death::DeathStrategy::FeralCar`]). У согласившейся (`{ДИЗ 0x518C28..0x518C63}`) смерть обнуляет слот реестра, и каждая проверка выродилась бы в тавтологию: тела нет — нечему выделяться, ходить, стрелять, занимать клетку. Отказавшая запись остаётся ([`crate::logic::death::DeathStrategy`]), и проверки меряют РЕШЕНИЕ, а не отсутствие записи.
/// Пополнение очков хода до такого трупа ДОХОДИТ — это перенос: `{ДИЗ 0x5573E1..0x5573EF}` у `sub_5573C0` между шагом итератора и `call 0x527570` нет ни одной инструкции (ни чтения здоровья). Красная мутация: вернуть в ветку игрока [`Self::begin_side_turn`] страховку `!is_gone()` — последняя проверка упадёт. Прежняя редакция сравнивала `try_body(...).is_none()` до и после `begin_side_turn`, то есть не меряла ничего: [`Self::bodies`] сам обход реестра, а `begin_side_turn` записей не заводит.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_dead_body_is_out_of_the_game() {
    let mut scene = real_h_house();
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

    // Сначала живое: всё ниже должно быть ИЗМЕНЕНИЕМ, а не свойством фикстуры.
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

    // Убиваем НАСТОЯЩИМ путём гибели (`sub_518BC0`), но со стратегией, которая слот не отдаёт: иначе записи не станет и мерить будет нечего.
    scene.debug_set_death_strategy(player, crate::logic::death::DeathStrategy::FeralCar);
    scene.body_mut(player).health = Some(health::Health {
        current: 0,
        max: 100,
    });
    scene.world.selected = None;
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

    // Пополнение начала хода до этого трупа ДОХОДИТ: у `sub_5573C0` страховки по здоровью нет ни одной инструкцией, а запись отказавшей стратегии лежит в реестре и несёт младший байт `0x04`. Краснеет, если вернуть в ветку игрока снятое `!is_gone()`.
    scene.begin_side_turn(turn::Side::Player);
    assert_eq!(
        scene.body(player).current_mp,
        Some(full_turn_mp),
        "обход `(0x700, 4, 0x3B0000)` не выдал труп, оставшийся в реестре: в ветке игрока \
             завелась страховка по здоровью, которой у `sub_5573C0` нет"
    );
}

/// Соглашение `!repeat`, как у каждой разовой привязки `Self::on_event`: повтор клавиши ОС не должен передавать несколько ходов за одну зажатую клавишу.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_repeat_enter_event_does_not_advance_the_turn() {
    let mut scene = real_h_house();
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

/// Смена стороны пишет в ленту строку `str_res` по коду НОВОЙ стороны (`sub_557150`: `sub_5230E0` по `game_new_enemy_turn`/`game_new_turn`/`game_new_neutral_turn` → `sub_56E350`); скобки — часть строки данных. Порядок кольца 4 → 2 → 8 → 4.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_change_of_side_writes_its_banner_into_the_message_feed() {
    let mut scene = real_level("china_town");
    // Вступительная реплика china_town держит кольцо (гейт `sub_510260`): кампания без триггеров.
    install_triggerless_campaign();
    scene.debug_pin_combat_mode(Some(true));
    let before = scene.messages.lines.len();
    scene.debug_end_turn();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    for _ in 0..30000 {
        scene.tick(std::time::Duration::from_millis(16), &mut ctx);
        if scene.messages.lines[before..]
            .iter()
            .filter(|line| line.starts_with('['))
            .count()
            >= 3
        {
            break;
        }
    }
    let banners: Vec<String> = scene.messages.lines[before..]
        .iter()
        .filter(|line| line.starts_with('['))
        .cloned()
        .collect();
    let strings = &scene.level.strings;
    let want: Vec<String> = [
        "game_new_enemy_turn",
        "game_new_neutral_turn",
        "game_new_turn",
    ]
    .iter()
    .map(|key| strings.get(key).to_owned())
    .collect();
    assert!(want.iter().all(|line| line.starts_with('[')), "{want:?}");
    assert_eq!(banners, want);
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn debug_end_turn_matches_the_enter_key() {
    let mut scene = real_h_house();
    assert_eq!(scene.current_turn_side(), Some(turn::Side::Player));
    scene.debug_end_turn();
    assert_eq!(scene.current_turn_side(), Some(turn::Side::Enemy));
}

/// Смена стойки — событие ВИДИМОСТИ: `StanceChangeDrv` наследует `SpectatorObserver` (`classes/StanceChangeDrv.c`). Сцена кэширует от видимости одно — [`CombatMode::current`], его и должен пересчитать присед. Флаг нарочно фальсифицируется до смены и после обязан сойтись с [`GameScene::recompute_combat_mode`]; `set_stance`, лишь сбрасывавший оверлей дальности, оставил бы фальшивое значение и упал здесь.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_stance_change_re_derives_the_visibility_flag_this_scene_caches() {
    let mut scene = real_level("h_house");
    let expected = scene.recompute_combat_mode();
    // Нарочно устарел, как после приседа, изменившего, кто кого видит.
    scene.world.combat.current = !expected;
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
        scene.world.combat.current, expected,
        "the crouch left `combat_mode` at the falsified value -- nothing re-derived it"
    );
}

/// Поворот на прицеливание оплачивается тем же швом, что нога обхода: `sub_5AE170` — одна функция, и оба `think*` идут через неё, поэтому [`GameScene::queue_rotation`] проверяется и на маске [`activity::MASK_ROTATE_AIM`], а не только обхода. Полуоборот, чтобы цена была максимумом шипнутого порога (`pi / (pi/4)` = 4 MP) и неверный порог не прятался за совпадением.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_aim_turn_is_priced_by_the_same_seam_as_a_sweep_leg() {
    let mut scene = real_h_house();
    let unit_inv = scene
        .level
        .unit_inv
        .expect("h_house must resolve unit_inv.txt");
    let body = scene
        .bodies()
        .find(|(_, placement)| placement.current_mp.is_some())
        .map(|(number, _)| number)
        .expect("h_house must place at least one body this port keeps an MP balance for");
    scene.body_mut(body).facing_degrees = 0.0;

    assert!(scene.queue_rotation(body, std::f32::consts::PI, activity::MASK_ROTATE_AIM));

    let rotation = scene.turn.active_rotation.as_ref().expect("queued");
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

/// `disappear` носителя БЕЗ продолжения (`spawnz`): экипаж ждёт новый корпус один прогон скриптовой очереди и, не дождавшись, выбрасывается видимо на клетки вокруг места носителя ([`GameScene::drop_stranded_respawn_crews`] ≙ путь гибели `sub_5824F0` → `sub_598770`). У оригинала пассажиры остаются «в никуда» — порт с переиспользованием номеров этого себе позволить не может. Раньше трамвай уезжал телепортом (`_bus_turn.act`: `disappear`+`spawnz`), хакер оставался запаркованным навсегда и «бежал от точки посадки одними кружками выделения».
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
    // Выброс — фолбэком ПОСЛЕ дедлайна (2 с ≈ 120 тиков): ранние кадры экипаж просто ждёт.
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
    // Клетка выброса — из оболочки габарита носителя: |dx|/|dy| в пределах колец+2.
    let grid = scene.debug_grid().expect("china_town ships a grid");
    let (jx, jy) = grid.coords(jeep_hex).expect("hex джипа валиден");
    let (mx, my) = grid
        .coords(scene.body(moru).hex)
        .expect("клетка выброса валидна");
    let reach = jeep_rings as i64 + 2;
    assert!(
        (mx as i64 - jx as i64).abs() <= reach && (my as i64 - jy as i64).abs() <= reach,
        "пассажир выброшен у места исчезнувшего носителя ({jx},{jy}), а не у точки посадки: \
             встал на ({mx},{my})"
    );
}

/// Второй проход `sub_5573C0` `{ДИЗ 0x55743E..0x5574B0}` на ходу игрока: ЧУЖАЯ техника с вместимостью получает SET очков прототипа.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_player_turn_refills_foreign_cars_with_capacity() {
    // Строки `city_bus_02*` стоят в china_town.txt с ПУСТОЙ фазой — при загрузке их нет, ставит только скрипт (тот же приём, что в `tests/logic_carrier_wiring.rs`).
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

    // Круг ходов: Player → (компьютерные стороны) → Player; второй ход Player запускает второй проход.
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

/// Боец игрока на h_house стоит в горящем гексе: огонь под ним лежит в `cell+0x2C`. Возвращает номер тела, у которого есть здоровье.
fn a_player_body_standing_in_fire(scene: &mut GameScene) -> usize {
    let body = scene
        .bodies()
        .find(|(_, placement)| {
            placement.team == crate::logic::squad::PLAYER_TEAM && placement.health.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house ставит бойца игрока со здоровьем");
    let hex = scene.body(body).hex;
    let centre = scene.world.grid.as_ref().expect("grid").hexes[hex].center;
    // Клинья выбираются жребием: поджигать, пока гекс бойца не попадёт в огонь (занятые клетки пропускаются сами).
    for _ in 0..40 {
        if scene.debug_fire_amount_at(hex).is_some() {
            break;
        }
        scene.debug_ignite_ground(centre, 4.0, 10.0);
    }
    assert!(
        scene.debug_fire_amount_at(hex).is_some(),
        "предусловие: гекс бойца горит"
    );
    let placement = scene.body_mut(body);
    placement.health = Some(crate::logic::health::Health {
        current: 100,
        max: 100,
    });
    placement.regeneration = 0;
    placement.periodic_damage = 0;
    body
}

fn flame_points(scene: &GameScene, body: usize) -> i32 {
    match crate::logic::damage::route(
        10.0,
        crate::logic::items::DamageType::Flame,
        scene.body(body).resistances,
    ) {
        crate::logic::damage::DamageOutcome::Health(points) => points,
        other => panic!("flame идёт в здоровье, а не {other:?}"),
    }
}

/// `sub_530710` шаг 6 {ДИЗ 0x5308DF..}: НАЧАЛО хода стороны тела, стоящего на горящем гексе, жжёт его огнём `cell+0x2C` — без единого шага и на КАЖДЫЙ следующий ход, пока клин горит.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_body_standing_in_ground_fire_burns_at_every_start_of_its_turn() {
    let mut scene = real_h_house();
    quiet_after_load();
    let body = a_player_body_standing_in_fire(&mut scene);
    let points = flame_points(&scene, body);
    assert!(points > 0, "огонь 10.0 пробивает сопротивление бойца");
    scene.begin_side_turn(turn::Side::Player);
    assert_eq!(
        scene.body(body).health.map(|h| h.current),
        Some(100 - points),
        "первое начало хода: ожог"
    );
    scene.begin_side_turn(turn::Side::Player);
    assert_eq!(
        scene.body(body).health.map(|h| h.current),
        Some(100 - 2 * points),
        "СЛЕДУЮЩИЙ ход: ожог снова (огонь не сгорает после применения)"
    );
}

/// Ожог идёт на начале хода СВОЕЙ стороны тела (обход `sub_5573C0` по стороне): ход другой стороны тело игрока не трогает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn another_sides_turn_start_does_not_burn_the_body() {
    let mut scene = real_h_house();
    quiet_after_load();
    let body = a_player_body_standing_in_fire(&mut scene);
    scene.begin_side_turn(turn::Side::Enemy);
    assert_eq!(scene.body(body).health.map(|h| h.current), Some(100));
}

/// Гексы без огня ожога не дают: после гашения клиньев начало хода ничего не отнимает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_burnt_out_hex_burns_nobody_at_the_start_of_a_turn() {
    let mut scene = real_h_house();
    quiet_after_load();
    let body = a_player_body_standing_in_fire(&mut scene);
    for _ in 0..=crate::level::effects::GROUND_FLAME_TURNS {
        scene.audio.effects.risk_site_tick();
    }
    assert!(scene.debug_burning_cells().is_empty());
    scene.begin_side_turn(turn::Side::Player);
    assert_eq!(scene.body(body).health.map(|h| h.current), Some(100));
}

/// `sub_515EE0` {ДИЗ 0x530710}: у сидящего в машине тела ветка опасности клетки пропускается (`goto LABEL_19`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_seated_body_is_not_burned_by_the_hex_it_was_left_on() {
    let mut scene = real_h_house();
    quiet_after_load();
    let body = a_player_body_standing_in_fire(&mut scene);
    let other = scene
        .body_numbers()
        .find(|&number| number != body)
        .expect("на h_house есть другое тело");
    scene.seat_passenger(body, Some(other));
    scene.begin_side_turn(turn::Side::Player);
    assert_eq!(scene.body(body).health.map(|h| h.current), Some(100));
}

/// Огонь добивает: ожог до нуля здоровья — гибель тела без убийцы (хвост шага 6: пустой пул -> `sub_518BC0(тело, 0)`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn ground_fire_at_the_start_of_a_turn_can_kill() {
    let mut scene = real_h_house();
    quiet_after_load();
    let body = a_player_body_standing_in_fire(&mut scene);
    scene.body_mut(body).health = Some(crate::logic::health::Health {
        current: 1,
        max: 100,
    });
    scene.begin_side_turn(turn::Side::Player);
    assert!(
        scene.try_body(body).is_none_or(|p| p.is_gone()),
        "тело погибло от огня"
    );
}

/// Горящая земля считает не концы ходов сторон, а НАЧАЛА ходов игрока (событие `{4, 0}`, `sub_5302E0`): полный круг Player -> компьютерные стороны -> Player снимает ровно один тик, и клин с литералом `3` остаётся с `2`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_full_round_of_turns_ticks_the_ground_fire_once() {
    let mut scene = real_h_house();
    quiet_after_load();
    let _body = a_player_body_standing_in_fire(&mut scene);
    let lit = scene.debug_ground_fire_count();
    assert!(lit > 0);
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
    let saved = scene.audio.effects.saved_ground_fires();
    assert_eq!(saved.len(), lit, "за один круг ни один клин не погас");
    assert!(
        saved.iter().all(|fire| fire.turns == 2),
        "ровно один тик за круг: {:?}",
        saved.iter().map(|fire| fire.turns).collect::<Vec<_>>()
    );
}

/// Событие `5` шины от ожога: удар огня идёт через `EntityDamagerImp` с флагами `0xF` ({ДИЗ 0x5308FC}), бит `8` рассылает событие ({ДИЗ 0x584F32..0x584F4A}) с НУЛЕВЫМ атакующим ({ДИЗ 0x584A66}); гражданский `CivilianNode` (`sub_59AD60` → `sub_598AB0`) пугается и без стрелка. Прежде гражданскому порт сообщал только о пуле.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_civilian_burned_at_the_start_of_its_turn_is_told_it_was_hit() {
    let mut scene = real_h_house();
    quiet_after_load();
    let civilian = scene
        .bodies()
        .find(|(_, placement)| {
            matches!(placement.behaviour, ai_table::Behaviour::RandomNpc(_))
                && placement.health.is_some()
                && !placement.is_gone()
        })
        .map(|(number, _)| number)
        .expect("h_house ставит гуляющего гражданского");
    let hex = scene.body(civilian).hex;
    let centre = scene.world.grid.as_ref().expect("grid").hexes[hex].center;
    for _ in 0..40 {
        if scene.debug_fire_amount_at(hex).is_some() {
            break;
        }
        scene.debug_ignite_ground(centre, 4.0, 10.0);
    }
    assert!(
        scene.debug_fire_amount_at(hex).is_some(),
        "предусловие: гекс гражданского горит"
    );
    scene.body_mut(civilian).health = Some(crate::logic::health::Health {
        current: 100,
        max: 100,
    });
    assert!(scene.body(civilian).civilian_hit.is_none());
    let side = turn::side_of_team(&scene.body(civilian).team).expect("сторона гражданского");
    scene.begin_side_turn(side);
    assert_eq!(
        scene.body(civilian).civilian_hit,
        Some(None),
        "удар без хозяина: событие есть, атакующего нет"
    );
}
