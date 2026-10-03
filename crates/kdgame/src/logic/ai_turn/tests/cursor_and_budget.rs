//! Тесты стороны ИИ: курсор обхода, бюджет кадров, дробь прогресса.

use super::*;

/// While a body is walking, nothing acts: the node is still ticked but the machine is not
/// entered (`previous_action_busy`), so the frame passes without a shot.
///
/// (G3): busy — пер-тельный вопрос (`sub_5B8750` читает слот `+0x10`
/// КОНКРЕТНОГО узла; у настоящего мира — [`AiWorld::activity_owner`] `== Some(body)`),
/// не свойство мира. Здесь заняты оба ребёнка, поэтому кадр пуст.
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

/// (G3): ходьба ОДНОГО тела не замораживает решения другого.
/// Тело 1 сыграло, его ходьба ещё играет (`activity_owner == Some(1)`); курсор стоит
/// на теле 2, чей собственный слот пуст, — машина тела 2 вводится и тело действует.
/// Прежний глобальный ответ (`activity_in_flight()`) морозил узел тела 2 из-за ходьбы
/// тела 1; сценическая половина шва закреплена тестом `GameScene`'а на `activity_owner`.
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

/// (G2): курсор не откатывается за сыгравших детей. Тело 1 сыграло;
/// кадр курсорного тела 2 держит ЕГО собственная активность — тело 1 при этом не
/// спрашивается вовсе (sense не зовётся: оно позади курсора), и решение остаётся за
/// курсорным ребёнком, сколько бы кадров ни прошло.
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

/// (G2): порядок детей — порядок ВСТАВКИ (первое появление в
/// `side_bodies`, ≙ спавн), не порядок номеров. У движка список строит конструктор;
/// переиспользованный номер встаёт как новый ребёнок, и «сортировка по номерам» дала бы
/// другой порядок решений. Красная проба: тела приходят `[5, 2]`, и первым играет 5.
#[test]
fn the_child_list_order_is_insertion_order_not_body_number() {
    let mut world = FakeWorld::armed_and_aimed(&[5, 2], 9);
    world.sensed.entry(5).and_modify(|s| s.can_act = false);
    let mut side = AiSide::new(2);

    assert_eq!(side.child_order(), &[], "до первого кадра список пуст");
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

/// Нога, закортавшая ходьбу, держит курсор на ребёнке, ПОКА
/// играет его активность, — как у движка, где ходящий ребёнок и остаётся курсорным
/// (пре-гейт `sub_5B8750` видит его занятый слот `+0x10`). Когда активность доиграла,
/// тот же ребёнок завершается БЕЗ нового решения, и курсор уходит дальше.
#[test]
fn a_queued_walk_holds_the_cursor_until_the_activity_ends() {
    let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.patrols = true;
    });
    world.next_draw = 42;
    // Активность тела 1 начинает играть в момент, когда нога закортавана ходьбу, —
    // завершение ребёнка держится, пока она играет.
    world.activity_owner = Some(1);
    let mut side = AiSide::new(2);

    // Кадр ноги: ходьба закортавана, но курсор ребёнка не отпустил.
    let leg = side.tick(&mut world);
    assert_eq!(leg.acted, Some(Act::Patrol { body: 1 }));
    assert!(!leg.done, "ходьба тела 1 держит ход");
    assert_eq!(side.cursor(), 0, "курсор стоит на ходящем ребёнке");

    // Кадры ожидания: ребёнок сыграл, но его активность играет — решение не повторяется.
    for _ in 0..2 {
        let waiting = side.tick(&mut world);
        assert!(!waiting.done);
        assert_eq!(side.cursor(), 0);
        assert_eq!(waiting.acted, None, "ходьба не переигрывается");
    }
    assert_eq!(world.draws.len(), 1);

    // Ходьба доиграла: тот же кадр завершает ребёнка и отдаёт следующий — телу 2.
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

/// (G1): reep с фиксапом курсора. Индекс снимаемого ребёнка МЕНЬШЕ
/// курсора — курсор сдвигается влево, и следующий кадр достаётся следующему живому
/// ребёнку, а не перескакивает через него.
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

    // Тело 3 (индекс == курсора) умирает: курсор ОСТАЁТСЯ на индексе — теперь это
    // хвост списка, ход доигран.
    world.bodies = vec![2];
    let last = side.tick(&mut world);
    assert_eq!(side.child_order(), &[2], "тело 3 снято");
    assert!(
        last.done,
        "== курсора: курсор указывает на следующего, то есть на хвост"
    );
    // F2.2: знаменатель сжался (1 ребёнок); числитель — накопитель, который уже
    // собрал вес ДОИГРАВШИХ детей и не уменьшается при reep'е — как `this+12`
    // у движка (sub_5969D0 ничего из него не вычитает). 2.0 == вес обоих доигравших.
    assert_eq!(last.fraction, 2.0);
}

/// A body with no target at all sees its leaf ask for a retry, which reports the turn played
/// out on the very same frame -- `tick_base`'s own retry branch.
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

/// The frame budget ends a turn that would otherwise never end, and SAYS it did -- a silent
/// end would read exactly like a normal one.
#[test]
fn the_frame_budget_ends_a_turn_that_never_plays_out() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    // Permanently busy: the machine is never entered, so nothing is ever spent.
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.previous_action_busy = true);
    let mut side = AiSide::new(2);
    // A side held off by an activity that IS playing gets the larger ceiling, so the
    // fifteen-second one must NOT fire anywhere along the way.
    for frame in 1..MAX_FRAMES_WHILE_ACTION_PLAYS {
        let tick = side.tick(&mut world);
        assert!(!tick.done, "frame {frame} must not end the turn");
        assert!(!tick.exhausted);
    }
    let last = side.tick(&mut world);
    assert!(last.done);
    assert!(last.exhausted, "the budget must announce itself");
}

/// 's split, stated as its own fact: the two ceilings are different numbers, and the larger
/// one is the one a waiting side gets.
///
/// The opposite case -- a stall with NOTHING playing, cut at [`MAX_FRAMES_PER_TURN`] -- has no
/// test because it is not reachable: every state whose handler declines to act either reports
/// the turn played out on the spot (`Base`'s retry branch, `LookRound`'s step counter) or is
/// declared played out by [`AiSide::act`]. The small ceiling is a backstop against a future
/// state that does neither, and saying so is more honest than a test that arranges an
/// impossible world to reach it.
#[test]
fn a_waiting_side_gets_the_larger_of_two_distinct_ceilings() {
    assert_eq!(MAX_FRAMES_PER_TURN, 900);
    assert_eq!(MAX_FRAMES_WHILE_ACTION_PLAYS, 5400);
}

/// `begin_turn` hands the turn back to bodies that played out, and KEEPS what their nodes
/// remember -- a leaf's state outlives the turn in the original.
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

/// The fraction is the MEAN over the side's bodies, not a sum -- a two-body side with one body
/// finished reports exactly one half.
///
/// F2.2 (G4): формула — `sub_557040`'s quotient: числитель = накопитель веса `this+12`
/// (завершённый ребёнок принёс slot4 = 1.0, `sub_59AE10`) плюс доля курсорного ребёнка,
/// знаменатель = число детей [`AiSide::order`].
#[test]
fn the_fraction_is_the_mean_over_the_sides_bodies() {
    let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
    // Body 1 plays out on the first frame, body 2 keeps going.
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

    // Ходьба курсорного ребёнка числитель не двигает: доля листа бинарная, играет — 0.0.
    world.activity_owner = Some(2);
    let walking = side.tick(&mut world);
    assert_eq!(
        walking.fraction, 0.5,
        "накопитель стоит, пока ребёнок играет"
    );
}

/// (G4), красная проба: reep уменьшает ЗНАМЕНАТЕЛЬ — «остановленный
/// ребёнок исчезает из slot4» (`sub_5969D0` вычёркивает его из списка детей, а
/// `sub_557040` делит на вес корня). Накопитель `this+12` при этом не уменьшается:
/// у движка из него никто не вычитает. Три ребёнка, один доиграл (1/3), один умер —
/// та же степень готовности читается как 1/2.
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

/// A body that leaves the side mid-turn (killed) must not keep the turn from ending, and must
/// not count toward it either.
#[test]
fn a_body_that_leaves_the_side_stops_holding_the_turn() {
    let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
    world.sensed.entry(1).and_modify(|s| s.can_act = false);
    let mut side = AiSide::new(2);
    let first = side.tick(&mut world);
    assert!(!first.done);

    // Body 2 dies: the side is now just the played-out body 1.
    world.bodies = vec![1];
    let second = side.tick(&mut world);
    assert!(second.done);
    assert_eq!(second.fraction, 1.0);
}
