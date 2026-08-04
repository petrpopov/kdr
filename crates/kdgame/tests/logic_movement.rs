//! M5.5b corpus gate: on several real shipped maps, pick a real placed body, route it to a real,
//! genuinely reachable far hex, and run `logic::movement`'s own [`MovingBody`] to completion
//! through `GameScene`'s real click-to-move path (`GameScene::debug_start_move`/
//! `debug_advance_movement` -- the SAME code `CursorManager::Move` drives, not a re-implementation
//! of it). Mirrors `logic_movepoints.rs`'s own style: `KDR_GAME_DIR` override, silent skip when the
//! corpus is not mounted.
//!
//! CPU-only throughout -- `GameScene::load_from_bytes` never touches a GPU (`level/scene.rs`'s own
//! doc), and neither does anything `logic::movement`/`logic::path` do.

use kdgame::level::scene::GameScene;
use kdgame::logic::hex::SealedGrid;
use kdgame::logic::path::PassField;
use kdgame::logic::spawn::Section;
use kdgame::model::species::Action;
use kdgame::shell::Assets;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
const DEFAULT_MAPS: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn maps_dir() -> PathBuf {
    std::env::var_os("KDR_MAPS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_MAPS))
}

/// Same "explicit override that can't be found is a misconfiguration, not corpus-unavailable"
/// convention `level_character.rs`/`logic_movepoints.rs` already use.
fn corpus_available() -> bool {
    let base = game_dir();
    let maps = maps_dir();
    if base.is_dir() && maps.is_dir() {
        return true;
    }
    if std::env::var_os("KDR_GAME_DIR").is_some() {
        panic!(
            "KDR_GAME_DIR was set explicitly to {:?} but it does not look like a game install",
            base
        );
    }
    false
}

fn load(level: &str) -> Option<GameScene> {
    let base = game_dir();
    let maps = maps_dir();
    let bytes = std::fs::read(maps.join(format!("{level}.mllev"))).ok()?;
    let assets = Rc::new(Assets::new(base));
    GameScene::load_from_bytes(assets, level, &bytes).ok()
}

/// Runs one map's own walk-to-completion: selects the first `team == player` `Section::People`
/// body with both a movement snapshot and a measured walk speed, routes it to the farthest hex
/// [`PassField::path_to`] can actually reach from its own hex, drives the walk through
/// `GameScene`'s real click-to-move path, and reports the numbers. `None` when this particular map
/// has no such body at all (some maps place no player-team person, or none with a resolvable Walk
/// clip) -- not a failure, just nothing this map can exercise.
fn run_one_map(level: &str) -> Option<(String, usize, u32, i32)> {
    let mut scene = load(level)?;
    let grid = scene.debug_grid()?.clone();
    let sealed = SealedGrid::seal(grid.clone());

    let (start_index, start_hex) = scene
        .population_placements()
        .iter()
        .enumerate()
        .find(|(_, placement)| {
            // Not restricted to `team == PLAYER_TEAM`: `set_possess_any(true)` below already lets
            // any body be selected, and most of the shipped maps place no player-team person at
            // all when loaded WITHOUT an incoming squad (`GameScene::squad`'s own doc) -- this
            // test wants to exercise the movement MECHANIC on whichever body a given map actually
            // offers one for, not specifically a player-controlled one.
            placement.section == Section::People
                && placement.movement.is_some()
                && placement.walk_speed.is_some()
        })
        .map(|(index, placement)| (index, placement.hex))?;

    // The farthest hex this body's own field can reach -- a real, genuinely reachable target
    // (unlike an arbitrary other body's hex, which might sit behind a wall/door this map's data
    // seals off).
    let field = PassField::compute(&sealed, start_hex, |_| None);
    let target_hex = (0..grid.hexes.len())
        .filter_map(|index| field.distance(index).map(|distance| (distance, index)))
        .max_by_key(|&(distance, index)| (distance, index))
        .map(|(_, index)| index)?;
    if target_hex == start_hex {
        return None;
    }

    scene.set_possess_any(true);
    assert!(
        scene.debug_select_by_hex(start_hex),
        "{level}: selecting the body this test just found on hex {start_hex} must succeed"
    );
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    assert!(
        scene.is_moving(),
        "{level}: body #{start_index} on hex {start_hex} must actually start walking toward the \
         farthest hex its own field reached ({target_hex})"
    );

    // Bounded iteration count: a real walk across even the largest shipped map finishes in well
    // under this many 1/30s ticks (a few real seconds of simulated time at any plausible speed).
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
    }
    assert!(
        !scene.is_moving(),
        "{level}: body #{start_index} never finished walking within {ticks} ticks"
    );

    let final_placement = &scene.population_placements()[start_index];
    let expected_center = grid.hexes[final_placement.hex].center;
    let distance = (final_placement.position[0] - expected_center[0]).powi(2)
        + (final_placement.position[1] - expected_center[1]).powi(2)
        + (final_placement.position[2] - expected_center[2]).powi(2);
    assert!(
        distance.sqrt() < 1.0e-3,
        "{level}: the body must end EXACTLY on its final hex's own centre, off by {}",
        distance.sqrt()
    );

    let mp_per_hex = final_placement.movement.as_ref().unwrap().mp_per_hex;
    Some((level.to_owned(), ticks, target_hex as u32, mp_per_hex))
}

#[test]
fn several_real_maps_walk_a_squad_member_to_completion_with_no_panics() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let maps = ["h_house", "science", "bar", "police_dept", "radar"];
    let mut exercised = 0usize;
    for level in maps {
        match run_one_map(level) {
            Some((level, ticks, target_hex, mp_per_hex)) => {
                exercised += 1;
                eprintln!(
                    "{level}: walked to hex {target_hex} in {ticks} ticks ({:.2}s simulated), \
                     mp_per_hex={mp_per_hex}",
                    ticks as f32 / 30.0
                );
            }
            None => {
                eprintln!("{level}: nothing to exercise on this map (no eligible body, or start == target)");
            }
        }
    }
    assert!(
        exercised >= 3,
        "expected at least 3 of {} maps to exercise a real walk, got {exercised}",
        maps.len()
    );
}

/// M5.5c corpus measurement: over several real shipped maps, how many `Section::People` placements
/// resolve a non-empty `Walk` clip pool (`PopulationPlacement::walk_speed.is_some()` -- itself
/// derived from `IdlePools::walk` being non-empty, `level/scene.rs`'s own `load_population` doc) vs
/// how many do not, broken down by `sys_name` -- a body with `walk_speed == None` can never actually
/// be sent walking (`GameScene::start_move_to_cursor` refuses it), so this is the direct headcount
/// for "how much of the shipped cast can even play a Walk animation at all" the task asked for,
/// reported with real numbers rather than a silent fallback either way.
#[test]
fn walk_pool_coverage_across_several_real_maps_is_measured_not_assumed() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let maps = ["h_house", "science", "bar", "police_dept", "radar"];
    let mut total_people = 0usize;
    let mut with_walk_pool = 0usize;
    let mut without_walk_pool: BTreeMap<String, usize> = BTreeMap::new();
    for level in maps {
        let Some(scene) = load(level) else {
            eprintln!("{level}: failed to load, skipping");
            continue;
        };
        for placement in scene.population_placements() {
            if placement.section != Section::People {
                continue;
            }
            total_people += 1;
            if placement.walk_speed.is_some() {
                with_walk_pool += 1;
            } else {
                *without_walk_pool
                    .entry(placement.sys_name.clone())
                    .or_default() += 1;
            }
        }
    }
    eprintln!(
        "walk pool coverage across {} maps: {with_walk_pool}/{total_people} Section::People \
         placements resolved a non-empty Walk clip pool",
        maps.len()
    );
    if !without_walk_pool.is_empty() {
        eprintln!("sys_names with NO Walk pool (cannot be sent walking): {without_walk_pool:?}");
    }
    assert!(
        total_people > 0,
        "expected at least one Section::People placement across {:?}",
        maps
    );
    assert!(
        with_walk_pool > 0,
        "expected at least one body across {:?} to resolve a non-empty Walk pool -- if this ever \
         fires, every species on these maps lost its Walk cell, which is a real finding, not a \
         silent fallback",
        maps
    );
}

/// M5.5c end-to-end: driving a real walk through `GameScene`'s own public seams
/// (`debug_start_move`/`debug_advance_movement`, the same code `CursorManager::Move` uses) must
/// also flip [`GameScene::active_movement_action`] to `Action::Walk` while under way and
/// [`GameScene::take_stopped_movement_action`] to `Action::Stay` exactly once the walk ends --
/// the actual observable behaviour the task closes, not just the position/facing
/// `active_movement_transform` already covered before this milestone.
#[test]
fn a_real_walk_reports_action_walk_while_moving_and_action_stay_once_it_stops() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    let grid = scene.debug_grid().expect("h_house has a grid").clone();
    let sealed = SealedGrid::seal(grid.clone());
    let Some((start_index, start_hex)) = scene
        .population_placements()
        .iter()
        .enumerate()
        .find(|(_, placement)| {
            placement.section == Section::People
                && placement.movement.is_some()
                && placement.walk_speed.is_some()
        })
        .map(|(index, placement)| (index, placement.hex))
    else {
        eprintln!("skip: {level} has no eligible walking body");
        return;
    };
    let field = PassField::compute(&sealed, start_hex, |_| None);
    let Some(target_hex) = (0..grid.hexes.len())
        .filter_map(|index| field.distance(index).map(|distance| (distance, index)))
        .max_by_key(|&(distance, index)| (distance, index))
        .map(|(_, index)| index)
    else {
        eprintln!("skip: {level}'s field reaches no other hex");
        return;
    };
    if target_hex == start_hex {
        eprintln!("skip: farthest reachable hex is the body's own hex");
        return;
    }

    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    assert!(
        scene.is_moving(),
        "{level}: body must actually start walking"
    );

    // While under way, the walker's own action must resolve to Walk (Turning is also legal for the
    // very first tick or two, before the body finishes orienting toward its first step -- so this
    // polls a few ticks rather than asserting on tick 0 alone, matching `MovingBody::start`'s own
    // documented turn-before-walk phase).
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut saw_walk = false;
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 100_000 {
        if let Some((index, action)) = scene.active_movement_action() {
            assert_eq!(index, start_index);
            assert!(
                matches!(action, Action::Walk | Action::Turn),
                "a body under `MovingBody`'s own progress must resolve to Walk or Turn, got \
                 {action:?}"
            );
            if action == Action::Walk {
                saw_walk = true;
            }
        }
        scene.debug_advance_movement(tick);
        ticks += 1;
    }
    assert!(
        !scene.is_moving(),
        "{level}: walk must finish within {ticks} ticks"
    );
    assert!(
        saw_walk,
        "{level}: the walk must spend at least one tick actually in Action::Walk, not just Turn"
    );

    let stopped = scene.take_stopped_movement_action();
    assert_eq!(
        stopped,
        Some((start_index, Action::Stay)),
        "the tick a walk finishes must queue exactly one Action::Stay request for the body that \
         was walking"
    );
    // Consumed: a second call must not repeat the same request.
    assert_eq!(scene.take_stopped_movement_action(), None);
}
