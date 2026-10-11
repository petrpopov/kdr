//! Тесты стороны ИИ: гейт вооружения в верху обработчика (`sub_5B77E0 || sub_5B7900`) и гранатная ветка `Patrol::thinkAttack`.

use super::*;

/// Крутит ход стороны, пока он не доигран (с потолком кадров).
fn play_turn(side: &mut AiSide, world: &mut FakeWorld) {
    for _ in 0..64 {
        if side.tick(world).done {
            return;
        }
    }
}

/// Ствол в рюкзаке, в руках пусто (аптечка после самолечения): `{ДИЗ 0x59CEFA}` `sub_5B77E0(FixedWeaponComparator)` берёт его в руки до любого решения, и тело стреляет, а не уходит искать оружие на земле. Без гейта порт видел «безоружен» и шёл в `WeaponSearch`.
#[test]
fn a_fixed_body_with_its_gun_in_the_backpack_re_arms_and_fires() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.models_inventory = true;
    world.stowed_gun.insert(1);
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.has_usable_weapon = false);
    world.weapon_sites.insert(1, 555);
    world.fire_ends_turn = true;
    let mut side = AiSide::new(2);
    play_turn(&mut side, &mut world);
    assert_eq!(
        world.fired_with,
        vec![(1, "gun")],
        "ствол взят из рюкзака и выстрелил"
    );
    assert!(
        !matches!(
            side.node_of(1),
            Some(Node::Fixed(ref node)) if matches!(node.state(), State::WeaponSearch | State::WeaponTake)
        ),
        "вооружённое гейтом тело оружие не ищет"
    );
}

/// То же у патруля (`{ДИЗ 0x5A1429}` в `thinkPatrol`, `0x5A012D` в `thinkAttack`): полиция china_town с пистолетом в рюкзаке ходила к куче вещей вместо боя.
#[test]
fn a_patrol_body_with_its_gun_in_the_backpack_re_arms_and_fires() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.models_inventory = true;
    world.stowed_gun.insert(1);
    world.sensed.entry(1).and_modify(|s| {
        s.has_usable_weapon = false;
        s.patrols = true;
    });
    world.weapon_sites.insert(1, 555);
    world.fire_ends_turn = true;
    // Ствол переложен в той же ветке атаки, и «прицелен» переспрашивается у мира (`aimed_at`).
    world.aimed_bodies.insert(9);
    let mut side = AiSide::new(2);
    play_turn(&mut side, &mut world);
    assert_eq!(world.fired_with, vec![(1, "gun")]);
    assert!(
        !matches!(
            side.node_of(1),
            Some(Node::Patrol(ref node)) if matches!(node.state(), PatrolState::WeaponSearch | PatrolState::WeaponTake)
        ),
        "вооружённый гейтом патруль оружие не ищет"
    );
}

/// Ни ствола, ни гранаты: гейт отказал дважды — поиск оружия, как у движка (`state = 2`).
#[test]
fn a_body_with_neither_gun_nor_grenade_still_hunts_for_a_weapon() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.models_inventory = true;
    world
        .sensed
        .entry(1)
        .and_modify(|s| s.has_usable_weapon = false);
    let mut side = AiSide::new(2);
    side.tick(&mut world);
    assert!(world.fired_with.is_empty());
    assert!(matches!(
        side.node_of(1),
        Some(Node::Fixed(ref node)) if node.state() == State::WeaponSearch
    ));
}

/// `Patrol::thinkAttack` (`sub_5A00D0`) после доворота бросает гранату ПЕРВОЙ, без гейта «зацепит ли кучу».
#[test]
fn a_patrol_body_with_a_grenade_throws_it_first() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.models_inventory = true;
    world.grenade_carriers.insert(1);
    world.fire_ends_turn = true;
    world.sensed.entry(1).and_modify(|s| s.patrols = true);
    let mut side = AiSide::new(2);
    play_turn(&mut side, &mut world);
    assert_eq!(world.fired_with.first(), Some(&(1, "grenade")));
}

/// Бросок не встал — тот же проход берёт ствол (`sub_5B77E0(PatrolWeaponComparator)`) и стреляет.
#[test]
fn a_refused_patrol_throw_falls_back_to_the_gun() {
    let mut world = FakeWorld::armed_and_aimed(&[1], 9);
    world.models_inventory = true;
    world.grenade_carriers.insert(1);
    world.refuse_throw = true;
    world.fire_ends_turn = true;
    world.aimed_bodies.insert(9);
    world.sensed.entry(1).and_modify(|s| s.patrols = true);
    let mut side = AiSide::new(2);
    play_turn(&mut side, &mut world);
    assert_eq!(world.fired_with, vec![(1, "gun")]);
}
