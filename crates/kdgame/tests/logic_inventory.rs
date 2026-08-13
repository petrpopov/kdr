//! Headless real-data gate for the instancing layer: every `storage=`/`database=` on all 32
//! shipped maps resolves through `item_sets.txt` and the five item tables to concrete
//! [`ItemInstance`]s, and the known data rot along that chain is fixed by exact numbers.

mod shipped_corpus;

use kdgame::level::document::LevelDocument;
use kdgame::logic::inventory::{fill_object, ContainerContents, ItemInstance, UnresolvedItem};
use kdgame::logic::item_sets::ItemSets;
use kdgame::logic::items::ItemTables;
use kdgame::logic::objects::LevelObjects;
use kdgame::shell::Assets;
use std::collections::BTreeMap;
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

/// Every `storage=`/`database=` property on every placed object, corpus-wide, fed through
/// [`fill_object`]. Counted once here rather than duplicated per test, since several assertions
/// below are facets of the same pass over the same 32 maps.
struct Survey<'a> {
    /// `(level, object name, outcome)`, in traversal order.
    outcomes: Vec<(String, String, ContainerContents<'a>)>,
}

fn survey<'a>(
    documents: &[(String, LevelDocument)],
    sets: &ItemSets,
    tables: &'a ItemTables,
) -> Survey<'a> {
    let mut outcomes = Vec::new();
    for (level, document) in documents {
        let objects = LevelObjects::from_document(document);
        for object in objects.iter() {
            if let Some(outcome) = fill_object(object, sets, tables) {
                outcomes.push((level.clone(), object.name.clone(), outcome));
            }
        }
    }
    Survey { outcomes }
}

#[test]
fn every_storage_and_database_property_resolves_to_a_contents_outcome() {
    let Some(assets) = assets() else { return };
    let sets = ItemSets::load(&assets).expect("item_sets.txt");
    let tables = ItemTables::load(&assets).expect("item tables");
    let documents = documents(&assets);
    let survey = survey(&documents, &sets, &tables);

    // 151 containers (storage=) + 41 terminals (database=) = 192, matching the counts the item
    // layer's own gate (logic_items.rs) already asserts independently by reading the properties
    // directly rather than through LevelObject.
    assert_eq!(survey.outcomes.len(), 192);

    let mut empty = 0usize;
    let mut filled = 0usize;
    let mut unknown_set: Vec<String> = Vec::new();
    let mut unparsed_set: Vec<String> = Vec::new();
    for (level, name, outcome) in &survey.outcomes {
        match outcome {
            ContainerContents::Empty => empty += 1,
            ContainerContents::Filled(_) => filled += 1,
            ContainerContents::UnknownSet(set_name) => {
                unknown_set.push(format!("{level}: {name} -> {set_name}"))
            }
            ContainerContents::UnparsedSet(set_name) => {
                unparsed_set.push(format!("{level}: {name} -> {set_name}"))
            }
        }
    }
    // 27 properties carry no `items(...)` at all — the same number logic_items.rs measures for
    // the raw `storage=`/`database=` text, confirming LevelObject's typed reading changes nothing.
    assert_eq!(empty, 27);
    assert_eq!(filled, 192 - 27);
    // No shipped container or terminal names a set that is missing or one of the two unparsable
    // ones (`set_body`, `set_knee_left`) — both belong only to the player's starting kit.
    assert!(
        unknown_set.is_empty(),
        "containers naming a set item_sets.txt does not have: {unknown_set:?}"
    );
    assert!(
        unparsed_set.is_empty(),
        "containers naming set_body/set_knee_left: {unparsed_set:?}"
    );
}

#[test]
fn every_resolved_item_kind_is_counted_and_nothing_is_silently_unresolved() {
    let Some(assets) = assets() else { return };
    let sets = ItemSets::load(&assets).expect("item_sets.txt");
    let tables = ItemTables::load(&assets).expect("item tables");
    let documents = documents(&assets);
    let survey = survey(&documents, &sets, &tables);

    let mut kind_counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut total_items = 0usize;
    let mut all_unresolved: Vec<UnresolvedItem> = Vec::new();
    for (_, _, outcome) in &survey.outcomes {
        let ContainerContents::Filled(instantiated) = outcome else {
            continue;
        };
        all_unresolved.extend(instantiated.unresolved.iter().cloned());
        for item in &instantiated.items {
            total_items += 1;
            let kind = match item {
                ItemInstance::Key(_) => "key",
                ItemInstance::Money(_) => "money",
                ItemInstance::Implant(_) => "implant",
                ItemInstance::Camera(_) => "camera",
                ItemInstance::Shield(_) => "shield",
                ItemInstance::Weapon { .. } => "weapon",
                ItemInstance::Ammo { .. } => "ammo",
                ItemInstance::Armor(_) => "armor",
                ItemInstance::Scanner(_) => "scanner",
                ItemInstance::Grenade(_) => "grenade",
                ItemInstance::Medikit { .. } => "medikit",
                ItemInstance::Info { .. } => "info",
            };
            *kind_counts.entry(kind).or_default() += 1;
        }
    }

    // Measured independently over the corpus by a standalone probe walking the same three data
    // sources (LevelObjects, ItemSets, ItemTables) without going through `fill_object`, so a
    // regression here means the reader changed, not that the fixture was fitted to the code.
    assert_eq!(
        kind_counts,
        BTreeMap::from([
            ("ammo", 165),
            ("armor", 26),
            ("camera", 1),
            ("grenade", 4),
            ("implant", 6),
            ("info", 278),
            ("key", 5),
            ("medikit", 17),
            ("money", 15),
            ("scanner", 1),
            ("shield", 2),
            ("weapon", 17),
        ])
    );
    assert_eq!(total_items, 537);
    // No container or terminal on the shipped 32 maps references either authoring slip
    // (`henric_specialist`/`hustav44` live only in `*_normal` sets used by character spawn kits,
    // never by a placed object's storage=/database=), so the container-level unresolved list is
    // empty even though the item-table layer sees those two names.
    assert!(
        all_unresolved.is_empty(),
        "unexpected unresolved item references reachable from placed containers: {all_unresolved:?}"
    );
}

#[test]
fn the_two_dangling_item_set_references_surface_as_unresolved_weapon_calls() {
    // logic_items.rs proves `henric_specialist_normal`/`hustav44_normal` name items no table has;
    // this proves what `instantiate` does about it when asked directly, since no shipped
    // container reaches these two sets to exercise the path end-to-end (previous test).
    use kdgame::logic::inventory::instantiate;

    let Some(assets) = assets() else { return };
    let sets = ItemSets::load(&assets).expect("item_sets.txt");
    let tables = ItemTables::load(&assets).expect("item tables");

    for (set_name, missing_weapon) in [
        ("henric_specialist_normal", "henric_specialist"),
        ("hustav44_normal", "hustav44"),
    ] {
        let set = sets
            .get(set_name)
            .unwrap_or_else(|| panic!("{set_name} must parse"));
        let result = instantiate(&set.script, &tables);
        assert!(
            result.items.is_empty(),
            "{set_name} should resolve to no items, got {:?}",
            result.items
        );
        assert_eq!(
            result.unresolved,
            [UnresolvedItem {
                name: missing_weapon.to_owned(),
                call: "weapon",
            }]
        );
    }
}

#[test]
fn every_database_terminal_hands_out_only_encyclopedia_records() {
    // Measured fact about the shipped data, not a rule the language enforces: every one of the 15
    // distinct sets a `database=` property names contains only `info(...)` calls. If a future
    // dataset routes a physical item through a terminal, this is the test that will catch it
    // rather than the port silently treating an encyclopedia screen as an inventory.
    let Some(assets) = assets() else { return };
    let sets = ItemSets::load(&assets).expect("item_sets.txt");
    let tables = ItemTables::load(&assets).expect("item tables");
    let documents = documents(&assets);

    let mut non_info: Vec<String> = Vec::new();
    let mut database_containers = 0usize;
    for (level, document) in &documents {
        let objects = LevelObjects::from_document(document);
        for object in objects.iter() {
            let Some(database) = &object.database else {
                continue;
            };
            if database.items.is_empty() {
                continue;
            }
            database_containers += 1;
            let Some(outcome) = fill_object(object, &sets, &tables) else {
                continue;
            };
            let ContainerContents::Filled(instantiated) = outcome else {
                continue;
            };
            for item in &instantiated.items {
                if !matches!(item, ItemInstance::Info { .. }) {
                    non_info.push(format!(
                        "{level}: database items({}) -> {item:?}",
                        database.items
                    ));
                }
            }
        }
    }
    assert!(
        database_containers > 0,
        "expected at least one filled database corpus-wide"
    );
    assert!(
        non_info.is_empty(),
        "database terminal handing out a non-encyclopedia item: {non_info:?}"
    );
}

#[test]
fn a_worked_shipped_container_carries_its_measured_money_amount() {
    // china_town has a storage=`wisdom(60), items(money1000),weight(0), experience(100)` property;
    // `money1000` is a one-call set (`money(1000)`), so this is an end-to-end check that the exact
    // amount an item_sets record carries survives fill_object unchanged.
    let Some(assets) = assets() else { return };
    let sets = ItemSets::load(&assets).expect("item_sets.txt");
    let tables = ItemTables::load(&assets).expect("item tables");

    let maps = assets.base.join("Data_unpacked/kdr_maps/Maps");
    let bytes = std::fs::read(maps.join("china_town.mllev")).expect("china_town.mllev");
    let document = LevelDocument::parse("china_town", &bytes).expect("parse");
    let objects = LevelObjects::from_document(&document);

    let found = objects.iter().find_map(|object| {
        let storage = object.storage.as_ref()?;
        (storage.items == "money1000").then_some(object)
    });
    let object = found.expect("china_town must place a storage=items(money1000) container");
    let outcome = fill_object(object, &sets, &tables).expect("has storage");
    let ContainerContents::Filled(instantiated) = outcome else {
        panic!("money1000 must resolve, got {outcome:?}");
    };
    assert_eq!(instantiated.items, [ItemInstance::Money(Some(1000))]);
    assert!(instantiated.unresolved.is_empty());
}
