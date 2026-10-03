//! Тесты стороны ИИ: боты, шина, паникёр и смешанные мирные стороны.

use super::*;

/// Расстановка со строкой `ai.txt` `a_bot` НЕ должна выходить стоящим телом: раньше выходила через `CivilianBehaviour::Still`.
#[test]
fn an_advertising_bot_gets_a_bot_node_and_walks() {
    let mut world = civilian_world(
        &[1],
        CivilianBehaviour::Bot {
            kind: BotKind::Advertising,
        },
    );
    world.bot_reachable = vec![55];
    let mut side = AiSide::new(8);
    let tick = side.tick(&mut world);
    assert!(
        matches!(side.node_of(1), Some(Node::Bot(_))),
        "the class, not a stand-in"
    );
    assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(world.walked_to, vec![(1, 55)]);
}

/// `t_bot` обязан задавать вопросы с зоной, а `a_bot` без: единственная разница классов, которую формульный тест не увидит, потому что обе в одной машине.
#[test]
fn only_a_trading_bot_carries_a_zone_into_the_world() {
    for (kind, zoned) in [
        (BotKind::Advertising, false),
        (BotKind::Trading, true),
        (BotKind::Repair, false),
    ] {
        let mut world = civilian_world(&[1], CivilianBehaviour::Bot { kind });
        world.bot_reachable = vec![55];
        let mut side = AiSide::new(8);
        side.tick(&mut world);
        assert!(!world.bot_zones_asked.is_empty(), "{kind:?} asked nothing");
        assert!(
            world.bot_zones_asked.iter().all(|z| z.is_some() == zoned),
            "{kind:?}: {:?}",
            world.bot_zones_asked
        );
    }
}

/// Ремонтный бот достаёт выстрел через шов, и отказ шва (что отвечает `GameScene`) не должен его обездвижить.
#[test]
fn a_repair_bot_reaches_the_shot_seam_and_survives_its_refusal() {
    let mut world = civilian_world(
        &[1],
        CivilianBehaviour::Bot {
            kind: BotKind::Repair,
        },
    );
    world.bot_reachable = vec![55];
    let mut side = AiSide::new(8);
    // Ход один: выбирает клетку и сразу идёт в свои ремонтные ходы.
    assert!(side.tick(&mut world).done);
    assert!(world.repair_shots.is_empty(), "no shot on the drawing turn");
    for turn in 0..3 {
        side.begin_turn();
        assert!(side.tick(&mut world).done, "turn {turn} must end");
    }
    assert_eq!(world.repair_shots, vec![1, 1, 1], "three refused shots");
    assert!(!world.repair_shot_ok, "and `GameScene` refuses them too");
}

/// Автобус без маршрута (а таков каждый автобус, которого порт может построить) всё равно обязан кончить ход; иначе гражданская сторона не доигрывалась бы никогда, как это сделала ловушка безоружного тела на живом прогоне.
#[test]
fn a_bus_with_no_route_still_ends_the_side_turn() {
    let mut world = civilian_world(&[1], CivilianBehaviour::Bus);
    let mut side = AiSide::new(8);
    for turn in 0..5 {
        side.begin_turn();
        let tick = side.tick(&mut world);
        assert!(tick.done, "turn {turn}");
        assert!(!tick.exhausted, "and not by the frame budget");
    }
    assert!(matches!(side.node_of(1), Some(Node::Bus(_))));
    assert!(world.walked_to.is_empty(), "it has nowhere to drive");
}

/// Паникёр загоняет в `shock` САМ СЕБЯ каждый ход и продолжает после шока. Вторая половина — ловушка: шокированное тело обычно выводится из машины до узла, и паникёр, обработанный так, запаниковал бы ровно раз.
#[test]
fn an_alarmist_forces_shock_on_itself_every_turn_including_while_shocked() {
    let mut world = civilian_world(&[1], CivilianBehaviour::Alarmist);
    let mut side = AiSide::new(8);
    let tick = side.tick(&mut world);
    assert_eq!(world.forced_shocks, vec![1]);
    assert_eq!(tick.acted, Some(Act::Frozen { body: 1 }));
    assert!(tick.done);

    // Мир теперь сообщает то, что произвела эта запись.
    world.sensed.entry(1).and_modify(|s| s.mood = Mood::Frozen);
    for turn in 1..4 {
        side.begin_turn();
        let tick = side.tick(&mut world);
        assert!(tick.done, "turn {turn}");
        assert_eq!(
            world.forced_shocks.len(),
            turn + 1,
            "turn {turn}: the write must keep happening"
        );
    }
}

/// ...и ни один ДРУГОЙ гражданский класс не тикает, будучи в шоке: исключение принадлежит одному паникёру, чтобы не стать правилом.
#[test]
fn a_shocked_wanderer_is_still_taken_out_of_its_machine() {
    let mut world = civilian_world(&[1], CivilianBehaviour::Wanders { spread: 4 });
    world.sensed.entry(1).and_modify(|s| s.mood = Mood::Frozen);
    let mut side = AiSide::new(8);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Frozen { body: 1 }));
    assert!(world.civilian_draws.is_empty(), "the node never thought");
}

/// `IndifferentNode` (`sub_59AA50`): раз в ход тело отдаётся panic-player и кадр держится, ПОКА реакция играет; затем ход сдаётся. Поиска оружия нет: acted пуст.
#[test]
fn an_indifferent_holds_its_turn_only_while_the_panic_reaction_plays() {
    let mut world = civilian_world(&[1], CivilianBehaviour::Indifferent);
    // Реакция играет: выдача (`sub_5AD060`) прозвучала в первом кадре, ход держится. У выданного состояния (шок) есть объект поведения: иначе синглтон тут же чистится.
    world.panic_state = Some(crate::logic::panic::PanicState::Shock);
    let mut side = AiSide::new(8);
    world.panic_playing = true;
    let tick = side.tick(&mut world);
    assert!(!tick.done, "реакция играет -- кадр держится");
    assert_eq!(tick.acted, None, "никакого поиска оружия");
    // Реакция доиграла: тот же ход сдаётся, узел НИЧЕГО не сделал.
    world.panic_playing = false;
    let tick = side.tick(&mut world);
    assert!(tick.done);
    // Новый ход: выдача ПОВТОРЯЕТСЯ (вызов `a2 == nullptr` сбрасывает фазу)...
    world.panic_playing = true;
    side.begin_turn();
    let tick = side.tick(&mut world);
    assert!(!tick.done, "следующий ход снова ждёт свою реакцию");
}

/// Интеграционная: МИРНАЯ СТОРОНА целиком (семь классов фабрики: `randomNPC`, `a_bot`, `r_bot`, `bus`, `alarmist`, `indifferent`, `fixednpc`): три полных хода, каждый доигрывается БЕЗ ПРЕДОХРАНИТЕЛЯ (`exhausted == false`), все тела spent. Indifferent сдаёт ход через СВОЙ panic-гейт (`sub_59AA50`),
/// FixedNPC немедленно (без гейта), так что в мирную сторону не просачивается ни один поиск оружия боевых классов.
#[test]
fn a_mixed_peaceful_side_plays_out_whole_turns_without_the_fuse() {
    let behaviours: [(usize, CivilianBehaviour); 7] = [
        (1, CivilianBehaviour::Wanders { spread: 4 }),
        (
            2,
            CivilianBehaviour::Bot {
                kind: BotKind::Advertising,
            },
        ),
        (
            3,
            CivilianBehaviour::Bot {
                kind: BotKind::Repair,
            },
        ),
        (4, CivilianBehaviour::Bus),
        (5, CivilianBehaviour::Alarmist),
        (6, CivilianBehaviour::Indifferent),
        (7, CivilianBehaviour::Still),
    ];
    let bodies: Vec<usize> = behaviours.iter().map(|(b, _)| *b).collect();
    let mut world = FakeWorld::armed_and_aimed(&bodies, 9);
    for &(body, behaviour) in &behaviours {
        world.sensed.entry(body).and_modify(|s| {
            s.civilian = Some(behaviour);
            s.target = None;
            s.aimed_at_target = false;
            s.route_to_target = false;
        });
        world.stands_on.insert(body, HOME_HEX);
    }
    world.bot_reachable = vec![55];
    // Мгновенные маршруты фейка списывают ход, как `sub_5AD6D0(.., 7)` в живой сцене.
    world.walk_ends_turn = true;

    let mut side = AiSide::new(8);
    for turn in 1..=3 {
        side.begin_turn();
        // Начало хода: бюджет восстановлен (в живой сцене refill стороны).
        for &(body, _) in &behaviours {
            world.sensed.entry(body).and_modify(|s| s.can_act = true);
        }
        let mut frames = 0;
        let tick = loop {
            let ticked = side.tick(&mut world);
            if ticked.done {
                break ticked;
            }
            frames += 1;
            assert!(
                frames < 500,
                "turn {turn} never played out; holding={:?}",
                side.still_holding()
            );
        };
        assert!(!tick.exhausted, "turn {turn}: сработал предохранитель");
        assert_eq!(
            side.spent_count(),
            bodies.len(),
            "turn {turn}: не все тела сыграли"
        );
    }
    // Пройденные кадры: у мирных ходят randomNPC/a_bot, у остальных ход — сам факт тика.
    assert!(
        !world.walked_to.is_empty(),
        "мирная сторона живёт: кто-то ходил"
    );
}

/// Гейт паники открывается для каждого мирного тела, и для `normal` он ничего не стоит: это случай, идущий у порта; бот, чей гейт держал бы, не ходил бы никогда.
#[test]
fn the_panic_gate_is_free_for_a_calm_bot() {
    let mut world = civilian_world(
        &[1],
        CivilianBehaviour::Bot {
            kind: BotKind::Advertising,
        },
    );
    world.bot_reachable = vec![55];
    let mut side = AiSide::new(8);
    let tick = side.tick(&mut world);
    assert_eq!(
        tick.acted,
        Some(Act::Patrol { body: 1 }),
        "a calm body's gate must not hold it"
    );
    assert!(
        !tick.done,
        "...and a queued walk holds the turn, as it should"
    );
}

/// «кончились мувпоинты» (событие `7`) кончает ход бота, и оно должно дойти до УЗЛА, а не вызывающий кончает ход поверх узла: без этого бот ставит ходьбу каждый кадр вечно, и бюджет кадров отрезает сторону. Событие приходит КАНАЛОМ мира, как у движка, где узел подписан через `sub_5AD6D0(this+8, 7)`,
/// а пишет его завершившееся движение; вывод «can_act == false ⇒ код 7» снят.
#[test]
fn a_bot_out_of_move_points_ends_its_own_turn_through_event_seven() {
    let mut world = civilian_world(
        &[1],
        CivilianBehaviour::Bot {
            kind: BotKind::Advertising,
        },
    );
    world.bot_reachable = vec![55];
    let mut side = AiSide::new(8);
    assert!(!side.tick(&mut world).done, "it walked");
    // Ходьба доиграла на пустом бюджете: мир пишет событие 7.
    world.sensed.entry(1).and_modify(|s| s.can_act = false);
    world.move_points_spent.insert(1);
    let tick = side.tick(&mut world);
    assert!(tick.done);
    assert!(!tick.exhausted, "and not by the frame budget");
    assert_eq!(world.walked_to.len(), 1, "one walk, not one a frame");
    assert!(
        !world.move_points_spent.contains(&1),
        "событие погашено доставкой, не осталось висеть"
    );
}

/// Красная проба «хвост против кода 7»: у тела с ПУСТЫМ бюджетом и НЕ НАЧАТЫМ движением кода 7 нет: ход сдаёт ХВОСТ диспетчера (`sub_5B8160`, mp == 0), и свитч `thinkAttack` отрабатывает свой настоящий код. Здесь код `1` («нет линии огня»; у fixedtech подавление не гасит: компаратора у техники нет):
/// next_target'а нет, тело не сидит → ветка завершения `sub_5B6D30`: сесть и сдать ход. Прежний синтез «can_act == false ⇒ код 7» эту ветку глушил.
#[test]
fn zero_move_points_without_a_started_move_deliver_no_code_seven() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.tech = true; // fixedtech: comparator_for -> None, подавление кода 1 не срабатывает
        s.aimed_at_target = false;
        // Тело смотрит мимо цели: кадр 1 уходит на доворот (не GaveUp); свитч thinkAttack получит свой кадр следующим проходом.
        s.turned_onto_target = false;
    });
    assert!(world.move_points_spent.is_empty(), "движение не начиналось");
    let mut side = AiSide::new(2);
    // Кадр 1: thinkBase заводит узел в Attack, мир доворачивает; свитч thinkAttack на следующем проходе, как у движка (ненулевой ответ крутит автомат в том же кадре только у thinkAttack).
    let first = side.tick(&mut world);
    assert_eq!(first.acted, Some(Act::Turn { body: 1, target: 9 }));
    assert!(!first.done);
    // Кадр 2: доворот доиграл, очки кончились БЕЗ движения: события 7 нет, свитч берёт свой настоящий код 1.
    world.sensed.entry(1).and_modify(|s| {
        s.turned_onto_target = true;
        s.can_act = false;
    });
    let tick = side.tick(&mut world);
    assert!(tick.done, "MP == 0: хвост сдал ход");
    assert_eq!(
        tick.acted,
        Some(Act::SitDown { body: 1 }),
        "код 7 не приходил: thinkAttack отработал свой код 1 — присед `sub_5B6D30`"
    );
    assert_eq!(world.sat_down, vec![1]);
}

/// ...а завершение движения НА ПОСЛЕДНЕМ очке доставляет код 7 (`5AD6D0(this+8, 7)`): свежее событие поля `+0x24` сильнее кода 1: `thinkAttack` берёт ветку `7` (`phase = 3`, ход сдан на месте), и ветка приседа не запускается.
#[test]
fn finishing_a_move_on_the_last_mp_delivers_code_seven() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.tech = true;
        s.aimed_at_target = false;
        s.turned_onto_target = false; // кадр 1 — доворот, как в парном тесте выше
    });
    let mut side = AiSide::new(2);
    side.tick(&mut world); // thinkBase -> Attack, мир доворачивает
                           // Движение только что доиграло на последнем очке: сцена сообщила каналом.
    world.sensed.entry(1).and_modify(|s| {
        s.turned_onto_target = true;
        s.can_act = false;
    });
    world.move_points_spent.insert(1);
    let tick = side.tick(&mut world);
    assert!(tick.done, "код 7: ход сдан на месте");
    assert_eq!(
        tick.acted, None,
        "ветка 7 без приседа — движение, а не игнор-набор, кончило ход"
    );
    assert!(world.sat_down.is_empty());
    assert!(
        !world.move_points_spent.contains(&1),
        "событие погашено доставкой"
    );
}

/// `begin_turn` обязан сбрасывать фазу бота, иначе `sub_5AD060` идёт раз за жизнь узла, и счётчики бота не уходят дальше первого хода.
#[test]
fn begin_turn_reopens_a_bot_phase() {
    let mut world = civilian_world(
        &[1],
        CivilianBehaviour::Bot {
            kind: BotKind::Advertising,
        },
    );
    world.bot_visible = vec![9];
    let mut side = AiSide::new(8);
    side.tick(&mut world);
    let Some(Node::Bot(node)) = side.node_of(1) else {
        panic!("no bot node");
    };
    assert_ne!(node.phase(), super::super::super::ai_bot::BotPhase::Fresh);
    side.begin_turn();
    let Some(Node::Bot(node)) = side.node_of(1) else {
        panic!("no bot node");
    };
    assert_eq!(node.phase(), super::super::super::ai_bot::BotPhase::Fresh);
}
