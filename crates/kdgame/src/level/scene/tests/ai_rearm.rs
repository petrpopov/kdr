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

/// Режим огня бросается ПЕРЕД выстрелом (`sub_5B6CA0` → `sub_5B71A0`), поэтому «хватит ли ОД» у трёх человеческих классов смотрит самый дешёвый режим броска, а не режим расстановки. Полицейский china_town стоял в прицельном (36 ОД) с 29 ОД: порт считал его неспособным стрелять, и до броска, давшего бы очередь (24), дело не доходило никогда.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_body_short_of_mp_for_its_current_mode_still_reads_able_to_fire() {
    let mut scene = real_level("redhot");
    let (body, target) = {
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
        // Вопрос «хватит ли ОД» от цели не зависит; цель — любое другое тело, не машина (у той своя дальность).
        let target = scene
            .bodies()
            .find(|(number, placement)| *number != body && !placement.is_vehicle)
            .map(|(number, _)| number)
            .expect("redhot places a second person");
        (body, target)
    };
    let (aimed_cost, cheapest) = {
        let placement = scene.body(body);
        let (weapon, _) = GameScene::body_weapon(placement, &scene.level.item_tables)
            .expect("the gun is in hands");
        let costs = [
            crate::logic::shot::mp_cost(
                weapon,
                crate::logic::accuracy::FireMode::Aimed,
                &scene.level.unit_inv_extra(),
            ),
            crate::logic::shot::mp_cost(
                weapon,
                crate::logic::accuracy::FireMode::Snapshot,
                &scene.level.unit_inv_extra(),
            ),
            crate::logic::shot::mp_cost(
                weapon,
                crate::logic::accuracy::FireMode::Autoshot,
                &scene.level.unit_inv_extra(),
            ),
        ];
        (costs[0], *costs.iter().min().expect("three modes"))
    };
    assert!(
        cheapest < aimed_cost,
        "precondition: the aimed shot is the dearest"
    );
    let placement = scene.try_body_mut(body).expect("the body exists");
    placement.behaviour = ai_table::Behaviour::Patrol;
    placement.fire_mode = crate::logic::accuracy::FireMode::Aimed;
    placement.current_mp = Some(cheapest);
    assert!(
        scene.ai_can_fire(body, target),
        "ОД хватает на самый дешёвый режим броска — выстрел возможен"
    );
    scene
        .try_body_mut(body)
        .expect("the body exists")
        .current_mp = Some(cheapest - 1);
    assert!(
        !scene.ai_can_fire(body, target),
        "не хватает ни на один режим — выстрела нет при любом броске"
    );
}
