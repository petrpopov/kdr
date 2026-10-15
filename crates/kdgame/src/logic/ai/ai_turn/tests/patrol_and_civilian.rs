//! Тесты стороны ИИ: патруль, гражданский, шок и паника.

use super::*;

/// Патрулирующее тело, которому нечего атаковать, ХОДИТ: это его ход. Тело `fixed` в том же положении стоит: разница, по которой поведения и названы.
#[test]
fn a_patrolling_body_walks_when_it_has_nothing_to_attack() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.patrols = true;
    });
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(world.wandered, vec![1]);
    assert!(tick.done, "one patrol leg is the whole turn");

    // То же тело без флага патруля стоит.
    let mut fixed = FakeWorld::armed_and_aimed(&[1], 9);
    fixed.sensed.entry(1).and_modify(|s| s.target = None);
    let mut fixed_side = AiSide::new(2);
    let fixed_tick = fixed_side.tick(&mut fixed);
    assert_eq!(fixed_tick.acted, None);
    assert!(fixed.wandered.is_empty(), "a fixed body does not patrol");
}

/// **Точка патруля переживает ходы.** `thinkPatrol` держит её в узле (`+80/+84`) и выбирает новую, только когда тело стоит на ней: в этом вся разница между телом, идущим куда-то, и телом, блуждающим по карте случайно (симптом живого прогона `r3`).
#[test]
fn the_patrol_point_is_drawn_once_and_walked_to_until_the_body_arrives() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.patrols = true;
    });
    world.next_draw = 42;
    let mut side = AiSide::new(2);

    // Ход один: ничего не сохранено, тело выбирает `42` и идёт к нему.
    side.tick(&mut world);
    assert_eq!(world.draws, vec![1], "the first turn draws");
    assert_eq!(world.walked_to, vec![(1, 42)]);

    // Ходы два и три: ещё не дошло до `42`, так что выбирать заново НЕ должно: идёт к ТОЙ ЖЕ точке; свежий выбор здесь — прежнее поведение.
    world.next_draw = 77;
    for _ in 0..2 {
        side.begin_turn();
        side.tick(&mut world);
    }
    assert_eq!(world.draws, vec![1], "a body en route must not draw again");
    assert_eq!(world.walked_to, vec![(1, 42), (1, 42), (1, 42)]);

    // Прибыл: стояние на сохранённой точке и заставляет выбрать следующую.
    world.stands_on.insert(1, 42);
    side.begin_turn();
    side.tick(&mut world);
    assert_eq!(world.draws, vec![1, 1], "arriving draws a new point");
    assert_eq!(world.walked_to.last(), Some(&(1, 77)));
}

/// Недостижимая точка возвращается на место, а не кончает патруль навсегда: пустой маршрут оригинала пишет собственную позицию тела в `+80/+84`.
#[test]
fn an_unreachable_patrol_point_is_cleared_so_the_next_turn_draws_again() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.patrols = true;
    });
    world.next_draw = 42;
    world.unreachable.insert(42);
    let mut side = AiSide::new(2);

    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, None, "no walk was queued");
    assert!(tick.done, "the turn still ends");

    // Ничего не сохранено, так что следующий ход выбирает заново, а не повторяет `42` вечно.
    world.next_draw = 77;
    world.unreachable.clear();
    side.begin_turn();
    side.tick(&mut world);
    assert_eq!(world.draws, vec![1, 1]);
    assert_eq!(world.walked_to, vec![(1, 77)]);
}

/// Прерывание ходьбы по ЗАМЕЧЕННОМУ ретейкает доигранный ход. Нога патруля помечает тело доигравшим, как только ходьба поставлена; `OpponentViewDrv` движка (`sub_5C0F20` -> код 5) тогда останавливает ходьбу посреди маршрута, и узел РЕТЕЙКАЕТ ход
/// (`{ДИЗ sub_59CEB0`/`sub_5A00D0`: коды 4/5 -> фаза 1}): выбирает цель заново и стреляет, всё в тот же ход. Пока замеченное не пришло, сторона у тела ничего не спрашивает: дефект, который показывает ход 14 `td.log` владельца.
#[test]
fn a_walk_interrupt_on_a_sighting_retakes_a_played_out_turn() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.patrols = true;
    });
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert!(tick.done, "the leg played the turn out");
    assert!(world.fired.is_empty(), "there was nothing to shoot at");

    // Контроль: замеченного нет, сторона у доигравшего тела НИЧЕГО не спрашивает.
    side.tick(&mut world);
    assert!(
        world.wandered.len() + world.fired.len() == 1,
        "a spent body is not asked again: {:?} / {:?}",
        world.wandered,
        world.fired
    );

    // Замеченное останавливает ходьбу и называет врага; ТОТ ЖЕ ход ретейкается: тело снова не доиграло, видит цель (мир изменился под ходьбой) и стреляет.
    world.walk_interrupts.insert(1, 9);
    world.sensed.entry(1).and_modify(|s| s.target = Some(9));
    let retaken = side.tick(&mut world);
    assert_eq!(retaken.acted, Some(Act::Fire { body: 1, target: 9 }));
    assert_eq!(world.fired, vec![(1, 9)]);
    assert!(
        !retaken.done,
        "a retaken turn is not played out -- the side keeps ticking"
    );
    assert!(
        world.walk_interrupts.is_empty(),
        "the sighting was consumed, not kept"
    );
}

/// `randomNPC(<n>)` ходит и выбирает через ГРАЖДАНСКУЮ выборку, неся свой разброс, а не через патрульную. Раньше эти тела получали боевой лист, видели «нет оружия», шли в `thinkWeaponSearch` и не выходили оттуда.
#[test]
fn a_random_npc_walks_its_own_square_and_never_enters_the_combat_leaf() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        // У гражданского нет оружия: ровно то, что раньше его обездвиживало.
        s.has_usable_weapon = false;
        s.civilian = Some(CivilianBehaviour::Wanders { spread: 4 });
    });
    world.next_draw = 55;
    let mut side = AiSide::new(8);

    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(
        world.civilian_draws,
        vec![1],
        "it must take its point from its own `CheckPoints` object"
    );
    assert!(
        world.draws.is_empty(),
        "a civilian must not use the patrol pass-field draw"
    );
    assert_eq!(world.walked_to, vec![(1, 55)]);

    // Ходьба НЕ кончает ход: `sub_599020` пишет состояние `5` и возвращает `0`, диспетчер выходит из цикла, не дойдя до случая `1`, единственного места, где пишется `*a2 = 1`. До узла порт объявлял гражданского доигравшим после ровно одного действия за ход, чего ни один узел движка не делает.
    assert!(!tick.done);
    assert_eq!(
        side.node_of(1).map(Node::state),
        Some(NodeState::Civilian(CivilianState::Arrived))
    );

    // Стоит на точке: `sub_598A00` ставит поворот на собственный курс точки...
    world.stands_on.insert(1, 55);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::CivilianTurn { body: 1 }));
    assert_eq!(world.civilian_turns, vec![(1, 1.0)]);
    assert!(
        !tick.done,
        "...and still returns 0, so the turn is not over"
    );

    // ...а кадр после него идёт случаем `1`, который и кончает ход.
    let tick = side.tick(&mut world);
    assert!(tick.done);
    assert_eq!(tick.fraction, 1.0);

    // И боевой машины он не касался: ни один лист не остался припаркованным в `WeaponSearch`.
    assert_ne!(side.state_of(1), Some(State::WeaponSearch));
}

/// Наблюдатель целиком: попадание, припаркованное на теле, отдаётся узлу в `tick`, и машина идёт по сохранённому вектору, а не по маршруту. Это проводка, на которой держится вся задача: без неё одиннадцать состояний недостижимы дальше ходьбы, потому что быть обстрелянным — ЕДИНСТВЕННОЕ чувство гражданского.
#[test]
fn a_hit_delivered_through_the_world_sends_the_civilian_running() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.has_usable_weapon = false;
        s.civilian = Some(CivilianBehaviour::Wanders { spread: 4 });
    });
    world.next_draw = 55;
    world.flee_cell = Some(70);
    world.civilian_hits.insert(
        1,
        Some(CivilianAttacker {
            faction: 4,
            away: [0.0, -1.0, 0.0],
            weapon_nearby: false,
        }),
    );
    let mut side = AiSide::new(8);

    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(
        world.walked_to,
        vec![(1, 70)],
        "it ran to the projected cell, not to its route point 55"
    );
    // «Бежит» буквально: `sub_598AB0` зовёт `sub_545F70(.., 1)` при доставке, это собственный `set_gait` порта; шов спрашивается ДО тика машины.
    assert_eq!(
        world.gaits,
        vec![(1, Gait::Run)],
        "the hit put the body into a run through the world's gait seam"
    );
    // `sub_5993A0` оставила узел в состоянии `1` и вернула `0`, так что тело всё ещё держит ход; кадр после доигрывает его (в живой сцене этот кадр идёт после конца ходьбы, потому что `previous_action_busy` не пускает тело).
    assert!(side.tick(&mut world).done);

    // ...и попадание потреблено ровно раз: в следующий ход он снова блуждает.
    side.begin_turn();
    world.walked_to.clear();
    side.tick(&mut world);
    assert_eq!(world.walked_to, vec![(1, 55)]);
}

/// `indifferent`/`fixednpc` отдают ход сразу: в `sub_59AA50` и `sub_59A9B0` ходьбы нет вовсе.
#[test]
fn an_indifferent_body_ends_its_turn_without_moving_or_drawing() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.has_usable_weapon = false;
        s.civilian = Some(CivilianBehaviour::Still);
    });
    let mut side = AiSide::new(8);

    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, None, "it does nothing at all");
    assert!(tick.done, "and its turn is over immediately");
    assert!(world.civilian_draws.is_empty());
    assert!(world.walked_to.is_empty());
    // Тело, сообщающее полную долю, держит полосу прогресса честной.
    assert_eq!(tick.fraction, 1.0);
}

/// Собственный гейт преамбулы `CivilianNode::tick`: вне боя одиннадцатисостоянный switch не входится вовсе: узел сообщает ход доигранным и возвращает `1.0`, не трогая ни одного поля; гражданский путь раньше проскакивал этот гейт и ходил. `assert_ne!` на ходьбе, потому что «не действовало в этом кадре» и «не ходило» — разные ответы, и верен только второй.
#[test]
fn a_civilian_does_not_walk_when_the_combat_gate_is_shut() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.in_combat = false;
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.has_usable_weapon = false;
        s.civilian = Some(CivilianBehaviour::Wanders { spread: 4 });
    });
    world.next_draw = 55;
    let mut side = AiSide::new(8);

    let tick = side.tick(&mut world);
    assert_ne!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(tick.acted, None);
    assert!(world.civilian_draws.is_empty(), "it must not even draw");
    assert!(world.walked_to.is_empty());
    assert!(tick.done, "\"*a2 = 1\" -- the turn is declared played out");
    assert_eq!(tick.fraction, 1.0, "\"return 1.0\"");
}

/// ...а при открытом гейте то же тело ходит, так что тест выше закрепляет гейт, а не какой-то другой отказ.
#[test]
fn the_same_civilian_walks_once_the_combat_gate_is_open() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.in_combat = true;
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.has_usable_weapon = false;
        s.civilian = Some(CivilianBehaviour::Wanders { spread: 4 });
    });
    world.next_draw = 55;
    let mut side = AiSide::new(8);

    assert_eq!(side.tick(&mut world).acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(world.civilian_draws, vec![1]);
}

/// Патрулирующее тело, которое КОГО-ТО ВИДИТ, атакует, а не патрулирует.
#[test]
fn a_patrolling_body_with_a_target_attacks_instead() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| s.patrols = true);
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Fire { body: 1, target: 9 }));
    assert!(world.wandered.is_empty(), "a target beats a patrol leg");
}

/// Патрулировать некуда: тело просто тратит ход стоя, не переспрашиваясь каждый кадр.
#[test]
fn a_patrolling_body_with_nowhere_to_go_still_ends_its_turn() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.target = None;
        s.patrols = true;
    });
    world.refuse_wander.insert(1);
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, None);
    assert!(tick.done);
    assert!(!tick.exhausted);
}

/// Тело в ШОКЕ теряет остаток хода там, где стоит, а его дерево не трогается: паника у оригинала заменяет драйвер, а не питает дерево.
#[test]
fn a_body_in_shock_loses_its_turn_without_thinking() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| s.mood = Mood::Frozen);
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Frozen { body: 1 }));
    assert!(tick.done);
    assert!(world.fired.is_empty(), "a frozen body must not shoot");
    assert_eq!(side.state_of(1), None, "its leaf must not have been ticked");
}

/// ПАНИКУЮЩЕЕ тело бежит от цели, а не стреляет, даже с чистым выстрелом.
#[test]
fn a_panicking_body_flees_instead_of_firing() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| s.mood = Mood::Fleeing);
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Flee { body: 1, from: 9 }));
    assert_eq!(world.fled, vec![(1, 9)]);
    assert!(
        world.fired.is_empty(),
        "fleeing must beat a clear line of fire"
    );
}

/// Бежать некуда: тело теряет ход, а не переспрашивается каждый кадр вечно.
#[test]
fn a_cornered_panicking_body_gives_up_its_turn() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| s.mood = Mood::Fleeing);
    world.refuse_flee.insert(1);
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
    assert!(tick.done);
}

/// BERSERK — не особый случай действия: стреляет ровно как спокойное тело; закреплено, чтобы ветку нельзя было тихо свернуть в бегущую.
#[test]
fn a_berserk_body_attacks_like_a_calm_one() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| s.mood = Mood::Berserk);
    let mut side = AiSide::new(2);
    let tick = side.tick(&mut world);
    assert_eq!(tick.acted, Some(Act::Fire { body: 1, target: 9 }));
    assert!(world.fled.is_empty(), "berserk is not flight");
}
