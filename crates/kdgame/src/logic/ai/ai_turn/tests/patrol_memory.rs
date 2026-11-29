//! Память патруля о враге: список игнорирования, погоня к месту, где врага видели, триггер погони. Лог владельца 2026-10-15 (china_town): полицейский выстрелил в Катрин раз, а потом ходами бродил туда-сюда, «не видя» её.

use super::*;

/// Патрульное тело с целью `9`, уже в `thinkAttack`.
fn patrol_in_attack(world: &mut FakeWorld) -> AiSide {
    world.sensed.entry(1).and_modify(|s| s.patrols = true);
    let mut side = AiSide::new(2);
    side.nodes.insert(1, {
        let mut node = PatrolNode::new();
        node.set_state(PatrolState::Attack);
        Node::Patrol(node)
    });
    side
}

fn patrol_ignored(side: &AiSide) -> Vec<usize> {
    match side.node_of(1) {
        Some(Node::Patrol(node)) => node.ignored_targets().to_vec(),
        other => panic!("expected the patrol node, got {other:?}"),
    }
}

/// Пустая разность «видимые минус список» — выбор из ПОЛНОГО набора ({ДИЗ 0x5A026C/0x5A0281}): враг, однажды отказавший по линии огня, остаётся целью, если других в виду нет. Прежде порт отдавал «цели нет», узел уходил в погоню за ним же и ходами не видел его.
#[test]
fn an_ignored_enemy_alone_in_sight_is_still_the_patrol_target() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.visible = vec![9];
    world.aimed_bodies.insert(9);
    let mut side = patrol_in_attack(&mut world);
    if let Some(Node::Patrol(node)) = side.nodes.get_mut(&1) {
        node.push_ignored(9);
    }
    // Не первый проход хода: список не чистится, работает только запасной выбор из полного набора.
    side.repositioned.insert(1);

    side.tick(&mut world);

    assert_eq!(
        side.node_of(1).map(|n| n.state()),
        Some(NodeState::Patrol(PatrolState::Attack)),
        "враг в виду — атака, а не погоня"
    );
    assert_eq!(world.fired, vec![(1, 9)]);
}

/// Фаза `1` (первый проход хода в `thinkAttack`) чистит список до разности ({ДИЗ 0x5A0211..0x5A021A}): враг, попавший в список в прошлом ходу, в новом снова первый.
#[test]
fn a_new_turn_clears_the_patrol_ignore_list_before_choosing() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.visible = vec![9, 10];
    world.aimed_bodies.insert(9);
    world.aimed_bodies.insert(10);
    let mut side = patrol_in_attack(&mut world);
    if let Some(Node::Patrol(node)) = side.nodes.get_mut(&1) {
        node.push_ignored(9);
    }

    side.tick(&mut world);

    assert_eq!(
        world.fired,
        vec![(1, 9)],
        "без чистки фокус ушёл бы на 10, а 9 оставался бы в списке весь бой"
    );
    assert!(patrol_ignored(&side).is_empty());
}

/// «Враг скрылся» → погоня к месту врага, а его клетку занимает он сам: маршрут пуст, движок пишет в клетку погони СВОЮ клетку и поворачивается туда, где видел врага ({ПСК sub_5A1E80}). Прежде узел спрашивал «достижима ли ЦЕЛЬ» (у тела в погоне цели нет — всегда «нет») и в начале каждого хода бросал погоню в патруль без поворота.
#[test]
fn a_chase_toward_the_enemys_own_cell_turns_toward_him_on_the_next_turn() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.target_hex = None;
        s.aimed_at_target = false;
        s.route_to_target = false;
    });
    world.unreachable.insert(TARGET_HEX);
    world.looking_away.insert(1);
    world.sensed.entry(1).and_modify(|s| s.patrols = true);
    let mut side = AiSide::new(2);
    side.nodes.insert(1, {
        let mut node = PatrolNode::new();
        node.set_state(PatrolState::Attack);
        // Кадр, где враг ещё виден: узел запоминает его клетку (`+92/+96`).
        node.tick(&Inputs {
            in_combat: true,
            can_act: true,
            has_usable_weapon: true,
            target_found: true,
            target_hex: Some(TARGET_HEX),
            aimed_at_target: true,
            ..Inputs::default()
        });
        node.set_last_enemy_body(Some(9));
        // Враг скрылся: погоня к его клетке.
        node.tick(&Inputs {
            in_combat: true,
            can_act: true,
            has_usable_weapon: true,
            ..Inputs::default()
        });
        assert_eq!(node.state(), PatrolState::Pursuit);
        assert_eq!(node.patrol_target(), Some(TARGET_HEX));
        Node::Patrol(node)
    });
    side.begin_turn();

    let tick = side.tick(&mut world);

    assert_eq!(
        tick.acted,
        Some(Act::LookToward {
            body: 1,
            hex: TARGET_HEX
        }),
        "поворот к месту, где видел врага, а не нога патруля"
    );
    assert_eq!(world.looked_toward, vec![(1, TARGET_HEX, Some(9))]);
    assert!(world.draws.is_empty(), "точку патруля не тянули");
    assert_eq!(
        side.node_of(1).map(|n| n.state()),
        Some(NodeState::Patrol(PatrolState::Pursuit))
    );
}

/// На клетке погони и уже смотрит туда: `state = 0`, и тот же проход диспетчера — `thinkPatrol` целиком: флаг «в меня стреляли» ведёт в погоню к стрелку, и клетку триггера забирают ровно раз.
#[test]
fn a_finished_chase_hands_over_to_think_patrol_which_follows_the_shooter() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.target_hex = None;
        s.aimed_at_target = false;
        s.route_to_target = false;
        s.patrols = true;
        s.shot_at = true;
    });
    world.pursuit_cells.insert((1, PursuitTrigger::ShotAt), 55);
    let mut side = AiSide::new(2);
    side.nodes.insert(1, {
        let mut node = PatrolNode::new();
        node.set_state(PatrolState::Pursuit);
        node.set_patrol_target(Some(HOME_HEX));
        Node::Patrol(node)
    });

    let tick = side.tick(&mut world);

    assert_eq!(world.triggers_taken, vec![(1, PursuitTrigger::ShotAt)]);
    assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(world.walked_to.last(), Some(&(1, 55)), "к стрелку");
}

/// «Враг скрылся» не забирает клетку триггера ({ДИЗ 0x5A0B31..0x5A0B4B}: флаги не читаются): прежде порт брал здесь триггер ПРОШЛОЙ погони и вёл тело к давнему стрелку вместо места врага.
#[test]
fn losing_the_target_does_not_reuse_an_old_pursuit_trigger() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.target_hex = None;
        s.aimed_at_target = false;
        s.patrols = true;
    });
    world.pursuit_cells.insert((1, PursuitTrigger::ShotAt), 55);
    let mut side = AiSide::new(2);
    side.nodes.insert(1, {
        let mut node = PatrolNode::new();
        // Погоня по триггеру уже была: клетку тогда забрали.
        node.tick(&Inputs {
            in_combat: true,
            can_act: true,
            has_usable_weapon: true,
            shot_at: true,
            ..Inputs::default()
        });
        assert_eq!(node.take_entered_trigger(), Some(PursuitTrigger::ShotAt));
        // Потом бой: враг виден.
        node.set_state(PatrolState::Attack);
        node.tick(&Inputs {
            in_combat: true,
            can_act: true,
            has_usable_weapon: true,
            target_found: true,
            target_hex: Some(TARGET_HEX),
            aimed_at_target: true,
            ..Inputs::default()
        });
        Node::Patrol(node)
    });
    side.repositioned.insert(1);

    side.tick(&mut world);

    assert!(
        world.triggers_taken.is_empty(),
        "флаг «в меня стреляли» эта ветка не трогает"
    );
    assert_eq!(world.walked_to.last(), Some(&(1, TARGET_HEX)));
}

/// Событие `5` от удара без хозяина (огонь на земле, {ДИЗ 0x584A66} атакующий ноль): `sub_598AB0` всё равно пускает гражданского бежать.
#[test]
fn a_hit_without_an_attacker_still_sends_the_civilian_running() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.has_usable_weapon = false;
        s.civilian = Some(CivilianBehaviour::Wanders { spread: 4 });
    });
    world.civilian_hits.insert(1, None);
    let mut side = AiSide::new(8);

    side.tick(&mut world);

    assert_eq!(world.gaits.first(), Some(&(1, Gait::Run)));
}

/// Тот же пустой маршрут погони, но тело уже смотрит на место врага: своя клетка становится клеткой погони, поворот не нужен, и тот же ход продолжает `thinkPatrol` ({ПСК sub_5A1E80}) — а не сдаётся.
#[test]
fn an_unreachable_chase_cell_already_faced_goes_on_with_think_patrol() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.target_hex = None;
        s.aimed_at_target = false;
        s.route_to_target = false;
        s.patrols = true;
        s.shot_at = true;
    });
    world.unreachable.insert(TARGET_HEX);
    world.pursuit_cells.insert((1, PursuitTrigger::ShotAt), 55);
    let mut side = AiSide::new(2);
    side.nodes.insert(1, {
        let mut node = PatrolNode::new();
        node.set_state(PatrolState::Pursuit);
        node.set_patrol_target(Some(TARGET_HEX));
        Node::Patrol(node)
    });

    let tick = side.tick(&mut world);

    assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(world.walked_to.last(), Some(&(1, 55)));
}

/// Достижимая клетка погони в начале нового хода: нога идёт к ней. Прежний вопрос узла «достижима ли ЦЕЛЬ» у тела в погоне (цели в виду нет) всегда отвечал «нет», и погоня сбрасывалась в патрульную точку.
#[test]
fn a_reachable_chase_cell_is_walked_to_on_the_next_turn() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.target_hex = None;
        s.aimed_at_target = false;
        s.route_to_target = false;
        s.patrols = true;
    });
    let mut side = AiSide::new(2);
    side.nodes.insert(1, {
        let mut node = PatrolNode::new();
        node.set_state(PatrolState::Pursuit);
        node.set_patrol_target(Some(77));
        Node::Patrol(node)
    });
    side.begin_turn();

    let tick = side.tick(&mut world);

    assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(world.walked_to, vec![(1, 77)]);
    assert!(world.draws.is_empty(), "точку патруля не тянули");
}
