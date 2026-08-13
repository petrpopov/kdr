//! Headless real-data gate for the item layer: every shipped `item_sets.txt` record, every
//! `storage=` container and every `database=` terminal on all 32 maps.

mod shipped_corpus;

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

/// Все `.mllev` ШИПНУТОГО корпуса, разобранные. «32 карты» в числах ниже — это поставка.
///
/// Перечисление идёт через `shipped_corpus`: без него в список попадут `h_sandbox.mllev`
/// (песочница разработчика, остаётся на месте намеренно) и AppleDouble-двойники macOS
/// `._*.mllev`, на которых `LevelDocument::parse` просто падает («не парсится уровень»).
fn documents(assets: &Assets) -> Vec<(String, LevelDocument)> {
    let maps = assets.base.join("Data_unpacked/kdr_maps/Maps");
    shipped_corpus::shipped_files(&maps, "mllev")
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

#[test]
fn every_use_caption_resolves_to_a_str_res_key() {
    // `use=uo_maindoor` is not a behaviour selector: it is the caption key the UI looks up. If a
    // value had no string, the object would be usable but nameless on screen.
    use kdgame::logic::objects::LevelObjects;

    let Some(assets) = assets() else { return };
    let strings: BTreeSet<String> = load_logic_table(&assets, "str_res")
        .expect("str_res")
        .rows()
        .filter_map(|row| row.get("sys_name").map(str::to_owned))
        .collect();

    let (mut usable, mut missing) = (0usize, Vec::new());
    for (level, document) in documents(&assets) {
        for object in LevelObjects::from_document(&document).iter() {
            let Some(label) = &object.use_label else {
                continue;
            };
            usable += 1;
            if !strings.contains(label) {
                missing.push(format!("{level}: use({label})"));
            }
        }
    }
    assert_eq!(usable, 544, "usable objects corpus-wide");
    missing.sort();
    missing.dedup();
    assert!(
        missing.is_empty(),
        "captions with no str_res key: {missing:?}"
    );
}

#[test]
fn locked_objects_name_a_key_item_that_some_item_set_hands_out() {
    // `usekey=old_key` must match a `key(old_key)` somewhere, or the door can never be opened.
    use kdgame::logic::objects::LevelObjects;
    use kdgame::logic::things::ThingSpec;

    let Some(assets) = assets() else { return };
    let sets = ItemSets::load(&assets).expect("item_sets");
    let keys: BTreeSet<&str> = sets
        .iter()
        .flat_map(|set| set.script.items.iter())
        .filter_map(|item| match item {
            ThingSpec::Key(name) => Some(name.as_str()),
            _ => None,
        })
        .collect();

    let (mut locked, mut unobtainable) = (0usize, Vec::new());
    for (level, document) in documents(&assets) {
        for object in LevelObjects::from_document(&document).iter() {
            let Some(key) = &object.use_key else { continue };
            locked += 1;
            if !keys.contains(key.as_str()) {
                unobtainable.push(format!("{level}: usekey({key})"));
            }
        }
    }
    assert_eq!(locked, 46);
    unobtainable.sort();
    unobtainable.dedup();
    // One shipped lock is unopenable by key: `science`'s gate wants `sc_vorota_key`, which no
    // item set contains and no act `give`s. It is asserted by name so a reader regression that
    // loses keys shows up as a longer list, not as a silently plausible one.
    assert_eq!(unobtainable, ["science: usekey(sc_vorota_key)"]);
}

#[test]
fn the_grid_reaches_its_objects_through_the_object_table() {
    // End-to-end: a `.grid` property block names an object, and that object resolves to a placed
    // `.mllev` object with behaviour. `h_house`'s Door4 is the worked example.
    use kdgame::logic::grid::Grid;
    use kdgame::logic::objects::LevelObjects;

    let Some(assets) = assets() else { return };
    let maps = assets.base.join("Data_unpacked/kdr_maps");
    let bytes = std::fs::read(maps.join("Maps/h_house.mllev")).expect("h_house.mllev");
    let document = LevelDocument::parse("h_house", &bytes).expect("parse");
    let objects = LevelObjects::from_document(&document);
    let grid_bytes = std::fs::read(maps.join("Models/h_house.grid")).expect("h_house.grid");
    let grid = Grid::parse("h_house", &grid_bytes).expect("parse grid");

    let door_block = grid
        .properties
        .iter()
        .find(|property| property.maneuver_object_name == "door4")
        .expect("h_house.grid references door4");
    assert_ne!(
        door_block.height_dynamic_maneuverability, 0,
        "a door's passability is dynamic"
    );

    let door = objects
        .by_name(&door_block.maneuver_object_name)
        .next()
        .expect("door4 is placed on the map");
    assert_eq!(door.hitpoints, Some(99));
    assert!(door.is_destructible());
}

#[test]
fn all_five_item_tables_type_every_shipped_row() {
    use kdgame::logic::items::ItemTables;

    let Some(assets) = assets() else { return };
    let tables = ItemTables::load(&assets).expect("item tables must type-check");
    assert_eq!(
        (
            tables.weapons.len(),
            tables.ammunition.len(),
            tables.armors.len(),
            tables.equipment.len(),
            tables.grenades.len(),
        ),
        (49, 61, 13, 50, 9)
    );

    // A worked row, read through the real CP1251 bytes.
    let du = tables.weapons.get("du").expect("weapons.txt lists `du`");
    assert_eq!(du.common.name, "Дамский угодник");
    assert_eq!(du.basic_accuracy_percent, 60);
    assert!(du.barrel.is_some() && du.shell.is_some());
}

#[test]
fn the_item_namespaces_overlap_in_exactly_one_place() {
    // `ItemTables::kind_of` returns a single kind, so every overlap is a name it answers
    // ambiguously. There is exactly one, and it is deliberate content: `fiery_grenade` is both a
    // thrown grenade and a round of ammunition.
    use kdgame::logic::items::ItemTables;

    let Some(assets) = assets() else { return };
    let tables = ItemTables::load(&assets).expect("load");
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut collisions: Vec<&str> = Vec::new();
    let names = tables
        .weapons
        .keys()
        .chain(tables.ammunition.keys())
        .chain(tables.armors.keys())
        .chain(tables.equipment.keys())
        .chain(tables.grenades.keys());
    for name in names {
        if !seen.insert(name.as_str()) {
            collisions.push(name.as_str());
        }
    }
    assert_eq!(collisions, ["fiery_grenade"]);
}

#[test]
fn every_item_an_item_set_hands_out_resolves_to_a_typed_record() {
    // The end of the item chain: a set names an item, and the item tables say what it is. Keys
    // (`key(old_key)`) have no table of their own — they exist only as names — so they are the
    // one expected miss.
    use kdgame::logic::items::ItemTables;
    use kdgame::logic::things::ThingSpec;

    let Some(assets) = assets() else { return };
    let tables = ItemTables::load(&assets).expect("load");
    let sets = ItemSets::load(&assets).expect("item_sets");

    let (mut resolved, mut unresolved) = (0usize, Vec::new());
    for set in sets.iter() {
        for item in &set.script.items {
            let name = match item {
                ThingSpec::Key(_) | ThingSpec::Money(_) | ThingSpec::Info { .. } => continue,
                ThingSpec::Implant(name)
                | ThingSpec::Camera(name)
                | ThingSpec::Shield(name)
                | ThingSpec::Scanner(name)
                | ThingSpec::Grenade(name)
                | ThingSpec::Armor(name) => name.as_str(),
                ThingSpec::Weapon { name, .. }
                | ThingSpec::Ammo { name, .. }
                | ThingSpec::Medikit { name, .. } => name.as_str(),
            };
            // A set may nest another set by name; that is resolved elsewhere.
            if sets.get(name).is_some() {
                continue;
            }
            match tables.kind_of(name) {
                Some(_) => resolved += 1,
                None => unresolved.push(format!("{} -> {name}", set.name)),
            }
        }
    }
    assert_eq!(
        resolved, 225,
        "items handed out by sets and resolved to a table record"
    );
    unresolved.sort();
    unresolved.dedup();
    // The same two authoring slips the reference test records, and nothing else.
    assert_eq!(
        unresolved,
        [
            "henric_specialist_normal -> henric_specialist",
            "hustav44_normal -> hustav44",
        ]
    );
}

#[test]
fn every_weapon_has_ammunition_of_its_caliber() {
    // A weapon whose caliber no round matches could never be loaded.
    use kdgame::logic::items::ItemTables;

    let Some(assets) = assets() else { return };
    let tables = ItemTables::load(&assets).expect("load");
    let mut orphans: Vec<&str> = Vec::new();
    for weapon in tables.weapons.values() {
        let has_ammo = tables
            .ammunition
            .values()
            .any(|ammo| (ammo.caliber - weapon.caliber).abs() < 1e-6);
        if !has_ammo {
            orphans.push(weapon.common.sys_name.as_str());
        }
    }
    assert!(
        orphans.is_empty(),
        "weapons with no ammunition: {orphans:?}"
    );
}

/// ⭐ B0.2 on the shipped corpus: the `usewisdom = 150` rule at the tail of both `ReadVars` twins
/// (`0x42BDC7`..`0x42BDD0`) is what makes a key-locked object key-locked.
///
/// Without it every one of these would carry threshold `0`, and `sub_566F50`'s wisdom arm — which
/// runs even when the key is MISSING — would open all of them for anybody. This asserts the split
/// the shipped maps actually authored: some locks are meant to be pickable by a skilled character
/// (`50`..`100`), the rest are key-only.
#[test]
fn a_shipped_lock_is_either_pickable_at_an_authored_skill_or_key_only() {
    use kdgame::logic::objects::{LevelObject, LevelObjects, KEY_ONLY_WISDOM};

    let Some(assets) = assets() else { return };
    let keyed = |object: &LevelObject| {
        object
            .use_key
            .as_deref()
            .is_some_and(|key| !key.trim().is_empty())
    };

    let (mut key_only, mut pickable, mut zero) = (0usize, Vec::new(), Vec::new());
    for (level, document) in documents(&assets) {
        for object in LevelObjects::from_document(&document).iter() {
            if !keyed(object) {
                continue;
            }
            if object.use_wisdom == 0 {
                zero.push(format!("{level}: {}", object.name));
            } else if object.use_wisdom >= KEY_ONLY_WISDOM {
                key_only += 1;
            } else {
                pickable.push(object.use_wisdom);
            }
        }
    }

    assert!(
        zero.is_empty(),
        "a keyed object at threshold 0 opens for everyone -- the reader rule is not firing: {zero:?}"
    );
    assert_eq!(key_only, KEY_ONLY, "keyed placements at 150 or above");
    assert_eq!(pickable.len(), PICKABLE, "keyed placements below 150");
    pickable.sort_unstable();
    pickable.dedup();
    assert_eq!(
        pickable, PICKABLE_THRESHOLDS,
        "the thresholds the maps authored beside a key"
    );
    // And the forced value really is the one the disassembler shows, not a rounder-looking guess.
    assert_eq!(KEY_ONLY_WISDOM, 150);
}

const KEY_ONLY: usize = 31;
const PICKABLE: usize = 15;
const PICKABLE_THRESHOLDS: [i32; 6] = [50, 60, 62, 80, 90, 100];
