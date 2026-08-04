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
use kdgame::logic::movement::{step_turn, walking_speed};
use kdgame::logic::path::PassField;
use kdgame::logic::spawn::Section;
use kdgame::logic::turn::side_of_team;
use kdgame::model::pose::{Clip, DEFAULT_ANISPEED};
use kdgame::model::skel::Skel;
use kdgame::model::skin_mesh::clip_logical_path;
use kdgame::model::species::{Action, Species, Stance, WeaponClass};
use kdgame::shell::Assets;
use std::collections::{BTreeMap, BTreeSet};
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

/// M5.7 corpus gate, the live MP balance on REAL data: a real body on a real map, sent along a real
/// route longer than it can afford, must stop after exactly `floor(MP / price)` hexes and keep
/// `MP mod price` in its own `PopulationPlacement::current_mp` -- the remainder the original leaves
/// for a turn or a `use` (`sub_5BBA40`'s own consequence (2)).
///
/// Combat mode is PINNED on (`debug_pin_combat_mode`): on most shipped maps loaded headless the
/// player's side sees no enemy at all, and `sub_518DF0`'s own gate would then correctly deduct
/// nothing -- which is a different behaviour, covered by its own test below.
#[test]
fn a_real_body_spends_its_live_mp_hex_by_hex_and_keeps_the_remainder() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let maps = ["h_house", "science", "bar", "police_dept", "radar"];
    let mut exercised = 0usize;
    for level in maps {
        let Some(mut scene) = load(level) else {
            continue;
        };
        scene.debug_pin_combat_mode(Some(true));
        let Some((index, start_hex, target_hex, route_hexes)) = pick_a_long_route(&scene) else {
            eprintln!("{level}: no eligible body/route");
            continue;
        };
        let placement = &scene.population_placements()[index];
        let price = placement.movement.as_ref().unwrap().mp_per_hex;
        let start_mp = placement
            .current_mp
            .expect("a body with a movement snapshot always carries a live balance");
        assert_eq!(
            start_mp,
            placement.movement.as_ref().unwrap().turn_start_mp,
            "{level}: a freshly loaded body starts its turn on a full turn's worth"
        );
        let affordable = kdgame::logic::movepoints::hex_budget(start_mp, price);
        if affordable == 0 || route_hexes == 0 {
            eprintln!(
                "{level}: body #{index} cannot afford a single hex ({start_mp} MP / {price})"
            );
            continue;
        }

        scene.set_possess_any(true);
        assert!(scene.debug_select_by_hex(start_hex));
        scene.debug_set_cursor_hex(Some(target_hex));
        scene.debug_start_move();
        assert!(
            scene.is_moving(),
            "{level}: body #{index} must start walking"
        );
        let tick = Duration::from_secs_f32(1.0 / 30.0);
        let mut ticks = 0usize;
        while scene.is_moving() && ticks < 100_000 {
            scene.debug_advance_movement(tick);
            ticks += 1;
        }
        assert!(!scene.is_moving(), "{level}: the walk must finish");

        let remaining = scene.population_placements()[index]
            .current_mp
            .expect("the live balance must survive the walk");
        let walked = u32::try_from((start_mp - remaining) / price).unwrap();
        let expected_hexes = affordable.min(route_hexes);
        eprintln!(
            "{level}: body #{index} {start_mp} MP at {price} MP/hex over a {route_hexes}-hex route: \
             walked {walked}, {remaining} MP left"
        );
        assert_eq!(
            walked, expected_hexes,
            "{level}: a body must walk exactly floor(MP / price) hexes of a route it cannot afford"
        );
        if route_hexes >= affordable {
            assert_eq!(
                remaining,
                start_mp % price,
                "{level}: the leftover MP mod price must NOT be burned"
            );
        }
        exercised += 1;
    }
    assert!(
        exercised >= 3,
        "expected at least 3 maps to exercise a real MP spend, got {exercised}"
    );
}

/// The other side of `sub_518DF0`'s gate on real data: out of combat NOTHING is deducted, so the
/// same body walks the WHOLE route (however long) and ends the walk on the balance it started with.
#[test]
fn out_of_combat_a_real_body_walks_the_whole_route_without_spending_a_point() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(false));
    let Some((index, start_hex, target_hex, route_hexes)) = pick_a_long_route(&scene) else {
        eprintln!("skip: {level} has no eligible body/route");
        return;
    };
    let placement = &scene.population_placements()[index];
    let price = placement.movement.as_ref().unwrap().mp_per_hex;
    let start_mp = placement.current_mp.unwrap();
    assert!(
        route_hexes > kdgame::logic::movepoints::hex_budget(start_mp, price),
        "{level}: this test is only meaningful on a route the body could NOT afford in combat \
         ({route_hexes} hexes, {start_mp} MP at {price}/hex)"
    );

    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    assert!(scene.is_moving());
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
    }
    assert!(!scene.is_moving());
    assert_eq!(
        scene.population_placements()[index].current_mp,
        Some(start_mp),
        "out of combat sub_518DF0 deducts nothing at all"
    );
    assert_eq!(
        scene.population_placements()[index].hex,
        target_hex,
        "out of combat StepLimitDrv never refuses, so the whole route is walked"
    );
}

/// `sub_51FCC0` on real data: the start of a side's turn ASSIGNS a fresh turn's worth of MP -- it
/// does not add to what the body had left. Two full turn cycles in a row must leave the same number,
/// and a body that spent MP walking must be back at exactly its `turn_start_mp`, never above it.
#[test]
fn the_start_of_a_turn_assigns_a_fresh_turns_worth_and_never_accumulates() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    // Pinned ON so the player's own turn actually passes (`sub_557150`: out of combat it does not)
    // and so the walk below really does spend points.
    scene.debug_pin_combat_mode(Some(true));
    let Some((index, start_hex, target_hex, _)) = pick_a_long_route(&scene) else {
        eprintln!("skip: {level} has no eligible body/route");
        return;
    };
    let placement = &scene.population_placements()[index];
    let fresh_turn_mp = placement.movement.as_ref().unwrap().turn_start_mp;
    let Some(side) = side_of_team(&placement.team) else {
        eprintln!("skip: this body's team joins no registered side");
        return;
    };

    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
    }
    let spent_down = scene.population_placements()[index].current_mp.unwrap();
    assert!(
        spent_down < fresh_turn_mp,
        "{level}: the walk must actually have spent MP ({spent_down} of {fresh_turn_mp})"
    );

    // Round 1: pass turns until this body's own side starts again.
    let mut first_restore = None;
    for _ in 0..8 {
        scene.debug_end_turn();
        if scene.current_turn_side() == Some(side) {
            first_restore = scene.population_placements()[index].current_mp;
            break;
        }
    }
    assert_eq!(
        first_restore,
        Some(fresh_turn_mp),
        "{level}: the start of a turn restores exactly one turn's worth"
    );

    // Round 2: a whole further cycle, with NOTHING spent in between -- an implementation that added
    // instead of assigning would show 2x here.
    let mut second_restore = None;
    for _ in 0..8 {
        scene.debug_end_turn();
        if scene.current_turn_side() == Some(side) {
            second_restore = scene.population_placements()[index].current_mp;
            break;
        }
    }
    assert_eq!(
        second_restore,
        Some(fresh_turn_mp),
        "{level}: a second turn must not stack another turn's worth on top"
    );
}

/// M5.7 corpus measurement: combat mode (`sub_5C3800`, `GameScene::combat_mode`) is DERIVED from
/// vision, not hardcoded -- on a freshly loaded map it can only be on when the player's side has a
/// body placed at all AND some enemy body is placed for it to see. Reports the real headcounts per
/// map rather than asserting a number nobody measured.
#[test]
fn combat_mode_is_derived_from_vision_not_assumed() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let maps = ["h_house", "science", "bar", "police_dept", "radar"];
    let mut checked = 0usize;
    let mut saw_combat = false;
    for level in maps {
        let Some(scene) = load(level) else {
            continue;
        };
        let mut player = 0usize;
        let mut enemy = 0usize;
        for placement in scene.population_placements() {
            match side_of_team(&placement.team) {
                Some(kdgame::logic::turn::Side::Player) => player += 1,
                Some(kdgame::logic::turn::Side::Enemy) => enemy += 1,
                _ => {}
            }
        }
        eprintln!(
            "{level}: {player} player-side / {enemy} enemy-side bodies -> combat_mode={}",
            scene.combat_mode()
        );
        if player == 0 || enemy == 0 {
            assert!(
                !scene.combat_mode(),
                "{level}: nobody on the player's side to see an enemy (or no enemy at all), so \
                 combat mode cannot be on -- a hardcoded `true` would show up exactly here"
            );
        }
        saw_combat |= scene.combat_mode();
        checked += 1;
    }
    assert!(
        checked >= 3,
        "expected at least 3 maps to load, got {checked}"
    );
    // Measured: `h_house` places exactly one player-side body, and it really does see one of that
    // map's 21 enemy-side bodies through `vision::body_visible` -- so the flag is not hardcoded
    // `false` either. If this ever fires, the vision wiring stopped answering, which is a finding.
    assert!(
        saw_combat,
        "no map reported combat mode ON -- vision is no longer driving the flag at all"
    );
}

/// M5.7: a SECOND move in the same turn starts from what the first one left, not from a fresh
/// turn's worth -- the whole point of a live balance. A body that walked its points down to less
/// than one hex's price cannot be sent walking again until its side's turn comes round.
#[test]
fn a_second_move_in_the_same_turn_starts_from_what_the_first_one_left() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let Some((index, start_hex, target_hex, _)) = pick_a_long_route(&scene) else {
        eprintln!("skip: {level} has no eligible body/route");
        return;
    };
    let price = scene.population_placements()[index]
        .movement
        .as_ref()
        .unwrap()
        .mp_per_hex;

    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
    }
    let left = scene.population_placements()[index].current_mp.unwrap();
    assert!(
        left < price,
        "{level}: the first walk must have spent the balance down below one hex's price \
         ({left} left, {price} per hex) for this test to mean anything"
    );
    let landed_on = scene.population_placements()[index].hex;
    assert_ne!(landed_on, start_hex, "{level}: the body must have moved");

    // Second order, same turn, back the way it came -- a route it demonstrably could walk.
    scene.debug_set_cursor_hex(Some(start_hex));
    scene.debug_start_move();
    assert!(
        !scene.is_moving(),
        "{level}: with {left} MP left and {price} MP per hex, a second move in the SAME turn must \
         be refused -- reading the turn-start snapshot here would let the body walk twice"
    );
    assert_eq!(
        scene.population_placements()[index].hex,
        landed_on,
        "{level}: the refused order must not have moved the body"
    );
}

/// M5.7: the two things the PLAYER sees must both price against the LIVE balance, not the
/// turn-start snapshot -- the highlighted move range (`sub_530530`/`sub_581A90`, which shrinks hex
/// by hex as a body walks in the original) and the cursor's own route price/shortfall
/// (`sub_572470`). Driven through `GameScene`'s real public seams, on a real map.
#[test]
fn the_move_range_and_the_cursor_price_both_read_the_live_balance() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let level = "h_house";
    let Some(mut scene) = load(level) else {
        eprintln!("skip: {level} failed to load");
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let Some((index, start_hex, target_hex, _)) = pick_a_long_route(&scene) else {
        eprintln!("skip: {level} has no eligible body/route");
        return;
    };
    let movement = scene.population_placements()[index]
        .movement
        .clone()
        .unwrap();
    let fresh_turn_mp = movement.turn_start_mp;

    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    let front_before = scene.grid_overlay_layers().front.len();

    scene.debug_start_move();
    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
    }
    let live_mp = scene.population_placements()[index].current_mp.unwrap();
    assert!(
        live_mp < fresh_turn_mp,
        "{level}: the walk must have spent MP for this test to mean anything"
    );

    // Re-aim at the same far hex from wherever the body ended up, and read both numbers back.
    scene.debug_set_cursor_hex(Some(target_hex));
    let layers = scene.grid_overlay_layers();
    let front_after = layers.front.len();
    let hops = u32::try_from(layers.path.len()).unwrap();
    let cost = scene.cursor_route_cost().expect("a priced route");
    eprintln!(
        "{level}: after walking, {live_mp} of {fresh_turn_mp} MP left; move-range border \
         {front_before} -> {front_after} hexes; a {hops}-hex route prices at {cost}"
    );
    assert!(
        front_after < front_before,
        "{level}: the highlighted move range must SHRINK as the body spends its points \
         ({front_before} -> {front_after})"
    );
    let priced_live = kdgame::logic::movepoints::route_cost(
        hops,
        movement.mp_per_hex,
        live_mp,
        true,
        movement.overloaded,
    );
    let priced_from_the_stale_snapshot = kdgame::logic::movepoints::route_cost(
        hops,
        movement.mp_per_hex,
        fresh_turn_mp,
        true,
        movement.overloaded,
    );
    assert_eq!(
        cost, priced_live,
        "{level}: the cursor price must be computed against the live balance"
    );
    assert_ne!(
        priced_live, priced_from_the_stale_snapshot,
        "{level}: this test only discriminates while the two readings actually differ"
    );
}

/// Shared setup for the MP tests above: the first body with both a movement snapshot and a walk
/// speed, plus the farthest hex its own `PassField` reaches and how many hops that is.
fn pick_a_long_route(scene: &GameScene) -> Option<(usize, usize, usize, u32)> {
    let grid = scene.debug_grid()?.clone();
    let sealed = SealedGrid::seal(grid.clone());
    let (index, start_hex) = scene
        .population_placements()
        .iter()
        .enumerate()
        .find(|(_, placement)| {
            placement.section == Section::People
                && placement.movement.is_some()
                && placement.walk_speed.is_some()
        })
        .map(|(index, placement)| (index, placement.hex))?;
    let field = PassField::compute(&sealed, start_hex, |_| None);
    let target_hex = (0..grid.hexes.len())
        .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
        .max_by_key(|&(distance, hex)| (distance, hex))
        .map(|(_, hex)| hex)?;
    if target_hex == start_hex {
        return None;
    }
    let hops = field.distance(target_hex)?;
    Some((index, start_hex, target_hex, hops))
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

/// The one absolute number in the whole walk chain, measured against the SHIPPED data rather than
/// against another of this port's own constants: how fast a `human` in `Simple Stand` with a
/// `Pistol` actually travels, in world units (= hex steps, the grid pitch is `1.0`) per real
/// second.
///
/// Every input is real: `Scripts/species/human.txt`'s own `Walk` cell resolves the clip name, the
/// shipped `.SKEL` supplies both the root displacement and the clip length, and
/// [`walking_speed`] is the port's own `sub_44E1C0` formula run at the shipped
/// [`DEFAULT_ANISPEED`]. Nothing here is a fixture.
///
/// The expected value comes from the ORIGINAL, twice over:
/// * `sub_4908A0`'s config-default list sets `game.anispeed` to `1.5` -- read as instruction bytes
///   at `0x4909d4` (`C7 04 24 00 00 C0 3F` = `mov dword [esp], 1.5f`, immediately before
///   `push offset "game.anispeed"`), not from Hex-Rays, and not from the `2.0` sitting in `.data`
///   at `0x6F1EAC`, which `Person`'s ctor (`sub_441F00`) overwrites with the config value before
///   anything reads it;
/// * `sub_44E1C0`'s formula applies that multiplier exactly ONCE, to the denominator.
///
/// So `2.46045 units / (1.366667 / 1.5) s = 2.70 u/s`. This test therefore fails on three distinct
/// regressions at once: a default that drifts back to `2.0` (3.60 u/s -- the play-test defect
/// `docs/bugs/2026-08-04-walk-speed-too-fast.md` reports), a `walking_speed` that applies
/// `anispeed` twice (4.05 u/s), and a species/clip lookup that silently resolves some other clip.
#[test]
fn the_shipped_human_pistol_walk_clip_travels_at_the_originals_speed() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let assets = Assets::new(game_dir());
    let Ok(species_bytes) = assets.asset_bytes("scripts/species/human.txt") else {
        eprintln!("skip: scripts/species/human.txt unavailable");
        return;
    };
    let species = Species::parse("scripts/species/human.txt", &species_bytes)
        .expect("human.txt must parse as a species table");
    let references = species.clips(Stance::SimpleStand, WeaponClass::Pistol, Action::Walk);
    assert_eq!(
        references,
        ["p_st_walk"],
        "human's (Simple Stand, Pistol, Walk) cell names exactly this one shipped clip"
    );

    let logical = clip_logical_path(&references[0]);
    let clip_bytes = assets
        .asset_bytes(&logical)
        .expect("p_st_walk's .SKEL is shipped");
    let clip = Clip::from_skel(Skel::parse(&logical, &clip_bytes).expect("p_st_walk parses"));
    let displacement = (clip.root_offset(clip.duration()) - clip.root_offset(0.0)).length();
    let speed = walking_speed(&clip, DEFAULT_ANISPEED);
    eprintln!(
        "p_st_walk: root displacement {displacement:.5} u over a clip length of {:.6} \
         (clip time) => {speed:.4} u/s at anispeed {DEFAULT_ANISPEED}",
        clip.duration()
    );

    // 1% of the expected value. The measurement is fully deterministic (fixed shipped bytes, one
    // division), so the only slack needed is for f32 rounding -- the tolerance is this wide only
    // because the expected number itself is quoted to 3 digits from the recon note, not because
    // the measurement is noisy.
    const EXPECTED_UNITS_PER_SECOND: f32 = 2.70;
    assert!(
        (speed - EXPECTED_UNITS_PER_SECOND).abs() <= 0.01 * EXPECTED_UNITS_PER_SECOND,
        "p_st_walk must travel {EXPECTED_UNITS_PER_SECOND} u/s at the shipped anispeed \
         {DEFAULT_ANISPEED}, measured {speed}"
    );
}

/// The same shipped-data measurement for the OTHER weapon class a `human` walks in -- a
/// second, independent clip (`Freehands`, not `Pistol`), so the test above cannot be satisfied by
/// a lookup that returns one hardcoded clip for every cell.
///
/// No absolute expectation is asserted here (the original ships no walk-speed table to check it
/// against, and no recon measurement of this cell exists): what IS asserted is the relation the
/// formula guarantees -- both clips are measured at the same `anispeed`, so their speeds must
/// stand in exactly the ratio of their own root-displacement-per-clip-second, and neither may be
/// anywhere near the 3.6 u/s the 2.0 default produced.
#[test]
fn a_second_shipped_walk_clip_is_measured_too_and_is_nowhere_near_the_old_reading() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir unavailable");
        return;
    }
    let assets = Assets::new(game_dir());
    let Ok(species_bytes) = assets.asset_bytes("scripts/species/human.txt") else {
        eprintln!("skip: scripts/species/human.txt unavailable");
        return;
    };
    let species = Species::parse("scripts/species/human.txt", &species_bytes)
        .expect("human.txt must parse as a species table");

    let mut measured: Vec<(String, f32)> = Vec::new();
    for class in [WeaponClass::Freehands, WeaponClass::Pistol] {
        for reference in species.clips(Stance::SimpleStand, class, Action::Walk) {
            let logical = clip_logical_path(reference);
            let Ok(bytes) = assets.asset_bytes(&logical) else {
                continue;
            };
            let Ok(skel) = Skel::parse(&logical, &bytes) else {
                continue;
            };
            let clip = Clip::from_skel(skel);
            let speed = walking_speed(&clip, DEFAULT_ANISPEED);
            eprintln!(
                "{class:?}/{reference}: length {:.6} (clip time) => {speed:.4} u/s",
                clip.duration()
            );
            measured.push((reference.clone(), speed));
        }
    }
    assert!(
        measured.len() >= 2,
        "human must resolve a shipped Walk clip for both Freehands and Pistol, got {measured:?}"
    );
    let distinct: BTreeSet<&str> = measured.iter().map(|(name, _)| name.as_str()).collect();
    assert!(
        distinct.len() >= 2,
        "the two cells must not collapse onto one clip: {measured:?}"
    );
    for (name, speed) in &measured {
        assert!(
            (0.5..3.0).contains(speed),
            "{name}: a walking human travels well under the 3.6 u/s the 2.0 anispeed default \
             produced (and is not standing still), measured {speed}"
        );
    }
}

/// Turning in place is scaled by the same `anispeed` the walk is (`sub_443A50`:
/// `step = min(delta, 4.18879 * dt * anispeed)`), so the shipped default fixes the in-place turn
/// rate too: `240 deg/s * 1.5 = 360 deg/s`, i.e. a full circle per second, not the `480 deg/s` the
/// `2.0` reading implied. Written as a literal, like its siblings in `logic::movement`'s own unit
/// tests, so a change to [`DEFAULT_ANISPEED`] must be made deliberately here as well.
#[test]
fn an_in_place_turn_at_the_shipped_anispeed_is_one_full_circle_per_second() {
    let (heading, reached) = step_turn(0.0, std::f32::consts::PI, 0.1, DEFAULT_ANISPEED);
    assert!(!reached, "half a turn is not covered by a single 0.1s step");
    let expected_36_degrees = 36.0_f32.to_radians();
    assert!(
        (heading - expected_36_degrees).abs() < 1.0e-4,
        "0.1s of turning at the shipped anispeed must cover 36 deg (360 deg/s), got {} deg",
        heading.to_degrees()
    );
}
