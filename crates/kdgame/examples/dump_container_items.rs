//! What does a container actually hand out? The end of the item chain, printed.
//!
//! `logic::inventory` resolves `storage=`/`database=` through `item_sets.txt` and the five item
//! tables into concrete [`ItemInstance`]s, but nothing shows them yet -- the inventory screen is
//! M8 work. This exists so the spawn layer can be checked by eye against the shipped data instead
//! of only through the corpus gate.
//!
//! Usage: `cargo run -q -p kdgame --example dump_container_items [level]`
//!   no arguments — one summary line per shipped map, then the corpus totals
//!   level         — every container and terminal on that map with its resolved contents

use std::collections::BTreeMap;
use std::path::PathBuf;

use kdgame::level::document::LevelDocument;
use kdgame::logic::inventory::{fill_object, ContainerContents, ItemInstance};
use kdgame::logic::item_sets::ItemSets;
use kdgame::logic::items::ItemTables;
use kdgame::logic::objects::LevelObjects;
use kdgame::shell::Assets;

/// One line per item, short enough to scan a whole map's worth at once.
fn describe(item: &ItemInstance<'_>) -> String {
    match item {
        ItemInstance::Weapon {
            weapon,
            ammo,
            rounds,
        } => {
            let loaded = match (ammo, rounds) {
                (Some(ammo), Some(rounds)) => format!(" loaded {} x{rounds}", ammo.common.sys_name),
                (Some(ammo), None) => format!(" loaded {}", ammo.common.sys_name),
                (None, _) => String::new(),
            };
            format!("weapon {}{loaded}", weapon.common.sys_name)
        }
        ItemInstance::Ammo { ammo, count } => match count {
            Some(count) => format!("ammo {} x{count}", ammo.common.sys_name),
            None => format!("ammo {}", ammo.common.sys_name),
        },
        ItemInstance::Armor(armor) => format!("armor {}", armor.common.sys_name),
        ItemInstance::Grenade(grenade) => format!("grenade {}", grenade.common.sys_name),
        ItemInstance::Medikit { equipment, charge } => match charge {
            Some(charge) => format!("medikit {} charge {charge}", equipment.common.sys_name),
            None => format!("medikit {}", equipment.common.sys_name),
        },
        ItemInstance::Implant(equipment) => format!("implant {}", equipment.common.sys_name),
        ItemInstance::Camera(equipment) => format!("camera {}", equipment.common.sys_name),
        ItemInstance::Shield(equipment) => format!("shield {}", equipment.common.sys_name),
        ItemInstance::Scanner(equipment) => format!("scanner {}", equipment.common.sys_name),
        ItemInstance::Key(name) => format!("key {name}"),
        ItemInstance::Money(amount) => match amount {
            Some(amount) => format!("money {amount}"),
            None => "money (unspecified)".to_owned(),
        },
        ItemInstance::Info { category, key } => format!("info {category:?} {key}"),
    }
}

fn main() {
    let base = PathBuf::from(
        std::env::var("KDR_GAME_DIR")
            .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned()),
    );
    let maps = base.join("Data_unpacked/kdr_maps/Maps");
    let only = std::env::args().nth(1);

    let assets = Assets::new(base.clone());
    let sets = ItemSets::load(&assets).expect("item_sets.txt");
    let tables = ItemTables::load(&assets).expect("item tables");

    let mut levels: Vec<String> = std::fs::read_dir(&maps)
        .expect("read maps dir")
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.extension()?.eq_ignore_ascii_case("mllev"))
                .then(|| path.file_stem()?.to_str().map(str::to_owned))
                .flatten()
        })
        .collect();
    levels.sort();
    if let Some(one) = &only {
        levels.retain(|level| level == one);
    }

    let (mut containers, mut empty, mut items) = (0usize, 0usize, 0usize);
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    for level in &levels {
        let bytes = std::fs::read(maps.join(format!("{level}.mllev"))).expect("read level");
        let document = LevelDocument::parse(level, &bytes).expect("parse level");
        let objects = LevelObjects::from_document(&document);
        let (mut here_containers, mut here_items) = (0usize, 0usize);
        for object in objects.iter() {
            let Some(contents) = fill_object(object, &sets, &tables) else {
                continue;
            };
            containers += 1;
            here_containers += 1;
            match &contents {
                ContainerContents::Empty => {
                    empty += 1;
                    if only.is_some() {
                        println!("{}: empty (no items(...) in the property)", object.name);
                    }
                }
                ContainerContents::Filled(filled) => {
                    if only.is_some() {
                        println!("{}:", object.name);
                    }
                    for item in &filled.items {
                        items += 1;
                        here_items += 1;
                        *kinds.entry(kind_of(item)).or_default() += 1;
                        if only.is_some() {
                            println!("    {}", describe(item));
                        }
                    }
                    for missing in &filled.unresolved {
                        println!("    !! {} names no item: {}", missing.call, missing.name);
                    }
                }
                ContainerContents::UnknownSet(name) => {
                    println!("{}: !! names a set nothing defines: {name}", object.name)
                }
                ContainerContents::UnparsedSet(name) => println!(
                    "{}: !! names a set the original cannot parse either: {name}",
                    object.name
                ),
            }
        }
        if only.is_none() {
            println!("{level:24} {here_containers:4} containers {here_items:5} items");
        }
    }

    println!(
        "== {} maps, {containers} containers ({empty} empty), {items} items ==",
        levels.len()
    );
    for (kind, count) in &kinds {
        println!("{count:6}  {kind}");
    }
}

fn kind_of(item: &ItemInstance<'_>) -> &'static str {
    match item {
        ItemInstance::Weapon { .. } => "weapon",
        ItemInstance::Ammo { .. } => "ammo",
        ItemInstance::Armor(_) => "armor",
        ItemInstance::Grenade(_) => "grenade",
        ItemInstance::Medikit { .. } => "medikit",
        ItemInstance::Implant(_) => "implant",
        ItemInstance::Camera(_) => "camera",
        ItemInstance::Shield(_) => "shield",
        ItemInstance::Scanner(_) => "scanner",
        ItemInstance::Key(_) => "key",
        ItemInstance::Money(_) => "money",
        ItemInstance::Info { .. } => "info",
    }
}
