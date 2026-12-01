//! Тесты сцены: ai_behaviour_b.

use super::*;

/// Уровень для ALARMIST-половины: у `cityhall` три строки `alarm`, у `china_town` ни одной.
const ALARMIST_LEVEL: &str = "cityhall";

/// Рекламный бот ИДЁТ К МИРНОМУ ЧЕЛОВЕКУ: один a_bot и один видимый человек рядом (прочие тела далеко). Машина `sub_59A520` берёт его целью (маска вида `5B4CB0`) и проходит кадры сближения — позиция бота меняется. Техника/враг фильтром отсекаются.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_advertising_bot_walks_after_a_peaceful_human() {
    let mut scene = real_level(CIVIL_LEVEL);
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
                    .world
                    .entities
                    .entry(n)
                    .map(|e| e.word().kind() == registry::KIND_PEOPLE)
                    .unwrap_or(false)
        })
        .expect("china_town seats a peaceful human");
    scene.debug_teleport_body_beside(passerby, bot);
    let mut ctx = crate::testkit::ctx();
    let frame = std::time::Duration::from_millis(16);
    scene.debug_pin_combat_mode(Some(true));
    // Каждый кандидат фильтра — ЧЕЛОВЕК (маска вида `sub_5B4CB0`); техника и враг-не-человек в списке не появляются, кому бы ни была враждебна подкоманда бота.
    let targets = AiWorld::bot_visible_targets(&mut scene, bot, None);
    assert!(targets.contains(&passerby), "видимый человек — кандидат");
    assert!(
        targets.iter().all(|&t| {
            scene
                .world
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

/// Гранатная половина гейта годности позиции `sub_5B6130`: граната в руках мерит позицию дальностью броска (`dist <= max(strength/3.3 - 1, 1)`), а не дальностью ствола.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_grenade_in_hands_measures_position_by_throw_reach() {
    let mut scene = real_h_house();
    let (assault, victim, _witness) = seat_assault_grenadier(&mut scene);
    // Граната в руки вместо ствола: гейт идёт по классу 4 (`sub_4FB390 == 4`).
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
    // Бросок силой 42 → `42/3.3 - 1.0 = 11.7`: изнутри позиция годна, издалека нет.
    assert!(
        suitable(&scene, 5.2),
        "внутри дальности броска позиция годна"
    );
    assert!(
        !suitable(&scene, 30.0),
        "за дальностью броска позиция негодна — гранатомётчик переходит ближе"
    );
}

/// Ствольные половины K2/K3 гейта `sub_5B6130`. Заряженный ствол (`amc4` + `standart_shell`: damage_falloff = 0, K2 молчит, как у движка на поставленных данных) мерит позицию ТОЧНОСТЬЮ (`sub_527930` против `ai[+420]` = 70): вблизи конус мал и шанс ≥ 70 — годна; издалека формула дальности давит шанс — негодна. Прежняя «половина дальности» с `range = 0` у amc4 отвечала бы «никогда не годна».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_loaded_gun_measures_position_by_accuracy() {
    let mut scene = real_h_house();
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
    // unit = 50 у h_house-полиции; канал точности поднят до 80 (бонус +30): максимум формулы 1.2*80 = 96 > 70, порог K3 достижим вблизи.
    scene.body_mut(assault).accuracy_bonus += 30;
    assert!(suitable(&scene, 2.0), "вблизи конус мал — позиция годна");
    assert!(
        !suitable(&scene, 60.0),
        "издалека шанс попадания ниже ai_min_accuracy — негодна"
    );
}

/// K3-гейт `sub_5B6130` на ЖИВЫХ данных не выбивает гвардию из «стоит и стреляет». Строка people.txt (`police`; accuracy 60 в базовой таблице, 50 в kdr-оверлее — {ДАН}) с настоящим стволом и патроном (`penta6` + `standart_police_shell`, {ДАН} weapons.txt/ammunition.txt: max_scatter 10°, falloff_level 7) проходит порог 70 (`ai[+420]`, [ДИЗ 0x005195D9 `mov dword ptr [ebx+0x1a4], 0x46]`) на боевой дистанции: зона смешения конуса держит шанс ~92 на двух юнитах и ~79 на 2.5. Дальше формула дальности честно валит шанс ниже 70 — гейт отвечает «подойди»: тот же ответ движка на тех же данных, ослаблять нечего.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_real_guard_row_passes_the_accuracy_threshold_at_combat_range() {
    let mut scene = real_h_house();
    let (guard, victim, _witness) = seat_assault_grenadier(&mut scene);
    // Строка людей не трогается (accuracy 60 у живой `police`), в руки — живой ствол h_house-полиции с живым патроном; вопрос задаёт `ai_position_suitable`, класс узла значения не имеет.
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

/// «Пустой магазин → 0» (`sub_538050(в_руках) == 0 → return false`): ствол в руках без патронного ряда делает позицию негодной на любой дистанции.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_empty_magazine_makes_the_position_unsuitable() {
    let mut scene = real_h_house();
    let (assault, victim, _witness) = seat_assault_grenadier(&mut scene);
    // `seat_assault_grenadier` сажает ствол с rounds, но без патронного ряда — ровно «нет cartridge» у движка.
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
    let mut scene = real_h_house();
    let (assault, victim, _witness) = seat_assault_grenadier(&mut scene);
    // Цепочка кадра thinkAttack: гранатная ветка (`5A5B10:375-381`) ставит гранату в руки ([`Self::ai_arm_grenade`]), СЛЕДУЮЩИЙ fire уходит в ThrowActivity — активный предмет класса 4 идёт путём `sub_5B6E20` → `sub_5AE600`, не ствольным.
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
    // Полёт доигран: граната ушла из подсумка.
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

/// y-центра гекса — для пробы зерна.
fn hex_center_y(scene: &GameScene, hex: usize) -> Option<f32> {
    scene
        .world
        .grid
        .as_ref()
        .and_then(|grid| grid.hexes.get(hex))
        .map(|cell| cell.center[1])
}

/// Ход, прерванный на замечании, пересчитывается и кончается выстрелом. Форма хода 14 из лога владельца (`h_house`): Лорис (`spawnz(loris)`, `ai.txt` `ss_p` = `patrol`) идёт патрульную ногу, ПОСРЕДИ ноги живой глаз замечает игрока — ходьба стоит, маршрут гибнет — и узел получает код 5 («увидел нового врага»), пересчитывает ход и стреляет В ТОМ ЖЕ ХОДЕ (`{ДИЗ} sub_59CEB0`/`sub_5A00D0`: коды 4/5 → фаза 1; `sub_5C0F20` → `sub_5AEB10(5,…)`). Если тело помечено «отходившим» уже при постановке ноги (`AiSide::act`, патрульная ветка), замечание до узла не доходит и выстрела нет.
/// Расстановка: кампания без триггеров (`install_triggerless_campaign`), игрок за стенкой верхней этажки (hex 2482, z 0.79) — из стартового конуса Лорис не видна (в начале хода `0 see a target`), но вся её нога южнее стенки (y < 19.2) его видит. Второй патрульный (`specops_1`, дальний угол) с БОЛЬШИМ номером держит ход стороны живым, пока играет нога Лорис. Зерно подбирается пробой до хода (тот же код `ai_patrol_draw`, сцена не тикает), чтобы нога зашла в комнату игрока; затем генератор ставится заново.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn loris_patrol_walk_interrupted_by_a_sighting_fires_within_the_same_turn() {
    install_triggerless_campaign();
    let mut scene = real_h_house();
    let mut ctx = crate::testkit::ctx();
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
    // Проба зерна: тот же код расстановки, сцена не тикала, потребление генератора не важно (перед ходом зерно ставится заново). Нога обязана привести Лорис в комнату игрока (южнее стенки), иначе замечания не будет.
    let chosen = (1..=500u32)
        .find(|&seed| {
            scene.world.rng = crate::logic::rng::Lehmer::new(seed);
            let _ = scene.ai_patrol_draw(drone);
            scene
                .ai_patrol_draw(loris)
                .and_then(|draw| hex_center_y(&scene, draw))
                .is_some_and(|y| y < 19.0)
        })
        .unwrap_or_else(|| panic!("no seed sends her leg into the player's room in 500"));
    scene.world.rng = crate::logic::rng::Lehmer::new(chosen);

    // Никто не видит игрока в начале хода: иначе тест стрелял бы без замечания.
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

/// Строка `a_bot`/`t_bot`/`r_bot`/`bus`/`alarmist` доходит до ИИ КАК СВОЙ класс. Раньше все они приходили как `CivilianBehaviour::Still`, и юнит-тест ни одной машины этого не видел. Сверка идёт с телами ТОГО ЖЕ уровня, которые не из этих пяти, чтобы `sense`, отвечающий всем одинаково, провалился.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn shipped_bot_bus_and_alarmist_rows_reach_the_ai_as_their_own_classes() {
    let scene = real_level(CIVIL_LEVEL);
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

/// Единственный акт `sub_59C6C0` на живом теле: байт принудительного шока и то, что из него делает `panic.txt`. Паникёр, дошедший до `PanicState::Normal`, означал бы, что запись не легла.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shipped_alarmist_forces_itself_into_shock() {
    let mut scene = real_level(ALARMIST_LEVEL);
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

/// Оценка паники начала хода пишет СТРОКУ В ЛОГ и не трогает экраны. `sub_550B40` строит «<имя> <сообщение>» по ключам `aiu_shock_panic` / `aiu_usual_panic` / `aiu_berserk_panic` (`str_res.txt`: «%s в шоке» / «%s в панике» / «%s в ярости») и кладёт в ленту; экрана путь не открывает, а в поставке КДР `PanicScreen.txt` отсутствует (владелец: «просто в игровом логе справа внизу пишется»). Оценку вызывает только начало хода узла (`sub_5AD060`); порт-дверь «по попаданию» снята.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_panic_evaluation_writes_the_log_line_and_never_a_screen() {
    let mut scene = real_h_house();
    assert!(
        !scene.level.panic_table.is_empty(),
        "panic.txt must load, or every roll is a no-op"
    );
    let Some(body) = scene.body_numbers().find(|&body| {
        scene.body(body).team == squad::PLAYER_TEAM && scene.body(body).morale.is_some()
    }) else {
        panic!("h_house must carry a player body with morale");
    };
    // Обе половины ДЕТЕРМИНИРОВАНЫ шипнутой таблицей: строка `morale 0` не содержит `normal` вовсе (100% поведение), `morale 60` — ровно `normal` (100%).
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
    let want = crate::data::str_res::format1(scene.level.strings.get(key), &name);
    assert!(
        scene.messages.lines.contains(&want),
        "строка не дошла до ленты сообщений: {:?}",
        scene.messages.lines
    );
    assert_eq!(
        scene.ui.screens.current(),
        crate::logic::screens::GameScreenState::None,
        "экрана паники не существует — путь пишет только строку"
    );

    // `normal` поведения не имеет — сообщений нет. Селектор сбрасывается руками: «липкость» паники иначе переиграла бы бросок.
    scene.body_mut(body).panic = crate::logic::panic::PanicSelector::new();
    scene.body_mut(body).morale = Some(60);
    let before = scene.messages.lines.len();
    for _ in 0..20 {
        let state = AiWorld::refresh_panic(&mut scene, body).expect("оценка обязана идти");
        assert_eq!(state, crate::logic::panic::PanicState::Normal);
    }
    assert_eq!(
        scene.messages.lines.len(),
        before,
        "`normal` не пишет строк в лог"
    );
    assert_eq!(
        scene.ui.screens.current(),
        crate::logic::screens::GameScreenState::None
    );
}

/// Строка паники пишется и про ЧУЖОЕ тело: у `sub_550B40` гейта «своё/чужое» нет, сообщение строится по имени бойца любой стороны. Экрана нет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_panicking_enemy_writes_the_log_line_too() {
    let mut scene = real_h_house();
    let Some(body) = scene.body_numbers().find(|&body| {
        scene.body(body).team != squad::PLAYER_TEAM && scene.body(body).morale.is_some()
    }) else {
        panic!("h_house carries no non-player body with morale");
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
            .lines
            .iter()
            .any(|line| line.contains(&name) && line.as_str() != name);
        assert_eq!(
            scene.ui.screens.current(),
            crate::logic::screens::GameScreenState::None
        );
    }
    assert!(
        wrote,
        "за 1000 оценок чужое тело обязано было попасть в лог со строкой паники"
    );
}

/// `sub_5B54A0` выбирает ИНДЕКС общим генератором уровня: то же зерно — тот же розыгрыш и тот же кандидат по индексу. Кандидаты лежат в ПОРЯДКЕ ХРАНЕНИЯ, без HashSet и сортировки, переставляющих элементы между зерном и выборкой.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn patrol_draw_with_the_same_seed_redraws_the_same_cell() {
    let mut scene = real_level(CIVIL_LEVEL);
    let body = scene
        .body_numbers()
        .find(|&body| scene.body_budget_hexes(body) > 0)
        .expect("CIVIL_LEVEL must carry a body with move points");

    let draws: Vec<Option<usize>> = (1..=8)
        .map(|seed| {
            scene.world.rng = Lehmer::new(seed);
            let first = scene.ai_patrol_draw(body);
            // То же зерно заново: ответ совпадает клетка в клетку.
            scene.world.rng = Lehmer::new(seed);
            assert_eq!(
                scene.ai_patrol_draw(body),
                first,
                "зерно {seed}: тот же розыгрыш — та же клетка"
            );
            first
        })
        .collect();
    // Кандидатов у живого тела много, а розыгрыш — именно ИНДЕКС: восемь зёрен дают больше одной клетки. Вместе с проверкой scan-порядка в `candidate_disc` контракт «индекс в порядке хранения» закрыт с двух сторон (сортированный или хэшированный набор с фиксированным отображением в жребий тоже удовлетворил бы одной половине).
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

/// Зона торгового бота — диск `sub_5B47D0(home, 10)` на настоящей сетке: непустой, с центром там, где стоит тело, и НЕ вся карта.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shipped_trading_bot_gets_a_real_zone_around_where_it_stands() {
    let scene = real_level(CIVIL_LEVEL);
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
    let total = scene.world.grid.as_ref().map_or(0, |g| g.width * g.height);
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

/// Подходная клетка бота — СВОБОДНАЯ клетка РЯДОМ с целью, не сама цель, и маршрут к ней строится. Прежний ответ «клетка самой цели» маршрута не имел никогда: `walk_to` отвечал `false`, узел садился в отдых, ход пропадал. Замер: все 15 пар «бот — видимая цель» на этой карте не имеют маршрута в клетку цели и имеют в свободные соседние; тест меряет те же пары швом целиком.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_bots_approach_cell_is_a_free_ring_cell_of_the_target_and_a_route_reaches_it() {
    let mut scene = real_level(CIVIL_LEVEL);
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
            let grid = scene.world.grid.as_ref().expect("{CIVIL_LEVEL} has a grid");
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

/// Цель-«остров» (волна ни разу в неё не упёрлась): `bot_approach_cell` отвечает `None` — гейт «к цели нельзя подойти» (`sub_55CC20`, строка `0x6956B0`), а не паника. Остров честный для движка: закрытая дверь пишет в рёбра `100` тем же манером (`sub_437170`, [`crate::logic::hex::SealedGrid::door_edges_mut`]).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_unreachable_target_yields_no_approach_cell() {
    let mut scene = real_level(CIVIL_LEVEL);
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
        let sealed = scene
            .world
            .sealed_grid
            .as_mut()
            .expect("{CIVIL_LEVEL} grid");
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

/// Фильтр «на кого кидаться» (`sub_5B4CB0`, маска `256`) — ВИД ЧЕЛОВЕК (`sub_516AC0(entity) & 256`), а не враждебность: видимый мирный человек — допустимая цель (бот «реклама» ходит за прохожим), видимая ТЕХНИКА (вид `0x200`) маску не проходит. Боевой фильтр с отношением живёт в отдельном `sub_5B4950` (в `sub_5B4CB0` нет `hostile_between`); зонная половина `sub_5B4E00` покрыта тестом `a_shipped_trading_bot_gets_a_real_zone_around_where_it_stands`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_bot_chases_any_visible_human_and_never_a_vehicle() {
    let mut scene = real_level(CIVIL_LEVEL);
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
        scene
            .world
            .entities
            .entry(passerby)
            .map(|e| e.word().kind()),
        Some(registry::KIND_PEOPLE),
        "подопытное тело в {CIVIL_LEVEL} обязано быть человеком"
    );
    let targets = AiWorld::bot_visible_targets(&mut scene, bot, None);
    assert!(
        targets.contains(&passerby),
        "видимый мирный человек {passerby} — кандидат (вид, не враждебность): {targets:?}"
    );

    // Та же точка обзора, но прохожий переписан в вид «техника» (`sub_516AC0` отвечает `0x200`): маска `256` его не пропускает.
    scene
        .world
        .entities
        .clear_word_bits(passerby, registry::KIND_PEOPLE);
    scene
        .world
        .entities
        .set_word_bits(passerby, registry::KIND_VEHICLE);
    let targets = AiWorld::bot_visible_targets(&mut scene, bot, None);
    assert!(
        !targets.contains(&passerby),
        "видимая техника не проходит маску человека: {targets:?}"
    );
}

/// Тела-боты [`CIVIL_LEVEL`] — строки `a_bot`/`t_bot`/`r_bot`.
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

/// Цельный ход мирной стороны на `china_town` (три `a_bot`, два `t_bot`, шесть `bus(...)`) на настоящей сцене, с ходьбой, отыгранной по кадрам. Проверяет то, чего юнит-тесты не видят: (1) пять новых машин не вешают игру — бот, ставящий ходьбу каждый кадр вечно, автобус, не кончающий ход, или паникёр, держащий сторону открытой, проявились бы стороной, которая не доигрывается; (2) боты ДВИГАЮТСЯ — не жребий: с подходной клеткой из волны ([`Self::bot_approach_cell`]) ход в атаке строится в СВОБОДНУЮ клетку у цели, и все пять ботов сдвигаются на каждом зерне (раньше `bot_approach_cell` отвечал клеткой самой цели, ход терялся: `0..2` из пяти).
/// `combat_mode` форсируется на КАЖДОЙ итерации — не обман: на `china_town` нет отряда игрока, поэтому [`Self::recompute_combat_mode`] (он идёт после каждой законченной ходьбы) может ответить только `false`, а все классы ИИ порта стоят за этим гейтом (`sub_5C3800`, смысл НЕ разрешён, полярность — решение порта); без форса тест не мерил бы ничего.
/// Кампания НАСТОЯЩАЯ (`PolRuntime::load`): триггер `china_train_01_spawn` сажает два трамвая (`spawnz(city_bus_02)`, `spawnz(city_bus_02_2)`) на первом ходу. Подмена пустой кампанией была обходом чужого дефекта: трамваи (~19-клеточные следы, ~20 клеток из ~1500) ничего не запирали, причиной был `bot_approach_cell`.
/// Проверка идёт по СУММЕ ТРЁХ зёрен: одно зерно — лотерея, которую перещёлкивает любое возмущение потока жребия. Измерено `5 + 5 + 5` (свип по шести зёрнам — `5, 5, 5, 5, 5, 5`); порог `10` заметно ниже измеренного (поток жребия не контракт), но далеко от «хоть что-нибудь»; просело ниже — снять распределение заново (`china_town_civilian_turn` на `зерно уровня + 0..5`), а не крутить порог.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_real_civilian_turn_on_china_town_walks_the_bots_and_ends() {
    /// Измерено на этих же трёх зёрнах: `5 + 5 + 5` (настоящая кампания с трамваями; свип по шести зёрнам — `5, 5, 5, 5, 5, 5`).
    const MEASURED_TOTAL: usize = 15;
    /// Заметно ниже измеренного (поток жребия не контракт), но не «хоть что-нибудь»: прежний дефект давал `0..2` из пятнадцати ходов, и порог `10` такой провал ловит.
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
             {seen:?}. Распределение — снять `china_town_civilian_turn` по зёрнам"
    );
}

/// Один целый ход мирной стороны на `china_town`, отыгранный по кадрам: сколько ботов поменяло клетку и где они стояли. `None` — файлы игры не подключены. Зерно ОБЯЗАТЕЛЬНОЕ: оба вызывающих гоняют карту по нескольким потокам, потому что на одном счёт сдвинувшихся ботов — жребий (зёрна `+0..5` давали `0, 2, 1, 2, 1, 2` до исправления `bot_approach_cell` и `5, 5, 5, 5, 5, 5` после). Ветки «возьми зерно по умолчанию» нет, чтобы её не позвали случайно.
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
    // Рантайм грузит НАСТОЯЩУЮ кампанию: `china_train_01_spawn` сажает пару трамваев на первом `on_start_turn` (как в `the_china_town_tram_act_spawns_the_buses_on_the_first_player_turn`). С подходной клеткой из волны трамваи ботам не мешают: их ~20 клеток из ~1500 ничего не запирают.
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::load(&assets));
    let mut scene = GameScene::load(assets, CIVIL_LEVEL)
        .unwrap_or_else(|error| panic!("{CIVIL_LEVEL} must load: {error}"));
    let mut ctx = crate::testkit::ctx();
    let frame = std::time::Duration::from_millis(16);

    // Где стоит каждый бот до хода: чтобы потом видеть его ходьбу.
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
    // ЗАКРЕПЛЕНО, а не дёргается каждый кадр: флаг, который `GameScene::tick` перевыводит каждый кадр, превращается в боевой FLIP на каждом кадре и двигает очки хода всех тел (`sub_5C39D0`); см. `a_repair_bot_fires_at_a_point_inside_a_real_civilian_turn`.
    scene.debug_pin_combat_mode(Some(true));
    side.begin_turn();
    let mut frames = 0;
    loop {
        let ticked = AiWorld::in_combat(&scene).then(|| side.tick(&mut scene));
        let ticked = ticked.expect("the gate was just forced open");
        // Поставленное в очередь отыгрывается как у драйвера.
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

/// Шов триггера одноразовый: `take_pursuit_trigger` отдаёт ячейку и снимает флаг, поэтому один выстрел не перезапускает ту же погоню на каждом следующем ходу. Ячейка теперь не клетка триггера, а случайная достижимая из диска (`sub_5B47D0`/`sub_5B54F0`/`sub_5B54A0`): закреплены одноразовость и принадлежность диску, а не конкретный номер.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_pursuit_trigger_is_consumed_exactly_once() {
    let mut scene = real_level(ASSAULT_LEVEL);
    scene.body_mut(1).shot_at_from = Some(31);
    scene.body_mut(1).reported_enemy_at = Some(77);

    let first = AiWorld::take_pursuit_trigger(&mut scene, 1, ai_node::PursuitTrigger::ShotAt);
    assert!(first.is_some(), "the trigger owns a cell to hand over");
    assert_eq!(
        AiWorld::take_pursuit_trigger(&mut scene, 1, ai_node::PursuitTrigger::ShotAt),
        None,
        "the flag is cleared on the way out (`*(this+68) = 0`)"
    );
    // Другой триггер — ДРУГОЕ поле, переживает взятие первого.
    assert!(
        AiWorld::take_pursuit_trigger(&mut scene, 1, ai_node::PursuitTrigger::Reported).is_some()
    );
    assert_eq!(
        AiWorld::take_pursuit_trigger(&mut scene, 1, ai_node::PursuitTrigger::Reported),
        None
    );
}

/// Рассыпка триггера: `sub_5A5230`/`sub_5A5000` идут не в клетку стрелка/доклада, а в случайную ДОСТИЖИМУЮ клетку диска радиуса 3/1 вокруг неё (`sub_5B47D0` → `sub_5B54F0` → `sub_5B54A0`). Ответ всегда лежит в диске своего радиуса вокруг клетки триггера (оба триггера, реальный уровень). ОТСТУПЛЕНИЕ: пустой или недостижимый диск деградирует к самой клетке (у оригинала `{0, 0}`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_pursuit_trigger_scatters_over_its_disc_around_the_trigger_cell() {
    let mut scene = real_level(ASSAULT_LEVEL);
    let Some(sealed) = scene.world.sealed_grid.as_ref() else {
        return;
    };
    // Клетки 31 и 77 существуют на уровне и различны; вторая подальше первой.
    let (Some((ax, ay)), Some((bx, by))) = (sealed.coords(31), sealed.coords(77)) else {
        panic!("the fixed trigger cells must resolve on the level grid");
    };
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
            .world
            .sealed_grid
            .as_ref()
            .and_then(|sealed| sealed.coords(drawn));
        assert!(
            in_disc(xy, centre, radius),
            "{which:?}: drawn cell {drawn} escaped the radius-{radius} disc around {cell}"
        );
    }
}

/// Assault-половина события 3 (`sub_5A4650`): репортёр доклада умер — его доклад снят целиком (`+48 = 0`), «сообщили» больше не открывает погоню. Смерть живого НЕ репортёра и доклад без репортёра поле не трогают.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_dead_reporter_takes_his_report_back() {
    let mut scene = real_level(ASSAULT_LEVEL);
    scene.body_mut(1).reported_enemy_at = Some(31);
    scene.body_mut(1).reported_enemy_reporter = Some(2);
    scene.body_mut(2).reported_enemy_at = Some(77);
    scene.body_mut(2).reported_enemy_reporter = Some(3);

    // Репортёр тела 1 (тело 2) умирает — доклад тела 1 снят, доклад тела 2 (его принёс живой 3) не тронут.
    scene.body_mut(2).health = Some(health::Health {
        current: 0,
        max: 100,
    });
    AiWorld::forget_dead_report(&mut scene, 1);
    assert_eq!(scene.body(1).reported_enemy_at, None, "`+48 = 0` у движка");
    assert_eq!(scene.body(1).reported_enemy_reporter, None);
    assert_eq!(scene.body(2).reported_enemy_at, Some(77));

    // Тело без доклада: вопрос безопасен.
    AiWorld::forget_dead_report(&mut scene, 2);
    assert_eq!(scene.body(2).reported_enemy_at, Some(77));
}

/// У машины нет человека: `sub_5B6D30`/`sub_5B6D80` берут его слотом 5 сущности и на нуле ничего не делают (`{ДИЗ}` `VehicleEntity` `0x69017C` слот 5 = `sub_4ED350`, `return 0`). Прежний порт сажал дрона веткой завершения стационарного листа, и шаг стоил ему 12 ОД вместо 2.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_machine_never_changes_stance_on_the_ai_request() {
    let mut scene = real_level(ASSAULT_LEVEL);
    let drone = scene
        .bodies()
        .find(|(_, p)| p.is_vehicle && p.movement.is_some())
        .map(|(i, _)| i)
        .expect("на prison есть дроны");
    scene.body_mut(drone).current_mp = Some(100);
    assert!(!AiWorld::sit_down(&mut scene, drone));
    scene.body_mut(drone).health = Some(health::Health {
        current: 1,
        max: 100,
    });
    assert!(!AiWorld::stance_by_health(&mut scene, drone));
    assert_eq!(scene.body(drone).stance, movepoints::Stance::SimpleStand);
    assert_eq!(
        scene.body(drone).current_mp,
        Some(100),
        "ни одного ОД на стойку"
    );
}

/// Осанка штурмовика по ЗДОРОВЬЮ (`sub_5A5B10`, `{ДИЗ 0x5A627F}`): доля здоровья `sub_510BE0` против 0.6 — сидящий здоровый встаёт, стоящий раненый садится (по данным species — `can_crouch`; в скафандре не приседают). Ровно 0.6 уже здоров (`comiss` + `jbe` читаются как `>=`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_assault_stance_follows_health() {
    let mut scene = real_level(ASSAULT_LEVEL);
    // Тело — ЧЕЛОВЕК: тело `#1` на prison — дрон, а у машины человека нет, и обёртки стойки на ней ничего не делают (`a_machine_never_changes_stance_on_the_ai_request`).
    let body = scene
        .bodies()
        .find(|(_, p)| !p.is_vehicle && p.health.is_some() && p.movement.is_some())
        .map(|(i, _)| i)
        .expect("на prison есть люди");
    scene.body_mut(body).stance = movepoints::Stance::Crouch;
    scene.body_mut(body).health = Some(health::Health {
        current: 100,
        max: 100,
    });
    assert!(
        AiWorld::stance_by_health(&mut scene, body),
        "здоровый сидящий встаёт (sub_5B6D80)"
    );
    assert_eq!(scene.body(body).stance, movepoints::Stance::SimpleStand);

    scene.body_mut(body).health = Some(health::Health {
        current: 59,
        max: 100,
    });
    let can_crouch = scene.body(body).can_crouch();
    let changed = AiWorld::stance_by_health(&mut scene, body);
    if can_crouch {
        assert!(changed, "раненый стоящий садится (sub_5B6D30)");
        assert_eq!(scene.body(body).stance, movepoints::Stance::Crouch);
    } else {
        assert!(!changed, "виду присед недоступен — отказ цены");
    }

    // Ровно 0.6 — уже здоров: стоящее тело остаётся стоять (`changed = false`), что бы ни было шагом выше.
    scene.body_mut(body).health = Some(health::Health {
        current: 60,
        max: 100,
    });
    scene.body_mut(body).stance = movepoints::Stance::SimpleStand;
    assert!(
        !AiWorld::stance_by_health(&mut scene, body),
        "ровно 0.6 — здоров, стоящий не садится"
    );
    assert_eq!(scene.body(body).stance, movepoints::Stance::SimpleStand);
}

// Поворот на месте ОПЛАЧИВАЕТСЯ: `movepoints::turn_cost` (`sub_527830`) нигде не вызывалась, и ИИ-тело крутилось весь ход бесплатно. Два первых теста ниже главные: очки хода действительно уходят с настоящего тела на шипнутом уровне.

/// Поворот с битом оплаты (он есть у обеих масок порта) оценивается [`movepoints::turn_cost`] и снимает с тела ровно столько очков — не больше и не ноль. Ожидаемое число не литерал, а `turn_cost`, пересчитанный по `unit_inv.txt` уровня и углу, который выбрал `start_sweep_leg`: тест говорит «игра платит по формуле», а не «платит 3».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_sweep_leg_bills_the_body_exactly_turn_costs_movement_points() {
    let mut scene = real_h_house();
    let unit_inv = scene
        .level
        .unit_inv
        .expect("h_house must resolve unit_inv.txt, or there is no threshold to bill against");
    // `sub_5C3800`: вне боя не списывается ничего — гейт должен быть открыт, иначе тест ничего не увидит.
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
    let target_facing = scene
        .turn
        .active_rotation
        .as_ref()
        .expect("start_sweep_leg queues the activity")
        .target_facing;
    let expected = i32::try_from(movepoints::turn_cost(0.0, target_facing, &unit_inv))
        .expect("a turn price fits an i32");
    assert!(
        expected > 0,
        "a 120-degree sweep leg must cost something, or this test cannot tell billing from \
             the old free turn"
    );

    let mut ticks = 0;
    while scene.turn.active_rotation.is_some() {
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

/// Очки уходят ВО ВРЕМЯ поворота, а не разом при посадке: `sub_5BCBC0` снимает по одному за каждое пересечение `+0x24`, чтобы игрок видел, как счётчик падает на ходу. Одна закрытая формула этого не даёт.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_turn_bills_while_the_body_swings_not_only_when_it_lands() {
    let mut scene = real_h_house();
    scene.debug_pin_combat_mode(Some(true));
    let body = scene
        .bodies()
        .find(|(_, placement)| placement.current_mp.is_some())
        .map(|(number, _)| number)
        .expect("h_house must place at least one body this port keeps an MP balance for");
    scene.body_mut(body).facing_degrees = 0.0;
    scene.body_mut(body).current_mp = Some(50);
    let before = scene.body(body).current_mp.expect("just set");
    // {ДИЗ 0x4492B9..0x4492DA} `sub_4492B0`: ненарисованное тело разворачивается мгновенно (курс сразу, конец = `now`), без качания, которое и биллится по пересечениям. Качается ЗАМЕЧЕННОЕ отрядом тело — его и отдаём тесту.
    scene.sighting.drawn_marks.insert(body);

    assert!(scene.start_sweep_leg(body, 0));
    let mut billed_mid_turn = false;
    let mut ticks = 0;
    while scene.turn.active_rotation.is_some() {
        scene.advance_active_rotation(1.0 / 60.0);
        ticks += 1;
        assert!(ticks < 10_000, "the turn must finish, not spin forever");
        if scene.turn.active_rotation.is_some() && scene.body(body).current_mp < Some(before) {
            billed_mid_turn = true;
        }
    }
    assert!(
        billed_mid_turn,
        "every point was taken on the landing tick -- the per-crossing deduction of \
             `sub_5BCBC0` step 5 is not running"
    );
}

/// Поворот без бита `0` бесплатен, включая посадочный сброс (`+0x30` запирает обе половины у оригинала). Шипнутого вызывающего такого нет (оба маски порта несут бит), поэтому поле проверяется здесь, а не остаётся непроверенной веткой.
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

/// Одно пересечение платит ровно ОДНО очко, как бы далеко за порог ни качнул тик: шаг 5 `sub_5BCBC0` — `if`, не цикл.
#[test]
fn one_threshold_crossing_bills_exactly_one_point() {
    let mut rotation = billing_fixture(4, true);
    // Два порога качка в одном тике.
    assert_eq!(rotation.bill(std::f32::consts::FRAC_PI_2, false), 1);
    assert_eq!(rotation.mp_reserve, 3);
    assert_eq!(
        rotation.billing_mark,
        std::f32::consts::FRAC_PI_2,
        "the mark moves to where the body actually is, not to mark + threshold"
    );
}

/// Излишек не теряется: посадочный тик сбрасывает остаток резерва, и даже поворот, завершённый ОДНИМ грубым тиком, стоит полный `turn_cost` (утверждение, которое прежняя ревизия перепутала: «большой скачок теряет излишек даром»).
#[test]
fn a_single_coarse_tick_still_bills_the_whole_reserve() {
    let mut rotation = billing_fixture(4, true);
    assert_eq!(rotation.bill(std::f32::consts::PI, true), 4);
    assert_eq!(rotation.mp_reserve, 0);
}

/// Тело без `unit_inv.txt` не имеет порога пересечения и не платит ничего, а не выдуманную цену.
#[test]
fn a_rotation_without_a_threshold_is_free() {
    let mut rotation = billing_fixture(4, true);
    rotation.billing_threshold = 0.0;
    assert_eq!(rotation.bill(std::f32::consts::PI, true), 0);
}

/// [`ActiveRotation`] с одним заполненным состоянием оплаты: четыре теста выше зовут [`ActiveRotation::bill`] напрямую, им не нужны ни тело, ни уровень.
fn billing_fixture(mp_reserve: i32, billing_enabled: bool) -> ActiveRotation {
    ActiveRotation {
        index: 0,
        target_facing: std::f32::consts::PI,
        camera_follows: false,
        mp_reserve,
        billing_mark: 0.0,
        // Порог шипнутого `unit_inv.txt`: `turn_angle_for_1mp = 90`, свёрнуто через `pi/360` — 45 градусов (`UnitInv::turn_threshold_radians`).
        billing_threshold: std::f32::consts::FRAC_PI_4,
        billing_enabled,
        brawl_hidden: false,
    }
}

/// ≙ `VehicleMoveStrategy` (`sub_57F2C0`): у машины с водителем приказ Move (слот 1 `sub_568480` → `Activity 0x8FBB`) ведёт её обычным `MoveActivity`; каждый шаг `UpdateMPDrv` списывает `speed = 4 − dexterity/25` (dex 40 → 3) из пула МАШИНЫ (`VehicleContext+0x40`), не водителя; «остаётся» выражается в шагах (`sub_581B00`: `пул / speed`). Очки водителя при езде НЕ трогаются.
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
    eprintln!("kdrport test: водитель jeep — тело #{driver} (mechanics {mechanics})");
    scene.debug_board_carrier(jeep, driver);
    assert_eq!(scene.debug_driver_of(jeep), Some(driver), "за рулём не тот");
    scene.debug_set_current_mp(jeep, 54);
    // Выделить машину: `possess_any` обходит строку `team`, которая после наследования слова остаётся `none` (известное расхождение).
    scene.set_possess_any(true);
    assert!(scene.debug_select(jeep), "машина с водителем выделяется");

    // В бою: только там езда платит (`sub_5C3800`).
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
    // Маршрут сцены: то же поле (габарит ходока не блокирует), та же цель; длина нужна для сверки списания с числом шагов.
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

    // Гекс машины переписывается ОДИН раз — при прибытии (mover `sub_5BB8B0`). Ждём его.
    let mut frames = 0;
    while scene.body(jeep).hex == start_hex {
        tick_china_town(&mut scene, 4);
        frames += 4;
        assert!(frames < 2400, "машина не поехала от приказа Move");
    }
    assert_eq!(scene.body(jeep).hex, target, "машина доехала до цели");
    // Списание: ровно `speed × шагов` из пула МАШИНЫ (`VehicleContext+0x40`, visit-машина UpdateMPDrv `sub_5BFA50`), не из очков водителя.
    let mp_left = scene.body(jeep).current_mp.expect("пул машины жив");
    assert_eq!(
        54 - mp_left,
        mp_per_hex * route_len as i32,
        "списание не равно `speed × шагов`: путь {route_len} клеток, остаток {mp_left}"
    );
    // Пул водителя езда не трогает (свои очки — `статор+0x0C`).
    assert_eq!(
        scene.body(driver).current_mp,
        Some(45),
        "очки водителя изменила езда"
    );
}

// Гранатная ветка ИИ против робота: выбор гранаты получает цель.

/// Имена гранат в складе тела в порядке слотов.
fn grenade_names(scene: &GameScene, body: usize) -> Vec<String> {
    scene
        .body(body)
        .inventory
        .iter_items()
        .filter_map(|(_, item)| match item {
            carried::Carried::Grenade(name) => Some(name.clone()),
            _ => None,
        })
        .collect()
}

/// Заменить все гранаты склада заданным списком (порядок — порядок подсумка).
fn seat_grenades(scene: &mut GameScene, body: usize, names: &[&str]) {
    let body_ref = scene.body_mut(body);
    let slots: Vec<usize> = body_ref
        .inventory
        .iter_group(crate::logic::death::Group::Backpack)
        .filter_map(|(slot, item)| matches!(item, carried::Carried::Grenade(_)).then_some(slot))
        .collect();
    let hands: Vec<usize> = body_ref
        .inventory
        .iter_group(crate::logic::death::Group::Hands)
        .filter_map(|(slot, item)| matches!(item, carried::Carried::Grenade(_)).then_some(slot))
        .collect();
    for slot in slots.into_iter().chain(hands) {
        let _ = body_ref.inventory.take(slot);
    }
    for name in names {
        let _ = body_ref.inventory.insert(
            crate::logic::death::Group::Backpack,
            carried::Carried::Grenade((*name).to_owned()),
        );
    }
}

/// «Куча» для гранатной пары «ИИ против РОБОТА»: штурмовик-полицейский против живого робота
/// `h_house`. `seat_assault_grenadier` даёт штурмовика с оружием и трёх тело-человек; робот —
/// `patrol_drone` (техника, слоты урона 2-3 взрыв ей не доставляются).
///
/// Три вещи, без которых боевой кадр не доходит до гранаты:
/// * **сторона врага — только штурмовик**, а враги у него — только робот и человек-свидетель:
///   `side_bodies` читает строку `team` расстановки, враждебность — слово записи;
/// * **штурмовик на ГЕКСЕ** в 6.2–7.5 юнитах от робота с линией обзора: `firing_cell` выбирает
///   клетку вокруг `body_hex`, а `debug_place_body` гекс не двигает;
/// * **`MP = 25`**: у штурмового класса выбор клетки обстрела идёт ПЕРВЫМ, и на полном запасе
///   тело уходит с места, теряет робота из виду и уходит в `Sweep`. Малый запас сжимает диск до
///   своей клетки, и кадр падает к гранатной ветке.
fn seat_ai_grenadier_against_a_robot(scene: &mut GameScene) -> (usize, usize, usize) {
    let (assault, human, witness) = seat_assault_grenadier(scene);
    let robot = scene
        .bodies()
        .find(|(number, placement)| {
            *number != assault
                && placement.is_vehicle
                && placement.is_robot
                && placement.health.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house ships patrol drones");
    // Прочие тела — СОЮЗНИКИ штурмовика: слово записи той же подкоманды, строка расстановки
    // «player» (иначе они попали бы в ход стороны врага).
    let ally_subteam = scene.body(assault).subteam.clone();
    let allies: Vec<usize> = scene
        .body_numbers()
        .filter(|&n| n != assault && n != robot && n != human)
        .collect();
    for n in allies {
        scene.body_mut(n).team = "player".to_owned();
        scene.body_mut(n).subteam = ally_subteam.clone();
        scene.world.entities.set_team(n, registry::TEAM_ENEMY);
    }
    // Робот и свидетель враждебны словом записи, но строка «player» держит их вне хода врага.
    for n in [robot, human] {
        scene.body_mut(n).team = "player".to_owned();
    }
    let robot_at = scene.body(robot).position;
    // Свидетель вплотную к роботу: гейт группы `sub_5B4310` ищет ВТОРОГО врага в радиусе взрыва.
    let _ = scene.debug_place_body(human, [robot_at[0] + 0.7, robot_at[1], robot_at[2]]);
    let _ = scene.debug_place_body(witness, [2.5, 30.3, 0.1]);
    // Настоящий гекс в 6.2–7.5 юнитах, откуда робот виден.
    let grid = scene.world.grid.as_ref().expect("h_house ships a grid");
    let mut candidates: Vec<(usize, f32)> = grid
        .hexes
        .iter()
        .enumerate()
        .map(|(hex, cell)| {
            let dx = cell.center[0] - robot_at[0];
            let dy = cell.center[1] - robot_at[1];
            (hex, (dx * dx + dy * dy).sqrt())
        })
        .filter(|(_, distance)| (6.2..=7.5).contains(distance))
        .collect();
    candidates.sort_by(|a, b| {
        (a.1 - 6.5)
            .abs()
            .partial_cmp(&(b.1 - 6.5).abs())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut seated = None;
    for (hex, _) in candidates {
        if scene.debug_teleport_body(assault, hex)
            && AiWorld::sense(scene, assault).target == Some(robot)
        {
            seated = Some(hex);
            break;
        }
    }
    seated.expect("a hex in 6.2-7.5 units with a clear sight of the robot");
    scene.body_mut(assault).current_mp = Some(25);
    scene.body_mut(assault).facing_degrees = 90.0;
    (assault, robot, human)
}

/// Что боевой кадр стороны сделал с целью.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AiAttack {
    /// Не добрался до выстрела/броска.
    None,
    /// Выстрел стволом.
    Shot,
    /// Бросок гранаты (полёт поставлен).
    Thrown,
}

/// Прогнать настоящий ход стороны врага до первого действия по `robot`: поиск действия — машина
/// [`ai_turn::AiSide::tick`] над сценой, бросок/выстрел — шов [`AiWorld::fire`] той же машины.
/// После действия полёт/выстрел доигрываются [`GameScene::tick`].
fn play_enemy_turn_at(scene: &mut GameScene, assault: usize, robot: usize) -> AiAttack {
    scene.debug_pin_combat_mode(Some(true));
    let mut side =
        ai_turn::AiSide::new(i32::try_from(turn::Side::Enemy.code()).expect("a side code fits"));
    let mut ctx = crate::testkit::ctx();
    let frame = std::time::Duration::from_millis(16);
    for _turn in 0..12 {
        if scene.is_dead(assault) || scene.is_dead(robot) {
            break;
        }
        side.begin_turn();
        for _frame in 0..1200 {
            if !AiWorld::in_combat(scene) {
                break;
            }
            let ticked = side.tick(scene);
            if matches!(
                ticked.acted,
                Some(ai_turn::Act::Fire { body, target }) if body == assault && target == robot
            ) {
                let thrown = scene
                    .debug_active_throw()
                    .is_some_and(|(thrower, _)| thrower == assault);
                if thrown {
                    for _ in 0..900 {
                        if scene.debug_active_throw().is_none() {
                            break;
                        }
                        scene.tick(frame, &mut ctx);
                    }
                    return AiAttack::Thrown;
                }
                for _ in 0..900 {
                    if scene.debug_shot_shooter().is_none() {
                        break;
                    }
                    scene.tick(frame, &mut ctx);
                }
                return AiAttack::Shot;
            }
            if ticked.done {
                break;
            }
            scene.tick(frame, &mut ctx);
        }
    }
    AiAttack::None
}

/// ДЕФЕКТ, ЗАКРЕПЛЁННЫЙ ТЕСТОМ: `sub_5B7900` цели не получает и берёт ПЕРВУЮ гранату склада.
/// Поставочные данные: `police_shock_grenade` — `basic_dmg 0 none` + `additional 15 shock`, а
/// взрыв по технике несёт только первую запись (`blast::deliver`: `vehicle` → слоты 2-3
/// пропускаются), то есть роботу она не делает НИЧЕГО. `army_grenade` (`basic 90 strike`) его
/// убивает. Отличие от 1.64 согласовано владельцем: бесполезная для цели граната не бросается.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_assault_ai_throws_the_grenade_that_hurts_the_robot() {
    install_triggerless_campaign();
    let mut scene = real_h_house();
    let (assault, robot, _human) = seat_ai_grenadier_against_a_robot(&mut scene);
    // Поставочная ручная граната — прочь; бесполезная лежит ПЕРВОЙ, полезная второй.
    seat_grenades(
        &mut scene,
        assault,
        &["police_shock_grenade", "army_grenade"],
    );
    // Фактический урон пары по ЭТОМУ роботу — по его же профилю, до броска.
    let tables = &scene.level.item_tables;
    let vehicle = scene.body(robot).is_vehicle;
    let resistances = scene.body(robot).resistances;
    let affects = |name: &str| {
        let grenade = tables.grenades.get(name).expect("shipped row");
        crate::logic::blast::grenade_affects(grenade, vehicle, resistances)
    };
    assert!(
        !affects("police_shock_grenade"),
        "15 шока не доставляются технике: граната бесполезна"
    );
    assert!(affects("army_grenade"), "90 ударного бьёт эту технику");
    let before = scene.body(robot).health.expect("робот живой").current;

    assert_eq!(
        play_enemy_turn_at(&mut scene, assault, robot),
        AiAttack::Thrown,
        "штурмовик обязан бросить ПРИГОДНУЮ гранату, а не первую из подсумка"
    );
    assert_eq!(
        grenade_names(&scene, assault),
        vec!["police_shock_grenade".to_owned()],
        "брошена армейская, шоковая осталась"
    );
    let after = scene.body(robot).health.map(|health| health.current);
    assert!(
        scene.is_dead(robot) || after.is_some_and(|after| after < before),
        "робот не пострадал: hp до {before}, после {after:?}"
    );
}

/// Обратная сторона фильтра: пригодной гранаты нет — бесполезная остаётся в подсумке, а ход
/// уходит в обычное действие (`sub_5B7900 == 0` закрывает гейт, руки возвращаются к оружию).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_assault_ai_keeps_a_grenade_that_cannot_hurt_the_robot() {
    install_triggerless_campaign();
    let mut scene = real_h_house();
    let (assault, robot, _human) = seat_ai_grenadier_against_a_robot(&mut scene);
    seat_grenades(&mut scene, assault, &["police_shock_grenade"]);
    assert!(
        !scene.ai_arm_grenade(assault, robot),
        "бесполезную для робота гранату гейт не пропускает"
    );
    assert_eq!(
        grenade_names(&scene, assault),
        vec!["police_shock_grenade".to_owned()],
        "граната не потрачена"
    );
    assert!(
        scene
            .body(assault)
            .inventory
            .iter_group(crate::logic::death::Group::Hands)
            .any(|(_, item)| matches!(item, carried::Carried::Weapon { .. })),
        "в руках ствол, а не бесполезная граната"
    );
    assert_ne!(
        play_enemy_turn_at(&mut scene, assault, robot),
        AiAttack::Thrown,
        "бросок бесполезной гранаты не поставлен"
    );
    assert_eq!(
        grenade_names(&scene, assault),
        vec!["police_shock_grenade".to_owned()],
        "и после хода граната на месте"
    );
}

/// Граната с НУЛЕВЫМ уроном, но применимым эффектом остаётся годной против человека: 15 шока
/// снимают очки хода, и фильтр обязан это видеть (а не судить по классу предмета).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_zero_damage_shock_grenade_stays_usable_against_a_human() {
    let mut scene = real_h_house();
    let (assault, human, _witness) = seat_assault_grenadier(&mut scene);
    seat_grenades(&mut scene, assault, &["police_shock_grenade"]);
    let vehicle = scene.body(human).is_vehicle;
    let resistances = scene.body(human).resistances;
    assert!(!vehicle, "свидетель — человек");
    let grenade = scene
        .level
        .item_tables
        .grenades
        .get("police_shock_grenade")
        .expect("shipped row");
    assert!(
        crate::logic::blast::grenade_affects(grenade, vehicle, resistances),
        "15 шока без сопротивления — применимый эффект"
    );
    assert!(
        scene.ai_arm_grenade(assault, human),
        "по человеку шоковая граната остаётся броском"
    );
    assert_eq!(
        grenade_names(&scene, assault),
        vec!["police_shock_grenade".to_owned()],
        "граната в складе одна и не потрачена"
    );
    assert!(
        scene
            .body(assault)
            .inventory
            .iter_group(crate::logic::death::Group::Hands)
            .any(|(_, item)| matches!(item, carried::Carried::Grenade(name) if name == "police_shock_grenade")),
        "в руках та же шоковая граната"
    );
}

/// Убрать из склада всё оружие и патроны: годного ствола нет.
fn strip_weapons(scene: &mut GameScene, body: usize) {
    let body_ref = scene.body_mut(body);
    let slots: Vec<usize> = body_ref
        .inventory
        .iter_items()
        .filter_map(|(slot, item)| {
            matches!(
                item,
                carried::Carried::Weapon { .. } | carried::Carried::Ammo { .. }
            )
            .then_some(slot)
        })
        .collect();
    for slot in slots {
        let _ = body_ref.inventory.take(slot);
    }
}

/// Держат ли АКТИВНЫЕ руки гранату.
fn hands_hold_grenade(scene: &GameScene, body: usize) -> bool {
    scene
        .body(body)
        .inventory
        .iter_group(crate::logic::death::Group::Hands)
        .any(|(_, item)| matches!(item, carried::Carried::Grenade(_)))
}

/// Положить гранату в единственный слот рук — состояние после гейта верха `sub_5B7900` без ствола.
fn put_grenade_in_hands(scene: &mut GameScene, body: usize) {
    let hand_slot = crate::logic::death::Group::Hands
        .range(scene.body(body).inventory.slot_count())
        .start;
    let body_ref = scene.body_mut(body);
    let slots: Vec<usize> = body_ref
        .inventory
        .iter_items()
        .filter_map(|(slot, item)| matches!(item, carried::Carried::Grenade(_)).then_some(slot))
        .collect();
    let mut grenade = None;
    for slot in slots {
        grenade = body_ref.inventory.take(slot).or(grenade);
    }
    let grenade = grenade.expect("the arrangement put a grenade in the backpack");
    body_ref.inventory.place(hand_slot, grenade);
}

/// БЛОКЕР ИТОГОВОГО РЕВЬЮ: без годного ствола и патронов отказ гранатной ветки оставлял
/// бесполезную гранату АКТИВНОЙ, и `fire` (путь `walker_shot` → `fire` → `fire_between`) бросал её.
/// Тело без оружия не может стрелять, поэтому бросок был чистой потерей гранаты и хода.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_refused_grenade_never_stays_active_without_a_usable_gun() {
    install_triggerless_campaign();
    let mut scene = real_h_house();
    let (assault, robot, _human) = seat_ai_grenadier_against_a_robot(&mut scene);
    seat_grenades(&mut scene, assault, &["police_shock_grenade"]);
    strip_weapons(&mut scene, assault);
    put_grenade_in_hands(&mut scene, assault);
    assert!(
        !AiWorld::sense(&scene, assault).has_usable_weapon,
        "предусловие: годного ствола нет"
    );
    assert!(
        hands_hold_grenade(&scene, assault),
        "предусловие: бесполезная граната активна"
    );

    assert!(
        !scene.ai_arm_grenade(assault, robot),
        "граната бесполезна для робота — гейт закрыт"
    );
    assert!(
        !hands_hold_grenade(&scene, assault),
        "отказ оставил бесполезную гранату активной: её бросит следующий fire"
    );
    // Тот же вызов, что делает `walker_shot`, когда «прицелен»: бросок не должен ставиться.
    let _ = AiWorld::fire(&mut scene, assault, robot);
    assert!(
        scene.debug_active_throw().is_none(),
        "fire поставил бросок бесполезной гранаты"
    );
    // Настоящий ход стороны: тоже без броска, граната цела.
    assert_ne!(
        play_enemy_turn_at(&mut scene, assault, robot),
        AiAttack::Thrown,
        "бесполезная граната ушла броском без ствола"
    );
    assert_eq!(
        grenade_names(&scene, assault),
        vec!["police_shock_grenade".to_owned()],
        "граната не потрачена"
    );
}

/// Набить рюкзак до отказа (у порта рюкзак растёт, поэтому «отказ» — его текущая длина).
fn fill_backpack(scene: &mut GameScene, body: usize, count: usize) -> usize {
    let body_ref = scene.body_mut(body);
    let mut filled = 0;
    for _ in 0..count {
        if body_ref
            .inventory
            .insert(
                crate::logic::death::Group::Backpack,
                carried::Carried::Ammo {
                    ammo: "standart_shell".to_owned(),
                    count: Some(30),
                },
            )
            .is_ok()
        {
            filled += 1;
        }
    }
    filled
}

/// Набитый рюкзак не стоит гранаты, а `fire` не бросает бесполезную активную гранату, даже если
/// склад её не принял. У порта `Inventory::insert` для рюкзака растёт и не отказывает, поэтому
/// отказ склада моделируется возвратом гранаты в руки после отказа ветки — это ровно то состояние,
/// в котором раньше `fire_between` бросал её.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_packed_backpack_never_costs_the_grenade_and_fire_still_refuses_it() {
    install_triggerless_campaign();
    let mut scene = real_h_house();
    let (assault, robot, _human) = seat_ai_grenadier_against_a_robot(&mut scene);
    seat_grenades(&mut scene, assault, &["police_shock_grenade"]);
    strip_weapons(&mut scene, assault);
    assert_eq!(fill_backpack(&mut scene, assault, 300), 300, "рюкзак набит");
    let grenades = grenade_names(&scene, assault);
    assert_eq!(grenades, vec!["police_shock_grenade".to_owned()]);
    put_grenade_in_hands(&mut scene, assault);

    assert!(!scene.ai_arm_grenade(assault, robot), "граната бесполезна");
    assert_eq!(
        grenade_names(&scene, assault),
        grenades,
        "отказ не потерял гранату"
    );

    // Отказ склада оставил гранату активной — последний рубеж `fire` не бросает её.
    put_grenade_in_hands(&mut scene, assault);
    assert!(hands_hold_grenade(&scene, assault), "граната активна");
    assert!(
        !AiWorld::fire(&mut scene, assault, robot),
        "fire отказал бесполезной гранате"
    );
    assert!(scene.debug_active_throw().is_none(), "бросок не поставлен");
    assert_eq!(
        grenade_names(&scene, assault),
        grenades,
        "и после fire граната цела"
    );
}
