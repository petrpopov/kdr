//! Тесты стороны ИИ: погоня штурмового узла и учёт тел.

use super::*;

/// The difference the whole class exists for, end to end: with the target gone, an assault body
/// WALKS to where it last saw it; a fixed body on identical inputs does not walk at all.
#[test]
fn an_assault_body_chases_the_last_known_position_where_a_fixed_body_does_not() {
    // Turn one takes the target (`thinkFixed` -> state 2 and the rest of the turn spent);
    // turn two is the first one `thinkAttack` itself runs, and that is what writes `+84/+88`.
    let mut world = assault_world(&[1], 9);
    world.stands_on.insert(9, TARGET_HEX);
    let mut side = AiSide::new(2);
    side.tick(&mut world);
    assert_eq!(side.assault_state_of(1), Some(AssaultState::Attack));
    side.begin_turn();
    side.tick(&mut world);

    // ...and then the target is gone.
    side.begin_turn();
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.target_hex = None;
        s.aimed_at_target = false;
    });
    let tick = side.tick(&mut world);

    assert_eq!(
        side.assault_state_of(1),
        Some(AssaultState::Pursuit),
        "thinkAttack with no target chases, it does not go home"
    );
    assert_eq!(
        tick.acted,
        Some(Act::Pursue {
            body: 1,
            cell: TARGET_HEX
        })
    );
    assert_eq!(world.walked_to, vec![(1, TARGET_HEX)]);

    // The control: the same scene with the fixed class walks nowhere at all.
    let mut fixed_world = FakeWorld::armed_and_aimed(&[1], 9);
    fixed_world.stands_on.insert(9, TARGET_HEX);
    let mut fixed_side = AiSide::new(2);
    fixed_side.tick(&mut fixed_world);
    fixed_side.begin_turn();
    fixed_world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
    });
    let fixed_tick = fixed_side.tick(&mut fixed_world);
    assert_eq!(fixed_side.state_of(1), Some(State::Return2Base));
    assert_eq!(fixed_tick.acted, None, "a fixed body stands there");
    assert!(fixed_world.walked_to.is_empty());
    assert_ne!(fixed_tick.acted, tick.acted);
}

/// Being shot at starts the chase, the chase walks to the SHOOTER's cell, and the flag is
/// consumed so the same shot cannot restart it next turn.
#[test]
fn a_shot_starts_one_chase_and_only_one() {
    let mut world = assault_world(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.shot_at = true;
    });
    world.pursuit_cells.insert((1, PursuitTrigger::ShotAt), 77);
    let mut side = AiSide::new(2);

    let tick = side.tick(&mut world);
    assert_eq!(side.assault_state_of(1), Some(AssaultState::Pursuit));
    assert_eq!(tick.acted, Some(Act::Pursue { body: 1, cell: 77 }));
    assert_eq!(
        world.triggers_taken,
        vec![(1, PursuitTrigger::ShotAt)],
        "the flag is consumed exactly once"
    );
    assert_eq!(world.walked_to, vec![(1, 77)]);

    // The world now reports the flag down, as `take_pursuit_trigger` cleared it; the body keeps
    // walking to the SAME cell instead of asking for another.
    world.sensed.entry(1).and_modify(|s| s.shot_at = false);
    side.begin_turn();
    side.tick(&mut world);
    assert_eq!(
        world.triggers_taken,
        vec![(1, PursuitTrigger::ShotAt)],
        "a consumed flag must not be taken twice"
    );
}

/// A report from an ally starts a chase of the reported cell, and it is the OTHER field: the
/// two triggers must not be collapsed into one.
#[test]
fn an_allys_report_starts_a_chase_of_the_reported_cell() {
    let mut world = assault_world(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.enemy_reported = true;
    });
    world
        .pursuit_cells
        .insert((1, PursuitTrigger::Reported), 55);
    let mut side = AiSide::new(2);

    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Pursue { body: 1, cell: 55 }));
    assert_eq!(world.triggers_taken, vec![(1, PursuitTrigger::Reported)]);
    assert_ne!(world.triggers_taken, vec![(1, PursuitTrigger::ShotAt)]);
}

/// `sub_5A44A0`'s state gate, end to end: a body shot at while it is ATTACKING must not
/// remember it -- the engine refuses the write for states 2, 3 and 4. Held against the same
/// body in `thinkFixed`, which does remember.
#[test]
fn a_body_shot_at_while_attacking_never_remembers_it() {
    let mut attacking = assault_world(&[1], 9);
    attacking.sensed.entry(1).and_modify(|s| s.shot_at = true);
    let mut side = AiSide::new(2);
    side.nodes.insert(1, {
        let mut node = AssaultNode::new();
        node.set_state(AssaultState::Attack);
        Node::Assault(node)
    });
    side.tick(&mut attacking);
    assert_eq!(
        attacking.forgotten,
        vec![1],
        "the flag is dropped, exactly as the engine declines to raise it"
    );
    assert_ne!(side.assault_state_of(1), Some(AssaultState::Pursuit));
    assert!(attacking.triggers_taken.is_empty());

    // The control: the same flag on a body in state 0 does start the chase.
    let mut standing = assault_world(&[1], 9);
    standing.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.shot_at = true;
    });
    standing
        .pursuit_cells
        .insert((1, PursuitTrigger::ShotAt), 12);
    let mut standing_side = AiSide::new(2);
    standing_side.tick(&mut standing);
    assert_eq!(
        standing_side.assault_state_of(1),
        Some(AssaultState::Pursuit)
    );
    assert!(standing.forgotten.is_empty());
}

/// "Я увидел врага!" broadcasts -- that is what raises the report on everybody else, and it is
/// the only writer of the second trigger.
///
/// Радиус — свой у каждого класса (гвардия 34.0, штурмовик 22.0); прежняя
/// редакция этого теста закрепляла «гвардия не рассылает», что дизасемблер `sub_59D950`
/// опроверг (`0x697c20` = 34.0 в её собственной ветке «я увидел врага!»).
#[test]
fn spotting_an_enemy_tells_the_allies() {
    let mut world = assault_world(&[1], 9);
    let mut side = AiSide::new(2);
    side.tick(&mut world);
    assert_eq!(
        world.alerted,
        vec![(1, 9)],
        "thinkFixed follows \"я увидел врага!\" with sub_596A40(..., 22.0)"
    );

    // A FIXED body broadcasts TOO -- `sub_59D950`'s own-sight branch -- but at 34.0
    // (`0x697c20`): гвардия держит дальнюю связь.
    let mut fixed_world = FakeWorld::armed_and_aimed(&[1], 9);
    let mut fixed_side = AiSide::new(2);
    fixed_side.tick(&mut fixed_world);
    assert_eq!(fixed_world.alerted, vec![(1, 9)]);
    assert_eq!(
        fixed_world.alert_ranges,
        vec![crate::logic::ai_node::AI_ALERT_RANGE_FIXED]
    );
    assert_eq!(
        world.alert_ranges,
        vec![crate::logic::ai_node::AI_ALERT_RANGE_ASSAULT]
    );
}

/// The chase is one leg per turn, to the same cell, until the body arrives -- and arriving is
/// what ends it, in `thinkFixed`, on the spot.
#[test]
fn a_chase_walks_to_the_same_cell_until_it_arrives_and_then_gives_up_there() {
    let mut world = assault_world(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.aimed_at_target = false;
        s.shot_at = true;
    });
    world.pursuit_cells.insert((1, PursuitTrigger::ShotAt), 42);
    let mut side = AiSide::new(2);

    side.tick(&mut world);
    world.sensed.entry(1).and_modify(|s| s.shot_at = false);
    for _ in 0..2 {
        side.begin_turn();
        side.tick(&mut world);
    }
    assert_eq!(
        world.walked_to,
        vec![(1, 42), (1, 42), (1, 42)],
        "the same cell every turn -- the memory lives on the node"
    );
    assert_eq!(side.assault_state_of(1), Some(AssaultState::Pursuit));

    // Arrived: "никого не догнал - переход стационарное состояние".
    world.stands_on.insert(1, 42);
    side.begin_turn();
    let tick = side.tick(&mut world);
    assert_eq!(side.assault_state_of(1), Some(AssaultState::Fixed));
    assert_eq!(tick.acted, None, "and it does not walk anywhere else");
    assert_eq!(world.walked_to.len(), 3);
}

/// The class a body gets comes from its `ai.txt` row and nothing else: an assault body is never
/// handed a fixed leaf, and a fixed body never an assault one.
#[test]
fn the_two_classes_never_swap_bodies() {
    let mut world = assault_world(&[1], 9);
    world.sensed.entry(2).or_insert(Sensed {
        can_act: true,
        has_usable_weapon: true,
        target: Some(9),
        aimed_at_target: true,
        turned_onto_target: true,
        route_to_target: true,
        at_home: true,
        target_hex: Some(TARGET_HEX),
        ..Default::default()
    });
    world.bodies = vec![1, 2];
    let mut side = AiSide::new(2);
    // F1.2: полный кадр получает только курсорный ребёнок. Тело 1 доигрывает своим
    // кадром, тело 2 получает следующий.
    side.tick(&mut world);
    world.sensed.entry(1).and_modify(|s| s.can_act = false);
    side.tick(&mut world);
    side.tick(&mut world);

    assert!(side.assault_state_of(1).is_some());
    assert_eq!(side.state_of(1), None, "body 1 must not carry a fixed leaf");
    assert!(side.state_of(2).is_some());
    assert_eq!(
        side.assault_state_of(2),
        None,
        "body 2 must not carry an assault leaf"
    );
}

/// Vtable slot 8 (`sub_5A4B90`) and reep (`sub_5969D0`), тело, покинувшее
/// сторону (убито, удалено), снимается с ДЕРЕВА ЦЕЛИКОМ — из узлов и из списка детей,
/// с фиксапом курсора. Прежняя остановка «на месте» (state 6 с сохранением узла) —
/// порт-решение времён «все дети тикаются», reep движка удаляет ребёнка; узел привязан
/// к сущности, которой больше нет, поэтому вернувшийся НОМЕР получает свежий лист —
/// тот же ответ, что у [`Self::forget_body`] (R4a2b). Юнит-семантика слотов 8/7
/// ([`Node::stop`]/[`Node::is_stopped`]) остаётся в тестах `ai_node`.
#[test]
fn a_body_that_leaves_the_side_is_reaped_from_the_tree() {
    let mut world = assault_world(&[1], 9);
    world.bodies = vec![1, 2];
    world.sensed.insert(
        2,
        Sensed {
            can_act: false,
            has_usable_weapon: true,
            assault: true,
            ..Default::default()
        },
    );
    let mut side = AiSide::new(2);
    // Тело 1 доигрывает своим кадром; тело 2 строит узел и доигрывает своим.
    side.tick(&mut world);
    world.sensed.entry(1).and_modify(|s| s.can_act = false);
    side.tick(&mut world);
    side.tick(&mut world);
    assert!(side.assault_state_of(2).is_some(), "body 2 has a node");
    assert_eq!(side.child_order(), &[1, 2]);

    // Body 2 dies: `side_bodies` stops listing it; the next frame's service pass reaps
    // it -- узла нет и в списке детей нет, ход сторона не держит.
    world.bodies = vec![1];
    side.begin_turn();
    let tick = side.tick(&mut world);
    assert!(side.node_of(2).is_none(), "reep: узла больше нет");
    assert_eq!(side.child_order(), &[1], "вычеркнут и из списка детей");
    assert!(tick.done, "остановленное/снятое тело не держит ход");

    // ...и вернувшийся НОМЕР — новое тело со свежим листом: ничего из прежней мысли.
    world.bodies = vec![1, 2];
    side.begin_turn();
    side.tick(&mut world);
    side.tick(&mut world);
    assert!(side.node_of(2).is_some(), "свежий узел построен");
    assert_ne!(
        side.assault_state_of(2),
        Some(AssaultState::Stopped),
        "не унаследовал остановку предшественника номера"
    );
    assert_eq!(side.child_order(), &[1, 2], "вернулся в конец списка детей");
}
