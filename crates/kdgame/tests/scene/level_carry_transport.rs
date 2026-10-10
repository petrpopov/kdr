//! YOLO «Транспорт едет с отрядом» (E8): взломанный робот отряда переезжает на следующую карту вместе с бойцами. Настоящие уровни (`h_house` -> `china_town`), настоящий взлом (`debug_hack` -- тот же путь, что клик режима взлома), настоящий переход (`level(X)` через кадры сцены). `{ДИЗ}` у оригинала 1.64 заход сносит всю технику (`sub_5107C0`, снос №3) -- без галки робот пропадает; доремастерный `game.exe` её не сносил (`sub_55A360`).

use crate::common::game_dir;
use kdgame::core::{config::CARRY_TRANSPORT_KEY, yolo};
use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::pol::world::ScriptWorld;
use kdgame::logic::transitions::CrossingPoints;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCmd, SceneCtx, SceneNode};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::{rc::Rc, time::Duration};

fn load_h_house() -> GameScene {
    kdgame::logic::rng::pin_seed(Some(4242));
    GameScene::load_debug(
        Rc::new(Assets::new(game_dir())),
        "h_house",
        &kdgame::level::scene::DebugOptions {
            possess_any: true,
            ..Default::default()
        },
        &kdgame::core::config::SystemConfig::default(),
    )
    .expect("h_house")
}

fn cross(scene: &mut GameScene) -> Box<dyn GpuScene> {
    ScriptWorld::request_level(scene, "china_town");
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    for _ in 0..20 {
        if let SceneCmd::Switch(SceneNode::Gpu(next)) =
            scene.tick(Duration::from_millis(16), &mut ctx)
        {
            return next;
        }
    }
    panic!("переход не завершился");
}

/// Хакер и одноклеточный чужой робот; взлом проходит (мудрость 500 даёт шанс 1.0).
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
fn a_hacked_robot_rides_along_to_the_next_map_when_the_option_is_on() {
    yolo::set_thread_flag(CARRY_TRANSPORT_KEY, Some(true));
    let mut scene = load_h_house();
    let robot = hack_a_robot(&mut scene);
    let (name, health) = (
        scene.body(robot).sys_name.clone(),
        scene.body(robot).health.map(|h| h.current),
    );
    assert_eq!(scene.debug_hack_vehicle_roster(), &[robot]);

    let next = cross(&mut scene);
    let next = next
        .as_any()
        .downcast_ref::<GameScene>()
        .expect("GameScene");
    yolo::set_thread_flag(CARRY_TRANSPORT_KEY, None);

    assert_eq!(next.debug_level_name(), "china_town");
    let body = next.body(robot);
    assert!(!body.is_gone(), "тот же номер, то же тело");
    assert_eq!((body.sys_name.clone(), body.is_robot), (name, true));
    assert_eq!(body.health.map(|h| h.current), health, "здоровье переехало");
    // Встал на участок входа назначения.
    let grid = next.debug_grid().expect("сетка china_town");
    let zone: Vec<usize> = (1..=8u8)
        .flat_map(|slot| CrossingPoints::from_grid(grid).hexes(slot).to_vec())
        .collect();
    assert!(
        zone.contains(&body.hex),
        "робот на гексе перехода, а не где попало"
    );
    // Панель взломанной техники доехала.
    assert_eq!(next.debug_hack_vehicle_roster(), &[robot]);
    assert_eq!(next.debug_hud_vehicle_rows().len(), 1);
}

#[test]
fn without_the_option_the_robot_is_left_behind_like_in_the_original() {
    yolo::set_thread_flag(CARRY_TRANSPORT_KEY, Some(false));
    let mut scene = load_h_house();
    let robot = hack_a_robot(&mut scene);
    let name = scene.body(robot).sys_name.clone();
    let next = cross(&mut scene);
    let next = next
        .as_any()
        .downcast_ref::<GameScene>()
        .expect("GameScene");
    yolo::set_thread_flag(CARRY_TRANSPORT_KEY, None);
    assert!(
        next.debug_hack_vehicle_roster().is_empty(),
        "панелей нет: заход снёс технику"
    );
    assert!(
        !next
            .bodies()
            .any(|(_, p)| p.team == "player" && p.sys_name == name && !p.is_gone()),
        "и тела отряда с таким именем нет"
    );
}
