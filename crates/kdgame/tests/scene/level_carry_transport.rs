//! YOLO «Машина едет с отрядом», «Взломанные роботы едут с отрядом», «Сохранять машину». Настоящие уровни (`redhot` ⇄ `h_house`), настоящая посадка (`board_carrier`), настоящий взлом (`debug_hack` — тот же путь, что клик режима взлома), настоящий уход через участок перехода (`go_through_exit` — ответ «да» на вопрос конца хода).
//! `{ДИЗ}` у оригинала 1.64 заход высаживает экипаж и сносит всю технику (`sub_5107C0`), роботов — `sub_50BA00`; доремастерный `game.exe` машину с экипажем не сносил (`sub_55A360`). Правила порта — `kdgame::logic::transport_carry`.

use crate::common::game_dir;
use kdgame::core::config::{CARRY_ROBOTS_KEY, CARRY_TRANSPORT_KEY, KEEP_VEHICLES_KEY};
use kdgame::core::yolo;
use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::spawn::load_spawn_table;
use skin_ui::scene::{GpuScene, SceneCmd, SceneNode};
use std::rc::Rc;

/// `redhot` слот 1 ведёт на `h_house`, `h_house` слот 3 — на `redhot` ({ДАН} `levels.txt`, журнал владельца 2026-10-17).
const REDHOT_TO_H_HOUSE: u8 = 1;
const H_HOUSE_TO_REDHOT: u8 = 3;

/// Галки этого потока; снимаются в `Drop`, чтобы упавший тест не протёк в соседний.
struct Flags;

impl Flags {
    fn set(carry: bool, robots: bool, keep: bool) -> Flags {
        yolo::set_thread_flag(CARRY_TRANSPORT_KEY, Some(carry));
        yolo::set_thread_flag(CARRY_ROBOTS_KEY, Some(robots));
        yolo::set_thread_flag(KEEP_VEHICLES_KEY, Some(keep));
        Flags
    }
}

impl Drop for Flags {
    fn drop(&mut self) {
        for key in [CARRY_TRANSPORT_KEY, CARRY_ROBOTS_KEY, KEEP_VEHICLES_KEY] {
            yolo::set_thread_flag(key, None);
        }
    }
}

fn load(level: &str) -> GameScene {
    kdgame::logic::rng::pin_seed(Some(4242));
    GameScene::load_debug(
        Rc::new(Assets::new(game_dir())),
        level,
        &kdgame::level::scene::DebugOptions {
            possess_any: true,
            ..Default::default()
        },
        &kdgame::core::config::SystemConfig::default(),
    )
    .unwrap_or_else(|error| panic!("{level}: {error}"))
}

/// `redhot` с отрядом: загрузка `h_house` и уход через участок к `redhot` (своего отряда у `redhot` нет).
fn redhot_with_squad() -> Box<dyn GpuScene> {
    let mut h_house = load("h_house");
    cross(&mut h_house, H_HOUSE_TO_REDHOT, "redhot")
}

fn scene(node: &mut Box<dyn GpuScene>) -> &mut GameScene {
    node.as_any_mut()
        .downcast_mut::<GameScene>()
        .expect("GameScene")
}

/// Ответ «да» на «выйти на уровень?» через участок `slot`.
fn cross(scene: &mut GameScene, slot: u8, expected: &str) -> Box<dyn GpuScene> {
    match scene.debug_go_through_exit(slot) {
        SceneCmd::Switch(SceneNode::Gpu(mut next)) => {
            assert_eq!(self::scene(&mut next).debug_level_name(), expected);
            next
        }
        _ => panic!("уход через участок {slot} не состоялся"),
    }
}

fn squad_people(scene: &GameScene) -> Vec<usize> {
    scene
        .bodies()
        .filter(|(_, p)| p.team == "player" && !p.is_vehicle && !p.is_gone())
        .map(|(n, _)| n)
        .collect()
}

fn the_car(scene: &GameScene) -> usize {
    scene
        .bodies()
        .find(|(_, p)| p.is_vehicle && !p.is_robot && p.carrier_capacity > 0 && !p.is_gone())
        .map(|(n, _)| n)
        .expect("машина на карте")
}

fn zone(scene: &GameScene, slot: u8) -> Vec<usize> {
    scene
        .debug_exit_hexes()
        .into_iter()
        .find(|(number, _)| *number == slot)
        .map(|(_, hexes)| hexes)
        .expect("участок перехода")
}

/// До двух бойцов садятся в машину.
fn board_two(scene: &mut GameScene, car: usize) -> Vec<usize> {
    let crew: Vec<usize> = squad_people(scene).into_iter().take(2).collect();
    assert!(!crew.is_empty(), "в отряде есть бойцы");
    for &member in &crew {
        assert!(scene.debug_board_carrier(car, member), "посадка #{member}");
    }
    crew
}

/// Поставить машину так, чтобы весь её след лежал на участке `slot`; `false` — участок мал.
fn park_wholly_on(scene: &mut GameScene, car: usize, slot: u8) -> bool {
    for hex in zone(scene, slot) {
        assert!(scene.debug_teleport_body(car, hex));
        if scene.debug_transport_to_carry(Some(slot)).contains(&car) {
            return true;
        }
    }
    false
}

/// Клетка участка, где машина в него не помещается (центр на участке, след — нет).
fn park_sticking_out(scene: &mut GameScene, car: usize, slot: u8) -> bool {
    for hex in zone(scene, slot) {
        assert!(scene.debug_teleport_body(car, hex));
        if !scene.debug_transport_to_carry(Some(slot)).contains(&car) {
            return true;
        }
    }
    false
}

fn count_named(scene: &GameScene, name: &str) -> usize {
    scene
        .bodies()
        .filter(|(_, p)| p.sys_name == name && !p.is_gone())
        .count()
}

#[test]
fn a_crewed_car_wholly_on_the_exit_rides_along_with_the_crew_inside() {
    let _flags = Flags::set(true, false, false);
    let mut start = redhot_with_squad();
    let redhot = scene(&mut start);
    let car = the_car(redhot);
    let name = redhot.body(car).sys_name.clone();
    let crew = board_two(redhot, car);
    assert!(
        park_wholly_on(redhot, car, REDHOT_TO_H_HOUSE),
        "машина помещается на участок"
    );
    let mut next = cross(redhot, REDHOT_TO_H_HOUSE, "h_house");
    let h_house = scene(&mut next);

    assert_eq!(
        h_house.body(car).sys_name,
        name,
        "та же машина, тот же номер"
    );
    let landing = zone(h_house, H_HOUSE_TO_REDHOT);
    assert!(
        landing.contains(&h_house.body(car).hex),
        "машина встала на участок входа"
    );
    for &member in &crew {
        assert_eq!(
            h_house.debug_body_carrier(member),
            Some(car),
            "#{member} приехал внутри"
        );
        assert_eq!(h_house.drawn_body(member), None, "фигура сидящего скрыта");
        assert_eq!(h_house.body(member).hex, h_house.body(car).hex);
    }
    assert_eq!(h_house.debug_crew_count(car), crew.len() as u32);
}

#[test]
fn an_empty_car_on_the_exit_stays_behind() {
    let _flags = Flags::set(true, true, false);
    let mut start = redhot_with_squad();
    let redhot = scene(&mut start);
    let car = the_car(redhot);
    let name = redhot.body(car).sys_name.clone();
    let crew = board_two(redhot, car);
    assert!(park_wholly_on(redhot, car, REDHOT_TO_H_HOUSE));
    assert!(redhot.debug_drop_all_passengers(car), "экипаж вышел");
    assert!(
        !redhot
            .debug_transport_to_carry(Some(REDHOT_TO_H_HOUSE))
            .contains(&car),
        "пустая машина не едет"
    );
    let mut next = cross(redhot, REDHOT_TO_H_HOUSE, "h_house");
    let h_house = scene(&mut next);
    assert_eq!(count_named(h_house, &name), 0, "машина осталась на redhot");
    for member in crew {
        assert_eq!(h_house.debug_body_carrier(member), None);
    }
}

#[test]
fn a_car_sticking_out_of_the_exit_stays_and_its_crew_walks_over() {
    let _flags = Flags::set(true, false, false);
    let mut start = redhot_with_squad();
    let redhot = scene(&mut start);
    let car = the_car(redhot);
    let name = redhot.body(car).sys_name.clone();
    let crew = board_two(redhot, car);
    assert!(
        park_sticking_out(redhot, car, REDHOT_TO_H_HOUSE),
        "есть клетка участка, с которой след машины выступает"
    );
    let mut next = cross(redhot, REDHOT_TO_H_HOUSE, "h_house");
    let h_house = scene(&mut next);
    assert_eq!(count_named(h_house, &name), 0);
    for member in crew {
        assert_eq!(h_house.debug_body_carrier(member), None, "#{member} пешком");
        assert!(h_house.drawn_body(member).is_some(), "и виден");
    }
}

#[test]
fn without_the_option_the_crew_gets_out_and_the_car_stays_like_in_the_original() {
    let _flags = Flags::set(false, false, false);
    let mut start = redhot_with_squad();
    let redhot = scene(&mut start);
    let car = the_car(redhot);
    let name = redhot.body(car).sys_name.clone();
    let crew = board_two(redhot, car);
    let zone = zone(redhot, REDHOT_TO_H_HOUSE);
    assert!(redhot.debug_teleport_body(car, zone[0]));
    assert!(redhot
        .debug_transport_to_carry(Some(REDHOT_TO_H_HOUSE))
        .is_empty());
    let mut next = cross(redhot, REDHOT_TO_H_HOUSE, "h_house");
    let h_house = scene(&mut next);
    assert_eq!(count_named(h_house, &name), 0);
    for member in crew {
        assert_eq!(h_house.debug_body_carrier(member), None);
    }
}

/// Баг владельца 2026-10-17 №9: приехавшая машина навсегда получала сторону отряда, и пустая, вне участка, запирала отряд на карте.
#[test]
fn after_the_crew_gets_out_the_car_no_longer_holds_the_squad_on_the_map() {
    let _flags = Flags::set(true, false, false);
    let mut start = redhot_with_squad();
    let redhot = scene(&mut start);
    let car = the_car(redhot);
    board_two(redhot, car);
    assert!(park_wholly_on(redhot, car, REDHOT_TO_H_HOUSE));
    let mut next = cross(redhot, REDHOT_TO_H_HOUSE, "h_house");
    let h_house = scene(&mut next);
    assert!(h_house.debug_drop_all_passengers(car), "экипаж вышел");
    // Весь отряд на участок к redhot, машина остаётся где стоит (участок входа — другой).
    let exit = zone(h_house, H_HOUSE_TO_REDHOT);
    let people = squad_people(h_house);
    assert!(people.len() <= exit.len());
    for (member, hex) in people.into_iter().zip(exit) {
        assert!(h_house.debug_teleport_body(member, hex));
    }
    let far = zone(h_house, 1)[0];
    assert!(h_house.debug_teleport_body(car, far));
    assert_eq!(
        h_house.debug_party_exit().map(|(slot, _)| slot),
        Some(H_HOUSE_TO_REDHOT),
        "пустая машина вне участка уходу не мешает"
    );
}

#[test]
fn the_crew_dies_with_a_carried_car() {
    let _flags = Flags::set(true, false, false);
    let mut start = redhot_with_squad();
    let redhot = scene(&mut start);
    let car = the_car(redhot);
    let crew = board_two(redhot, car);
    assert!(park_wholly_on(redhot, car, REDHOT_TO_H_HOUSE));
    let mut next = cross(redhot, REDHOT_TO_H_HOUSE, "h_house");
    let h_house = scene(&mut next);
    h_house.debug_kill_body(car, None);
    assert!(h_house.is_gone(car));
    for member in crew {
        assert!(h_house.is_gone(member), "#{member} погиб вместе с машиной");
    }
}

/// Машина увезена с redhot и привезена обратно: дом не ставит вторую.
#[test]
fn a_car_brought_back_home_is_not_doubled() {
    let _flags = Flags::set(true, false, false);
    let mut start = redhot_with_squad();
    let redhot = scene(&mut start);
    let car = the_car(redhot);
    let name = redhot.body(car).sys_name.clone();
    let before = count_named(redhot, &name);
    let crew = board_two(redhot, car);
    assert!(park_wholly_on(redhot, car, REDHOT_TO_H_HOUSE));
    let mut next = cross(redhot, REDHOT_TO_H_HOUSE, "h_house");
    let h_house = scene(&mut next);
    assert!(park_wholly_on(h_house, car, H_HOUSE_TO_REDHOT));
    let mut back = cross(h_house, H_HOUSE_TO_REDHOT, "redhot");
    let redhot = scene(&mut back);
    assert_eq!(
        count_named(redhot, &name),
        before,
        "машин столько же, сколько было"
    );
    assert!(!redhot.is_gone(car), "и одна из них — наша, с экипажем");
    assert_eq!(redhot.debug_crew_count(car), crew.len() as u32);
}

/// «Сохранять машину»: брошенная машина ждёт там, где её оставили.
#[test]
fn with_keep_vehicles_an_abandoned_car_waits_where_it_was_left() {
    let _flags = Flags::set(false, false, true);
    let mut start = redhot_with_squad();
    let redhot = scene(&mut start);
    let car = the_car(redhot);
    let name = redhot.body(car).sys_name.clone();
    let before = count_named(redhot, &name);
    board_two(redhot, car);
    // Отогнать машину на другой участок (свободная клетка заведомо есть) и выйти.
    let spot = zone(redhot, REDHOT_TO_H_HOUSE)[0];
    assert!(redhot.debug_teleport_body(car, spot));
    assert!(redhot.debug_drop_all_passengers(car));
    let mut next = cross(redhot, REDHOT_TO_H_HOUSE, "h_house");
    let h_house = scene(&mut next);
    let mut back = cross(h_house, H_HOUSE_TO_REDHOT, "redhot");
    let redhot = scene(&mut back);
    assert_eq!(count_named(redhot, &name), before, "машина не задвоилась");
    assert!(
        redhot
            .bodies()
            .any(|(_, p)| p.sys_name == name && !p.is_gone() && p.hex == spot),
        "машина стоит там, где её бросили"
    );
}

/// Без «сохранять машину» брошенная машина возвращается на стоянку (как у оригинала): одна, не на месте брошенной.
#[test]
fn without_keep_vehicles_an_abandoned_car_is_back_on_its_stand() {
    let _flags = Flags::set(false, false, false);
    let mut start = redhot_with_squad();
    let redhot = scene(&mut start);
    let car = the_car(redhot);
    let name = redhot.body(car).sys_name.clone();
    let before = count_named(redhot, &name);
    board_two(redhot, car);
    let spot = zone(redhot, REDHOT_TO_H_HOUSE)[0];
    assert!(redhot.debug_teleport_body(car, spot));
    assert!(redhot.debug_drop_all_passengers(car));
    let mut next = cross(redhot, REDHOT_TO_H_HOUSE, "h_house");
    let h_house = scene(&mut next);
    let mut back = cross(h_house, H_HOUSE_TO_REDHOT, "redhot");
    let redhot = scene(&mut back);
    assert_eq!(count_named(redhot, &name), before);
    assert!(
        !redhot
            .bodies()
            .any(|(_, p)| p.sys_name == name && !p.is_gone() && p.hex == spot),
        "на месте брошенной её нет"
    );
}

/// Хакер и одноклеточный чужой робот h_house; взлом проходит (мудрость 500 даёт шанс 1.0).
fn hack_a_robot(scene: &mut GameScene) -> usize {
    let hacker = scene
        .bodies()
        .find(|(_, p)| p.team == "player" && p.movement.is_some())
        .map(|(n, _)| n)
        .expect("игрок");
    let robot = scene
        .bodies()
        .find(|(_, p)| p.is_robot && p.team != "player" && p.footprint_rings == 0)
        .map(|(n, _)| n)
        .expect("одноклеточный робот h_house");
    scene.debug_pin_combat_mode(Some(false));
    assert!(scene.debug_select(hacker));
    scene.body_mut(hacker).wisdom = 500;
    assert!(scene.debug_stand_beside(hacker, robot));
    assert!(scene.debug_hack(robot));
    robot
}

#[test]
fn a_hacked_robot_on_the_exit_rides_along_when_its_option_is_on() {
    let _flags = Flags::set(false, true, false);
    let mut h_house = load("h_house");
    let robot = hack_a_robot(&mut h_house);
    let (name, health) = (
        h_house.body(robot).sys_name.clone(),
        h_house.body(robot).health.map(|h| h.current),
    );
    let exit = zone(&h_house, H_HOUSE_TO_REDHOT);
    assert!(h_house.debug_teleport_body(robot, exit[0]));
    assert_eq!(
        h_house.debug_transport_to_carry(Some(H_HOUSE_TO_REDHOT)),
        vec![robot]
    );
    let mut next = cross(&mut h_house, H_HOUSE_TO_REDHOT, "redhot");
    let redhot = scene(&mut next);
    let body = redhot.body(robot);
    assert!(!body.is_gone(), "тот же номер, то же тело");
    assert_eq!((body.sys_name.clone(), body.is_robot), (name, true));
    assert_eq!(body.health.map(|h| h.current), health, "здоровье переехало");
    assert!(zone(redhot, REDHOT_TO_H_HOUSE).contains(&body.hex));
    assert_eq!(redhot.debug_hack_vehicle_roster(), &[robot]);
}

/// Баги владельца 2026-10-17 №1 и №2: робот, оставленный где-то на карте, не едет; галка машин роботов не везёт.
#[test]
fn a_hacked_robot_off_the_exit_or_without_its_option_stays_behind() {
    for (carry, robots) in [(false, true), (true, false)] {
        let _flags = Flags::set(carry, robots, false);
        let mut h_house = load("h_house");
        let robot = hack_a_robot(&mut h_house);
        if !robots {
            let exit = zone(&h_house, H_HOUSE_TO_REDHOT);
            assert!(h_house.debug_teleport_body(robot, exit[0]));
        }
        assert!(
            h_house
                .debug_transport_to_carry(Some(H_HOUSE_TO_REDHOT))
                .is_empty(),
            "carry={carry} robots={robots}"
        );
        let mut next = cross(&mut h_house, H_HOUSE_TO_REDHOT, "redhot");
        let redhot = scene(&mut next);
        assert!(redhot.debug_hack_vehicle_roster().is_empty());
    }
}

#[test]
fn a_scripted_transition_within_an_episode_does_not_carry_equipment() {
    use kdgame::logic::pol::world::ScriptWorld;
    use std::time::Duration;

    let _flags = Flags::set(true, true, false);
    let mut start = redhot_with_squad();
    let redhot = scene(&mut start);
    let car = the_car(redhot);
    let car_name = redhot.body(car).sys_name.clone();
    let crew = board_two(redhot, car);
    assert!(park_wholly_on(redhot, car, REDHOT_TO_H_HOUSE));
    let free_hex = zone(redhot, REDHOT_TO_H_HOUSE)
        .into_iter()
        .find(|&hex| redhot.debug_occupant_of_hex(hex).is_none())
        .expect("свободная клетка выхода");
    let drone = stage_crossing_body(redhot, "redhot", "patrol_drone", "player", free_hex);
    let eligible = redhot.debug_transport_to_carry(Some(REDHOT_TO_H_HOUSE));
    assert!(eligible.contains(&car) && eligible.contains(&drone));

    runtime::install(PolRuntime::from_sources(Vec::new()));
    redhot.request_level("h_house");
    let SceneCmd::Switch(SceneNode::Gpu(mut arrival)) =
        redhot.tick(Duration::from_millis(50), &mut kdgame::testkit::ctx())
    else {
        panic!("level(h_house) не сменил карту");
    };
    let h_house = scene(&mut arrival);
    assert_eq!(h_house.debug_level_name(), "h_house");
    assert_eq!(count_named(h_house, &car_name), 0, "машина не приехала");
    assert!(!h_house
        .bodies()
        .any(|(_, body)| body.is_robot && body.team == "player" && !body.is_gone()));
    for passenger in crew {
        assert_eq!(h_house.debug_body_carrier(passenger), None);
        assert!(
            h_house.drawn_body(passenger).is_some(),
            "экипаж приехал пешком"
        );
    }
}

/// Расстановка для проверки смены эпизода: берём прототипы из поставки, но начинаем
/// сразу на выходе. Сторона отряда у дрона — состояние ПОСЛЕ взлома.
fn stage_crossing_body(
    scene: &mut GameScene,
    source: &str,
    name: &str,
    team: &str,
    hex: usize,
) -> usize {
    let assets = Assets::new(game_dir());
    let mut row = load_spawn_table(&assets, source)
        .expect("поставочная расстановка")
        .entries
        .into_iter()
        .find(|row| row.people == name)
        .expect("поставочный прототип");
    row.phase.clear();
    row.quantity = 1;
    row.team = team.into();
    let regions: Vec<_> = scene
        .debug_grid()
        .expect("сетка")
        .properties
        .iter()
        .filter(|p| !p.region_name.is_empty())
        .map(|p| p.region_name.clone())
        .collect();
    for region in regions {
        row.zone = region;
        let number = scene.debug_spawn_row(row.clone(), hex);
        if number != 0 {
            return number;
        }
    }
    panic!("не удалось поставить {name}");
}

#[test]
fn crossing_an_episode_boundary_leaves_the_equipment_behind() {
    use std::time::Duration;
    use winit::keyboard::KeyCode;

    let _flags = Flags::set(true, true, false);
    for (from, slot, to, with_car) in [
        ("cityhall", 4, "lift", false),
        ("gigamarket", 6, "hall", true),
        // Прямой выход из промежуточной карты: в сюжете вместо него
        // отряд уводит movie(episode4,dock), где переноса уже нет.
        ("spaceport_temp", 2, "dock", false),
    ] {
        runtime::install(PolRuntime::from_sources(vec![(
            "__sys.act".to_owned(),
            b"strigger go_highcity = context(lift_temp,0) : movie(episode2,lift).
              strigger go_skycity = context(hall_temp,0) : movie(episode3,hall).
"
            .to_vec(),
        )]));
        let mut start = load(from);
        for number in start.body_numbers().collect::<Vec<_>>() {
            start.debug_disappear_body(number);
        }
        let cells = zone(&start, slot);
        let car = with_car.then(|| {
            let car = stage_crossing_body(&mut start, "redhot", "car_01", "none", cells[0]);
            let driver = stage_crossing_body(&mut start, "redhot", "jerom", "player", cells[1]);
            assert!(start.debug_board_carrier(car, driver));
            assert!(park_wholly_on(&mut start, car, slot));
            car
        });
        let free = |scene: &GameScene| {
            *cells
                .iter()
                .find(|&&hex| scene.debug_occupant_of_hex(hex).is_none())
                .expect("свободный гекс выхода")
        };
        let hex = free(&start);
        stage_crossing_body(&mut start, "h_house", "player", "player", hex);
        let hex = free(&start);
        let drone = stage_crossing_body(&mut start, "redhot", "patrol_drone", "player", hex);
        let candidates = start.debug_transport_to_carry(Some(slot));
        assert!(candidates.contains(&drone), "дрон готов к переносу: {from}");
        if let Some(car) = car {
            assert!(
                candidates.contains(&car),
                "машина готова к переносу: {from}"
            );
        }
        assert_eq!(start.debug_party_exit().map(|(slot, _)| slot), Some(slot));

        let mut command = start.debug_go_through_exit(slot);
        if start.debug_movie_playing() {
            kdgame::testkit::press_key(&mut start, KeyCode::Escape);
            command = start.tick(Duration::from_millis(50), &mut kdgame::testkit::ctx());
        }
        let SceneCmd::Switch(SceneNode::Gpu(mut arrival)) = command else {
            panic!("не состоялся переход {from} → {to}");
        };
        let next = scene(&mut arrival);
        assert_eq!(next.debug_level_name(), to);
        assert!(
            !next
                .bodies()
                .any(|(_, body)| body.team == "player" && body.is_robot && !body.is_gone()),
            "дрон не должен ехать: {from} → {to}"
        );
        if let Some(car) = car {
            assert!(
                next.try_body(car)
                    .is_none_or(|body| body.sys_name != "car_01" || body.is_gone()),
                "машина не должна ехать: {from} → {to}"
            );
            let (driver, _) = next
                .bodies()
                .find(|(_, body)| body.sys_name == "jerom" && body.team == "player")
                .expect("водитель доехал пешком");
            assert_eq!(next.debug_body_carrier(driver), None);
            assert!(next.drawn_body(driver).is_some());
        }
    }
}

/// Доремастер: машины ездят и без галки (`sub_55A360`), роботы — нет.
#[test]
fn the_preremaster_carries_cars_without_the_option() {
    let Some(root) = crate::common::pc18_dir() else {
        return;
    };
    let _flags = Flags::set(false, false, false);
    kdgame::logic::rng::pin_seed(Some(4242));
    let mut h_house = GameScene::load_debug(
        Rc::new(Assets::new(root)),
        "h_house",
        &kdgame::level::scene::DebugOptions {
            possess_any: true,
            ..Default::default()
        },
        &kdgame::core::config::SystemConfig::default(),
    )
    .expect("h_house 1.8");
    let mut next = cross(&mut h_house, H_HOUSE_TO_REDHOT, "redhot");
    let redhot = scene(&mut next);
    let car = the_car(redhot);
    let crew = board_two(redhot, car);
    assert!(
        park_wholly_on(redhot, car, REDHOT_TO_H_HOUSE),
        "машина с бойцом на участке едет без галки"
    );
    let mut back = cross(redhot, REDHOT_TO_H_HOUSE, "h_house");
    let h_house = scene(&mut back);
    assert!(!h_house.is_gone(car), "машина приехала");
    for member in crew {
        assert_eq!(
            h_house.debug_body_carrier(member),
            Some(car),
            "экипаж внутри"
        );
    }
}

fn reopen(save: &kdgame::logic::saves::SaveData) -> GameScene {
    use kdgame::level::scene::{DebugOptions, LevelSource, LoadRequest};
    GameScene::open(
        Rc::new(Assets::new(game_dir())),
        LoadRequest::new(LevelSource::Save(save))
            .debug(&DebugOptions::default())
            .config(&kdgame::core::config::SystemConfig::default())
            .progress(&mut |_tick| {}),
    )
    .expect("загрузка сейва")
}

/// Сейв с экипажем в увезённой машине: после загрузки бойцы внутри и не видны, память машин цела.
#[test]
fn a_save_keeps_the_crew_inside_and_the_vehicle_memory() {
    let _flags = Flags::set(true, false, false);
    let mut start = redhot_with_squad();
    let redhot = scene(&mut start);
    let car = the_car(redhot);
    let crew = board_two(redhot, car);
    assert!(park_wholly_on(redhot, car, REDHOT_TO_H_HOUSE));
    let mut next = cross(redhot, REDHOT_TO_H_HOUSE, "h_house");
    let save = scene(&mut next).snapshot().expect("снимок");
    assert!(
        save.vehicles
            .as_ref()
            .is_some_and(|memory| !memory.cars.is_empty()),
        "память машин в сейве"
    );
    drop(next);
    kdgame::logic::vehicle_memory::reset_for_new_game();
    let loaded = reopen(&save);
    for member in crew {
        assert_eq!(loaded.debug_body_carrier(member), Some(car));
        assert_eq!(loaded.drawn_body(member), None, "сидящий не стоит фигурой");
    }
    assert_eq!(
        kdgame::logic::vehicle_memory::snapshot(),
        save.vehicles.clone().expect("кусок"),
        "память машин восстановлена"
    );
}

/// Сейв прежней сборки (без куска памяти машин) с пустой машиной на стороне отряда — ошибка, из-за которой владелец не мог уйти с карты: загрузка возвращает машину ничьей.
#[test]
fn an_old_save_with_an_empty_squad_car_gets_the_car_back_to_nobody() {
    use kdgame::logic::registry;
    let _flags = Flags::set(true, false, false);
    let mut start = redhot_with_squad();
    let redhot = scene(&mut start);
    let car = the_car(redhot);
    let mut save = redhot.snapshot().expect("снимок");
    save.vehicles = None;
    let body = save
        .entities
        .as_mut()
        .expect("тела")
        .iter_mut()
        .find(|body| body.number == car)
        .expect("машина в сейве");
    body.word = (body.word & !0xFF) | u32::from(registry::TEAM_PLAYER_SQUAD);
    drop(start);
    let loaded = reopen(&save);
    assert_eq!(
        loaded.entities().entry(car).expect("машина").word().team(),
        registry::TEAM_CREATED,
        "пустая машина снова ничья"
    );
}
