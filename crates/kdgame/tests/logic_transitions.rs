//! Headless real-data gate for `logic::transitions::resolve_exit` — the pure "I'm on level A,
//! I take exit N" decision function — plus one end-to-end headless map switch.
//!
//! The measurement below deliberately does NOT compute its expected numbers by calling
//! `resolve_exit` itself (that would just check the function against its own answer). Instead it
//! reads `LevelEntry::exits` directly and reuses `arrival` — a separate, already unit-tested
//! primitive (`logic/transitions.rs`'s own `#[cfg(test)]` module) — the same way a human auditing
//! `levels.txt` by hand would, and only THEN cross-checks `resolve_exit` against that independent
//! classification, transition by transition.

mod shipped_corpus;

use kdgame::logic::grid::Grid;
use kdgame::logic::levels::LevelTable;
use kdgame::logic::transitions::{arrival, resolve_exit, CrossingPoints, ExitOutcome};
use kdgame::shell::Assets;
use std::path::PathBuf;
use std::rc::Rc;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

/// The stem of every shipped `.mllev`, i.e. every map name a `resolve_exit` `is_shipped` predicate
/// should accept. Read straight off the `Maps` directory, independently of `LevelTable`.
///
/// Через `shipped_corpus`: иначе к 32 шипнутым картам добавятся `h_sandbox.mllev` (песочница
/// разработчика — остаётся на диске намеренно) и AppleDouble-двойники macOS, и золотое «31
/// играбельная строка» ниже перестанет мерить ПОСТАВКУ.
fn shipped_map_names() -> Vec<String> {
    let maps = game_dir().join("Data_unpacked/kdr_maps/Maps");
    shipped_corpus::shipped_stems(&maps, "mllev")
}

fn assets_and_table() -> Option<(Assets, LevelTable, Vec<String>)> {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return None;
    }
    let assets = Assets::new(base);
    let mut table = LevelTable::load(&assets).expect("levels.txt must parse");
    // Строка песочницы `h_sandbox` живёт в `Scripts/levels.txt` (игра обязана её видеть, иначе
    // песочница не грузится) — из ШИПНУТОГО корпуса, который меряют числа ниже, она выбывает.
    shipped_corpus::retain_shipped_levels(&mut table);
    let shipped = shipped_map_names();
    if shipped.is_empty() {
        eprintln!("skip: KDR maps corpus unavailable");
        return None;
    }
    Some((assets, table, shipped))
}

#[test]
fn every_shipped_playable_exit_is_classified_with_the_measured_corpus_numbers() {
    let Some((_assets, table, shipped)) = assets_and_table() else {
        return;
    };
    let is_shipped = |name: &str| shipped.iter().any(|ship| ship.eq_ignore_ascii_case(name));

    // The 31 rows that both have a `levels.txt` entry AND ship a `.mllev` -- `suburbia_night`
    // ships a map with no row, and 27 rows name the dead Power of Law: Missions campaign, which
    // ships no map (`docs/bugs/2026-07-31-shipped-data-rot.md`).
    let playable = table.playable(&shipped);
    assert_eq!(playable.len(), 31);

    let (mut total, mut dead, mut with_arrival, mut without_arrival, mut two_way) =
        (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut dead_examples: Vec<String> = Vec::new();

    for source in &playable {
        for (index, destination) in source.exits.iter().enumerate() {
            let Some(destination) = destination else {
                continue;
            };
            total += 1;
            let slot = index as u8 + 1;

            // Independent classification (direct field read + `arrival`, never `resolve_exit`).
            let expected = if is_shipped(destination) {
                let crossing = arrival(&table, destination, &source.name);
                match crossing {
                    Some(crossing) => {
                        with_arrival += 1;
                        if crossing.leads_back {
                            two_way += 1;
                        }
                    }
                    None => without_arrival += 1,
                }
                ExitOutcome::Arrives {
                    destination: destination.clone(),
                    crossing,
                }
            } else {
                dead += 1;
                dead_examples.push(format!("{} -> {destination}", source.name));
                ExitOutcome::UnshippedDestination(destination.clone())
            };

            let actual = resolve_exit(&table, &source.name, slot, is_shipped);
            assert_eq!(
                actual, expected,
                "{} exit {slot} ({destination}): resolve_exit disagrees with the independent \
                 classification",
                source.name,
            );
        }
    }

    // MEASURED numbers, not assumed ones. `total`/`with_arrival`/`two_way` match HANDOFF.md's
    // orientation figures (87 shipped transitions, 80 of them with a declared entry, 70 of THOSE
    // leading back) exactly -- those orientors were themselves measured over shipped-to-shipped
    // transitions only, which is exactly what this loop counts too.
    //
    // `dead` is the one figure the task description did not have an orientor for, and it measures
    // exactly ZERO: no exit out of a SHIPPED, PLAYABLE level ever targets the dead campaign. All 13
    // of the corpus's dead-destination exits (found by a companion measurement, not asserted here)
    // originate from other dead-campaign rows, which are never `playable` themselves and so never
    // appear as a `source` in this loop. This is reported, not forced to a guessed nonzero value.
    assert_eq!(total, 87, "non-none exits out of the 31 playable levels");
    assert_eq!(
        dead, 0,
        "exits from a playable level into the dead campaign"
    );
    assert!(dead_examples.is_empty(), "{dead_examples:?}");
    assert_eq!(
        with_arrival, 80,
        "exits whose destination declares a matching entry_N"
    );
    assert_eq!(
        without_arrival, 7,
        "shipped one-way exits (destination declares no entry_N back at all)"
    );
    assert_eq!(
        two_way, 70,
        "of the 80 with an arrival, how many also lead back"
    );
}

/// A second, independent measurement: how many of the FULL 58-row table's exits (including the 27
/// dead-campaign rows themselves) target an unshipped map. This is what actually contains the
/// dead-campaign traffic that the playable-only measurement above found none of -- confirming that
/// figure is a real fact about the graph's shape (the dead campaign only talks to itself) rather
/// than an artifact of `playable()` filtering the dead rows out before they could be counted.
#[test]
fn the_dead_campaigns_own_exits_never_reach_a_shipped_map_either() {
    let Some((_assets, table, shipped)) = assets_and_table() else {
        return;
    };
    let is_shipped = |name: &str| shipped.iter().any(|ship| ship.eq_ignore_ascii_case(name));

    let mut dead_to_unshipped = 0usize;
    let mut dead_to_shipped: Vec<String> = Vec::new();
    for level in &table.levels {
        let is_playable = shipped
            .iter()
            .any(|ship| ship.eq_ignore_ascii_case(&level.name));
        if is_playable {
            continue;
        }
        for destination in level.exits.iter().flatten() {
            if is_shipped(destination) {
                dead_to_shipped.push(format!("{} -> {destination}", level.name));
            } else {
                dead_to_unshipped += 1;
            }
        }
    }
    assert_eq!(
        dead_to_unshipped, 13,
        "exits among the dead campaign's own rows, targeting another dead-campaign row"
    );
    assert!(
        dead_to_shipped.is_empty(),
        "a dead-campaign row exiting into playable territory: {dead_to_shipped:?}"
    );
}

/// End to end, on real data: leaving `h_house` through exit 1 loads `china_town` and aims the
/// camera at the crossing point `china_town` itself declares for `h_house`.
#[test]
fn h_house_exit_1_leads_to_china_town_and_lands_on_its_crossing_point() {
    let Some((assets, table, shipped)) = assets_and_table() else {
        return;
    };
    let is_shipped = |name: &str| shipped.iter().any(|ship| ship.eq_ignore_ascii_case(name));

    let outcome = resolve_exit(&table, "h_house", 1, is_shipped);
    let ExitOutcome::Arrives {
        destination,
        crossing,
    } = outcome
    else {
        panic!("h_house exit 1 must lead somewhere real: {outcome:?}");
    };
    assert_eq!(destination, "china_town");
    let crossing = crossing.expect("china_town declares an entry back to h_house");
    // Independently known from `levels.txt` (HANDOFF.md / `logic_tables.rs`'s own gate): china_town
    // lists `h_house` as both its `exit_3` and `entry_3`, so the crossing is point 3 and two-way.
    assert_eq!(crossing.point, 3);
    assert!(crossing.leads_back);

    let assets = Rc::new(assets);
    let mut scene =
        kdgame::level::scene::GameScene::load(assets, &destination).expect("china_town must load");
    scene
        .aim_camera_at_entry(crossing.point)
        .expect("china_town has crossing point 3");

    // The expected aim point, recomputed independently of `aim_camera_at_entry` by reading
    // `china_town.grid` straight off disk -- the same technique `debug_flags.rs`'s
    // `point_centroid` uses, so this is not just checking the production camera math against
    // itself.
    let grid_path = game_dir().join("Data_unpacked/kdr_maps/Models/china_town.grid");
    let bytes = std::fs::read(&grid_path).expect("china_town.grid must ship");
    let grid = Grid::parse("china_town", &bytes).expect("china_town.grid must parse");
    let hexes = CrossingPoints::from_grid(&grid)
        .hexes(crossing.point)
        .to_vec();
    assert!(!hexes.is_empty(), "china_town must have crossing point 3");
    let mut min = grid.hexes[hexes[0]].center;
    let mut max = min;
    for &index in &hexes[1..] {
        let center = grid.hexes[index].center;
        for axis in 0..3 {
            min[axis] = min[axis].min(center[axis]);
            max[axis] = max[axis].max(center[axis]);
        }
    }
    let center = glam::Vec3::from_array([
        (min[0] + max[0]) * 0.5,
        (min[1] + max[1]) * 0.5,
        (min[2] + max[2]) * 0.5,
    ]);
    let target_direction = (center - scene.camera().position()).normalize();
    assert!(
        scene.camera().forward().dot(target_direction) > 0.999,
        "camera does not aim at china_town's crossing point 3 centroid: forward {:?} from {:?}, target {center:?}",
        scene.camera().forward(),
        scene.camera().position(),
    );
}
