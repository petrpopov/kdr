//! YOLO «Отряд больше шести» (E7): красные хексы выхода на настоящей карте. `dock` (по корпусному анализу `crossing_widen_corpus`) несёт три участка ровно по 6 гексов; с галкой участки достраиваются соседними свободными гексами до размера отряда, без галки сетка остаётся байт в байт прежней.

use crate::common::game_dir;
use kdgame::core::{config::BIG_SQUAD_KEY, yolo};
use kdgame::data::Assets;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::transitions::CrossingPoints;
use std::path::PathBuf;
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

#[test]
fn energy_takes_the_existing_twelve_through_the_narrow_exit_even_without_yolo() {
    check_large_exit(game_dir(), "energy", 1, "cybercenter", 12);
}

#[test]
fn pre_remaster_energy_also_takes_the_existing_twelve_without_yolo() {
    let Some(base) = crate::common::pc18_dir() else {
        kdgame::testkit::skip::no_data("КДР 1.8 для проверки выхода");
        return;
    };
    check_large_exit(base, "energy", 1, "cybercenter", 12);
}

#[test]
fn crazy_takes_more_than_the_recruiting_limit_from_an_edited_party_without_yolo() {
    let Some(base) = crate::common::stock_dir() else {
        kdgame::testkit::skip::no_data("ВЗ для проверки выхода");
        return;
    };
    check_large_exit(base, "pd_5floor", 0, "crazy", 23);
}

/// Enter и ответ на вопрос. Фактический состав задан реестром, а не
/// скриптами найма (как у редактированного сейва/мода).
fn check_large_exit(base: PathBuf, source: &str, phase: u32, destination: &str, count: usize) {
    use kdgame::logic::{campaign, pol::runtime, registry::TEAM_PLAYER_SQUAD, spawn::Section};
    use kdgame::testkit::{key_down, press_key};
    use skin_ui::scene::{SceneCmd, SceneNode};
    use winit::keyboard::KeyCode;

    campaign::reset();
    runtime::install(runtime::PolRuntime::from_sources(Vec::new()));
    kdgame::logic::rng::pin_seed(Some(4242));
    yolo::set_thread_flag(BIG_SQUAD_KEY, Some(false));
    let mut scene = GameScene::load_debug(
        Rc::new(Assets::new(base)),
        source,
        &DebugOptions {
            phase: Some(phase),
            sandbox: true,
            ..DebugOptions::default()
        },
        &kdgame::core::config::SystemConfig::default(),
    )
    .expect(source);
    let party: Vec<_> = scene
        .bodies()
        .filter(|(_, body)| body.section == Section::People && !body.is_gone())
        .map(|(number, _)| number)
        .take(count)
        .collect();
    assert_eq!(party.len(), count);
    for &number in &party {
        assert!(scene.debug_set_body_team(number, TEAM_PLAYER_SQUAD));
    }
    assert_eq!(scene.debug_hud_monitor_bodies().len(), count);
    assert!(zone_sizes(&scene)
        .iter()
        .any(|&(slot, size)| slot == 2 && size < count));
    press_key(&mut scene, KeyCode::Enter);
    assert!(!scene.debug_exit_question_pending());

    let (_, cells) = scene
        .debug_exit_hexes()
        .into_iter()
        .find(|(slot, _)| *slot == 2)
        .expect("выход 2");
    assert!(!cells.is_empty());
    if source == "energy" {
        assert!(
            cells.len() >= count,
            "соседний выход не должен отрезать подход"
        );
    }
    // Закрытая дверь у Crazy может физически отрезать просторную часть карты.
    // С выключенным YOLO очередной подход всё равно должен собрать весь отряд.
    let grid = scene.debug_grid().unwrap();
    let occupied: std::collections::BTreeSet<_> =
        scene.bodies().map(|(_, body)| body.hex).collect();
    let waiting: Vec<_> = grid
        .hexes
        .iter()
        .enumerate()
        .filter(|(at, cell)| {
            !occupied.contains(at)
                && !kdgame::logic::hex::hex_is_solid(cell)
                && grid.property_of(cell).is_none_or(|p| p.joint == 0)
        })
        .map(|(at, _)| at)
        .take(count)
        .collect();
    assert_eq!(waiting.len(), count);
    let batches = party.chunks(cells.len());
    let rounds = batches.len();
    for (index, batch) in batches.enumerate() {
        for (&number, &cell) in party.iter().zip(&waiting) {
            assert!(scene.debug_teleport_body(number, cell));
        }
        for (&number, &cell) in batch.iter().zip(&cells) {
            assert!(scene.debug_teleport_body(number, cell));
        }
        press_key(&mut scene, KeyCode::Enter);
        assert_eq!(scene.debug_exit_question_pending(), index + 1 == rounds);
    }
    let SceneCmd::Switch(SceneNode::Gpu(mut next)) = key_down(&mut scene, KeyCode::KeyY) else {
        panic!("подтверждение должно загрузить {destination}");
    };
    let arrived = next
        .as_any_mut()
        .downcast_mut::<GameScene>()
        .expect("level scene");
    assert_eq!(arrived.debug_level_name(), destination);
    assert!(party
        .iter()
        .all(|number| arrived.debug_hud_monitor_bodies().contains(number)));
    let landed: std::collections::BTreeSet<_> = party
        .iter()
        .map(|&number| arrived.try_body(number).expect("боец приехал").hex)
        .collect();
    assert_eq!(landed.len(), count, "у каждого бойца отдельная клетка");
    yolo::set_thread_flag(BIG_SQUAD_KEY, None);
}
