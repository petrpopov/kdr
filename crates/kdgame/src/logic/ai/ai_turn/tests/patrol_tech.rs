//! `patroltech` (`PatrolTechEnemyNode`, vtable `0x69709C`): паук и патрульный дрон. Жалоба владельца 2026-10-16 (лог 2026-10-15 23-55-22, cityhall): паук не стрелял в Динару, стоявшую рядом, и не сходил с места весь бой — порт отдавал строку стационарному листу, у которого нет ни погони, ни реакции на огонь.
//! Класс оригинала — три состояния: `0` `thinkPatrol` (`sub_5A9A70`), `1` `thinkAttack` (`sub_5A9000`), `2` `thinkPursuit` (`sub_5AA330`); строки `|PT|` — `crates/kdgame/recon/AI-STATE-LOG-STRINGS.md`.

use super::*;

/// Тело `patroltech` без цели в виду.
fn spider(world: &mut FakeWorld) {
    world.sensed.entry(1).and_modify(|s| {
        s.patrols = true;
        s.tech = true;
        s.target = None;
        s.target_hex = None;
        s.aimed_at_target = false;
        s.route_to_target = false;
    });
}

fn patrol_state(side: &AiSide) -> Option<PatrolState> {
    match side.node_of(1) {
        Some(Node::Patrol(node)) => Some(node.state()),
        _ => None,
    }
}

/// «в меня стреляли - будем преследовать» ({ПСК sub_5A9A70}, строка `0x69710C`): попадание в машину, которая стрелка не видит, ведёт её к стрелку. У стационарного листа ветки нет — паук, в которого стреляли со спины, стоял весь ход.
#[test]
fn a_patroltech_body_shot_at_chases_the_shooter() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    spider(&mut world);
    world.sensed.entry(1).and_modify(|s| s.shot_at = true);
    world.pursuit_cells.insert((1, PursuitTrigger::ShotAt), 55);
    let mut side = AiSide::new(2);

    let tick = side.tick(&mut world);

    assert_eq!(
        patrol_state(&side),
        Some(PatrolState::Pursuit),
        "узел класса патруля, состояние погони"
    );
    assert_eq!(world.triggers_taken, vec![(1, PursuitTrigger::ShotAt)]);
    assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(world.walked_to.last(), Some(&(1, 55)), "к стрелку");
}

/// «мне сообщили о враге» ({ПСК sub_5A9A70}, строка `0x697144`): доклад союзника тоже ведёт машину в погоню.
#[test]
fn a_patroltech_body_told_about_an_enemy_chases_the_report() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    spider(&mut world);
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.enemy_reported = true);
    world
        .pursuit_cells
        .insert((1, PursuitTrigger::Reported), 44);
    let mut side = AiSide::new(2);

    side.tick(&mut world);

    assert_eq!(patrol_state(&side), Some(PatrolState::Pursuit));
    assert_eq!(world.walked_to.last(), Some(&(1, 44)));
}

/// «врагов нет - будем преследовать последнего» ({ПСК sub_5A9000}, строка `0x697254`): враг ушёл из конуса — машина идёт туда, где видела его, а не стоит.
#[test]
fn a_patroltech_body_that_loses_its_target_chases_where_it_was_seen() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    spider(&mut world);
    let mut side = AiSide::new(2);
    side.nodes.insert(1, {
        let mut node = PatrolNode::new();
        node.set_state(PatrolState::Attack);
        node.tick(&Inputs {
            in_combat: true,
            can_act: true,
            has_usable_weapon: true,
            tech: true,
            target_found: true,
            target_hex: Some(TARGET_HEX),
            aimed_at_target: true,
            ..Inputs::default()
        });
        Node::Patrol(node)
    });
    side.repositioned.insert(1);

    side.tick(&mut world);

    assert_eq!(patrol_state(&side), Some(PatrolState::Pursuit));
    assert_eq!(world.walked_to.last(), Some(&(1, TARGET_HEX)));
}

/// У `|PT|` нет ни поиска оружия, ни сбора вещей, ни лечения: в `thinkPatrol` первая ветка — «я увидела врага!», без гейта оружия ({ПСК sub_5A9A70}); лежащий рядом предмет машину не зовёт, она идёт свою ногу патруля.
#[test]
fn a_patroltech_body_ignores_items_and_walks_its_patrol_leg() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    spider(&mut world);
    world.sensed.entry(1).and_modify(|s| {
        s.item_site = Some(70);
        s.weapon_site = Some(71);
    });
    world.next_draw = 66;
    let mut side = AiSide::new(2);

    let tick = side.tick(&mut world);

    assert_eq!(patrol_state(&side), Some(PatrolState::Patrol));
    assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
    assert_eq!(world.walked_to, vec![(1, 66)]);
}

/// Безоружная машина в атаке: «нет оружия - будем преследовать» ({ПСК sub_5A9000}, строка `0x697220`, `state = 2`) — погоня, а не поиск оружия, которого у техники нет.
#[test]
fn an_unarmed_patroltech_body_in_attack_goes_to_pursuit() {
    let mut node = PatrolNode::new();
    node.set_state(PatrolState::Attack);

    node.tick(&Inputs {
        in_combat: true,
        can_act: true,
        has_usable_weapon: false,
        tech: true,
        target_found: true,
        target_hex: Some(TARGET_HEX),
        ..Inputs::default()
    });

    assert_eq!(node.state(), PatrolState::Pursuit);
}

/// Обработчик события `sub_5A8DD0` не взводит флаг «в меня стреляли», пока узел в `thinkAttack` (`*(this+12) != 1`): машина в бою не бросает цель ради погони за стрелком.
#[test]
fn a_patroltech_body_in_attack_does_not_keep_the_shot_at_flag() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.sensed.entry(1).and_modify(|s| {
        s.patrols = true;
        s.tech = true;
        s.shot_at = true;
    });
    world.pursuit_cells.insert((1, PursuitTrigger::ShotAt), 55);
    let mut side = AiSide::new(2);
    side.nodes.insert(1, {
        let mut node = PatrolNode::new();
        node.set_state(PatrolState::Attack);
        Node::Patrol(node)
    });
    side.repositioned.insert(1);

    side.tick(&mut world);

    assert_eq!(world.forgotten, vec![1], "флаг снят");
    assert!(world.triggers_taken.is_empty());
    assert_eq!(world.fired, vec![(1, 9)], "стреляет в того, кого видит");
}

/// Машина в атаке, повёрнутая на цель: `sub_5B7360` зовётся сразу после проверки угла, без своей проверки ОД ({ДИЗ 0x5A97CC comiss AIM_EPSILON → 0x5A9876 call sub_5B7360}); отказ фабрики — `jz 0x5A98A7` → `0x5A9926 mov [edi+10h], 3`: ход сдан.
/// «Подойдем поближе» (`sub_530FD0`, `0x5A96A2`) живёт только в ветке прерывания `1` (нет линии огня). Жалоба владельца 2026-10-16: танк cityhall после выстрела (25 ОД при цене 45) подъезжал к цели.
fn tech_in_attack(world: &mut FakeWorld) -> AiSide {
    world.sensed.entry(1).and_modify(|s| {
        s.patrols = true;
        s.tech = true;
        s.approach_route = true;
    });
    let mut side = AiSide::new(2);
    side.nodes.insert(1, {
        let mut node = PatrolNode::new();
        node.set_state(PatrolState::Attack);
        Node::Patrol(node)
    });
    side.repositioned.insert(1);
    side
}

#[test]
fn a_machine_short_of_points_for_the_shot_gives_up_instead_of_approaching() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    // «Не прицелен» без отказа линии и без выхода за дальность: не хватает ОД (или патронов) — фабрика `sub_5B7360` откажет.
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.aimed_at_target = false);
    let mut side = tech_in_attack(&mut world);

    let tick = side.tick(&mut world);

    assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
    assert!(world.approached.is_empty(), "машина не подъезжает");
    assert!(world.fired.is_empty());
}

#[test]
fn a_machine_whose_shot_the_factory_refuses_gives_up_instead_of_approaching() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.refuse_fire.insert(1);
    let mut side = tech_in_attack(&mut world);

    let tick = side.tick(&mut world);

    assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
    assert!(world.approached.is_empty(), "машина не подъезжает");
}

/// Прерывание `1` (первая пуля упёрлась в стену): у `|PT|` это ветка «нет линии огня» — цель в игнор-список и, без другой цели, «подойдем поближе» `sub_530FD0` ({ДИЗ 0x5A96A2}).
#[test]
fn a_machine_without_a_line_of_fire_still_comes_closer() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.line_refused.insert(1);
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.aimed_at_target = false);
    let mut side = tech_in_attack(&mut world);

    let tick = side.tick(&mut world);

    assert_eq!(tick.acted, Some(Act::Approach { body: 1, target: 9 }));
}

/// YOLO `port.yolo.disarmed_driver`: машина, из которой вышел водитель, ход сдаёт сразу — ни доворота, ни выстрела, ни подхода; без галки (мир отвечает `false`) та же машина стреляет как прежде.
#[test]
fn a_machine_whose_driver_got_out_spends_its_turn_without_trying_to_fire() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.stood_down.insert(1);
    let mut side = tech_in_attack(&mut world);

    let tick = side.tick(&mut world);

    assert!(world.fired.is_empty(), "машина не стреляет");
    assert!(world.approached.is_empty(), "машина не подъезжает");
    assert!(
        world.reposition_calls.is_empty(),
        "клетку обстрела не выбирает"
    );
    assert!(world.turned.is_empty(), "на цель не доворачивает");
    assert!(tick.done, "ход стороны доигран: машина сдала свой");

    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    let mut side = tech_in_attack(&mut world);
    side.tick(&mut world);
    assert_eq!(world.fired, vec![(1, 9)], "без высадки машина стреляет");
}
