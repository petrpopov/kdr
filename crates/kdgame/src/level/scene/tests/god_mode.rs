//! Тесты сцены: чит-режим «бога» и чит ОД на технике под управлением отряда (порт-онли).

use super::*;
use crate::logic::health::Health;

/// Ничейная машина h_house с бойцом отряда в экипаже — как танк suburb из лога владельца: строка `team` машины `none`, сторона в слове реестра — от севшего.
fn crewed_vehicle(scene: &mut GameScene) -> (usize, usize) {
    let vehicle = a_vehicle_of(scene).expect("на h_house стоят patrol_drone");
    scene.body_mut(vehicle).carrier_capacity = 6;
    scene.body_mut(vehicle).team = "none".to_owned();
    scene
        .world
        .entities
        .set_team(vehicle, registry::TEAM_CREATED);
    let ours = squad_body(scene);
    assert!(scene.board_carrier(vehicle, ours), "боец не сел в машину");
    // Пассажир стоит там же, где машина: взрыв у неё бьёт по обоим (как в логе).
    scene.body_mut(ours).position = scene.body(vehicle).position;
    scene.body_mut(vehicle).health = Some(Health::full(60));
    scene.body_mut(ours).health = Some(Health::full(60));
    (vehicle, ours)
}

/// Любое другое живое тело — «метатель» взрыва.
fn thrower(scene: &GameScene, not: &[usize]) -> usize {
    scene
        .bodies()
        .find(|(number, placement)| !not.contains(number) && placement.health.is_some())
        .map(|(number, _)| number)
        .expect("на карте есть третье живое тело")
}

/// Лог владельца (suburb): god включён, Артур сидит в mortar_tank (`team="none"`), три снаряда добивают танк, и Артур гибнет вместе с ним — зажим стоял только на пуле. Теперь взрыв не убивает ни машину с экипажем отряда, ни бойца; без чита тот же взрыв убивает обоих.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn god_shields_the_squad_and_its_crewed_vehicle_from_a_blast() {
    let mut scene = real_h_house();
    quiet_after_load();
    let (vehicle, ours) = crewed_vehicle(&mut scene);
    let thrower = thrower(&scene, &[vehicle, ours]);
    assert!(
        scene.under_squad_control(vehicle),
        "машина с бойцом отряда — под управлением отряда"
    );
    assert!(!scene.god_protects(vehicle), "без чита защиты нет");

    scene.debug_god_mode(Some(squad::PLAYER_TEAM), None, true);
    assert!(scene.god_protects(vehicle) && scene.god_protects(ours));
    let at = scene.body(vehicle).position;
    let point = [at[0], at[1], at[2] + 0.5];
    let damage = [(1, 5000.0), (0, 0.0), (0, 0.0)];
    scene.debug_detonate_blast(thrower, point, 4.0, damage);
    for (who, number) in [("машина", vehicle), ("боец", ours)] {
        assert!(!scene.is_gone(number), "{who}: погибли под god");
        assert_eq!(
            scene.body(number).health.map(|health| health.current),
            Some(1),
            "{who}: ОЗ не ниже 1"
        );
    }

    scene.debug_god_mode(Some(squad::PLAYER_TEAM), None, false);
    scene.debug_detonate_blast(thrower, point, 4.0, damage);
    assert!(scene.is_gone(vehicle), "без чита взрыв добивает машину");
    assert!(
        scene.is_gone(ours),
        "без чита экипаж гибнет вместе с машиной"
    );
}

/// Чит `O` (ОД = 999) действует и на машину, которой управляет отряд, хотя её строка `team` — `none`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_mp_cheat_reaches_a_vehicle_crewed_by_the_squad() {
    let mut scene = real_h_house();
    quiet_after_load();
    let (vehicle, ours) = crewed_vehicle(&mut scene);
    scene.body_mut(vehicle).current_mp = Some(5);
    let stranger = scene
        .bodies()
        .find(|(number, placement)| {
            !scene.under_squad_control(*number) && placement.current_mp.is_some()
        })
        .map(|(number, _)| number)
        .expect("на h_house есть чужие с очками хода");
    let stranger_mp = scene.body(stranger).current_mp;

    scene.debug_cheat_squad_mp(CHEAT_MP);
    assert_eq!(
        scene.body(vehicle).current_mp,
        Some(CHEAT_MP),
        "машина отряда без 999"
    );
    assert_eq!(scene.body(ours).current_mp, Some(CHEAT_MP), "боец без 999");
    assert_eq!(
        scene.body(stranger).current_mp,
        stranger_mp,
        "чужих чит не трогает"
    );
}
