//! YOLO «Отряд больше шести» (E7): красные хексы выхода на настоящей карте. `dock` (по корпусному анализу `crossing_widen_corpus`) несёт три участка ровно по 6 гексов; с галкой участки достраиваются соседними свободными гексами до размера отряда, без галки сетка остаётся байт в байт прежней.

use crate::common::game_dir;
use kdgame::core::{config::BIG_SQUAD_KEY, yolo};
use kdgame::data::Assets;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::transitions::CrossingPoints;
use std::rc::Rc;

fn load_dock() -> GameScene {
    kdgame::logic::rng::pin_seed(Some(4242));
    GameScene::load_debug(
        Rc::new(Assets::new(game_dir())),
        "dock",
        &DebugOptions::default(),
        &kdgame::core::config::SystemConfig::default(),
    )
    .expect("dock")
}

fn zone_sizes(scene: &GameScene) -> Vec<(u8, usize)> {
    let grid = scene.debug_grid().expect("сетка dock");
    let points = CrossingPoints::from_grid(grid);
    points
        .numbers()
        .map(|slot| (slot, points.hexes(slot).len()))
        .collect()
}

#[test]
fn six_hex_exits_grow_to_the_party_size_when_the_option_is_on() {
    yolo::set_thread_flag(BIG_SQUAD_KEY, Some(true));
    let mut scene = load_dock();
    let before = zone_sizes(&scene);
    assert!(
        before.iter().any(|&(_, n)| n == 6),
        "dock должен нести шестигексовый выход: {before:?}"
    );
    scene.debug_widen_exits_to(12);
    let after = zone_sizes(&scene);
    yolo::set_thread_flag(BIG_SQUAD_KEY, None);
    for ((slot, was), (_, now)) in before.iter().zip(&after) {
        if *was < 12 {
            assert_eq!(*now, 12, "выход {slot}: было {was}, стало {now}");
        } else {
            assert_eq!(now, was, "длинный выход {slot} не трогаем");
        }
    }
}

#[test]
fn the_grid_is_untouched_when_the_option_is_off() {
    yolo::set_thread_flag(BIG_SQUAD_KEY, Some(false));
    let mut scene = load_dock();
    let before = zone_sizes(&scene);
    scene.debug_widen_exits_to(22);
    let after = zone_sizes(&scene);
    yolo::set_thread_flag(BIG_SQUAD_KEY, None);
    assert_eq!(before, after);
}
