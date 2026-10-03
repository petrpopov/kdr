//! Прогоняет парсер `ThingScript` по каждому скрипту, который содержат поставочные данные — содержимое `item_sets.txt` плюс свойства `storage=` и `database=` всех 32 карт — и сообщает, что не разбирается и какие названные имена не имеют записи в таблице предметов.
//!
//! Использование: `cargo run -q -p kdgame --example probe_thing_scripts --release`

use std::collections::BTreeSet;
use std::path::PathBuf;

use kdgame::data::level::document::LevelDocument;
use kdgame::data::table::Table;
use kdgame::data::tables::load_logic_table;
use kdgame::data::Assets;
use kdgame::logic::params::{DatabaseSpec, StorageSpec};
use kdgame::logic::things::ThingScript;

fn names(table: &Table) -> BTreeSet<String> {
    table
        .rows()
        .filter_map(|row| row.get("sys_name").map(str::to_owned))
        .collect()
}

fn main() {
    let base = PathBuf::from(
        std::env::var("KDR_GAME_DIR")
            .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned()),
    );
    let assets = Assets::new(base.clone());

    let mut known: BTreeSet<String> = BTreeSet::new();
    for table in ["weapons", "ammunition", "armors", "equipment", "grenades"] {
        known.extend(names(&load_logic_table(&assets, table).expect("table")));
    }
    let item_sets = load_logic_table(&assets, "item_sets").expect("item_sets");
    let set_names = names(&item_sets);
    known.extend(set_names.iter().cloned());

    println!("== item_sets.txt ==");
    let (mut ok, mut failed) = (0usize, 0usize);
    let mut unknown: BTreeSet<String> = BTreeSet::new();
    for row in item_sets.rows() {
        let content = row.get("content").unwrap_or_default();
        let name = row.get("sys_name").unwrap_or_default();
        match ThingScript::parse(content) {
            Ok(script) => {
                ok += 1;
                for referenced in script.referenced_names() {
                    if !known.contains(referenced) {
                        unknown.insert(format!("{name} -> {referenced}"));
                    }
                }
            }
            Err(error) => {
                failed += 1;
                println!("  FAIL {name}: {error}   [{content}]");
            }
        }
    }
    println!("  parsed {ok}, failed {failed}");
    println!(
        "  references with no item/set of that name: {}",
        unknown.len()
    );
    for entry in unknown.iter().take(20) {
        println!("    {entry}");
    }

    println!("== .mllev storage= / database= ==");
    let maps = base.join("Data_unpacked/kdr_maps/Maps");
    let mut levels: Vec<PathBuf> = std::fs::read_dir(&maps)
        .expect("maps")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("mllev"))
        })
        .collect();
    levels.sort();
    let (mut containers, mut databases) = (0usize, 0usize);
    let mut missing: BTreeSet<String> = BTreeSet::new();
    let mut empty_items: BTreeSet<String> = BTreeSet::new();
    for path in levels {
        let level = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let bytes = std::fs::read(&path).expect("read");
        let document = LevelDocument::parse(&level, &bytes).expect("parse");
        for placement in &document.object_placements {
            if let Some(value) = placement.property("storage") {
                containers += 1;
                let storage = StorageSpec::parse(value);
                if storage.items.is_empty() {
                    empty_items.insert(format!("{level}: storage [{value}]"));
                } else if !set_names.contains(&storage.items) {
                    missing.insert(format!("{level}: storage items({})", storage.items));
                }
            }
            if let Some(value) = placement.property("database") {
                databases += 1;
                let database = DatabaseSpec::parse(value);
                if database.items.is_empty() {
                    empty_items.insert(format!("{level}: database [{value}]"));
                } else if !set_names.contains(&database.items) {
                    missing.insert(format!("{level}: database items({})", database.items));
                }
            }
        }
    }
    println!("  containers {containers}, databases {databases}");
    println!("  items(...) naming no item_sets record: {}", missing.len());
    for entry in missing.iter().take(20) {
        println!("    {entry}");
    }
    println!(
        "  properties with no items(...) at all: {}",
        empty_items.len()
    );
    for entry in empty_items.iter().take(10) {
        println!("    {entry}");
    }
}
