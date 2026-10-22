//! Что на самом деле выдаёт контейнер? Конец цепочки предметов, напечатанный.
//!
//! `logic::inventory` разрешает `storage=`/`database=` через `item_sets.txt` и пять таблиц предметов в конкретные [`ItemInstance`], но ничто их пока не показывает — экран инвентаря ещё не сделан. Дамп нужен, чтобы слой спавна можно было проверить на глаз по поставочным данным, а не только через корпусный гейт.
//!
//! Использование: `cargo run -q -p kdgame --example dump_container_items [level]`: без аргументов — одна сводная строка на поставочную карту, затем итоги корпуса; с `level` — каждый контейнер и терминал на этой карте с разрешённым содержимым.

use std::collections::BTreeMap;

use kdgame::data::level::document::LevelDocument;
use kdgame::data::Assets;
use kdgame::logic::inventory::{fill_object, ContainerContents, ItemInstance};
use kdgame::logic::item_sets::ItemSets;
use kdgame::logic::items::ItemTables;
use kdgame::logic::objects::LevelObjects;

/// Одна строка на предмет, достаточно короткая, чтобы просматривать разом всю карту.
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
    let base = kdr_test_paths::require_game_dir();
    // `KDR_MAPS` — распакованные карты другой игры (у стока ВЗ своего `Data_unpacked` нет).
    let maps = std::env::var_os("KDR_MAPS").map_or_else(
        || base.join("Data_unpacked/kdr_maps/Maps"),
        std::path::PathBuf::from,
    );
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
                        let at = &object.world.0;
                        println!(
                            "{} @ ({:.1}, {:.1}, {:.1}), wisdom {:?}:",
                            object.name,
                            at[12],
                            at[13],
                            at[14],
                            object.storage.as_ref().map(|spec| spec.wisdom)
                        );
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
