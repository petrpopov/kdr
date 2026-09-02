//! M7.0a: end-to-end test for `loadout::equip` -- turning a body's seven name columns
//! into a live, slotted inventory.

use kdgame::logic::death::Group;
use kdgame::logic::inventory::ItemInstance;
use kdgame::logic::item_sets::ItemSets;
use kdgame::logic::items::{DamageType, ItemCommon, ItemTables, WeaponInfo};
use kdgame::logic::loadout;
use kdgame::logic::spawn::Section;
use kdgame::logic::spawn_runtime::PlacedCharacter;
use kdgame::logic::table::Table;

fn common(sys_name: &str) -> ItemCommon {
    ItemCommon {
        sys_name: sys_name.to_owned(),
        name: String::new(),
        basic_cost: 0,
        item_model: format!("weapons/{sys_name}"),
        item_shader: String::new(),
        item_width: 0,
        item_height: 0,
        description: String::new(),
    }
}

fn weapon_info(sys_name: &str) -> WeaponInfo {
    WeaponInfo {
        common: common(sys_name),
        weight: 0.0,
        min_rank: 0,
        hold_type: "rifle".to_owned(),
        strength: 0,
        wisdom: 0,
        caliber: 0.0,
        qty_in_aim_shot: 0,
        qty_in_auto_shot: 0,
        mp_to_shot: 0,
        mp_to_reload: 0,
        basic_damage: 0,
        additional_damage: 0,
        basic_damage_type: DamageType::None,
        additional_damage_type: DamageType::None,
        range: 0,
        basic_quality: 0,
        basic_accuracy_percent: 0,
        shot_sound: String::new(),
        autoshot_sound: String::new(),
        ammo_load_sound: String::new(),
        hold_model: sys_name.to_owned(),
        flash_effect_name: String::new(),
        barrel: None,
        shell: None,
        max_scatter: 0,
    }
}

fn tables_with(weapons: &[(&str, &str)]) -> ItemTables {
    let mut tables = ItemTables::default();
    for (name, hold) in weapons {
        let mut w = weapon_info(name);
        w.hold_type = (*hold).to_owned();
        tables.weapons.insert((*name).to_owned(), w);
    }
    tables
}

fn sets_from_table(rows: &str) -> ItemSets {
    let text = format!("sys_name\tcontent\tcaliber\tdescription\r\n{rows}");
    let table = Table::parse("item_sets.txt", text.as_bytes()).expect("parse");
    ItemSets::from_table(&table)
}

fn body_with_columns(columns: Vec<(&'static str, Vec<String>)>) -> PlacedCharacter {
    PlacedCharacter {
        person: "test".to_owned(),
        section: Section::People,
        hex: 0,
        position: [0.0; 3],
        facing_degrees: 0.0,
        team: String::new(),
        label: String::new(),
        zone: String::new(),
        record: 0,
        items: columns,
    }
}

fn empty_body() -> PlacedCharacter {
    body_with_columns(vec![
        ("hands", Vec::new()),
        ("implants", Vec::new()),
        ("backpack", Vec::new()),
        ("body", Vec::new()),
        ("head", Vec::new()),
        ("knee_left", Vec::new()),
        ("knee_right", Vec::new()),
    ])
}

#[test]
fn empty_columns_produce_an_empty_inventory_and_empty_diagnostics() {
    let tables = tables_with(&[("rifle", "rifle")]);
    let sets = ItemSets::default();
    let body = empty_body();
    let loadout = loadout::equip(&sets, &tables, &body);
    assert!(
        loadout.inventory.is_empty_of_items(),
        "inventory must be empty"
    );
    assert!(loadout.unresolved.is_empty(), "unresolved must be empty");
    assert!(
        loadout.unknown_names.is_empty(),
        "unknown_names must be empty"
    );
    assert!(loadout.overflow.is_empty(), "overflow must be empty");
}

#[test]
fn a_single_weapon_in_hands_lands_exactly_in_slot_3() {
    let tables = tables_with(&[("ak74", "rifle")]);
    let sets = ItemSets::default();
    let body = body_with_columns(vec![
        ("hands", vec!["ak74".to_owned()]),
        ("implants", Vec::new()),
        ("backpack", Vec::new()),
        ("body", Vec::new()),
        ("head", Vec::new()),
        ("knee_left", Vec::new()),
        ("knee_right", Vec::new()),
    ]);
    let loadout = loadout::equip(&sets, &tables, &body);
    assert_eq!(loadout.inventory.slot_count(), 22, "backpack not grown");
    assert!(
        matches!(
            loadout.inventory.slot(3),
            Some(ItemInstance::Weapon { weapon, .. }) if weapon.common.sys_name == "ak74"
        ),
        "slot 3 must hold the weapon"
    );
    // Slot 22 is the backpack start -- must still be empty when backpack is unused.
    assert!(
        loadout.inventory.slot(22).is_none(),
        "backpack start slot must be empty"
    );
    assert!(loadout.unknown_names.is_empty());
    assert!(loadout.overflow.is_empty());
}

/// Every item a multi-call set produces really is inserted -- run against `backpack`, the ONLY
/// group that grows, so the count answers "did the walk place them all" and nothing else.
///
/// The sibling test below deliberately runs the same set against a one-slot group; between them
/// the two sides of "does a group bound the insert" are both nailed down.
#[test]
fn every_item_of_a_set_lands_when_the_group_can_hold_them() {
    let tables = tables_with(&[("rifle", "rifle"), ("pistol", "pistol")]);
    let sets = sets_from_table("army_set\tweapon(rifle) weapon(pistol)\t\t\r\n");
    let body = body_with_columns(vec![
        ("hands", Vec::new()),
        ("implants", Vec::new()),
        ("backpack", vec!["army_set".to_owned()]),
        ("body", Vec::new()),
        ("head", Vec::new()),
        ("knee_left", Vec::new()),
        ("knee_right", Vec::new()),
    ]);
    let loadout = loadout::equip(&sets, &tables, &body);
    // Counted by hand off the set's own text: `weapon(rifle) weapon(pistol)` is two calls.
    assert_eq!(
        loadout.inventory.iter_group(Group::Backpack).count(),
        2,
        "both weapons of the set must be in the backpack"
    );
    assert!(
        loadout.overflow.is_empty(),
        "the backpack grows, never fills"
    );
    // The rejected hypothesis: a set is NOT collapsed to its first call.
    assert_ne!(
        loadout.inventory.iter_group(Group::Backpack).count(),
        1,
        "a multi-call set must not be reduced to one item"
    );
}

#[test]
fn a_set_larger_than_its_group_overflows_the_remainder() {
    // Two weapons in the set; Hands has exactly one slot, so the first goes into inventory
    // and the second overflows.
    let tables = tables_with(&[("rifle", "rifle"), ("pistol", "pistol")]);
    let sets = sets_from_table("army_set\tweapon(rifle) weapon(pistol)\t\t\r\n");
    let body = body_with_columns(vec![
        ("hands", vec!["army_set".to_owned()]),
        ("implants", Vec::new()),
        ("backpack", Vec::new()),
        ("body", Vec::new()),
        ("head", Vec::new()),
        ("knee_left", Vec::new()),
        ("knee_right", Vec::new()),
    ]);
    let loadout = loadout::equip(&sets, &tables, &body);
    let hands_count = loadout.inventory.iter_group(Group::Hands).count();
    assert_eq!(hands_count, 1, "Hands has exactly one slot");
    assert_eq!(
        loadout.overflow.len(),
        1,
        "second item from the set overflows"
    );
    assert!(matches!(loadout.overflow[0].1, ItemInstance::Weapon { .. }));
}

#[test]
fn head_overflow_second_item_goes_to_overflow_first_stays_in_inventory() {
    let tables = tables_with(&[("hat1", "freehands"), ("hat2", "freehands")]);
    let sets = ItemSets::default();
    let body = body_with_columns(vec![
        ("hands", Vec::new()),
        ("implants", Vec::new()),
        ("backpack", Vec::new()),
        ("body", Vec::new()),
        ("head", vec!["hat1".to_owned(), "hat2".to_owned()]),
        ("knee_left", Vec::new()),
        ("knee_right", Vec::new()),
    ]);
    let loadout = loadout::equip(&sets, &tables, &body);
    // Head is group 1, range [1..2), exactly one slot at index 1.
    assert!(
        matches!(
            loadout.inventory.slot(1),
            Some(ItemInstance::Weapon { weapon, .. }) if weapon.common.sys_name == "hat1"
        ),
        "slot 1 must hold the first head item"
    );
    assert_eq!(loadout.overflow.len(), 1, "second head item overflows");
    assert!(matches!(
        loadout.overflow[0].1,
        ItemInstance::Weapon { weapon, .. } if weapon.common.sys_name == "hat2"
    ));
    // The opposite side of the boundary: one item does NOT overflow.
    let body_one = body_with_columns(vec![
        ("hands", Vec::new()),
        ("implants", Vec::new()),
        ("backpack", Vec::new()),
        ("body", Vec::new()),
        ("head", vec!["hat1".to_owned()]),
        ("knee_left", Vec::new()),
        ("knee_right", Vec::new()),
    ]);
    let loadout_one = loadout::equip(&sets, &tables, &body_one);
    assert!(
        loadout_one.overflow.is_empty(),
        "one head item must not overflow"
    );
}

#[test]
fn an_unknown_name_appears_in_unknown_names_and_the_next_item_still_lands_in_inventory() {
    let tables = tables_with(&[("rifle", "rifle")]);
    let sets = ItemSets::default();
    let body = body_with_columns(vec![
        (
            "hands",
            vec!["nonexistent_weapon".to_owned(), "rifle".to_owned()],
        ),
        ("implants", Vec::new()),
        ("backpack", Vec::new()),
        ("body", Vec::new()),
        ("head", Vec::new()),
        ("knee_left", Vec::new()),
        ("knee_right", Vec::new()),
    ]);
    let loadout = loadout::equip(&sets, &tables, &body);
    assert_eq!(
        loadout.unknown_names,
        vec!["nonexistent_weapon".to_owned()],
        "unknown name recorded"
    );
    assert!(
        matches!(
            loadout.inventory.slot(3),
            Some(ItemInstance::Weapon { weapon, .. }) if weapon.common.sys_name == "rifle"
        ),
        "the known weapon must still land in slot 3"
    );
}
