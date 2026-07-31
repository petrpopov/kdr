//! Headless real-data gate for the item layer: every shipped `item_sets.txt` record, every
//! `storage=` container and every `database=` terminal on all 32 maps.

use kdgame::level::document::LevelDocument;
use kdgame::logic::item_sets::ItemSets;
use kdgame::logic::params::{DatabaseSpec, StorageSpec};
use kdgame::logic::tables::load_logic_table;
use kdgame::shell::Assets;
use std::collections::BTreeSet;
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

fn documents(assets: &Assets) -> Vec<(String, LevelDocument)> {
    let maps = assets.base.join("Data_unpacked/kdr_maps/Maps");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&maps)
        .expect("read maps")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("mllev"))
        })
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|path| {
            let level = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default()
                .to_owned();
            let bytes = std::fs::read(&path).expect("read level");
            let document = LevelDocument::parse(&level, &bytes).expect("parse level");
            (level, document)
        })
        .collect()
}

#[test]
fn all_but_two_shipped_item_sets_parse_and_the_two_are_the_ones_the_original_also_rejects() {
    let Some(assets) = assets() else { return };
    let sets = ItemSets::load(&assets).expect("item_sets.txt");
    assert_eq!(sets.len(), 252);

    let mut failed: Vec<&str> = sets
        .diagnostics()
        .iter()
        .map(|diagnostic| diagnostic.name.as_str())
        .collect();
    failed.sort_unstable();
    // `set_body` passes implants to `armor`, which takes one argument; `set_knee_left` uses the
    // non-keyword `equip`. Both are parse errors in the original too (itemsets.log).
    assert_eq!(failed, ["set_body", "set_knee_left"]);
}

#[test]
fn every_item_a_set_hands_out_exists_in_some_item_table() {
    let Some(assets) = assets() else { return };
    let sets = ItemSets::load(&assets).expect("item_sets.txt");
    let mut known: BTreeSet<String> = BTreeSet::new();
    for table in ["weapons", "ammunition", "armors", "equipment", "grenades"] {
        known.extend(
            load_logic_table(&assets, table)
                .expect("table")
                .rows()
                .filter_map(|row| row.get("sys_name").map(str::to_owned)),
        );
    }
    known.extend(sets.iter().map(|set| set.name.clone()));

    let mut dangling: Vec<String> = Vec::new();
    for set in sets.iter() {
        for name in set.script.referenced_names() {
            if !known.contains(name) {
                dangling.push(format!("{} -> {name}", set.name));
            }
        }
    }
    dangling.sort();
    dangling.dedup();
    // Two shipped references point at items that do not exist under that name — an authoring
    // slip (`*_normal` variants referring to a base name that was never added).
    assert_eq!(
        dangling,
        [
            "henric_specialist_normal -> henric_specialist",
            "hustav44_normal -> hustav44",
        ]
    );
}

#[test]
fn every_container_and_terminal_names_an_item_set_that_exists() {
    let Some(assets) = assets() else { return };
    let sets = ItemSets::load(&assets).expect("item_sets.txt");
    // The two records that fail to parse are still real names a container may reference, so the
    // existence check uses the table's keys, not just the sets that parsed.
    let mut names: BTreeSet<String> = sets.iter().map(|set| set.name.clone()).collect();
    names.extend(
        sets.diagnostics()
            .iter()
            .map(|diagnostic| diagnostic.name.clone()),
    );

    let (mut containers, mut databases, mut without_items) = (0usize, 0usize, 0usize);
    let mut missing: Vec<String> = Vec::new();
    for (level, document) in documents(&assets) {
        for placement in &document.object_placements {
            if let Some(value) = placement.property("storage") {
                containers += 1;
                let storage = StorageSpec::parse(value);
                if storage.items.is_empty() {
                    without_items += 1;
                } else if !names.contains(&storage.items) {
                    missing.push(format!("{level}: storage items({})", storage.items));
                }
            }
            if let Some(value) = placement.property("database") {
                databases += 1;
                let database = DatabaseSpec::parse(value);
                if database.items.is_empty() {
                    without_items += 1;
                } else if !names.contains(&database.items) {
                    missing.push(format!("{level}: database items({})", database.items));
                }
            }
        }
    }
    assert_eq!((containers, databases), (151, 41));
    assert!(missing.is_empty(), "containers naming no set: {missing:?}");
    // 27 properties carry no `items(...)` at all (15 distinct spellings) — empty containers
    // (`weight(100)`) and shipped typos (`weigth(30)`, `storage(money23)` where `items` was
    // meant). The engine reads "" for them and so do we.
    assert_eq!(without_items, 27);
}

#[test]
fn container_capacity_and_skill_checks_read_as_numbers() {
    let Some(assets) = assets() else { return };
    let mut with_wisdom = 0usize;
    let mut heaviest = 0i32;
    for (_, document) in documents(&assets) {
        for placement in &document.object_placements {
            let Some(value) = placement.property("storage") else {
                continue;
            };
            let storage = StorageSpec::parse(value);
            assert!(storage.weight >= 0, "negative capacity in {value:?}");
            heaviest = heaviest.max(storage.weight);
            if storage.wisdom > 0 {
                with_wisdom += 1;
            }
        }
    }
    assert!(
        with_wisdom > 10,
        "expected locked containers corpus-wide, found {with_wisdom}"
    );
    assert!(heaviest >= 90, "heaviest container capacity was {heaviest}");
}
