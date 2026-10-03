//! Тесты сцены: ai_behaviour_b.

use super::*;

/// ...and the level the ALARMIST half is checked on: `cityhall` carries three `alarm` rows and
/// `china_town` none.
const ALARMIST_LEVEL: &str = "cityhall";

/// интеграционная: рекламный бот ИДЁТ К МИРНОМУ ЧЕЛОВЕКУ. Один a_bot,
/// один видимый человек рядом (прочие тела далеко): машина `sub_59A520` обязана взять его
/// целью (маска вида `5B4CB0`, D6) и ПРОЙТИ кадры сближения — позиция бота меняется.
/// Техника/враг фильтром отсекаются (D6: `a_bot_chases_any_visible_human_and_never_a_vehicle`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_advertising_bot_walks_after_a_peaceful_human() {
    let Some(mut scene) = real_level(CIVIL_LEVEL) else {
        return;
    };
    let bot = bots_of(&scene)
        .into_iter()
        .find(|&bot| {
            matches!(
                scene.body(bot).behaviour,
                ai_table::Behaviour::AdvertisingBot
            )
        })
        .expect("china_town seats advertising bots");
    // Одинокий человек вплотную к боту: соседние клетки заняты только ими двумя.
    let passerby = scene
        .body_numbers()
        .find(|&n| {
            n != bot
                && scene.body(n).health.is_some()
                && scene
                    .entities
                    .entry(n)
                    .map(|e| e.word().kind() == registry::KIND_PEOPLE)
                    .unwrap_or(false)
        })
        .expect("china_town seats a peaceful human");
    scene.debug_teleport_body_beside(passerby, bot);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let frame = std::time::Duration::from_millis(16);
    scene.debug_pin_combat_mode(Some(true));
    // Каждый кандидат фильтра — ЧЕЛОВЕК (маска вида `sub_5B4CB0`); техника/враг-не-человек
    // в списке не появляется, кому бы ни была враждебна подкоманда бота.
    let targets = AiWorld::bot_visible_targets(&mut scene, bot, None);
    assert!(targets.contains(&passerby), "видимый человек — кандидат");
    assert!(
        targets.iter().all(|&t| {
            scene
                .entities
                .entry(t)
                .map(|e| e.word().kind() == registry::KIND_PEOPLE)
                .unwrap_or(false)
        }),
        "в кандидатах только люди: {targets:?}"
    );
    let before = scene.body(bot).position;
    let mut side =
        ai_turn::AiSide::new(i32::try_from(turn::Side::Civilian.code()).expect("a side code fits"));
    let mut walked = false;
    'turns: for _ in 0..3 {
        scene.body_mut(bot).current_mp = Some(500);
        side.begin_turn();
        let mut frames = 0;
        loop {
            let ticked = AiWorld::in_combat(&scene)
                .then(|| side.tick(&mut scene))
                .expect("the gate was just forced open");
            scene.tick(frame, &mut ctx);
            frames += 1;
            if scene.body(bot).position != before {
                walked = true;
                break 'turns;
            }
            if ticked.done {
                break;
            }
            assert!(frames < 24000, "the side never played out");
        }
    }
    assert!(
        walked,
        "рекламный бот не двинулся к мирному человеку за три хода — машина `sub_59A520` \
             не связана с фильтром `sub_5B4CB0`"
    );
}

/// Гранатная половина гейта годности позиции `sub_5B6130`: граната в руках мерит позицию
/// дальностью броска (`dist <= max(strength/3.3 - 1, 1)`), а не дальностью ствола.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_grenade_in_hands_measures_position_by_throw_reach() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let (assault, victim, _witness) = seat_assault_grenadier(&mut scene);
    // Граната — в руки вместо ствола: гейт обязан пойти по классу 4 (`sub_4FB390 == 4`).
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(assault).inventory.slot_count())
        .start;
    scene
        .body_mut(assault)
        .inventory
        .place(hands, carried::Carried::Grenade("handy_grenade".to_owned()));
    let suitable = |scene: &GameScene, distance: f32| {
        let here = scene.body(assault).position;
        let mut other = scene.body(victim).clone();
        other.position = [here[0] + distance, here[1], here[2]];
        scene.ai_position_suitable(scene.body(assault), &other)
    };
    // Бросок силой 42 -> `42/3.3 - 1.0 = 11.7`: изнутри позиция годна, издалека — нет.
    assert!(
        suitable(&scene, 5.2),
        "внутри дальности броска позиция годна"
    );
    assert!(
        !suitable(&scene, 30.0),
        "за дальностью броска позиция негодна — гранатомётчик переходит ближе"
    );
}

/// хвост: ствольные половины K2/K3 гейта `sub_5B6130`. Заряженный ствол
/// (`amc4` + `standart_shell`: damage_falloff = 0 → K2 молчит, как у движка на
/// поставленных данных) мерит позицию ТОЧНОСТЬЮ (`sub_527930` против `ai[+420]` = 70):
/// вблизи конус мал и шанс ≥ 70 — годна; издалека формула дальности давит шанс — негодна.
/// Прежняя «половина дальности» с `range = 0` у amc4 отвечала бы «никогда не годна».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_loaded_gun_measures_position_by_accuracy() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let (assault, victim, _witness) = seat_assault_grenadier(&mut scene);
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(assault).inventory.slot_count())
        .start;
    scene.body_mut(assault).inventory.place(
        hands,
        carried::Carried::Weapon {
            weapon: "amc4".to_owned(),
            ammo: Some("standart_shell".to_owned()),
            rounds: Some(30),
        },
    );
    let suitable = |scene: &GameScene, distance: f32| {
        let here = scene.body(assault).position;
        let mut other = scene.body(victim).clone();
        other.position = [here[0] + distance, here[1], here[2]];
        scene.ai_position_suitable(scene.body(assault), &other)
    };
    // unit = 50 у h_house-полиции; поднимем канал точности до 80 (бонус +30):
    // максимум формулы 1.2*80 = 96 > 70 — порог K3 достижим вблизи.
    scene.body_mut(assault).accuracy_bonus += 30;
    assert!(suitable(&scene, 2.0), "вблизи конус мал — позиция годна");
    assert!(
        !suitable(&scene, 60.0),
        "издалека шанс попадания ниже ai_min_accuracy — негодна"
    );
}

/// (d): K3-гейт `sub_5B6130` на ЖИВЫХ данных не выбивает гвардию из «стоит и
/// стреляет». Реальная строка people.txt (`police`; accuracy 60 в базовой таблице, 50 в
/// kdr-оверлее — [ДАН]) с настоящим стволом и патроном (`penta6` +
/// `standart_police_shell`, [ДАН] weapons.txt/ammunition.txt: max_scatter 10°,
/// falloff_level 7) проходит порог 70 (`ai[+420]`, [ДИЗ 0x005195D9
/// `mov dword ptr [ebx+0x1a4], 0x46]`) на боевой дистанции: зона смешения конуса держит
/// шанс ~92 на двух юнитах и ~79 на 2.5. Дальше формула дальности честно валит шанс ниже
/// 70 — гейт отвечает «подойди», и это его контракт (тот же ответ даёт движок на тех же
/// данных), а не строгость порта: ослаблять нечего.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_real_guard_row_passes_the_accuracy_threshold_at_combat_range() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let (guard, victim, _witness) = seat_assault_grenadier(&mut scene);
    // Строка людей не трогается (accuracy 60 живой `police`), в руки — живой ствол
    // h_house-полиции с живым патроном; поведение значения не имеет: вопрос задает
    // `ai_position_suitable`, а не класс узла.
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(guard).inventory.slot_count())
        .start;
    scene.body_mut(guard).inventory.place(
        hands,
        carried::Carried::Weapon {
            weapon: "penta6".to_owned(),
            ammo: Some("standart_police_shell".to_owned()),
            rounds: Some(30),
        },
    );
    let suitable = |scene: &GameScene, distance: f32| {
        let here = scene.body(guard).position;
        let mut other = scene.body(victim).clone();
        other.position = [here[0] + distance, here[1], here[2]];
        scene.ai_position_suitable(scene.body(guard), &other)
    };
    assert!(
        suitable(&scene, 2.0),
        "гвардия people.txt (accuracy 50 в kdr-оверлее) на дистанции 2 проходит порог 70 -- \
             K3 не должен выгонять её с поста"
    );
    assert!(
        suitable(&scene, 2.5),
        "зона смешения конуса держит шанс выше 70 и на 2.5 юнитах"
    );
    assert!(
        !suitable(&scene, 60.0),
        "за зоной конуса формула дальности валит шанс ниже ai_min_accuracy -- \
             гейт отвечает «подойди»"
    );
}

/// хвост: «пустой магазин → 0» (`sub_538050(в_руках) == 0 → return false`) —
/// ствол в руках без патронного ряда делает позицию негодной на любой дистанции.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_empty_magazine_makes_the_position_unsuitable() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let (assault, victim, _witness) = seat_assault_grenadier(&mut scene);
    // seat_assault_grenadier сажает ствол с rounds, но без патронного ряда — ровно
    // «нет cartridge» у движка.
    let suitable = |scene: &GameScene, distance: f32| {
        let here = scene.body(assault).position;
        let mut other = scene.body(victim).clone();
        other.position = [here[0] + distance, here[1], here[2]];
        scene.ai_position_suitable(scene.body(assault), &other)
    };
    assert!(
        !suitable(&scene, 2.0),
        "пустой магазин: return false независимо от дистанции"
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_assault_grenadier_throws_at_a_cluster_instead_of_shooting() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let (assault, victim, _witness) = seat_assault_grenadier(&mut scene);
    // Цепочка кадра thinkAttack: гранатная ветка (`5A5B10:375-381`) ставит гранату в руки
    // ([`Self::ai_arm_grenade`]), и СЛЕДУЮЩИЙ fire уходит в ThrowActivity — активный
    // предмет класса 4 идёт путём `sub_5B6E20` -> `sub_5AE600`, а не ствольным.
    assert!(
        scene.ai_arm_grenade(assault, victim),
        "двое вплотную — гейт `sub_5B7900`+`sub_5B4310` обязан пропустить бросок"
    );
    assert!(
        AiWorld::fire(&mut scene, assault, victim),
        "fire with a grenade in the hands must throw"
    );
    assert!(
        scene
            .debug_active_throw()
            .is_some_and(|(thrower, _)| thrower == assault),
        "the grenade must be in flight -- ShootActivity must not have started instead"
    );
    // Доигрываем полёт: граната ушла из подсумка.
    scene.debug_finish_throw();
    assert!(
        !scene
            .body(assault)
            .inventory
            .iter_items()
            .any(|(_, item)| matches!(item, carried::Carried::Grenade(_))),
        "the thrown grenade must have left the inventory"
    );
    let _ = victim;
}

/// y-координата центра гекса -- для пробы зерна в KDR-113.
fn hex_center_y(scene: &GameScene, hex: usize) -> Option<f32> {
    scene
        .grid
        .as_ref()
        .and_then(|grid| grid.hexes.get(hex))
        .map(|cell| cell.center[1])
}

/// Ход, прерванный на замечании, обязан пересняться и кончиться выстрелом.
///
/// Форма хода 14 из `td.log` владельца (второй запуск, `h_house`): Лорис (`spawnz(loris)`,
/// `ai.txt` `ss_p` = `patrol`) идёт свою патрульную ногу, ПОСРЕДИ ноги живой глаз замечает
/// игрока — ходьба останавливается, маршрут гибнет — и её узел должен получить код 5
/// («увидел нового врага»), переснять ход и выстрелить В ТОМ ЖЕ ХОДЕ
/// (`[ДИЗ] sub_59CEB0`/`sub_5A00D0`: коды 4/5 -> фаза 1; `sub_5C0F20` -> `sub_5AEB10(5,…)`).
///
/// До правки тело уже помечено «отходившим» в момент постановки ноги
/// (`AiSide::act`, патрульная ветка), замечание до узла не доходит, выстрела нет — тест
/// красный ровно на поведении из лога владельца.
///
/// Расстановка: кампания без триггеров (`install_triggerless_campaign`), игрок за стенкой
/// верхней этажки (hex 2482, z 0.79) — из стартового конуса Лорис не виден (проверено
/// прогоном: в начале хода `0 see a target`), но вся её нога южнее стенки (y < 19.2) видит
/// его. Второй патрульный (`specops_1`, дальний угол) с БОЛЬШИМ номером держит ход стороны
/// живым, пока нога Лорис играет, — как drone_1 и controller #8 в логе. Зерно подбирается
/// пробой до хода (одинаковый код `ai_patrol_draw`, сцена ещё не тикает), чтобы её нога
/// гарантированно зашла в комнату к игроку; после пробы генератор ставится заново.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn loris_patrol_walk_interrupted_by_a_sighting_fires_within_the_same_turn() {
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

    let loris = scene.debug_spawn_at("loris", 2567);
    assert_ne!(loris, 0, "spawnz(loris) must seat her");
    assert_eq!(
        scene.body(loris).behaviour,
        ai_table::Behaviour::Patrol,
        "the ambush row is a patrol one, or this test measures the wrong class"
    );
    let player = scene
        .body_numbers()
        .find(|&body| scene.body(body).sys_name == "player")
        .expect("h_house has the player");
    scene.debug_teleport_body(player, 2482);
    let rear = scene.debug_spawn_at("specops_1", 360);
    assert_ne!(rear, 0, "the rear patroller must seat");
    scene.debug_pin_combat_mode(Some(true));
    if let Some(health) = scene.body_mut(player).health.as_mut() {
        health.current = 9999;
    }
    let drone = scene
        .body_numbers()
        .find(|&body| scene.body(body).sys_name == "patrol_drone")
        .expect("h_house carries patrol drones");
    // Проба зерна: тот же код расстановки, сцена ещё не тикала, потребление генератора
    // не важно -- перед ходом зерно ставится заново. Нога обязана привести её в комнату
    // игрока (южнее стенки), иначе замечания не будет вовсе.
    let chosen = (1..=500u32)
        .find(|&seed| {
            scene.rng = crate::logic::rng::Lehmer::new(seed);
            let _ = scene.ai_patrol_draw(drone);
            scene
                .ai_patrol_draw(loris)
                .and_then(|draw| hex_center_y(&scene, draw))
                .is_some_and(|y| y < 19.0)
        })
        .unwrap_or_else(|| panic!("no seed sends her leg into the player's room in 500"));
    scene.rng = crate::logic::rng::Lehmer::new(chosen);

    // Никто не видит игрока в начале хода -- иначе тест стрелял бы без замечания.
    assert_eq!(
        AiWorld::sense(&scene, loris).target,
        None,
        "the arrangement must hide the player at turn start"
    );

    let mut side =
        ai_turn::AiSide::new(i32::try_from(turn::Side::Enemy.code()).expect("a side code fits"));
    side.begin_turn();
    let mut frames = 0;
    loop {
        let ticked = AiWorld::in_combat(&scene)
            .then(|| side.tick(&mut scene))
            .expect("the gate was just forced open");
        let fired_at_player = scene.debug_shot_shooter() == Some(loris)
            && scene.debug_shot_target() == Some(ShootTarget::Body(player));
        if fired_at_player {
            return; // её ход кончился выстрелом -- то, чего требует оригинал
        }
        scene.tick(frame, &mut ctx);
        frames += 1;
        if ticked.done {
            break;
        }
        assert!(frames < 24000, "the side never played out");
    }
    panic!(
        "the sighting stopped her leg ({frames} frames) but her turn ended without a shot \
             -- the interrupt never reached her node"
    );
}

/// A shipped `a_bot`/`t_bot`/`r_bot`/`bus`/`alarmist` row must reach the AI as ITS OWN class.
///
/// This is the check the whole task turns on: before P1-14 every one of these came through as
/// `CivilianBehaviour::Still`, and no unit test of any machine could see it. Held against the
/// bodies on the SAME level that are none of the five, so a `sense` that answered the same
/// thing for everybody would fail here.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn shipped_bot_bus_and_alarmist_rows_reach_the_ai_as_their_own_classes() {
    let Some(scene) = real_level(CIVIL_LEVEL) else {
        return;
    };
    let mut seen = std::collections::BTreeMap::<&'static str, usize>::new();
    for body in scene.body_numbers() {
        let row = scene.body(body).behaviour.clone();
        let expected = match row {
            ai_table::Behaviour::AdvertisingBot => Some(ai_turn::CivilianBehaviour::Bot {
                kind: ai_bot::BotKind::Advertising,
            }),
            ai_table::Behaviour::TradingBot => Some(ai_turn::CivilianBehaviour::Bot {
                kind: ai_bot::BotKind::Trading,
            }),
            ai_table::Behaviour::RepairBot => Some(ai_turn::CivilianBehaviour::Bot {
                kind: ai_bot::BotKind::Repair,
            }),
            ai_table::Behaviour::Bus(_) => Some(ai_turn::CivilianBehaviour::Bus),
            ai_table::Behaviour::Alarmist => Some(ai_turn::CivilianBehaviour::Alarmist),
            _ => None,
        };
        let got = AiWorld::sense(&scene, body).civilian;
        if let Some(expected) = expected {
            assert_eq!(got, Some(expected), "body {body} ({row:?})");
            let name = match expected {
                ai_turn::CivilianBehaviour::Bot { kind } => kind.log_prefix(),
                ai_turn::CivilianBehaviour::Bus => "bus",
                _ => "alarmist",
            };
            *seen.entry(name).or_default() += 1;
        } else {
            assert_ne!(
                got,
                Some(ai_turn::CivilianBehaviour::Alarmist),
                "body {body} ({row:?}) is not an alarmist row"
            );
            assert!(
                !matches!(got, Some(ai_turn::CivilianBehaviour::Bot { .. })),
                "body {body} ({row:?}) is not a bot row"
            );
        }
    }
    assert!(
        seen.get("|ABOT|").copied().unwrap_or(0) > 0
            && seen.get("|TBOT|").copied().unwrap_or(0) > 0,
        "{CIVIL_LEVEL} must carry these rows, or this test measures nothing: {seen:?}"
    );
    assert_eq!(
        seen.get("bus").copied().unwrap_or(0),
        0,
        "every `bus(...)` row in the corpus has an EMPTY phase cell -- a level load placing one \
             would mean the scripted-spawn selector leaked back into the loader: {seen:?}"
    );
}

/// `sub_59C6C0`'s only act, on a real body: the forced-shock byte, and what `panic.txt` makes
/// of it. An alarmist that reached `PanicState::Normal` would mean the write never landed.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shipped_alarmist_forces_itself_into_shock() {
    let Some(mut scene) = real_level(ALARMIST_LEVEL) else {
        return;
    };
    let Some(body) = scene
        .body_numbers()
        .find(|&body| matches!(scene.body(body).behaviour, ai_table::Behaviour::Alarmist))
    else {
        panic!("{ALARMIST_LEVEL} must carry an alarmist row");
    };
    assert_eq!(
        scene.body(body).panic.state(),
        panic::PanicState::Normal,
        "nothing has forced it yet"
    );
    AiWorld::force_shock(&mut scene, body);
    assert_eq!(
        scene.body(body).panic.state(),
        panic::PanicState::Shock,
        "`sub_5834E0`'s first branch: the flag answers shock without a roll"
    );
    assert_eq!(
        AiWorld::sense(&scene, body).mood,
        ai_turn::Mood::Frozen,
        "...and the turn sees it"
    );
}

/// Оценка паники начала хода пишет СТРОКУ В ЛОГ и не трогает экраны.
///
/// `sub_550B40` строит «<имя> <сообщение>» по ключам `aiu_shock_panic` / `aiu_usual_panic` /
/// `aiu_berserk_panic` (`str_res.txt`: «%s в шоке» / «%s в панике» / «%s в ярости») и кладёт
/// её в ленту сообщений — никакого экрана этот путь не открывает, а в поставке КДР
/// `PanicScreen.txt` и вовсе отсутствует (слово владельца 2026-09-09: «просто в игровом
/// логе справа внизу пишется»). Оценку вызывает только начало хода узла (`sub_5AD060`);
/// прежняя портовая дверь «по попаданию» снята тем же решением.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_panic_evaluation_writes_the_log_line_and_never_a_screen() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    assert!(
        !scene.panic_table.is_empty(),
        "panic.txt must load, or every roll is a no-op"
    );
    let Some(body) = scene.body_numbers().find(|&body| {
        scene.body(body).team == squad::PLAYER_TEAM && scene.body(body).morale.is_some()
    }) else {
        panic!("h_house must carry a player body with morale");
    };
    // Обе половины теста ДЕТЕРМИНИРОВАНЫ шипнутой таблицей: строка `morale 0` не содержит
    // `normal` вовсе (100% поведение), строка `morale 60` — ровно `normal` (100%).
    scene.body_mut(body).morale = Some(0);
    let name = scene.body(body).display_name.clone();
    let state = AiWorld::refresh_panic(&mut scene, body)
        .expect("мораль и таблица есть — оценка обязана состояться");
    assert!(
        crate::logic::panic::PanicPlayer::has_behaviour(state),
        "строка `morale 0` шипнутой panic.txt не содержит `normal` вовсе, выпало {state:?}"
    );
    assert_eq!(
        scene.body(body).panic.state(),
        state,
        "оценка обязана лечь в селектор тела"
    );
    let key = match state {
        crate::logic::panic::PanicState::Shock => crate::logic::panic::LOG_KEY_SHOCK,
        crate::logic::panic::PanicState::Panic => crate::logic::panic::LOG_KEY_PANIC,
        crate::logic::panic::PanicState::Berserk => crate::logic::panic::LOG_KEY_BERSERK,
        crate::logic::panic::PanicState::Normal => unreachable!("has_behaviour отсеял"),
    };
    let want = crate::logic::str_res::format1(scene.strings.get(key), &name);
    assert!(
        scene.messages.contains(&want),
        "строка не дошла до ленты сообщений: {:?}",
        scene.messages
    );
    assert_eq!(
        scene.screens.current(),
        crate::logic::screens::GameScreenState::None,
        "экрана паники не существует — путь пишет только строку"
    );

    // Вторая сторона границы: `normal` поведения не имеет — сообщений не бывает вовсе.
    // Селектор сбрасывается руками: «липкость» паники иначе переиграла бы бросок.
    scene.body_mut(body).panic = crate::logic::panic::PanicSelector::new();
    scene.body_mut(body).morale = Some(60);
    let before = scene.messages.len();
    for _ in 0..20 {
        let state = AiWorld::refresh_panic(&mut scene, body).expect("оценка обязана идти");
        assert_eq!(state, crate::logic::panic::PanicState::Normal);
    }
    assert_eq!(
        scene.messages.len(),
        before,
        "`normal` не пишет строк в лог"
    );
    assert_eq!(
        scene.screens.current(),
        crate::logic::screens::GameScreenState::None
    );
}

/// Строка паники пишется и про ЧУЖОЕ тело — у `sub_550B40` гейта «своё/чужое»
/// нет, сообщение строится по имени бойца любой стороны. Экрана по-прежнему никакого.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_panicking_enemy_writes_the_log_line_too() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some(body) = scene.body_numbers().find(|&body| {
        scene.body(body).team != squad::PLAYER_TEAM && scene.body(body).morale.is_some()
    }) else {
        eprintln!("skip: h_house carries no non-player body with morale");
        return;
    };
    scene.body_mut(body).morale = Some(0);
    let name = scene.body(body).display_name.clone();
    let mut wrote = false;
    for _ in 0..1000 {
        let Some(_state) = AiWorld::refresh_panic(&mut scene, body) else {
            panic!("оценка обязана состояться");
        };
        wrote |= scene
            .messages
            .iter()
            .any(|line| line.contains(&name) && line.as_str() != name);
        assert_eq!(
            scene.screens.current(),
            crate::logic::screens::GameScreenState::None
        );
    }
    assert!(
        wrote,
        "за 1000 оценок чужое тело обязано было попасть в лог со строкой паники"
    );
}

/// Приёмка аудита §2.3 (`2026-09-12-ai-inventory-finish.md`): `sub_5B54A0`
/// выбирает ИНДЕКС общим генератором уровня. То же зерно — тот же розыгрыш, и кандидат по
/// этому индексу один и тот же: кандидаты живут в ПОРЯДКЕ ХРАНЕНИЯ, без HashSet/сортировки,
/// переставляющих элементы между зерном и выборкой.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn patrol_draw_with_the_same_seed_redraws_the_same_cell() {
    let Some(mut scene) = real_level(CIVIL_LEVEL) else {
        return;
    };
    let body = scene
        .body_numbers()
        .find(|&body| scene.body_budget_hexes(body) > 0)
        .expect("CIVIL_LEVEL must carry a body with move points");

    let draws: Vec<Option<usize>> = (1..=8)
        .map(|seed| {
            scene.rng = Lehmer::new(seed);
            let first = scene.ai_patrol_draw(body);
            // Тот же зерно заново: ответ обязан совпасть клетка в клетку.
            scene.rng = Lehmer::new(seed);
            assert_eq!(
                scene.ai_patrol_draw(body),
                first,
                "зерно {seed}: тот же розыгрыш — та же клетка"
            );
            first
        })
        .collect();
    // Кандидатов у живого тела много, а розыгрыш — именно ИНДЕКС: восемь зёрен обязаны
    // дать больше одной клетки (для сортированного/хэшированного набора с фиксированным
    // отображением значения в жребий это тоже бы выполнялось, но вместе с проверкой
    // scan-порядка в `candidate_disc` контракт «индекс в порядке хранения» закрыт с двух
    // сторон).
    assert!(
        draws
            .iter()
            .filter_map(|d| *d)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            > 1,
        "восемь зёрен дали одну клетку — жребий не индексный: {draws:?}"
    );
}

/// A trading bot's zone is the disc `sub_5B47D0(home, 10)` on a real grid -- non-empty, centred
/// on where the body stands, and NOT the whole map.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shipped_trading_bot_gets_a_real_zone_around_where_it_stands() {
    let Some(scene) = real_level(CIVIL_LEVEL) else {
        return;
    };
    let Some(body) = scene
        .body_numbers()
        .find(|&body| matches!(scene.body(body).behaviour, ai_table::Behaviour::TradingBot))
    else {
        panic!("{CIVIL_LEVEL} must carry a t_bot row");
    };
    let home = AiWorld::bot_home_cell(&scene, body).expect("a placed body has a cell");
    assert_eq!(home, scene.body(body).hex);
    let zone = ai_bot::BotZone {
        home,
        radius: ai_bot::TRADING_ZONE_RADIUS,
    };
    let cells = scene.bot_zone_cells(zone);
    assert!(!cells.is_empty(), "the disc must land on the grid");
    assert!(
        cells.contains(&home),
        "and must contain the cell it is centred on"
    );
    let total = scene.grid.as_ref().map_or(0, |g| g.width * g.height);
    assert!(
        cells.len() < total,
        "a radius-10 disc is not the whole map ({} of {total})",
        cells.len()
    );
    assert!(
        AiWorld::bot_target_in_zone(&scene, body, body, zone),
        "the bot itself stands inside its own zone"
    );
}

/// Подходная клетка бота — СВОБОДНАЯ клетка РЯДОМ с целью, не сама цель, и маршрут
/// к ней строится. Именно на этом горел дефект
/// `docs/bugs/2026-08-19-bot-walks-into-the-occupied-cell.md`: прежний ответ «клетка самой
/// цели» не имел маршрута никогда, `walk_to` отвечал `false`, узел садился в отдых, ход
/// пропадал. Замер того раунда: все 15 пар «бот — видимая цель» на этой карте — маршрут в
/// клетку цели НЕТ, в свободные соседние ЕСТЬ; здесь те же пары меряются швом целиком.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_bots_approach_cell_is_a_free_ring_cell_of_the_target_and_a_route_reaches_it() {
    let Some(mut scene) = real_level(CIVIL_LEVEL) else {
        return;
    };
    let bots = bots_of(&scene);
    assert!(!bots.is_empty(), "{CIVIL_LEVEL} must carry bot rows");
    let occupancy = scene.occupancy_by_hex();

    let mut pairs = 0;
    for bot in bots {
        let Some(seen) = scene.visible_bodies(bot) else {
            continue;
        };
        for target in seen {
            let Some(cell) = AiWorld::bot_approach_cell(&mut scene, bot, target) else {
                panic!("волна обязана упереться в видимое тело {target}");
            };
            let target_hex = scene.body(target).hex;
            assert_ne!(
                cell, target_hex,
                "подходная клетка — не клетка самой цели (тот самый дефект)"
            );
            assert_ne!(
                occupancy.get(cell).copied().flatten(),
                Some(target as u32),
                "клетка {cell} занята целью"
            );
            let grid = scene.grid.as_ref().expect("{CIVIL_LEVEL} has a grid");
            let (tx, ty) = grid.coords(target_hex).expect("hex of a placed body");
            assert!(
                (0..crate::logic::grid::EDGES).any(|dir| grid.neighbour(tx, ty, dir) == Some(cell)),
                "клетка {cell} — не сосед цели {target_hex}: записана не frontier-клетка"
            );
            assert!(
                scene.ai_patrol_path(bot, cell).is_some(),
                "маршрут к подходной клетке {cell} не строится — ход опять потерян"
            );
            pairs += 1;
        }
    }
    assert!(
        pairs > 0,
        "нужна хотя бы одна пара «бот — видимая цель», иначе тест меряет пустоту"
    );
}

/// цель-«остров» — волна ни разу в неё не упёрлась ⇒ `bot_approach_cell` отвечает
/// `None`, и это гейт «к цели нельзя подойти» (`sub_55CC20`, строка `0x6956B0`), а не паника.
/// Остров честный для движка: закрытая дверь пишет в рёбра `100` тем же манером
/// (`sub_437170`, [`crate::logic::hex::SealedGrid::door_edges_mut`] — тот доступ и для этого).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_unreachable_target_yields_no_approach_cell() {
    let Some(mut scene) = real_level(CIVIL_LEVEL) else {
        return;
    };
    let bot = bots_of(&scene)
        .first()
        .copied()
        .expect("{CIVIL_LEVEL} must carry bot rows");
    let target = scene
        .body_numbers()
        .find(|&other| other != bot)
        .expect("a second body");
    let target_hex = scene.body(target).hex;

    // Замуровать цель: её исходящие рёбра и все встречные — по 100.
    {
        let sealed = scene.sealed_grid.as_mut().expect("{CIVIL_LEVEL} grid");
        let grid = sealed.door_edges_mut();
        let (tx, ty) = grid.coords(target_hex).expect("hex of a placed body");
        grid.hexes[target_hex].costs = [100; crate::logic::grid::EDGES];
        for dir in 0..crate::logic::grid::EDGES {
            if let Some(neighbour) = grid.neighbour(tx, ty, dir) {
                grid.hexes[neighbour].costs[(dir + 3) % crate::logic::grid::EDGES] = 100;
            }
        }
    }

    assert_eq!(
        AiWorld::bot_approach_cell(&mut scene, bot, target),
        None,
        "волна до цели не дошла — подходной клетки нет"
    );
}

/// Аудит §7.3: фильтр «на кого
/// кидаться» (`sub_5B4CB0`, маска `256`) — это ВИД ЧЕЛОВЕК (`sub_516AC0(entity) & 256`), а не
/// враждебность. Видимый мирный человек — ДОПУСТИМАЯ цель (бот «реклама» ходит за прохожим),
/// прежний тест «мирный не манит бота» закреплял опровергнутое чтением бита и обновлён.
/// Видимая ТЕХНИКА (вид `0x200`) маску человека не проходит.
///
/// Прежняя половина теста «враждебное тело проходит» (`police` ↔ `player`) проверяла
/// `hostile_between`, которого в `sub_5B4CB0` нет вовсе — боевой фильтр с отношением живёт в
/// отдельном `sub_5B4950`. Зонная половина `sub_5B4E00` покрыта тестом
/// `a_shipped_trading_bot_gets_a_real_zone_around_where_it_stands`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_bot_chases_any_visible_human_and_never_a_vehicle() {
    let Some(mut scene) = real_level(CIVIL_LEVEL) else {
        return;
    };
    let (bot, passerby) = bots_of(&scene)
        .into_iter()
        .find_map(|bot| {
            scene
                .visible_bodies(bot)
                .and_then(|seen| seen.into_iter().next().map(|other| (bot, other)))
        })
        .expect("нужна пара «бот — видимое тело»");

    // Видимый человек мирен (подкоманды ботов ни с кем не воюют) — и всё же кандидат.
    assert_eq!(
        scene.entities.entry(passerby).map(|e| e.word().kind()),
        Some(registry::KIND_PEOPLE),
        "подопытное тело в {CIVIL_LEVEL} обязано быть человеком"
    );
    let targets = AiWorld::bot_visible_targets(&mut scene, bot, None);
    assert!(
        targets.contains(&passerby),
        "видимый мирный человек {passerby} — кандидат (вид, не враждебность): {targets:?}"
    );

    // Та же точка обзора, но прохожий переписан в вид «техника» (`sub_516AC0` отвечает
    // `0x200`) — маска `256` его больше не пропускает.
    scene
        .entities
        .clear_word_bits(passerby, registry::KIND_PEOPLE);
    scene
        .entities
        .set_word_bits(passerby, registry::KIND_VEHICLE);
    let targets = AiWorld::bot_visible_targets(&mut scene, bot, None);
    assert!(
        !targets.contains(&passerby),
        "видимая техника не проходит маску человека: {targets:?}"
    );
}

/// Тела-боты [`CIVIL_LEVEL`] — `a_bot`/`t_bot`/`r_bot` строки.
fn bots_of(scene: &GameScene) -> Vec<usize> {
    scene
        .body_numbers()
        .filter(|&body| {
            matches!(
                scene.body(body).behaviour,
                ai_table::Behaviour::AdvertisingBot
                    | ai_table::Behaviour::TradingBot
                    | ai_table::Behaviour::RepairBot
            )
        })
        .collect()
}

/// The closest thing to running the game by eye that a test can be: `china_town` -- three
/// `a_bot`, two `t_bot` and six `bus(...)` placements -- given a whole civilian turn on the
/// real scene, with the walks actually played out frame by frame.
///
/// It asserts the two things the unit tests structurally cannot:
///
/// * **the five new machines do not hang the game.** Every failure mode this task could have
///   had (a bot that queues a walk every frame for ever, a bus that never ends its turn, an
///   alarmist that holds the side open) shows up here as a side that never plays out;
/// * **bots actually move — и с KDR-51 это уже не жребий.** Пока был жив дефект
///   `bot_approach_cell`, счёт сдвинувшихся на одном зерне колебался `0..2` из пяти (замеры
///   `U3`: `1, 0, 1, 1, 0, 0` и `0, 2, 1, 2, 1, 2` по шести зёрнам) — потому каждый ушедший в
///   атаку бот терял ход. С подходной клеткой из волны ([`Self::bot_approach_cell`]) ход в
///   атаке строится в СВОБОДНУЮ клетку у цели, и все пять ботов сдвигаются на каждом зерне.
///
/// ⚠️ `combat_mode` is forced on EVERY iteration, and that is not a cheat: `china_town` ships
/// no player squad at all, so [`Self::recompute_combat_mode`] -- which runs again after every
/// finished walk -- can only ever answer `false` there. Every AI class in this port is behind
/// that gate (`sub_5C3800`, whose meaning is UNRESOLVED and whose polarity the port has
/// committed to), so without the force this test would measure nothing at all. That it has to
/// be forced is itself worth knowing.
///
/// **Обход «пустая кампания» СНЯТ.** История вопроса: с тех пор как задача C4
/// подключила скриптовый движок, триггер `china_train_01_spawn` сажает два трамвая
/// (`spawnz(city_bus_02)`, `spawnz(city_bus_02_2)`) на первом же ходу, и этот тест подменял
/// кампанию пустой — иначе счёт ходящих падал до нуля. Замер 2026-08-19 доказал, что трамваи
/// ни при чём: их ~19-клеточные следы вынимают ~20 клеток из ~1500 и ничего не запирают;
/// «сжигание N чисел» вместо посадки давало тот же жребий `1, 0, 0, 1, 1, 2, 0, 1`; на
/// `2b658cf` (до подключения скриптов) — те же 1 из 5. Причиной был
/// [`Self::bot_approach_cell`], отвечавший клеткой САМОЙ цели: все 15 пар «бот — видимая
/// цель» на этой карте имеют маршрут в свободные соседние клетки и не имеют его в клетку
/// цели, узел садился в `Rest` с назначенной целью, ход пропадал. Подмена камеры была
/// обходом ЧУЖОГО дефекта, а не изоляцией подсистемы; с починкой возвращена НАСТОЯЩАЯ
/// кампания (`PolRuntime::load`, как в трамвайной проверке) — трамваи на карте, а ботов
/// ходит больше всех прежних замеров.
///
/// ⛔ **Проверка идёт по СУММЕ ТРЁХ зёрен — форма осталась, изменился масштаб.** Пока дефект
/// был жив, сумма по трём зёрнам (`0 + 2 + 1 = 3`, замер `U3` 2026-08-22) была самым сильным
/// честным утверждением: одно зерно — лотерея `0..2`, которую перещёлкивает любое
/// возмущение потока жребия (так 2026-08-21 откатили верный порядок секций по одному прогону
/// «0 из 5»). Теперь механизм потери хода устранён, и замер KDR-51 на тех же зёрнах даёт
/// `5 + 5 + 5`, а свип по шести — `5, 5, 5, 5, 5, 5` из пяти ботов. Порог держится на `10`
/// — заметно ниже измеренного (поток жребия по-прежнему не контракт), но далеко не «хоть
/// что-нибудь произошло»: просело ниже — идти в `sweep_china_town_bot_walks` за
/// распределением, а не крутить порог.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_real_civilian_turn_on_china_town_walks_the_bots_and_ends() {
    /// Измерено 2026-09-09 задачей KDR-51 на этих же трёх зёрнах: `5 + 5 + 5`
    /// (с настоящей кампанией и трамваями; свип по шести зёрнам — `5, 5, 5, 5, 5, 5`).
    const MEASURED_TOTAL: usize = 15;
    /// Заметно ниже измеренного — поток жребия не контракт, — но не «хоть что-нибудь»:
    /// прежний дефект давал `0..2` из пятнадцати ходов, и порог `10` такой провал ловит.
    const FLOOR: usize = 10;

    let mut moved_total = 0;
    let mut seen: Vec<(u32, usize, usize)> = Vec::new();
    for seed in (0..3).map(|step| level_population_seed(CIVIL_LEVEL).wrapping_add(step)) {
        let Some((moved, bots)) = china_town_civilian_turn(seed) else {
            return;
        };
        moved_total += moved;
        seen.push((seed, moved, bots.len()));
    }
    assert!(
        moved_total >= FLOOR,
        "боты {CIVIL_LEVEL} сдвинулись {moved_total} раз(а) за три хода при пороге {FLOOR} \
             (мерено {MEASURED_TOTAL} 2026-09-09). По зёрнам (зерно, сдвинулось, всего ботов): \
             {seen:?}. Распределение — sweep_china_town_bot_walks --ignored"
    );
}

/// Свип к предыдущей проверке: сколько ботов `china_town` трогается с места на КАЖДОМ из
/// нескольких зёрен.
///
/// Заведён задачей `U3`, когда порядок секций расстановки пришлось менять на порядок
/// оригинала. Прошлая попытка той же правки была откачена по одному прогону
/// «0 из 5», и разобрать это одним прогоном нельзя: счёт ходящих ботов — жребий, который
/// перещёлкивает ЛЮБОЕ возмущение потока. Мерить надо распределение, а не одно значение.
/// Замеры задачи `U3` на семействе `зерно уровня + 0..5`, снятые ЭТИМ свипом:
/// `1, 0, 1, 1, 0, 0` до перестановки секций, `0, 2, 1, 2, 1, 2` после.
///
/// С подходной клеткой из волны и НАСТОЯЩЕЙ кампанией распределение
/// `5, 5, 5, 5, 5, 5` — ходят все пятеро на каждом зерне. Жребий исчез вместе с дефектом
/// `bot_approach_cell`: больше некому терять ход в атаке.
///
/// ⚠️ Есть и более ранний замер того же жребия — «сжечь N чисел вместо посадки тел» даёт
/// `1, 0, 0, 1, 1, 2, 0, 1` для N = 1..8, — но он ЧУЖОЙ (сессия 2026-08-19,
/// `docs/bugs/2026-08-19-bot-walks-into-the-occupied-cell.md`, раздел «Почему это всплыло
/// только сейчас»), снят на другом дереве и задачей `U3` не переснимался. Опираться на него
/// нельзя — довод про лотерею держится на шести зёрнах выше, воспроизведённых в обе стороны.
///
/// ```text
/// cargo test -p kdgame --lib -- sweep_china_town_bot_walks --ignored --nocapture
/// ```
#[test]
#[ignore = "прибор: печатает распределение, ничего не утверждает"]
fn sweep_china_town_bot_walks() {
    let mut moved_total = 0;
    let mut runs = 0;
    for seed in (0..6).map(|step| level_population_seed(CIVIL_LEVEL).wrapping_add(step)) {
        let Some((moved, bots)) = china_town_civilian_turn(seed) else {
            return;
        };
        eprintln!("seed {seed:#x}: {moved} из {} ботов сдвинулись", bots.len());
        moved_total += moved;
        runs += 1;
    }
    eprintln!("итого {moved_total} сдвигов за {runs} прогонов");
}

/// Один целый ход мирной стороны на `china_town`, отыгранный по кадрам: сколько ботов
/// поменяло клетку и где они стояли. `None` в ответе — файлы игры не подключены.
///
/// Зерно ОБЯЗАТЕЛЬНОЕ, и это не придирка: оба вызывающих гоняют карту по нескольким потокам,
/// потому что на одном счёт сдвинувшихся ботов — жребий (см. `sweep_china_town_bot_walks`).
/// Удобной ветки «возьми зерно по умолчанию» здесь нет, чтобы её нельзя было позвать случайно.
fn china_town_civilian_turn(seed: u32) -> Option<(usize, Vec<(usize, usize)>)> {
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::squad::roster::reset();
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return None;
    }
    crate::logic::rng::pin_seed(Some(seed));
    let assets = Rc::new(Assets::new(base));
    // Обход «пустая кампания» СНЯТ — рантайм грузит НАСТОЯЩУЮ кампанию, и
    // `china_train_01_spawn` сажает свою пару трамваев на первом `on_start_turn` (как в
    // `the_china_town_tram_act_spawns_the_buses_on_the_first_player_turn`). С подходной
    // клеткой из волны присутствие трамваев ботам больше не мешает: их ~20 клеток из ~1500
    // ничего не запирают, а ход в атаке теперь строится в СВОБОДНУЮ клетку у цели.
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::load(&assets));
    let mut scene = GameScene::load(assets, CIVIL_LEVEL)
        .unwrap_or_else(|error| panic!("{CIVIL_LEVEL} must load: {error}"));
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let frame = std::time::Duration::from_millis(16);

    // Where every bot stands before the turn, so its walk can be seen afterwards.
    let bots: Vec<(usize, usize)> = scene
        .body_numbers()
        .filter(|&body| {
            matches!(
                scene.body(body).behaviour,
                ai_table::Behaviour::AdvertisingBot
                    | ai_table::Behaviour::TradingBot
                    | ai_table::Behaviour::RepairBot
            )
        })
        .map(|body| (body, scene.body(body).hex))
        .collect();
    assert!(
        !bots.is_empty(),
        "{CIVIL_LEVEL} must carry bot rows, or this test measures nothing"
    );

    let mut side =
        ai_turn::AiSide::new(i32::try_from(turn::Side::Civilian.code()).expect("a side code fits"));
    // PINNED, not poked per frame -- see `a_repair_bot_fires_at_a_point_inside_a_real_civilian_turn`
    // for why a flag `GameScene::tick` re-derives away every frame is now a combat FLIP every
    // frame, and what each flip does to every body's move points (`sub_5C39D0`).
    scene.debug_pin_combat_mode(Some(true));
    side.begin_turn();
    let mut frames = 0;
    loop {
        let ticked = AiWorld::in_combat(&scene).then(|| side.tick(&mut scene));
        let ticked = ticked.expect("the gate was just forced open");
        // Let whatever was queued actually play, exactly as the driver does.
        scene.tick(frame, &mut ctx);
        frames += 1;
        assert!(
            !ticked.exhausted,
            "the civilian side stalled after {frames} frames, still holding {:?}",
            side.still_holding()
        );
        if ticked.done {
            break;
        }
        assert!(frames < 24000, "the side never played out");
    }

    let moved = bots
        .iter()
        .filter(|(body, hex)| scene.body(*body).hex != *hex)
        .count();
    Some((moved, bots))
}

/// The trigger seam is one-shot: `take_pursuit_trigger` hands A CELL over and clears the flag,
/// so one shot cannot restart the same chase on every later turn.
///
/// хвост: ячейка больше не сама клетка триггера, а случайная достижимая из диска
/// (`sub_5B47D0`/`sub_5B54F0`/`sub_5B54A0`) — поэтому здесь закреплены свойство
/// одноразовости и принадлежность диску, а не конкретный номер клетки.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_pursuit_trigger_is_consumed_exactly_once() {
    let Some(mut scene) = real_level(ASSAULT_LEVEL) else {
        return;
    };
    scene.body_mut(1).shot_at_from = Some(31);
    scene.body_mut(1).reported_enemy_at = Some(77);

    let first = AiWorld::take_pursuit_trigger(&mut scene, 1, ai_node::PursuitTrigger::ShotAt);
    assert!(first.is_some(), "the trigger owns a cell to hand over");
    assert_eq!(
        AiWorld::take_pursuit_trigger(&mut scene, 1, ai_node::PursuitTrigger::ShotAt),
        None,
        "the flag is cleared on the way out (`*(this+68) = 0`)"
    );
    // The other trigger is a DIFFERENT field and must survive the first one being taken.
    assert!(
        AiWorld::take_pursuit_trigger(&mut scene, 1, ai_node::PursuitTrigger::Reported).is_some()
    );
    assert_eq!(
        AiWorld::take_pursuit_trigger(&mut scene, 1, ai_node::PursuitTrigger::Reported),
        None
    );
}

/// хвост: рассыпка триггера — `sub_5A5230`/`sub_5A5000` идут не в клетку
/// стрелка/доклада, а в случайную ДОСТИЖИМУЮ клетку диска радиуса 3/1 вокруг неё
/// (`sub_5B47D0` → `sub_5B54F0` → `sub_5B54A0`). Закреплено: ответ всегда лежит в
/// диске своего радиуса вокруг клетки триггера, при обоих триггерах и на реальном
/// уровне; пустой/недостижимый диск деградирует к самой клетке (документированное
/// расхождение с `{0, 0}` оригинала).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_pursuit_trigger_scatters_over_its_disc_around_the_trigger_cell() {
    let Some(mut scene) = real_level(ASSAULT_LEVEL) else {
        return;
    };
    let Some(sealed) = scene.sealed_grid.as_ref() else {
        return;
    };
    // Клетки 31 и 77 существуют на уровне и различны; вторая — подальше первой.
    let (Some((ax, ay)), Some((bx, by))) = (sealed.coords(31), sealed.coords(77)) else {
        panic!("the fixed trigger cells must resolve on the level grid");
    };
    drop(sealed);
    // Диск-тест — тот же предикат допуска `sub_5B47D0`, `(int)sqrt(d2) <= r`.
    let in_disc = |xy: Option<(usize, usize)>, cx: (usize, usize), radius: i32| {
        let Some((x, y)) = xy else {
            return false;
        };
        #[expect(
            clippy::cast_possible_wrap,
            reason = "grid coordinates are file-bounded"
        )]
        let (dx, dy) = (cx.0 as i32 - x as i32, cx.1 as i32 - y as i32);
        #[expect(
            clippy::cast_precision_loss,
            reason = "the engine's own `(int)sqrtf(d2) <= r` admission test"
        )]
        let reach = ((dx * dx + dy * dy) as f32).sqrt() as i32;
        reach <= radius
    };

    for which in [
        ai_node::PursuitTrigger::ShotAt,
        ai_node::PursuitTrigger::Reported,
    ] {
        scene.body_mut(1).shot_at_from = Some(31);
        scene.body_mut(1).reported_enemy_at = Some(77);
        let (cell, radius, centre) = match which {
            ai_node::PursuitTrigger::ShotAt => (31, ai_node::PURSUIT_SCATTER_SHOT_AT, (ax, ay)),
            ai_node::PursuitTrigger::Reported => (77, ai_node::PURSUIT_SCATTER_REPORTED, (bx, by)),
        };
        let drawn = AiWorld::take_pursuit_trigger(&mut scene, 1, which)
            .unwrap_or_else(|| panic!("{which:?} must hand a cell over"));
        let xy = scene
            .sealed_grid
            .as_ref()
            .and_then(|sealed| sealed.coords(drawn));
        assert!(
            in_disc(xy, centre, radius),
            "{which:?}: drawn cell {drawn} escaped the radius-{radius} disc around {cell}"
        );
    }
}

/// хвост: assault-половина события 3 (`sub_5A4650`) — репортёр доклада умер,
/// его доклад снят целиком (`+48 = 0`): «сообщили» больше не открывает погоню.
/// Смерть живого НЕ репортёра и доклад без репортёра поле не трогают.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_dead_reporter_takes_his_report_back() {
    let Some(mut scene) = real_level(ASSAULT_LEVEL) else {
        return;
    };
    scene.body_mut(1).reported_enemy_at = Some(31);
    scene.body_mut(1).reported_enemy_reporter = Some(2);
    scene.body_mut(2).reported_enemy_at = Some(77);
    scene.body_mut(2).reported_enemy_reporter = Some(3);

    // Репортёр тела 1 (тело 2) умирает — доклад тела 1 снят, доклад тела 2 (его принёс
    // живой 3) не тронут.
    scene.body_mut(2).health = Some(health::Health {
        current: 0,
        max: 100,
    });
    AiWorld::forget_dead_report(&mut scene, 1);
    assert_eq!(scene.body(1).reported_enemy_at, None, "`+48 = 0` у движка");
    assert_eq!(scene.body(1).reported_enemy_reporter, None);
    assert_eq!(scene.body(2).reported_enemy_at, Some(77));

    // Тело без доклада — вопрос безопасен.
    AiWorld::forget_dead_report(&mut scene, 2);
    assert_eq!(scene.body(2).reported_enemy_at, Some(77));
}

/// хвост: осанка штурмовика по ЗДОРОВЬЮ (`sub_5A5B10`, `[ДИЗ 0x5A627F]`) —
/// доля здоровья `sub_510BE0` против 0.6: сидящий здоровый встаёт, стоящий раненый
/// садится (по данным species — `can_crouch`; в скафандре не приседают). Ровно 0.6 —
/// уже здоров (`comiss` + `jbe` читаются как `>=`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_assault_stance_follows_health() {
    let Some(mut scene) = real_level(ASSAULT_LEVEL) else {
        return;
    };
    scene.body_mut(1).stance = movepoints::Stance::Crouch;
    scene.body_mut(1).health = Some(health::Health {
        current: 100,
        max: 100,
    });
    assert!(
        AiWorld::stance_by_health(&mut scene, 1),
        "здоровый сидящий встаёт (sub_5B6D80)"
    );
    assert_eq!(scene.body(1).stance, movepoints::Stance::SimpleStand);

    scene.body_mut(1).health = Some(health::Health {
        current: 59,
        max: 100,
    });
    let can_crouch = scene.body(1).can_crouch();
    let changed = AiWorld::stance_by_health(&mut scene, 1);
    if can_crouch {
        assert!(changed, "раненый стоящий садится (sub_5B6D30)");
        assert_eq!(scene.body(1).stance, movepoints::Stance::Crouch);
    } else {
        assert!(!changed, "виду присед недоступен — отказ цены");
    }

    // Ровно 0.6 — здоров: стоящее тело не меняется (`changed = false`).
    scene.body_mut(1).health = Some(health::Health {
        current: 60,
        max: 100,
    });
    if scene.body(1).stance == movepoints::Stance::SimpleStand {
        assert!(!AiWorld::stance_by_health(&mut scene, 1));
    }
}

// P0-8 -- audit `docs/audit/recon-rotate-billing.md`: turning on the spot is BILLED.
//
// `movepoints::turn_cost` (`sub_527830`) had no caller outside its own tests until 2026-08-08,
// so an AI body could swing round all turn for free. The first two tests below are the ones
// that matter: they prove movement points actually leave a real body on a shipped level.

/// A rotation with the billing bit set (both of this port's masks have it) prices itself with
/// [`movepoints::turn_cost`] and takes exactly that many points off the body -- not more, and
/// not the zero it took before P0-8.
///
/// The expected number is not a literal: it is `turn_cost` re-run against the level's own
/// `unit_inv.txt` and the angle `start_sweep_leg` actually chose, so the test says "the game
/// bills the formula", not "the game bills 3".
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_sweep_leg_bills_the_body_exactly_turn_costs_movement_points() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let unit_inv = scene
        .unit_inv
        .expect("h_house must resolve unit_inv.txt, or there is no threshold to bill against");
    // `sub_5C3800`: out of combat nothing is deducted at all, so the gate has to be open for
    // this test to be able to observe anything.
    scene.debug_pin_combat_mode(Some(true));
    let body = scene
        .bodies()
        .find(|(_, placement)| placement.current_mp.is_some())
        .map(|(number, _)| number)
        .expect("h_house must place at least one body this port keeps an MP balance for");
    scene.body_mut(body).facing_degrees = 0.0;
    scene.body_mut(body).current_mp = Some(50);
    let before = scene.body(body).current_mp.expect("just set");

    assert!(
        scene.start_sweep_leg(body, 0),
        "the sweep leg must be queued"
    );
    let rotation = scene
        .active_rotation
        .as_ref()
        .expect("start_sweep_leg queues the activity");
    let expected = i32::try_from(movepoints::turn_cost(
        0.0,
        rotation.target_facing,
        &unit_inv,
    ))
    .expect("a turn price fits an i32");
    assert!(
        expected > 0,
        "a 120-degree sweep leg must cost something, or this test cannot tell billing from \
             the old free turn"
    );
    assert_eq!(
        rotation.mp_reserve, expected,
        "`sub_5BC980`'s +0x2C is the price snapshot taken at construction"
    );
    assert!(
        rotation.billing_enabled,
        "MASK_ROTATE_SWEEP carries bit 0, so a look-round leg is a billed turn"
    );

    let mut ticks = 0;
    while scene.active_rotation.is_some() {
        scene.advance_active_rotation(1.0 / 60.0);
        ticks += 1;
        assert!(ticks < 10_000, "the turn must finish, not spin forever");
    }

    let after = scene
        .body(body)
        .current_mp
        .expect("the balance is not removed by a turn");
    assert_eq!(
        before - after,
        expected,
        "a completed turn must cost exactly `turn_cost` -- one point per threshold crossing \
             plus the flush of whatever is left of the reserve (`sub_5BCB50` with a negated \
             argument, which ADDS, so a negative argument charges)"
    );
}

/// ...and the points leave DURING the swing, not all at once when it lands.
///
/// This is the half the closed formula alone would not give: `sub_5BCBC0` bills one point per
/// crossing of `+0x24` precisely so a player watches the counter drop while the body turns.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_turn_bills_while_the_body_swings_not_only_when_it_lands() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let body = scene
        .bodies()
        .find(|(_, placement)| placement.current_mp.is_some())
        .map(|(number, _)| number)
        .expect("h_house must place at least one body this port keeps an MP balance for");
    scene.body_mut(body).facing_degrees = 0.0;
    scene.body_mut(body).current_mp = Some(50);
    let before = scene.body(body).current_mp.expect("just set");

    assert!(scene.start_sweep_leg(body, 0));
    let mut billed_mid_turn = false;
    let mut ticks = 0;
    while scene.active_rotation.is_some() {
        scene.advance_active_rotation(1.0 / 60.0);
        ticks += 1;
        assert!(ticks < 10_000, "the turn must finish, not spin forever");
        if scene.active_rotation.is_some() && scene.body(body).current_mp < Some(before) {
            billed_mid_turn = true;
        }
    }
    assert!(
        billed_mid_turn,
        "every point was taken on the landing tick -- the per-crossing deduction of \
             `sub_5BCBC0` step 5 is not running"
    );
}

/// A rotation the caller did NOT set bit `0` for is free, including its landing flush
/// (`+0x30` locks both halves in the original).
///
/// No shipped caller does this today -- both port masks carry the bit -- so the field is
/// exercised here rather than left as an untested branch.
#[test]
fn a_rotation_without_the_billing_bit_costs_nothing_at_all() {
    let mut rotation = billing_fixture(4, true);
    rotation.billing_enabled = false;
    assert_eq!(rotation.bill(std::f32::consts::PI, true), 0);
    assert_eq!(
        rotation.mp_reserve, 4,
        "the reserve is not even drained when billing is off"
    );
}

/// One crossing bills exactly ONE point, however far past the threshold the tick swung --
/// `sub_5BCBC0` step 5 is an `if`, not a loop.
#[test]
fn one_threshold_crossing_bills_exactly_one_point() {
    let mut rotation = billing_fixture(4, true);
    // Two thresholds' worth of swing in a single tick.
    assert_eq!(rotation.bill(std::f32::consts::FRAC_PI_2, false), 1);
    assert_eq!(rotation.mp_reserve, 3);
    assert_eq!(
        rotation.billing_mark,
        std::f32::consts::FRAC_PI_2,
        "the mark moves to where the body actually is, not to mark + threshold"
    );
}

/// ...and the excess is not lost: the landing tick flushes the rest of the reserve, so even a
/// turn that completes in ONE coarse tick costs the full `turn_cost`.
///
/// This is the exact claim the previous audit session got backwards ("a big jump loses the
/// excess for free"), which is why it has a test of its own.
#[test]
fn a_single_coarse_tick_still_bills_the_whole_reserve() {
    let mut rotation = billing_fixture(4, true);
    assert_eq!(rotation.bill(std::f32::consts::PI, true), 4);
    assert_eq!(rotation.mp_reserve, 0);
}

/// A body that turns without a `unit_inv.txt` has no threshold to cross, and is billed nothing
/// rather than billed an invented price.
#[test]
fn a_rotation_without_a_threshold_is_free() {
    let mut rotation = billing_fixture(4, true);
    rotation.billing_threshold = 0.0;
    assert_eq!(rotation.bill(std::f32::consts::PI, true), 0);
}

/// An [`ActiveRotation`] with nothing but its billing state filled in -- the four tests above
/// drive [`ActiveRotation::bill`] directly, which needs no body and no level.
fn billing_fixture(mp_reserve: i32, billing_enabled: bool) -> ActiveRotation {
    ActiveRotation {
        index: 0,
        target_facing: std::f32::consts::PI,
        camera_follows: false,
        mp_reserve,
        billing_mark: 0.0,
        // The shipped `unit_inv.txt`'s own threshold: `turn_angle_for_1mp = 90` folded through
        // `pi/360`, i.e. 45 degrees (`UnitInv::turn_threshold_radians`).
        billing_threshold: std::f32::consts::FRAC_PI_4,
        billing_enabled,
    }
}

/// Шаги 5–6 ≙ `VehicleMoveStrategy` (`sub_57F2C0`): у машины с водителем приказ Move
/// (слот 1 `sub_568480` → `Activity 0x8FBB`) ведёт её обычным `MoveActivity`; за каждый
/// шаг `UpdateMPDrv` списывает `speed = 4 − dexterity/25` (dex 40 → 3) из пула МАШИНЫ
/// (`VehicleContext+0x40`), а не водителя; «остаётся» выражается в шагах (`sub_581B00`:
/// `пул / speed`). Очки водителя при езде НЕ трогаются.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_driven_vehicle_walks_and_bills_its_own_speed_per_hex() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    // Водитель: moru, `mechanics 45` >= порога jeep `drive 35`.
    let beside = a_free_cell_beside(&scene, jeep, 0);
    let driver = a_player_mechanic(&mut scene, beside);
    let mechanics = scene.body(driver).mechanics.expect("moru — человек");
    eprintln!("kdr test: водитель jeep — тело #{driver} (mechanics {mechanics})");
    scene.debug_board_carrier(jeep, driver);
    assert_eq!(scene.debug_driver_of(jeep), Some(driver), "за рулём не тот");
    scene.debug_set_current_mp(jeep, 54);
    // Выделить машину: `possess_any` обходит строку `team`, которая (известное расхождение
    // `N2`) после наследования слова остаётся `none`.
    scene.set_possess_any(true);
    assert!(scene.debug_select(jeep), "машина с водителем выделяется");

    // В бою: только там езда вообще платит (`sub_5C3800`).
    scene.debug_pin_combat_mode(Some(true));
    let start_hex = scene.body(jeep).hex;
    let mp_per_hex = scene
        .body(jeep)
        .movement
        .as_ref()
        .map(|movement| movement.mp_per_hex)
        .expect("у техники есть цена шага");
    assert_eq!(
        mp_per_hex, 3,
        "tech.txt: jeep dexterity 40 -> speed = 4 - 40/25 = 3, а не {mp_per_hex}"
    );
    // Цель — клетка в нескольких шагах: соседняя свободная клетка габарита.
    let target = a_free_cell_beside(&scene, jeep, 0);
    assert_ne!(start_hex, target, "машина не должна «ехать» на месте");
    // Маршрут, который построит сцена: то же поле (собственный габарит ходока не блокирует),
    // та же цель — длина нужна, чтобы сверить списание с числом шагов.
    let route_len = {
        let grid = scene.debug_sealed_grid().expect("china_town ships a grid");
        let mut occupancy: Vec<Option<u32>> = (0..grid.hexes.len())
            .map(|hex| scene.debug_occupant_of_hex(hex).map(|number| number as u32))
            .collect();
        for hex in GameScene::footprint_hexes(scene.debug_grid().expect("grid"), scene.body(jeep)) {
            if let Some(slot) = occupancy.get_mut(hex) {
                *slot = None;
            }
        }
        PassField::compute(grid, start_hex, occupant_lookup(&occupancy))
            .path_to(grid, target)
            .expect("цель машины достижима тем же полем")
            .len()
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_select(jeep);
    scene.debug_set_cursor_hex(Some(target));
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(manager, CursorManager::Move, "приказ машине — обычный Move");
    scene.debug_tactical_click();

    // Гекс машины переписывается ОДИН раз — при прибытии (`sub_5BB8B0`'s mover). Ждём его.
    let mut frames = 0;
    while scene.body(jeep).hex == start_hex {
        tick_china_town(&mut scene, 4);
        frames += 4;
        assert!(frames < 2400, "машина не поехала от приказа Move");
    }
    assert_eq!(scene.body(jeep).hex, target, "машина доехала до цели");
    // Списание: ровно `speed × шагов` из пула МАШИНЫ (`VehicleContext+0x40`, UpdateMPDrv
    // visit-машина `sub_5BFA50`), а не из очков водителя.
    let mp_left = scene.body(jeep).current_mp.expect("пул машины жив");
    assert_eq!(
        54 - mp_left,
        mp_per_hex * route_len as i32,
        "списание не равно `speed × шагов`: путь {route_len} клеток, остаток {mp_left}"
    );
    // Пул водителя езда не трогает (у него свои очки — `статор+0x0C`).
    assert_eq!(
        scene.body(driver).current_mp,
        Some(45),
        "очки водителя изменила езда"
    );
}
