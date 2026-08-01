//! M4.6 measurement + Part-C regression: how many bodies `crate::logic::spawn_runtime::populate`
//! actually places once the level-load pass (`phase == -1`) and the campaign's current phase are
//! combined, on `h_house` and across the whole shipped corpus. Also the "population count matches
//! `populate`, on distinct hexes" gate the M4.6 task brief asks for, run against every shipped
//! level rather than just `h_house`.
//!
//! Prints its numbers (`cargo test -p kdgame --release --test logic_population -- --nocapture`)
//! so a report can quote them; the assertions themselves only check for gross regressions (a
//! level placing zero bodies, two bodies sharing a hex), not exact totals -- those are read off
//! the printed output instead of hardcoded, since the shipped spawn tables are the source of
//! truth, not a number typed into this file.

use kdgame::level::scene::GameScene;
use kdgame::logic::grid::Grid;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::{load_spawn_table, Section};
use kdgame::logic::spawn_runtime::populate;
use kdgame::shell::Assets;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

/// Same convention as `tests/model_skin_mesh.rs`: an explicit `KDR_GAME_DIR` override that then
/// can't be found is a misconfiguration (panic), not "corpus unavailable" (quiet skip).
fn corpus_available(base: &Path) -> bool {
    if base.is_dir() {
        return true;
    }
    if std::env::var_os("KDR_GAME_DIR").is_some() {
        panic!(
            "KDR_GAME_DIR was set explicitly to {base:?} but it does not look like a game install"
        );
    }
    false
}

/// Every level name with a `Scripts/Spawn/<level>.txt` table, across both overlays -- the same
/// enumeration `examples/dump_spawn.rs` uses for its own "every shipped level" pass.
fn shipped_levels(base: &Path) -> Vec<String> {
    let unpacked = base.join("Data_unpacked");
    let mut levels: Vec<String> = Vec::new();
    for overlay in ["kdr_scripts", "datavz"] {
        let Ok(entries) = std::fs::read_dir(unpacked.join(overlay).join("Scripts/Spawn")) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            if stem != "ai" && path.extension().is_some_and(|extension| extension == "txt") {
                levels.push(stem.to_owned());
            }
        }
    }
    levels.sort();
    levels.dedup();
    levels
}

/// One level's population, both spawn passes combined (module doc): counts by section, and
/// whether any two bodies of the SAME `populate` call landed on the same hex (a correctness bug in
/// `populate` itself, not something this crate should ever observe here -- `spawn_runtime.rs`'s
/// own corpus gate already covers this per-call invariant in isolation; this is a belt-and-braces
/// re-check at the level-of-a-real-level).
struct LevelPopulation {
    people: usize,
    vehicles: usize,
    traders: usize,
}

fn population_for(assets: &Assets, level: &str, phase: i32) -> Option<LevelPopulation> {
    let grid_bytes = assets.grid_bytes(level).ok()?;
    let grid = Grid::parse(level, &grid_bytes).ok()?;
    let people = PeopleTables::load(assets).ok()?;
    let table = load_spawn_table(assets, level).ok()?;

    let mut rng = Lehmer::new(0xC0FF_EE42);
    let initial = populate(&table, &grid, &people, -1, &mut rng);
    let this_phase = populate(&table, &grid, &people, phase, &mut rng);

    // Distinct-hex check: `populate` itself is not touched by this crate's own periметр, but this
    // re-affirms the property `logic_population`'s brief cares about ("different bodies, different
    // hexes") against real shipped tables, not just the synthetic fixtures `spawn_runtime.rs`'s own
    // tests use.
    for population in [&initial, &this_phase] {
        let mut seen: BTreeSet<usize> = BTreeSet::new();
        for body in &population.placed {
            assert!(
                seen.insert(body.hex),
                "{level}: two bodies from the SAME populate() call share hex {}",
                body.hex
            );
        }
    }

    let (mut people_count, mut vehicles, mut traders) = (0usize, 0usize, 0usize);
    for body in initial.placed.iter().chain(this_phase.placed.iter()) {
        match body.section {
            Section::People => people_count += 1,
            Section::Vehicles => vehicles += 1,
            Section::Traders => traders += 1,
        }
    }
    Some(LevelPopulation {
        people: people_count,
        vehicles,
        traders,
    })
}

#[test]
fn h_house_population_at_phase_zero() {
    let base = game_dir();
    if !corpus_available(&base) {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let assets = Assets::new(base);
    let Some(population) = population_for(&assets, "h_house", 0) else {
        eprintln!("skip: h_house data unavailable");
        return;
    };
    println!(
        "h_house @ phase 0: {} people, {} vehicles (tech), {} traders",
        population.people, population.vehicles, population.traders
    );
    assert!(
        population.people > 0,
        "h_house must place at least one Section::People body at phase 0"
    );
}

#[test]
fn population_across_every_shipped_level() {
    let base = game_dir();
    if !corpus_available(&base) {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let assets = Assets::new(base.clone());
    let levels = shipped_levels(&base);
    if levels.is_empty() {
        eprintln!("skip: no Scripts/Spawn tables found");
        return;
    }

    let (mut people_total, mut vehicles_total, mut traders_total) = (0usize, 0usize, 0usize);
    let mut levels_with_bodies = 0usize;
    for level in &levels {
        let Some(population) = population_for(&assets, level, 0) else {
            println!("{level}: population unavailable (no grid/people/spawn table)");
            continue;
        };
        println!(
            "{level:24} people={:<5} vehicles={:<4} traders={:<4}",
            population.people, population.vehicles, population.traders
        );
        people_total += population.people;
        vehicles_total += population.vehicles;
        traders_total += population.traders;
        if population.people + population.vehicles + population.traders > 0 {
            levels_with_bodies += 1;
        }
    }
    println!(
        "== {} levels, phase 0: {people_total} people, {vehicles_total} vehicles (tech, never \
         rendered -- tech.txt has no animations column), {traders_total} traders (never \
         rendered -- no skin/species table backs a trader identity) ==",
        levels.len()
    );
    assert!(
        levels.len() >= 30,
        "expected the full shipped level roster, got {levels:?}"
    );
    assert!(
        levels_with_bodies > 0,
        "at least one shipped level must place somebody"
    );
    assert!(
        people_total > 0,
        "the corpus as a whole must place at least one Section::People body"
    );
}

/// The Part-C brief's own gate, run across every shipped level rather than only `h_house`:
/// `GameScene`'s actually-rendered body count (`PreparedLevel::characters`) must equal how many
/// `Section::People` bodies `populate` placed for that level, UNLESS a body's own skin/species/
/// clip data failed to resolve (never observed on the shipped corpus, per this test's own
/// assertion) -- printed per level so a real loss would be visible, not silently averaged away.
#[test]
fn rendered_population_matches_populate_across_every_shipped_level() {
    let base = game_dir();
    if !corpus_available(&base) {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let assets = Rc::new(Assets::new(base.clone()));
    let levels = shipped_levels(&base);
    if levels.is_empty() {
        eprintln!("skip: no Scripts/Spawn tables found");
        return;
    }

    let mut mismatches: Vec<String> = Vec::new();
    for level in &levels {
        let Some(expected) = population_for(&Assets::new(base.clone()), level, 0) else {
            continue;
        };
        let scene = match GameScene::load(Rc::clone(&assets), level) {
            Ok(scene) => scene,
            Err(error) => {
                println!("{level}: level itself failed to load ({error}), skipping");
                continue;
            }
        };
        let rendered = scene.prepared().characters.len();
        println!(
            "{level:24} rendered={rendered:<5} populate(People)={:<5}",
            expected.people
        );
        if rendered != expected.people {
            mismatches.push(format!(
                "{level}: rendered {rendered}, populate(People) said {}",
                expected.people
            ));
        }
    }
    assert!(
        mismatches.is_empty(),
        "every People body populate() places should render on the shipped corpus (skin/species \
         data all resolves): {mismatches:?}"
    );
}
