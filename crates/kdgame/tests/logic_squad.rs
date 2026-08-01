//! Real-corpus gate for `logic::squad` -- the party-transfer piece of M4: does a squad land WHOLE
//! and UNDUPLICATED on a destination's crossing patch, across every shipped transition
//! (`tests/logic_transitions.rs`'s own 87-transition corpus, reused here by the same technique).
//!
//! `squad::land` takes no RNG at all (its own module doc: there is no shipped heading data to roll
//! against, so every arriving member gets a fixed facing) -- so "deterministic at one seed" holds
//! trivially, by construction, rather than needing a seed to hold it steady; this gate still checks
//! it directly (`land` called twice, same input, same output) rather than just asserting it away.

use kdgame::logic::grid::Grid;
use kdgame::logic::levels::LevelTable;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::load_spawn_table;
use kdgame::logic::spawn_runtime::populate;
use kdgame::logic::squad::{self, Squad, SquadMember};
use kdgame::logic::transitions::{arrival, CrossingPoints};
use kdgame::shell::Assets;
use std::collections::BTreeSet;
use std::path::PathBuf;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

/// `None` only means "genuinely no install configured or found" (no `KDR_GAME_DIR` and no default
/// path either). `KDR_GAME_DIR` set to a path that does not exist is a misconfiguration, not "no
/// install", and panics instead -- matching `tests/model_skin_mesh.rs::game_dir`'s own contract and
/// rationale exactly.
fn game_dir() -> Option<PathBuf> {
    match std::env::var_os("KDR_GAME_DIR") {
        Some(value) => {
            let path = PathBuf::from(&value);
            assert!(
                path.is_dir(),
                "KDR_GAME_DIR={} does not exist or is not a directory -- point it at a real \
                 ParadiseCrackedRemaster install, or unset it to fall back to the default \
                 ({DEFAULT_GAME_DIR})",
                path.display()
            );
            Some(path)
        }
        None => {
            let default = PathBuf::from(DEFAULT_GAME_DIR);
            default.is_dir().then_some(default)
        }
    }
}

/// The stem of every shipped `.mllev` -- identical technique to
/// `tests/logic_transitions.rs::shipped_map_names`, duplicated locally rather than shared because
/// neither file exposes the other as a library helper.
fn shipped_map_names(base: &std::path::Path) -> Vec<String> {
    let maps = base.join("Data_unpacked/kdr_maps/Maps");
    let Ok(entries) = std::fs::read_dir(&maps) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("mllev"))
                .then(|| path.file_stem()?.to_str().map(str::to_owned))
                .flatten()
        })
        .collect();
    names.sort();
    names
}

fn assets_and_table() -> Option<(Assets, LevelTable, Vec<String>)> {
    let base = game_dir()?;
    let shipped = shipped_map_names(&base);
    let assets = Assets::new(base);
    let table = LevelTable::load(&assets).expect("levels.txt must parse");
    if shipped.is_empty() {
        eprintln!("skip: KDR maps corpus unavailable");
        return None;
    }
    Some((assets, table, shipped))
}

fn synthetic_squad(size: usize) -> Squad {
    Squad {
        members: (0..size)
            .map(|index| SquadMember {
                person: format!("member_{index}"),
                label: "lbl".to_owned(),
                items: Vec::new(),
            })
            .collect(),
    }
}

/// `h_house.txt`'s own spawn table names exactly one `team == "player"` row (`Squad::form`'s own
/// module doc): the protagonist, `sys_name` `player`. Measured directly here, independently of
/// `level::scene`, so a change to `h_house.txt` or to `Squad::form`'s filter would show up as a
/// test failure rather than a silent behavior change.
#[test]
fn h_house_forms_a_one_member_squad_from_its_own_spawn_table() {
    let Some((assets, _table, _shipped)) = assets_and_table() else {
        return;
    };
    let grid_bytes = assets
        .grid_bytes("h_house")
        .expect("h_house.grid must ship");
    let grid = Grid::parse("h_house", &grid_bytes).expect("h_house.grid must parse");
    let spawn = load_spawn_table(&assets, "h_house").expect("h_house spawn table must load");
    let people = PeopleTables::load(&assets).expect("people tables must load");

    let mut rng = Lehmer::new(0xC0FF_EE42);
    let initial = populate(&spawn, &grid, &people, -1, &mut rng);
    // `player`'s own row carries `phase	0` (a non-empty, single-valued list) -- phase 0 is exactly
    // what a fresh session with no `-phase` override resolves against
    // (`level::scene::load_population`'s own `phase.map_or(0, ..)` default).
    let phase0 = populate(&spawn, &grid, &people, 0, &mut rng);
    let all: Vec<_> = initial.placed.into_iter().chain(phase0.placed).collect();

    let squad = Squad::form(&all);
    assert_eq!(
        squad.len(),
        1,
        "h_house.txt names exactly one team==player row"
    );
    assert_eq!(squad.members[0].person, "player");
}

/// End to end on real data: the one-member h_house squad lands on exactly the hex `arrival` +
/// `CrossingPoints` independently say china_town's crossing point 3 is made of (a subset check --
/// `land` picks the FIRST hex of the patch in grid order, which is a specific one of possibly
/// several, so this only asserts membership, not which one).
#[test]
fn the_h_house_squad_lands_on_china_towns_own_crossing_point_3() {
    let Some((assets, table, _shipped)) = assets_and_table() else {
        return;
    };
    let grid_bytes = assets
        .grid_bytes("china_town")
        .expect("china_town.grid must ship");
    let grid = Grid::parse("china_town", &grid_bytes).expect("china_town.grid must parse");

    let crossing = arrival(&table, "china_town", "h_house").expect("china_town declares an entry");
    assert_eq!(crossing.point, 3, "independently known from levels.txt");
    let landing_hexes = CrossingPoints::from_grid(&grid)
        .hexes(crossing.point)
        .to_vec();
    assert!(!landing_hexes.is_empty());

    let squad = synthetic_squad(1);
    let placed = squad::land(&squad, &grid, &landing_hexes);
    assert_eq!(placed.len(), 1, "the squad must not be lost");
    assert!(
        landing_hexes.contains(&placed[0].hex),
        "the squad member must land on china_town's own crossing-3 patch"
    );
}

/// The main gate: for every one of the corpus's 87 shipped-to-shipped transitions
/// (`tests/logic_transitions.rs`'s own measured total), landing squads of several sizes -- small
/// ones that fit inside the smallest shipped patch (6 hexes) and larger ones chosen specifically to
/// force the overflow path -- always gives every member its OWN hex and loses nobody, and does so
/// deterministically.
#[test]
fn every_shipped_transition_lands_every_squad_size_on_distinct_hexes_without_losing_anyone() {
    let Some((assets, table, shipped)) = assets_and_table() else {
        return;
    };
    let is_shipped = |name: &str| shipped.iter().any(|ship| ship.eq_ignore_ascii_case(name));
    let playable = table.playable(&shipped);

    // 1 and 3 are the real measured squad sizes this corpus ever forms (h_house: 1;
    // cybercenter/prison: 3, this module's own doc); 6 is exactly the smallest shipped patch; 9
    // forces every patch smaller than that into the overflow path.
    const SQUAD_SIZES: [usize; 4] = [1, 3, 6, 9];

    let mut transitions_checked = 0usize;
    let mut overflow_cases = 0usize;
    let mut grid_cache: std::collections::BTreeMap<String, Grid> =
        std::collections::BTreeMap::new();

    for source in &playable {
        for (index, destination_name) in source.exits.iter().enumerate() {
            let Some(destination_name) = destination_name else {
                continue;
            };
            if !is_shipped(destination_name) {
                // Measured elsewhere (`tests/logic_transitions.rs`) to never actually happen for a
                // playable source; skipped defensively rather than assumed away here too.
                continue;
            }
            let slot = index as u8 + 1;
            let _ = slot;

            let grid = grid_cache
                .entry(destination_name.clone())
                .or_insert_with(|| {
                    let bytes = assets.grid_bytes(destination_name).unwrap_or_else(|error| {
                        panic!("{destination_name}.grid must ship: {error}")
                    });
                    Grid::parse(destination_name, &bytes).unwrap_or_else(|error| {
                        panic!("{destination_name}.grid must parse: {error}")
                    })
                });

            let crossing = arrival(&table, destination_name, &source.name);
            let landing_hexes = crossing
                .map(|point| CrossingPoints::from_grid(grid).hexes(point.point).to_vec())
                .unwrap_or_default();

            transitions_checked += 1;
            for &size in &SQUAD_SIZES {
                if size > landing_hexes.len() {
                    overflow_cases += 1;
                }
                let squad = synthetic_squad(size);
                let first = squad::land(&squad, grid, &landing_hexes);
                assert_eq!(
                    first.len(),
                    size,
                    "{} <- {}: squad of {size} lost members (only {} landed)",
                    destination_name,
                    source.name,
                    first.len()
                );
                let hexes: BTreeSet<usize> = first.iter().map(|body| body.hex).collect();
                assert_eq!(
                    hexes.len(),
                    size,
                    "{} <- {}: squad of {size} did not get {size} DISTINCT hexes",
                    destination_name,
                    source.name
                );
                let second = squad::land(&squad, grid, &landing_hexes);
                assert_eq!(
                    first, second,
                    "{} <- {}: land() must be deterministic for the same inputs",
                    destination_name, source.name
                );
            }
        }
    }

    assert_eq!(
        transitions_checked, 87,
        "measured corpus total (tests/logic_transitions.rs)"
    );
    assert!(
        overflow_cases > 0,
        "this gate must actually exercise the overflow path at least once"
    );
}
