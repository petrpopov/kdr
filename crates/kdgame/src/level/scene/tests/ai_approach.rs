//! «подойдем поближе» ходячих классов и отказ выстрела телом на линии — лог 2026-10-14: полицейский china_town ходил туда-сюда и сдавал ход с 51 ОД, потому что подход гейтился «клетка цели достижима», а её занимает сама цель.

use super::*;
use crate::level::scene::ai_bridge::ApproachPlan;

/// Враг `patrol` на h_house, который ВИДИТ игрока с расстояния нескольких клеток: стенд для плана подхода.
fn patrol_seeing_the_player(scene: &mut GameScene) -> (usize, usize) {
    let player = scene
        .bodies()
        .find(|(_, placement)| turn::side_of_team(&placement.team) == Some(turn::Side::Player))
        .map(|(number, _)| number)
        .expect("h_house places a player body");
    let enemy = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
                && !placement.is_vehicle
                && placement.movement.is_some()
                && placement.behaviour == ai_table::Behaviour::Patrol
        })
        .map(|(number, _)| number)
        .expect("h_house seats patrol-row controllers at load");
    let sealed = scene.world.sealed_grid.clone().expect("h_house has a grid");
    let occupancy = scene.occupancy_by_hex();
    let field = PassField::compute(&sealed, scene.body(player).hex, occupant_lookup(&occupancy));
    let player_hex = scene.body(player).hex;
    let candidates: Vec<usize> = (0..sealed.hexes.len())
        .filter(|&hex| {
            field
                .distance(hex)
                .is_some_and(|distance| (6..=10).contains(&distance))
                && occupancy.get(hex).copied().flatten().is_none()
        })
        .collect();
    for hex in candidates {
        assert!(scene.debug_teleport_body(enemy, hex));
        let Some(wanted) = scene.ai_facing_to_hex(enemy, player_hex) else {
            continue;
        };
        scene.body_mut(enemy).facing_degrees = wanted.to_degrees();
        if scene.ai_target_for(enemy) == Some(player) {
            return (enemy, player);
        }
    }
    panic!("no cell 6..10 hexes off the player on h_house lets a patrol body see the player");
}

/// План подхода идёт к клетке упора волны в видимого врага и режется пополам — а прежний гейт «клетка цели достижима» на ту же расстановку отвечал «нет»: клетку цели занимает цель.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_patrol_that_sees_its_target_plans_half_the_way_to_the_cell_beside_it() {
    install_triggerless_campaign();
    let mut scene = real_h_house();
    let (enemy, player) = patrol_seeing_the_player(&mut scene);
    let player_hex = scene.body(player).hex;
    assert!(
        !scene.ai_hex_reachable(enemy, player_hex),
        "the flood never enters a cell its occupant stands on -- the old gate was always false"
    );

    let sealed = scene.world.sealed_grid.clone().expect("h_house has a grid");
    let occupancy = scene.occupancy_by_hex();
    let field = PassField::compute(&sealed, scene.body(enemy).hex, occupant_lookup(&occupancy));
    let beside = field
        .blocker(u32::try_from(player).expect("body number fits"))
        .expect("the flood reaches the player as a blocker")
        .from;
    let full = field
        .path_to(&sealed, beside)
        .expect("a route to the cell beside the player");
    let ApproachPlan::Enemy(path) = scene.ai_approach_plan(enemy) else {
        panic!("a visible, reachable enemy must give the enemy branch");
    };
    assert_eq!(
        path,
        ai_node::half_route(&full),
        "half of the route to the blocker cell"
    );
    assert!(!path.is_empty());
    assert!(
        scene.sense(enemy).approach_route,
        "the attack chain must be allowed to approach"
    );
}

/// Тело на линии огня (не враждебное стрелку) отказывает выстрел — и ИИ узнаёт это как отказ ЛИНИИ, как у стены: у движка это та же первая пуля очереди, прерывание `1`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shot_refused_by_a_friendly_body_on_the_line_is_remembered_as_a_line_refusal() {
    let mut scene = real_h_house();
    let shooter = scene
        .body_numbers()
        .find(|&number| {
            let placement = scene.body(number);
            turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
                && !placement.is_vehicle
                && GameScene::body_weapon(placement, &scene.level.item_tables)
                    .is_some_and(|(_, ammo)| ammo.is_some())
        })
        .expect("h_house places an armed enemy");
    let target = scene
        .bodies()
        .find(|(_, placement)| turn::side_of_team(&placement.team) == Some(turn::Side::Player))
        .map(|(number, _)| number)
        .expect("h_house places the player");
    let blocker = scene
        .body_numbers()
        .find(|&number| {
            number != shooter
                && number != target
                && turn::side_of_team(&scene.body(number).team) == Some(turn::Side::Enemy)
        })
        .expect("h_house places a second enemy body");
    if let Some((slot, _)) =
        carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables)
    {
        assert!(carried::set_rounds(
            &mut scene.body_mut(shooter).inventory,
            slot,
            100
        ));
    }
    // Все трое в небе: геометрия уровня не вмешивается, свой стоит РОВНО на линии.
    let at = scene.body(shooter).position;
    let sky = at[2] + 50.0;
    scene.body_mut(shooter).position = [at[0], at[1], sky];
    scene.body_mut(target).position = [at[0] + 6.0, at[1], sky];
    scene.body_mut(blocker).position = [at[0] + 3.0, at[1], sky];
    scene.body_mut(shooter).current_mp = Some(500);
    assert!(!scene.ai_line_refused(shooter, target));

    assert!(
        !scene.fire_between(shooter, target),
        "an ally on the line refuses the burst"
    );
    assert!(
        scene.ai_line_refused(shooter, target),
        "the refusal must reach the AI as a line refusal (interrupt 1), not as a factory refusal"
    );
    assert!(!scene.ai_can_fire(shooter, target));
}

/// Ответ «есть ли маршрут подхода» без построения маршрутов (`ai_approach_has_route`, его кормит `sense`) совпадает с полным планом у каждого тела карты.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_cheap_approach_answer_matches_the_full_plan_for_every_body() {
    install_triggerless_campaign();
    let scene = real_h_house();
    let sealed = scene.world.sealed_grid.clone().expect("h_house has a grid");
    let mut checked = 0;
    for body in scene.body_numbers().collect::<Vec<_>>() {
        let mover = scene.body(body);
        let occupancy = scene.occupancy_for_mover(body);
        let field = scene.walker_pass_field(body, &sealed, mover.hex, &occupancy);
        let seen = scene.ai_visible_hostiles(body).unwrap_or_default();
        assert_eq!(
            scene.ai_approach_has_route(body, &field, seen),
            scene.ai_approach_plan(body).has_route(),
            "body {body}"
        );
        checked += 1;
    }
    assert!(checked > 10);
}

/// Кеш волн ([`WaveCache`]) отдаёт ровно ту волну, что дала бы свежая заливка, и не отдаёт устаревшую: после шага любого тела и после правки рёбер сетки поле считается заново.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_wave_cache_matches_a_fresh_flood_and_forgets_after_the_world_changes() {
    install_triggerless_campaign();
    let mut scene = real_h_house();
    let bodies: Vec<usize> = scene.body_numbers().collect();
    let fresh = |scene: &GameScene, body: usize| {
        let sealed = scene.world.sealed_grid.clone().expect("h_house has a grid");
        let occupancy = scene.occupancy_for_mover(body);
        scene.walker_pass_field(body, &sealed, scene.body(body).hex, &occupancy)
    };
    let mover = bodies[0];
    let first = scene
        .mover_wave(mover, scene.body(mover).hex)
        .expect("grid");
    let again = scene
        .mover_wave(mover, scene.body(mover).hex)
        .expect("grid");
    assert!(
        std::sync::Arc::ptr_eq(&first, &again),
        "the same world is a hit"
    );
    assert_eq!(*first, fresh(&scene, mover));

    // Шаг другого тела меняет занятость: поле пересчитано и совпадает со свежим.
    let other = bodies[1];
    let reach = fresh(&scene, mover);
    let occupancy = scene.occupancy_by_hex();
    let free = (0..occupancy.len())
        .find(|&hex| occupancy[hex].is_none() && reach.distance(hex).is_some_and(|d| d > 2))
        .expect("a free reachable hex");
    assert!(scene.debug_teleport_body(other, free));
    let moved = scene
        .mover_wave(mover, scene.body(mover).hex)
        .expect("grid");
    assert!(!std::sync::Arc::ptr_eq(&first, &moved));
    assert_eq!(*moved, fresh(&scene, mover));

    // Правка рёбер (дверь) обязана сбросить кеш, даже когда тела стоят на месте.
    let before = scene
        .mover_wave(mover, scene.body(mover).hex)
        .expect("grid");
    let wall = free;
    scene
        .world
        .sealed_grid
        .as_mut()
        .expect("grid")
        .door_edges_mut()
        .hexes[wall]
        .costs = [100; crate::logic::grid::EDGES];
    let after = scene
        .mover_wave(mover, scene.body(mover).hex)
        .expect("grid");
    assert!(!std::sync::Arc::ptr_eq(&before, &after));
    assert_eq!(*after, fresh(&scene, mover));
}
