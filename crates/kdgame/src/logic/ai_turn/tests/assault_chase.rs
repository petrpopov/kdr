//! Тесты стороны ИИ: погоня штурмового узла и учёт тел.

use super::*;

/// Различие, ради которого класс существует, целиком: когда цель пропала, штурмовое тело ХОДИТ туда, где видело её в последний раз; фиксированное на тех же входах не ходит вовсе.
#[test]
fn an_assault_body_chases_the_last_known_position_where_a_fixed_body_does_not() {
    // Ход один берёт цель (`thinkFixed` -> состояние 2, остаток хода потрачен); ход два — первый, который гонит сам `thinkAttack`, и он пишет `+84/+88`.
    let mut world = assault_world(&[1], 9);
    world.stands_on.insert(9, TARGET_HEX);
    let mut side = AiSide::new(2);
    side.tick(&mut world);
    assert_eq!(side.assault_state_of(1), Some(AssaultState::Attack));
    side.begin_turn();
    side.tick(&mut world);

    // ...а затем цель пропала.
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

    // Контроль: та же сцена с фиксированным классом не идёт никуда.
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

/// Обстрел начинает погоню, погоня идёт к клетке СТРЕЛКА, а флаг потребляется, чтобы тот же выстрел не запустил её снова в следующий ход.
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

    // Мир теперь сообщает флаг опущенным, как его очистила `take_pursuit_trigger`; тело продолжает идти к ТОЙ ЖЕ клетке, а не просит другую.
    world.sensed.entry(1).and_modify(|s| s.shot_at = false);
    side.begin_turn();
    side.tick(&mut world);
    assert_eq!(
        world.triggers_taken,
        vec![(1, PursuitTrigger::ShotAt)],
        "a consumed flag must not be taken twice"
    );
}

/// Доклад союзника начинает погоню за докладенной клеткой, и это ДРУГОЕ поле: два триггера нельзя сливать в один.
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

/// Гейт состояния `sub_5A44A0` целиком: тело, обстрелянное, пока АТАКУЕТ, не должно это запоминать: движок отказывает в записи для состояний 2, 3 и 4. Сверено с тем же телом в `thinkFixed`, которое запоминает.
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

    // Контроль: тот же флаг на теле в состоянии 0 погоню начинает.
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

/// «Я увидел врага!» рассылается: это и поднимает доклад у остальных, и единственный писатель второго триггера. Радиус свой у каждого класса (гвардия 34.0, штурмовик 22.0); прежняя редакция теста закрепляла «гвардия не рассылает», что дизассемблер `sub_59D950` опроверг (`0x697c20` = 34.0 в её собственной ветке «я увидел врага!»).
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

    // ФИКСИРОВАННОЕ тело тоже рассылает (ветка собственного зрения `sub_59D950`), но на 34.0 (`0x697c20`): гвардия держит дальнюю связь.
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

/// Погоня — одна нога за ход к той же клетке, пока тело не прибудет, и прибытие её кончает, в `thinkFixed`, на месте.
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

    // Прибыл: «никого не догнал - переход стационарное состояние».
    world.stands_on.insert(1, 42);
    side.begin_turn();
    let tick = side.tick(&mut world);
    assert_eq!(side.assault_state_of(1), Some(AssaultState::Fixed));
    assert_eq!(tick.acted, None, "and it does not walk anywhere else");
    assert_eq!(world.walked_to.len(), 3);
}

/// Класс, который получает тело, идёт из его строки `ai.txt` и больше ниоткуда: штурмовое тело никогда не получает фиксированный лист, а фиксированное штурмового.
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
    // Полный кадр получает только курсорный ребёнок: тело 1 доигрывает своим кадром, тело 2 получает следующий.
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

/// Слот 8 vtable (`sub_5A4B90`) и reep (`sub_5969D0`): тело, покинувшее сторону (убито, удалено), снимается с ДЕРЕВА ЦЕЛИКОМ: из узлов и из списка детей, с фиксапом курсора. Прежняя остановка «на месте» (state 6 с сохранением узла) была решением порта времён «все дети тикаются», а reep движка удаляет ребёнка;
/// узел привязан к сущности, которой больше нет, поэтому вернувшийся НОМЕР получает свежий лист: тот же ответ, что у [`Self::forget_body`]. Юнит-семантика слотов 8/7 ([`Node::stop`]/[`Node::is_stopped`]) остаётся в тестах `ai_node`.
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

    // Тело 2 умирает: `side_bodies` его больше не называет; служебный проход следующего кадра его снимает: узла нет и в списке детей нет, ход сторона не держит.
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
