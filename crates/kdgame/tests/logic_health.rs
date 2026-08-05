//! M6.1 corpus gate: `PopulationPlacement::health`, measured against the shipped maps.
//!
//! Mirrors `logic_people.rs`'s own `KDR_GAME_DIR` handling (silent skip when the corpus is not
//! mounted) and `logic_stance.rs`'s own `KDR_GAME_DIR`/`KDR_MAPS` corpus sweep (`GameScene::
//! load_from_bytes`, never touching a GPU) -- pins the ONE number this module's own task brief
//! asked to be measured before any code was written: how many placed bodies across the whole
//! shipped corpus actually get a live HP pool, versus how many stay `None` and why.

use kdgame::level::scene::GameScene;
use kdgame::logic::spawn::Section;
use kdgame::shell::Assets;
use std::path::PathBuf;
use std::rc::Rc;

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

fn corpus_available() -> bool {
    let base = game_dir();
    let maps = maps_dir();
    if base.is_dir() && maps.is_dir() {
        return true;
    }
    if std::env::var_os("KDR_GAME_DIR").is_some() {
        panic!(
            "KDR_GAME_DIR was set explicitly to {base:?} but it does not look like a game install"
        );
    }
    false
}

fn load(level: &str) -> Option<GameScene> {
    let bytes = std::fs::read(maps_dir().join(format!("{level}.mllev"))).ok()?;
    let assets = Rc::new(Assets::new(game_dir()));
    GameScene::load_from_bytes(assets, level, &bytes).ok()
}

/// A freshly placed body's health snapshot always starts full -- `Health::full`'s own contract
/// (`current == max`), checked once here so a future change to the loader that starts a body
/// partway spent (there is no save/load yet to justify one) is caught corpus-wide, not just on
/// whichever level a hand-written test happens to touch.
///
/// Also the "who gets `None`, and why" measurement `PopulationPlacement::health`'s own doc
/// promises: `Section::Traders` and an unresolved `sys_name` are the only two reasons, mirroring
/// `Self::sight` exactly (same section match, same two tables).
#[test]
fn health_over_the_shipped_corpus_starts_full_and_is_none_only_for_traders_or_unresolved_names() {
    if !corpus_available() {
        eprintln!("skip: KDR game dir/maps unavailable");
        return;
    }
    let mut levels: Vec<String> = std::fs::read_dir(maps_dir())
        .expect("maps dir readable")
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let path = entry.path();
            (path.extension()?.to_str()? == "mllev")
                .then(|| path.file_stem()?.to_str().map(str::to_owned))?
        })
        .collect();
    levels.sort();

    let (mut total, mut some, mut none_traders, mut none_unresolved) =
        (0usize, 0usize, 0usize, 0usize);
    let mut min_max = i32::MAX;
    let mut max_max = i32::MIN;

    for level in &levels {
        let Some(scene) = load(level) else { continue };
        for placement in scene.population_placements() {
            total += 1;
            match placement.health {
                Some(health) => {
                    some += 1;
                    assert_eq!(
                        health.current, health.max,
                        "{level}: a freshly placed body ({}) must start with current == max, got \
                         {health:?}",
                        placement.sys_name
                    );
                    min_max = min_max.min(health.max);
                    max_max = max_max.max(health.max);
                }
                None => {
                    if placement.section == Section::Traders {
                        none_traders += 1;
                    } else {
                        none_unresolved += 1;
                    }
                }
            }
        }
    }
    assert!(total > 0, "the corpus must place some bodies");
    assert_eq!(
        none_unresolved, 0,
        "every shipped People/Vehicles sys_name is expected to resolve against people.txt/tech.txt \
         -- a nonzero count here means a placed body's species is missing from the table, not a \
         trader"
    );
    eprintln!(
        "health over {} shipped maps: {some} of {total} placed bodies get a live HP pool \
         ({none_traders} None for Section::Traders, {none_unresolved} None for an unresolved \
         sys_name); max HP ranges {min_max}..={max_max} across the resolved bodies",
        levels.len()
    );
    // Pinned against the 2026-08-05 measurement (`cargo test -p kdgame --release --test
    // logic_health -- --nocapture`, all 32 shipped maps, KDR_MAPS default). Re-derive the same
    // way rather than hand-editing this number if a shipped table or map roster ever changes.
    assert_eq!(total, 943, "total placed bodies across the shipped corpus");
    assert_eq!(some, 929, "placed bodies that resolve a live HP pool");
    assert_eq!(
        none_traders, 14,
        "placed Section::Traders bodies (never have HP)"
    );
}
