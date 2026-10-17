//! YOLO `port.yolo.disarmed_driver`: машина ИИ без патронов высаживает водителя ([`crate::logic::dismount`]). Настоящая cityhall фазы 3: ракетный танк `rocket_tank_police` ({ДАН Spawn/cityhall.txt: `pt_p`, `enemy`; tech.txt: `capacity 2`, `shots 23`}).

use super::*;
use crate::core::config::DISARMED_DRIVER_KEY;
use crate::core::yolo;
use crate::logic::ai_turn::AiWorld;

/// Галка функции на поток теста, снимается при выходе.
struct Flag;

impl Flag {
    fn set(on: bool) -> Self {
        yolo::set_thread_flag(DISARMED_DRIVER_KEY, Some(on));
        Flag
    }
}

impl Drop for Flag {
    fn drop(&mut self) {
        yolo::set_thread_flag(DISARMED_DRIVER_KEY, None);
    }
}

/// cityhall фазы 3, бой, танк с пустым боезапасом: (сцена, танк).
fn tank_out_of_ammo() -> (GameScene, usize) {
    install_triggerless_campaign();
    let mut h_house = real_h_house();
    crate::logic::campaign::with(|campaign| campaign.set_phase(3));
    let mut scene = h_house
        .arrive_at_named_level("cityhall", None)
        .expect("cityhall поставляется");
    install_triggerless_campaign();
    let tank = scene
        .bodies()
        .find(|(_, p)| p.sys_name == "rocket_tank_police" && p.health.is_some())
        .map(|(i, _)| i)
        .expect("на cityhall фазы 3 стоит ракетный танк");
    scene.debug_set_tech_ammo(tank, 0);
    assert_eq!(scene.debug_machine_ammo(tank), Some(0));
    scene.world.combat.current = true;
    (scene, tank)
}

/// Отыграть сторону врагов своим деревом до конца хода; возвращается дерево (порядок его детей — кто получил ход).
fn play_enemy_side(scene: &mut GameScene) -> ai_turn::AiSide {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let frame = std::time::Duration::from_millis(16);
    let mut side =
        ai_turn::AiSide::new(i32::try_from(turn::Side::Enemy.code()).expect("a side code fits"));
    side.begin_turn();
    let mut frames = 0;
    loop {
        let ticked = side.tick(scene);
        scene.tick(frame, &mut ctx);
        frames += 1;
        if ticked.done {
            break;
        }
        assert!(frames < 24000, "сторона врагов не доиграла ход");
    }
    side
}

fn planar(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn an_empty_tank_lets_out_one_police_driver_who_gets_an_ai_turn() {
    let _flag = Flag::set(true);
    let (mut scene, tank) = tank_out_of_ammo();
    let tank_team = scene.body(tank).team.clone();
    let before: std::collections::BTreeSet<usize> = scene.body_numbers().collect();

    let side = play_enemy_side(&mut scene);

    let fresh: Vec<usize> = scene
        .body_numbers()
        .filter(|number| !before.contains(number))
        .collect();
    assert_eq!(fresh.len(), 1, "из танка вышел ровно один водитель");
    let driver = fresh[0];
    let body = scene.body(driver);
    assert!(!body.is_vehicle, "водитель — человек");
    assert_eq!(body.subteam, "police", "подкоманда танка (ai.txt pt_p)");
    // {ДАН} ai.txt: `pt_p patroltech police` → `p_p patrol police`.
    assert_eq!(body.label, "p_p");
    assert_eq!(body.behaviour, ai_table::Behaviour::Patrol);
    assert_eq!(body.team, tank_team, "сторона танка");
    let people = PeopleTables::load(&scene.level.assets).expect("people.txt");
    assert_eq!(
        people.people.get(&body.sys_name).map(|person| person.role),
        Some(crate::logic::people::PersonRole::Enemy),
        "рядовой боец, не именной"
    );
    assert!(
        GameScene::body_weapon(body, &scene.level.item_tables).is_some(),
        "водитель вышел с оружием своей строки спавна"
    );
    // Встал у габарита танка, на свою клетку.
    let tank_at = scene.body(tank).position;
    assert!(
        planar(body.position, tank_at) <= 5.0,
        "водитель у танка: {:.1}",
        planar(body.position, tank_at)
    );
    let driver_hex = body.hex;
    let sharing = scene
        .bodies()
        .filter(|(number, p)| *number != driver && !scene.is_gone(*number) && p.hex == driver_hex)
        .count();
    assert_eq!(sharing, 0, "клетка водителя ничья");
    // Водитель вошёл в дерево стороны и получил ход как все.
    assert!(
        side.child_order().contains(&driver),
        "водитель в обычном ходе ИИ: {:?}",
        side.child_order()
    );
    assert!(scene.inflight.dismounted.contains(&tank));
    assert!(!scene.is_gone(tank), "танк цел и стоит на карте");

    // Следующий ход: второго водителя нет, танк сдаёт ход сразу.
    let before_second: std::collections::BTreeSet<usize> = scene.body_numbers().collect();
    play_enemy_side(&mut scene);
    assert_eq!(
        scene
            .body_numbers()
            .filter(|number| !before_second.contains(number))
            .count(),
        0,
        "водитель выходит один раз"
    );
    assert_eq!(scene.debug_machine_ammo(tank), Some(0));
}

#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn without_the_flag_an_empty_tank_lets_nobody_out() {
    let _flag = Flag::set(false);
    let (mut scene, tank) = tank_out_of_ammo();
    let before: std::collections::BTreeSet<usize> = scene.body_numbers().collect();

    play_enemy_side(&mut scene);

    assert_eq!(
        scene
            .body_numbers()
            .filter(|number| !before.contains(number))
            .count(),
        0,
        "как в оригинале: водителя нет"
    );
    assert!(!scene.inflight.dismounted.contains(&tank));
    assert!(!AiWorld::disarmed_machine_stands_down(&mut scene, tank));
}

#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_tank_with_ammunition_or_a_destroyed_one_lets_nobody_out() {
    let _flag = Flag::set(true);
    let (mut scene, tank) = tank_out_of_ammo();
    let before = scene.body_numbers().count();

    scene.debug_set_tech_ammo(tank, 1);
    assert!(!AiWorld::disarmed_machine_stands_down(&mut scene, tank));

    scene.debug_set_tech_ammo(tank, 0);
    scene.body_mut(tank).health = Some(crate::logic::health::Health {
        current: 0,
        max: scene.body(tank).health.map_or(1, |health| health.max),
    });
    assert!(scene.is_gone(tank), "танк уничтожен");
    assert!(!AiWorld::disarmed_machine_stands_down(&mut scene, tank));
    assert_eq!(scene.body_numbers().count(), before, "никто не вышел");
}

#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn an_empty_robot_has_no_driver_and_plays_as_in_the_original() {
    let _flag = Flag::set(true);
    let (mut scene, _tank) = tank_out_of_ammo();
    let spider = scene
        .bodies()
        .find(|(_, p)| p.sys_name == "cyber_spider" && p.health.is_some())
        .map(|(i, _)| i)
        .expect("на cityhall есть паук");
    scene.debug_set_tech_ammo(spider, 0);
    let before = scene.body_numbers().count();

    assert!(!AiWorld::disarmed_machine_stands_down(&mut scene, spider));
    assert_eq!(scene.body_numbers().count(), before);
    assert!(
        scene.inflight.no_driver.contains(&spider),
        "tech.txt cyber_spider: capacity 0"
    );
}
