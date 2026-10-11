//! Гейт вооружения ИИ на настоящей сцене: ствол из рюкзака в руки (`sub_5B77E0`) и аптечка, которой у техники нет (`sub_5B8840`).

use super::*;
use crate::logic::ai_inv::WeaponComparator;
use crate::logic::ai_turn::AiWorld;
use crate::logic::carried::Carried;
use crate::logic::death::Group;

/// Аптечка на полу у ног тела.
fn drop_medikit_at(scene: &mut GameScene, body: usize) {
    let at = scene.body(body).position;
    scene.debug_add_world_drop(
        Carried::Medikit {
            equipment: "standart_medikit".to_owned(),
            charge: Some(12),
        },
        at,
    );
}

/// `sub_5B8840` (точка аптечки) зовут только `FixedEnemyNode::thinkBase` (`sub_59D950`) и `AssaultEnemyNode::thinkFixed` (`sub_5A6650`) — граф вызовов корпуса; у обработчиков техники вызова нет. Дрон china_town шёл за аптечкой и тратил на это ход.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_machine_never_sees_a_medikit_site_and_a_person_does() {
    let mut scene = real_level("redhot");
    let machine = scene
        .bodies()
        .find(|(_, placement)| placement.is_vehicle && placement.tech_weapon.is_some())
        .map(|(number, _)| number)
        .expect("redhot places an armed machine");
    let person = scene
        .bodies()
        .find(|(_, placement)| {
            !placement.is_vehicle
                && turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
                && placement
                    .inventory
                    .iter_items()
                    .filter(|(_, item)| matches!(item, Carried::Medikit { .. }))
                    .count()
                    < 2
        })
        .map(|(number, _)| number)
        .expect("redhot places an enemy person carrying fewer than two medikits");
    drop_medikit_at(&mut scene, machine);
    drop_medikit_at(&mut scene, person);

    assert_eq!(
        AiWorld::sense(&scene, machine).kit_site,
        None,
        "у техники вопроса аптечки нет"
    );
    assert!(
        AiWorld::sense(&scene, person).kit_site.is_some(),
        "человек с меньше чем двумя аптечками видит лежащую"
    );
}

/// `sub_5B77E0`: ствол из рюкзака — в руки, тело снова вооружено. Так полицейский china_town, у которого после самолечения в руках осталась аптечка, а пистолет лежал в рюкзаке, возвращается в бой.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn equip_best_weapon_takes_the_gun_back_from_the_backpack() {
    let mut scene = real_level("redhot");
    let body = scene
        .bodies()
        .find(|(_, placement)| {
            !placement.is_vehicle
                && turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
                && placement
                    .inventory
                    .iter_group(Group::Hands)
                    .any(|(_, item)| matches!(item, Carried::Weapon { .. }))
        })
        .map(|(number, _)| number)
        .expect("redhot places an enemy person with a gun in hands");
    assert!(AiWorld::sense(&scene, body).has_usable_weapon);

    // Как после самолечения: ствол в рюкзаке, в руках аптечка.
    let placement = scene.try_body_mut(body).expect("the body exists");
    let hands = placement
        .inventory
        .iter_group(Group::Hands)
        .map(|(slot, _)| slot)
        .next()
        .expect("a hands slot holds the gun");
    let gun = placement.inventory.take(hands).expect("the gun is taken");
    placement
        .inventory
        .insert(Group::Backpack, gun)
        .expect("the backpack grows");
    placement
        .inventory
        .insert(
            Group::Hands,
            Carried::Medikit {
                equipment: "standart_medikit".to_owned(),
                charge: Some(12),
            },
        )
        .expect("the hands slot is free");
    assert!(
        !AiWorld::sense(&scene, body).has_usable_weapon,
        "precondition: with a medikit in hands the body reads unarmed"
    );

    assert_eq!(
        AiWorld::equip_best_weapon(&mut scene, body, WeaponComparator::Patrol),
        Some(true)
    );
    assert!(
        AiWorld::sense(&scene, body).has_usable_weapon,
        "ствол вернулся в руки"
    );
}
