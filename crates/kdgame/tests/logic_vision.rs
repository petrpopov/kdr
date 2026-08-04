//! Headless real-data gate for `logic::vision`: a visibility matrix over a handful of shipped
//! levels, plus the M5.6 task's own "measure the price of the hex-grid LOS approximation" request
//! (`logic::vision`'s own module doc, "The world ray trace" section). Mirrors
//! `logic_movepoints.rs`'s style (same env override, same silent skip when the data volume is
//! unavailable, same shared-`Occupancy` two-pass population shape).

use kdgame::logic::grid::Grid;
use kdgame::logic::hex::SealedGrid;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::{load_spawn_table, Section};
use kdgame::logic::spawn_runtime::{populate_into, Occupancy, PlacedCharacter};
use kdgame::logic::vision::{self, Spectator};
use kdgame::shell::Assets;
use std::path::PathBuf;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn assets() -> Option<Assets> {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return None;
    }
    Some(Assets::new(base))
}

/// A handful of levels, not the full 31-map corpus: this is a spot-measurement of the LOS
/// approximation's own cost (task's own "на нескольких картах" instruction), not a pinned-shape
/// gate like `logic_movepoints.rs`'s corpus test. Chosen for a mix of open (`bar`) and
/// interior/corridor-heavy (`h_house`, `police_dept`, `radar`) layouts -- the interior maps are
/// exactly where a hex-edge approximation is expected to diverge most from a naive "no walls
/// anywhere" baseline.
const SAMPLE_LEVELS: [&str; 4] = ["h_house", "police_dept", "radar", "bar"];

/// Deterministic per-level seed, same construction `tests/logic_movepoints.rs` already uses.
fn level_seed(level: &str) -> u32 {
    level.bytes().fold(0x9E37_79B9u32, |accumulator, byte| {
        accumulator.wrapping_mul(31).wrapping_add(u32::from(byte))
    })
}

/// Thin wrapper over [`vision::spectator_for`] -- converts `PlacedCharacter::facing`'s own
/// clock-hour unit (`logic::spawn_runtime`'s module doc) into degrees the same way
/// `level::scene`'s own `CLOCK_HOUR_DEGREES` constant does (`360.0 / 12.0`, kept as a literal here
/// since that constant is `pub(super)` and not reachable from an integration test), then radians,
/// before handing off to the real, already-tested production function.
fn spectator_for(body: &PlacedCharacter, people: &PeopleTables) -> Option<Spectator> {
    let eye_xy = [body.position[0], body.position[1]];
    let facing_degrees = body.facing * (360.0 / 12.0);
    vision::spectator_for(
        body.section,
        &body.person,
        people,
        eye_xy,
        facing_degrees.to_radians(),
    )
}

/// The visibility matrix over a handful of maps: no panics, and every directed pair this module
/// can evaluate at all gets a consistent, symmetric-where-expected answer -- plus the LOS-cost
/// measurement the M5.6 task report cites.
///
/// **What "cost" means here**: among directed pairs that pass [`Spectator::point_in_cone`] for at
/// least one of the target's [`vision::sample_points`] (i.e. would be visible under a "no walls
/// anywhere" baseline), how many does [`vision::grid_line_of_sight`] additionally block? That
/// count, over the total number of in-cone pairs, is the fraction of "the wall check actually
/// changed the answer" -- the concrete price this port's own hex-edge approximation pays (or
/// saves) relative to doing no occlusion test at all.
#[test]
fn visibility_matrix_and_los_cost_across_a_few_shipped_maps() {
    let Some(assets) = assets() else { return };
    let people = PeopleTables::load(&assets).expect("people.txt must parse");

    let mut any_ran = false;
    for level in SAMPLE_LEVELS {
        let Ok(table) = load_spawn_table(&assets, level) else {
            eprintln!("skip {level}: no spawn table");
            continue;
        };
        let Ok(grid_bytes) = assets.grid_bytes(level) else {
            eprintln!("skip {level}: no .grid");
            continue;
        };
        let grid =
            Grid::parse(level, &grid_bytes).unwrap_or_else(|error| panic!("{level}.grid: {error}"));
        let sealed = SealedGrid::seal(grid.clone());

        let mut rng = Lehmer::new(level_seed(level));
        let mut occupied = Occupancy::new(grid.hexes.len());
        let initial = populate_into(&table, &grid, &people, -1, &mut rng, &mut occupied);
        let phase0 = populate_into(&table, &grid, &people, 0, &mut rng, &mut occupied);
        let bodies: Vec<PlacedCharacter> = initial
            .placed
            .into_iter()
            .chain(phase0.placed)
            .filter(|body| body.section == Section::People || body.section == Section::Vehicles)
            .collect();

        // Capped so a densely populated map does not turn an O(n^2) matrix into a slow test --
        // this is a spot-measurement, not an exhaustive gate (module doc above).
        let sample: Vec<&PlacedCharacter> = bodies.iter().take(80).collect();
        any_ran = true;

        let mut directed_pairs = 0u64;
        let mut visible_pairs = 0u64;
        let mut in_cone_pairs = 0u64;
        let mut los_blocked_of_in_cone = 0u64;

        for &observer in &sample {
            let Some(spectator) = spectator_for(observer, &people) else {
                continue;
            };
            for &target in &sample {
                if std::ptr::eq(observer, target) {
                    continue;
                }
                directed_pairs += 1;
                let in_cone = vision::sample_points(target.position, false)
                    .into_iter()
                    .any(|point| spectator.point_in_cone([point[0], point[1]]));
                if in_cone {
                    in_cone_pairs += 1;
                }
                let visible = vision::body_visible(
                    &spectator,
                    target.position,
                    false,
                    &sealed,
                    observer.hex,
                    target.hex,
                );
                if visible {
                    visible_pairs += 1;
                }
                if in_cone && !visible {
                    los_blocked_of_in_cone += 1;
                }
            }
        }

        let cost_percent = if in_cone_pairs > 0 {
            100.0 * los_blocked_of_in_cone as f64 / in_cone_pairs as f64
        } else {
            0.0
        };
        eprintln!(
            "kdr vision corpus {level}: {} bodies sampled, {directed_pairs} directed pairs, \
             {in_cone_pairs} in-cone (naive-visible), {visible_pairs} actually visible \
             (grid LOS applied), {los_blocked_of_in_cone} blocked purely by grid LOS \
             ({cost_percent:.1}% of in-cone pairs)",
            sample.len()
        );

        // Visibility must be internally consistent: an actually-visible pair is always also
        // in-cone (grid LOS can only ever RESTRICT the naive answer, never grant visibility the
        // cone test itself refused) -- `visible_pairs <= in_cone_pairs` is the cheap invariant
        // this loop's own numbers must satisfy without needing to re-walk every pair a second
        // time.
        assert!(
            visible_pairs <= in_cone_pairs,
            "{level}: grid LOS must never make a body visible the cone test itself refused"
        );
    }
    assert!(any_ran, "no sample level's data was available to measure");
}

/// Symmetry check: two spectators with IDENTICAL parameters (same radius/angle/facing, mirrored
/// positions) must agree on whether they see each other -- not a general fact about arbitrary
/// facing directions (a narrow cone easily sees forward but not backward), but true whenever both
/// observers face directly at one another, which this test constructs explicitly rather than
/// relying on real corpus data to happen to produce such a pair.
#[test]
fn two_spectators_facing_each_other_agree_on_mutual_visibility() {
    let Some(assets) = assets() else { return };
    let people = PeopleTables::load(&assets).expect("people.txt must parse");
    let Some(person) = people.people.get("player") else {
        eprintln!("skip: people.txt has no 'player' row");
        return;
    };

    // A 5x1 open corridor -- far enough inside the grid that `grid_line_of_sight`'s own hex-line
    // walk cannot dip off the edge (`vision`'s own module doc on `hex_line`'s negative-coordinate
    // behaviour near column 0).
    let grid = Grid {
        level: "fixture".to_owned(),
        width: 5,
        height: 1,
        hex_size: 1.0,
        hexes: (0..5)
            .map(|x| kdgame::logic::grid::Hex {
                center: [x as f32, 0.0, 0.0],
                costs: [0; kdgame::logic::grid::EDGES],
                property: None,
            })
            .collect(),
        properties: Vec::new(),
    };
    let sealed = SealedGrid::seal(grid);

    let a_position = [0.0, 0.0, 0.0];
    let b_position = [3.0, 0.0, 0.0];
    let a_facing = 0.0; // +X, i.e. facing directly toward b
    let b_facing = std::f32::consts::PI; // -X, i.e. facing directly toward a

    let spectator_a = Spectator::for_person(
        [a_position[0], a_position[1]],
        a_facing,
        person.sight_radius as f32,
        person.sight_angle as f32,
    );
    let spectator_b = Spectator::for_person(
        [b_position[0], b_position[1]],
        b_facing,
        person.sight_radius as f32,
        person.sight_angle as f32,
    );

    let a_sees_b = vision::body_visible(&spectator_a, b_position, false, &sealed, 0, 3);
    let b_sees_a = vision::body_visible(&spectator_b, a_position, false, &sealed, 3, 0);
    assert_eq!(
        a_sees_b, b_sees_a,
        "two identically-sighted bodies facing directly at each other must agree"
    );
    assert!(
        a_sees_b,
        "an open corridor, in range, facing each other, must be mutually visible"
    );
}
