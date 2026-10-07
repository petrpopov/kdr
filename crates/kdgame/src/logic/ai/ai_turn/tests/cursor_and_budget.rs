//! Тесты стороны ИИ: курсор обхода, бюджет кадров, дробь прогресса.

use super::*;

/// Пока тело идёт, никто не действует: узел тикается, но машина не входится (`previous_action_busy`), и кадр проходит без выстрела. Busy — пер-тельный вопрос (`sub_5B8750` читает слот `+0x10` КОНКРЕТНОГО узла; у настоящего мира [`AiWorld::activity_owner`] `== Some(body)`), а не свойство мира. Здесь заняты оба ребёнка, поэтому кадр пуст.
#[test]
fn a_busy_body_blocks_the_frame_without_acting() {
    let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
    for body in [1, 2] {
        world
            .sensed
            .entry(body)
            .and_modify(|s| s.previous_action_busy = true);
    }
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, None);
    assert!(!tick.done);
    assert!(world.fired.is_empty());
    assert!(world.approached.is_empty());
}

/// Ходьба ОДНОГО тела не замораживает решения другого. Тело 1 сыграло, его ходьба ещё играет (`activity_owner == Some(1)`); курсор на теле 2, чей слот пуст: машина тела 2 вводится, и тело действует. Прежний глобальный ответ (`activity_in_flight()`) морозил узел тела 2 из-за ходьбы тела 1;
/// сценическая половина шва закреплена тестом `GameScene` на `activity_owner`.
#[test]
fn a_walking_body_does_not_freeze_other_nodes() {
    let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
    world.sensed.entry(1).and_modify(|s| s.can_act = false);
    let mut side = AiSide::new(2);
    // Тело 1 доигрывает; его активность (дописанная нога) ещё играет.
    side.tick(&mut world);
    world.activity_owner = Some(1);
    world
        .sensed
        .entry(2)
        .and_modify(|s| s.previous_action_busy = false);
    let tick = side.tick(&mut world);
    assert_eq!(
        tick.acted,
        Some(Act::Fire { body: 2, target: 9 }),
        "чужая ходьба не держит кадр курсорного ребёнка"
    );
    assert_eq!(world.fired, vec![(2, 9)]);
}

/// Курсор не откатывается за сыгравших детей. Тело 1 сыграло; кадр курсорного тела 2 держит ЕГО собственная активность, тело 1 при этом не спрашивается вовсе (sense не зовётся: оно позади курсора), и решение остаётся за курсорным ребёнком, сколько бы кадров ни прошло.
#[test]
fn the_cursor_does_not_fall_back_behind_done_children() {
    let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
    world.sensed.entry(1).and_modify(|s| s.can_act = false);
    world
        .sensed
        .entry(2)
        .and_modify(|s| s.previous_action_busy = true);
    let mut side = AiSide::new(2);
    side.tick(&mut world); // тело 1 доиграло, курсор -> тело 2
    assert_eq!(side.cursor(), 1);
    let asked_after_first = world.sense_asked.borrow().len();

    // Кадры ожидания тела 2: никто не действует, тело 1 не спрашивается.
    for _ in 0..3 {
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, None);
        assert!(!tick.done);
        assert_eq!(side.cursor(), 1, "курсор стоит на несыгравшем ребёнке");
    }
    assert_eq!(
        world.fired,
        vec![],
        "тело 1 не переигрывает: оно позади курсора"
    );
    assert_eq!(
        world.sense_asked.borrow().len() - asked_after_first,
        3,
        "спрашивается только курсорное тело, один раз за кадр"
    );
    assert!(
        world.sense_asked.borrow()[asked_after_first..]
            .iter()
            .all(|&b| b == 2),
        "и это тело 2, не сыгравшее тело 1"
    );
}

/// Порядок детей — порядок ВСТАВКИ (первое появление в `side_bodies`, ≙ спавн), не порядок номеров. У движка список строит конструктор; переиспользованный номер встаёт как новый ребёнок, и «сортировка по номерам» дала бы другой порядок решений. Красная проба: тела приходят `[5, 2]`, и первым играет 5.
#[test]
fn the_child_list_order_is_insertion_order_not_body_number() {
    let mut world = FakeWorld::armed_and_aimed(&[5, 2], 9);
    world.sensed.entry(5).and_modify(|s| s.can_act = false);
    let mut side = AiSide::new(2);

    assert_eq!(
        side.child_order(),
        &[] as &[usize],
        "до первого кадра список пуст"
    );
    let first = side.tick(&mut world);
    assert_eq!(
        side.child_order(),
        &[5, 2],
        "порядок вставки, не сортировка номеров"
    );
    assert_eq!(
        first.acted, None,
        "тело 5 кадром своего «отходил»; тело 2 — следующий ребёнок"
    );
    let second = side.tick(&mut world);
    assert_eq!(
        second.acted,
        Some(Act::Fire { body: 2, target: 9 }),
        "первое действие стороны принадлежит телу 2, вставшему вторым"
    );
}

/// Нога, поставившая ходьбу, держит курсор на ребёнке, ПОКА играет его активность, как у движка, где ходящий ребёнок и остаётся курсорным (пре-гейт `sub_5B8750` видит его занятый слот `+0x10`). Когда активность доиграла, тот же ребёнок завершается БЕЗ нового решения, и курсор уходит дальше.
#[test]
fn a_queued_walk_holds_the_cursor_until_the_activity_ends() {
    let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.patrols = true;
    });
    world.next_draw = 42;
    // Активность тела 1 начинает играть в момент, когда нога поставила ходьбу: завершение ребёнка держится, пока она играет.
    world.activity_owner = Some(1);
    let mut side = AiSide::new(2);

    // Кадр ноги: ходьба поставлена, но курсор ребёнка не отпущен.
    let leg = side.tick(&mut world);
    assert_eq!(leg.acted, Some(Act::Patrol { body: 1 }));
    assert!(!leg.done, "ходьба тела 1 держит ход");
    assert_eq!(side.cursor(), 0, "курсор стоит на ходящем ребёнке");

    // Кадры ожидания: ребёнок сыграл, но его активность играет: решение не повторяется.
    for _ in 0..2 {
        let waiting = side.tick(&mut world);
        assert!(!waiting.done);
        assert_eq!(side.cursor(), 0);
        assert_eq!(waiting.acted, None, "ходьба не переигрывается");
    }
    assert_eq!(world.draws.len(), 1);

    // Ходьба доиграла: тот же кадр завершает ребёнка и отдаёт следующий, телу 2.
    world.activity_owner = None;
    let resumed = side.tick(&mut world);
    assert_eq!(side.cursor(), 1, "тело 1 завершено тем же кадром");
    assert_eq!(side.completed_weight(), 1.0);
    assert_eq!(world.draws.len(), 1, "завершение без нового решения тела 1");
    assert_eq!(
        resumed.acted,
        Some(Act::Fire { body: 2, target: 9 }),
        "тело 2 получило свой кадр"
    );
    assert_eq!(world.walked_to, vec![(1, 42)]);
}

/// Reep с фиксапом курсора. Индекс снимаемого ребёнка МЕНЬШЕ курсора: курсор сдвигается влево, и следующий кадр достаётся следующему живому ребёнку, а не перескакивает через него.
#[test]
fn a_stopped_node_is_reaped_with_cursor_fixup() {
    let mut world = FakeWorld::armed_and_aimed(&[1, 2, 3], 9);
    world.sensed.entry(1).and_modify(|s| s.can_act = false);
    let mut side = AiSide::new(2);
    side.tick(&mut world); // тело 1 доиграло, курсор = 1 (тело 2)
    assert_eq!(side.cursor(), 1);

    // Тело 1 (ПОЗАДИ курсора) умирает: reep вычёркивает его, курсор 1 -> 0.
    world.bodies = vec![2, 3];
    let tick = side.tick(&mut world);
    assert_eq!(side.child_order(), &[2, 3], "ребёнок снят и со списка");
    assert_eq!(side.cursor(), 0, "фиксап: индекс был меньше курсора");
    assert_eq!(
        tick.acted,
        Some(Act::Fire { body: 2, target: 9 }),
        "кадр достался телу 2, а не пропущен"
    );

    // Тело 2 доигрывает; курсор встаёт на тело 3 (индекс 1).
    world.sensed.entry(2).and_modify(|s| s.can_act = false);
    let middle = side.tick(&mut world);
    assert_eq!(middle.acted, None);
    assert_eq!(side.cursor(), 1);

    // Тело 3 (индекс == курсора) умирает: курсор ОСТАЁТСЯ на индексе: теперь это хвост списка, ход доигран.
    world.bodies = vec![2];
    let last = side.tick(&mut world);
    assert_eq!(side.child_order(), &[2], "тело 3 снято");
    assert!(
        last.done,
        "== курсора: курсор указывает на следующего, то есть на хвост"
    );
    // Знаменатель сжался (1 ребёнок); числитель — накопитель, который уже собрал вес ДОИГРАВШИХ детей и не уменьшается при reep, как `this+12` у движка (`sub_5969D0` ничего из него не вычитает). 2.0 == вес обоих доигравших.
    assert_eq!(last.fraction, 2.0);
}

/// Тело вовсе без цели видит, что его лист просит повтор, и это сообщает ход доигранным в том же кадре: собственная ветка повтора `tick_base`.
#[test]
fn a_body_with_no_target_plays_out_without_acting() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| s.target = None);
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert!(tick.done);
    assert_eq!(tick.acted, None);
    assert_eq!(side.state_of(1), Some(State::Base));
}

/// Бюджет кадров кончает ход, который иначе не кончился бы, и ГОВОРИТ об этом: молчаливый конец читался бы как обычный.
#[test]
fn the_frame_budget_ends_a_turn_that_never_plays_out() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    // Постоянно занят: машина не входится, так что ничего не тратится.
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.previous_action_busy = true);
    let mut side = AiSide::new(2);
    // Сторона, удерживаемая активностью, КОТОРАЯ играет, получает больший потолок, так что пятнадцатисекундный НЕ должен срабатывать нигде по пути.
    for frame in 1..MAX_FRAMES_WHILE_ACTION_PLAYS {
        let tick = side.tick(&mut world);
        assert!(!tick.done, "frame {frame} must not end the turn");
        assert!(!tick.exhausted);
    }
    let last = side.tick(&mut world);
    assert!(last.done);
    assert!(last.exhausted, "the budget must announce itself");
    // Снимок страховки называет, кто держит ход, и счётчики, которые её сработали.
    let report = side.stall_report();
    assert!(
        report.contains("holding [\"#1:"),
        "names the holder: {report}"
    );
    assert!(
        report.contains(&format!(
            "{MAX_FRAMES_WHILE_ACTION_PLAYS}/{MAX_FRAMES_WHILE_ACTION_PLAYS} (action playing)"
        )),
        "shows the counter that tripped: {report}"
    );
}

/// Страховка считает ЗАСТОЙ, а не возраст хода: ходьба, игравшая дольше `MAX_FRAMES_PER_TURN` кадров (длинный маршрут на живой скорости), не должна оставлять сторону на краю малого потолка. Живой прогон (бот на 29 гексах, 902 кадра): в кадр, когда ходьба кончилась, накопленные «кадры ожидания» уже были выше 900, первый же кадр без прогресса резал ход как «баг», и остальные тела стороны не ходили вовсе.
#[test]
fn a_long_walk_does_not_eat_the_stall_budget() {
    let mut world = civilian_world(
        &[1],
        CivilianBehaviour::Bot {
            kind: BotKind::Advertising,
        },
    );
    // Бот видит прохожего: первый кадр после ходьбы переводит его в атаку, а действия и завершения в этом кадре нет (чистый кадр без прогресса).
    world.bot_visible = vec![9];
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.previous_action_busy = true);
    let mut side = AiSide::new(8);
    side.begin_turn();
    for frame in 0..=MAX_FRAMES_PER_TURN + 100 {
        let tick = side.tick(&mut world);
        assert!(!tick.done, "walk frame {frame} must not end the turn");
    }
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.previous_action_busy = false);
    let after = side.tick(&mut world);
    assert!(
        !after.exhausted,
        "the first idle frame after a long walk was cut by the stall budget"
    );
    assert!(!after.done);
}

/// Разделение потолков как самостоятельный факт: потолки — разные числа, и больший получает ожидающая сторона. Обратный случай (застой, когда НИЧЕГО не играет, режется на [`MAX_FRAMES_PER_TURN`]) теста не имеет, потому что недостижим: каждое состояние, чей обработчик отказывается действовать,
/// либо сразу сообщает ход доигранным (ветка повтора `Base`, счётчик шага `LookRound`), либо объявляется доигравшим [`AiSide::act`]. Малый потолок — страховка от будущего состояния, не делающего ни того ни другого; сказать это честнее, чем тест, строящий невозможный мир.
#[test]
fn a_waiting_side_gets_the_larger_of_two_distinct_ceilings() {
    assert_eq!(MAX_FRAMES_PER_TURN, 900);
    assert_eq!(MAX_FRAMES_WHILE_ACTION_PLAYS, 5400);
}

/// `begin_turn` отдаёт ход тем, кто доиграл, и СОХРАНЯЕТ то, что помнят их узлы: состояние листа переживает ход, как в оригинале.
#[test]
fn begin_turn_clears_who_played_out_but_keeps_the_nodes() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| s.can_act = false);
    let mut side = AiSide::new(2);
    let first = side.tick(&mut world);
    assert!(first.done);
    assert_eq!(side.spent_count(), 1);
    let remembered = side.state_of(1);
    assert!(remembered.is_some());

    side.begin_turn();
    assert_eq!(side.spent_count(), 0);
    assert_eq!(
        side.state_of(1),
        remembered,
        "the node's own state must survive the turn boundary"
    );
}

/// Доля — СРЕДНЕЕ по телам стороны, а не сумма: сторона из двух тел с одним доигравшим сообщает ровно половину. Формула — частное `sub_557040`: числитель = накопитель веса `this+12` (завершённый ребёнок принёс slot4 = 1.0, `sub_59AE10`) плюс доля курсорного ребёнка, знаменатель = число детей [`AiSide::order`].
#[test]
fn the_fraction_is_the_mean_over_the_sides_bodies() {
    let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
    // Тело 1 доигрывает в первом кадре, тело 2 продолжает.
    world.sensed.entry(1).and_modify(|s| s.can_act = false);
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.fraction, 0.5);
    assert_eq!(
        side.completed_weight(),
        1.0,
        "slot4 доигравшего в накопителе"
    );
    assert!(!tick.done);
    assert_ne!(
        tick.fraction, 1.0,
        "one finished body is not a finished side"
    );

    // Ходьба курсорного ребёнка числитель не двигает: доля листа бинарная, играет: 0.0.
    world.activity_owner = Some(2);
    let walking = side.tick(&mut world);
    assert_eq!(
        walking.fraction, 0.5,
        "накопитель стоит, пока ребёнок играет"
    );
}

/// Красная проба: reep уменьшает ЗНАМЕНАТЕЛЬ: «остановленный ребёнок исчезает из slot4» (`sub_5969D0` вычёркивает его из списка детей, а `sub_557040` делит на вес корня). Накопитель `this+12` при этом не уменьшается: у движка из него никто не вычитает. Три ребёнка, один доиграл (1/3), один умер: та же степень готовности читается как 1/2.
#[test]
fn reaping_a_child_shrinks_the_progress_denominator() {
    let mut world = FakeWorld::armed_and_aimed(&[1, 2, 3], 9);
    world.sensed.entry(1).and_modify(|s| s.can_act = false);
    let mut side = AiSide::new(2);
    let first = side.tick(&mut world);
    assert_eq!(first.fraction, 1.0 / 3.0, "один из трёх доиграл");

    // Тело 2 (ещё не игравшее) умирает: из списка детей вычеркнуто, знаменатель 3 -> 2.
    world.bodies = vec![1, 3];
    let second = side.tick(&mut world);
    assert_eq!(side.child_order(), &[1, 3], "тело 2 вычеркнуто reep'ом");
    assert_eq!(
        second.fraction, 0.5,
        "1.0 накопителя на двоих — та же готовность, другой знаменатель"
    );
    assert!(!second.done);
}

/// Тело, покинувшее сторону посреди хода (убитое), не должно мешать концу хода и не должно в нём считаться.
#[test]
fn a_body_that_leaves_the_side_stops_holding_the_turn() {
    let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
    world.sensed.entry(1).and_modify(|s| s.can_act = false);
    let mut side = AiSide::new(2);
    let first = side.tick(&mut world);
    assert!(!first.done);

    // Тело 2 умирает: сторона теперь лишь доигравшее тело 1.
    world.bodies = vec![1];
    let second = side.tick(&mut world);
    assert!(second.done);
    assert_eq!(second.fraction, 1.0);
}
