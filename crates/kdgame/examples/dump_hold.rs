//! Что держит в руках каждое поставленное тело и что это делает с его анимациями.
//!
//! `examples/dump_spawn.rs` обходит ТАБЛИЦУ спавна; этот обходит поставленное НАСЕЛЕНИЕ (`logic::spawn_runtime::populate_into`, оба прохода, ровно как их гоняет `level::scene::load_population`) и разрешает слот `hands` каждого тела через `logic::hold`: в какую колонку `species/*.txt` он попадает, из какого `.SKIN` рисовался бы его предмет и поставляется ли этот файл вообще.
//!
//! Использование: `cargo run -q -p kdgame --release --example dump_hold [level]`: без аргументов — итоги корпуса (гистограмма классов, разрешение скинов предметов, гниль данных); с `level` — то же плюс строка на каждое тело, что-то держащее.

use kdgame::level::assets::LevelAssets;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kdgame::logic::grid::Grid;
use kdgame::logic::hold;
use kdgame::logic::item_sets::ItemSets;
use kdgame::logic::items::ItemTables;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::{load_spawn_table, Section};
use kdgame::logic::spawn_runtime::{populate_into, Occupancy, PlacedCharacter};
use kdgame::model::skin_mesh::clip_logical_path;
use kdgame::model::species::{Action, Species, Stance, WeaponClass};
use kdgame::shell::Assets;

/// Наибольшая фаза кампании, которую называет какой-либо поставочный `Scripts/Spawn/*.txt`, — тот же предел обхода, что у `tests/logic_population.rs`. Этот дамп сообщает фазу 0 (свежая кампания), с которой `GameScene::load` идёт, когда фаза не задана.
const REPORTED_PHASE: i32 = 0;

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

/// Оба прохода спавна одного уровня с одним `Occupancy` — собственная последовательность `load_population`.
fn population(assets: &Assets, people: &PeopleTables, level: &str) -> Vec<PlacedCharacter> {
    let Ok(grid_bytes) = assets.grid_bytes(level) else {
        return Vec::new();
    };
    let Ok(grid) = Grid::parse(level, &grid_bytes) else {
        return Vec::new();
    };
    let Ok(table) = load_spawn_table(assets, level) else {
        return Vec::new();
    };
    let mut rng = Lehmer::new(0xC0FF_EE42);
    let mut occupied = Occupancy::new(grid.hexes.len());
    // ОДИН проход на фазе кампании — то, что гоняет `level::scene::load_population`. `-1` — селектор `spawnz` для строк пустой фазы, а не сентинель загрузки уровня (док `spawn_runtime::phase_matches`).
    let this_phase = populate_into(
        &table,
        &grid,
        people,
        REPORTED_PHASE,
        &mut rng,
        &mut occupied,
    );
    this_phase
        .placed
        .into_iter()
        .filter(|body| body.section == Section::People)
        .collect()
}

fn main() {
    let base = PathBuf::from(
        std::env::var("KDR_GAME_DIR")
            .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned()),
    );
    let only = std::env::args().nth(1);

    let assets = Assets::new(base.clone());
    let people = PeopleTables::load(&assets).expect("people.txt + tech.txt");
    let tables = ItemTables::load(&assets).expect("Scripts/Logic item tables");
    let sets = ItemSets::load(&assets).expect("item_sets.txt");

    let mut levels = shipped_levels(&base);
    if let Some(one) = &only {
        levels.retain(|level| level == one);
    }

    let mut classes: BTreeMap<WeaponClass, usize> = BTreeMap::new();
    let mut bodies = 0usize;
    let mut holding = 0usize;
    let mut skin_ok = 0usize;
    let mut skin_missing: BTreeMap<String, usize> = BTreeMap::new();
    let mut unresolved_items: BTreeMap<String, usize> = BTreeMap::new();
    let mut no_hold_model: BTreeMap<String, usize> = BTreeMap::new();
    let mut multi_item_hands = 0usize;
    let mut per_item: BTreeMap<String, usize> = BTreeMap::new();
    // Настоящий риск регрессии при смене колонки: вновь выбранная ячейка `(SimpleStand, class, Stay)` может быть пуста в файле вида, где `Freehands` не была, или называть клип, который не поставляется. Оба — дефекты поставочных данных, считаются здесь, а не «чинятся».
    let mut species_cache: BTreeMap<String, Option<Species>> = BTreeMap::new();
    let mut empty_cell: BTreeMap<String, usize> = BTreeMap::new();
    let mut missing_clip: BTreeMap<String, usize> = BTreeMap::new();
    let mut cell_ok = 0usize;

    for level in &levels {
        for body in population(&assets, &people, level) {
            bodies += 1;
            let class = hold::weapon_class_of(&sets, &tables, &body);
            *classes.entry(class).or_default() += 1;

            // Есть ли у вида этого тела клип `Stay` в колонке, в которую оно только что перешло? (`resolve_idle_pools` откатывается на `Lazy`, когда ячейка пуста.)
            if let Some(person) = people.people.get(&body.person) {
                let species = species_cache
                    .entry(person.animations.clone())
                    .or_insert_with(|| {
                        let logical = person.animations.replace('\\', "/").to_lowercase();
                        let bytes = assets.asset_bytes(&logical).ok()?;
                        Species::parse(&logical, &bytes).ok()
                    });
                if let Some(species) = species.as_ref() {
                    let references = species.clips(Stance::SimpleStand, class, Action::Stay);
                    if references.is_empty() {
                        *empty_cell
                            .entry(format!("{} {class:?}", person.animations))
                            .or_default() += 1;
                    } else {
                        let missing: Vec<&String> = references
                            .iter()
                            .filter(|reference| {
                                assets.asset_bytes(&clip_logical_path(reference)).is_err()
                            })
                            .collect();
                        if missing.is_empty() {
                            cell_ok += 1;
                        } else {
                            for reference in missing {
                                *missing_clip
                                    .entry(format!("{} {class:?} {reference}", person.animations))
                                    .or_default() += 1;
                            }
                        }
                    }
                }
            }

            let Some(name) = hold::hands_item_name(&body) else {
                continue;
            };
            holding += 1;
            *per_item.entry(name.to_owned()).or_default() += 1;
            if body
                .items
                .iter()
                .find(|(slot, _)| *slot == hold::HANDS_SLOT)
                .is_some_and(|(_, items)| items.len() > 1)
            {
                multi_item_hands += 1;
            }
            let Some(item) = hold::resolve_hands(&sets, &tables, name) else {
                *unresolved_items.entry(name.to_owned()).or_default() += 1;
                continue;
            };
            match &item.skin_logical {
                None => *no_hold_model.entry(name.to_owned()).or_default() += 1,
                Some(logical) => {
                    if assets.asset_bytes(logical).is_ok() {
                        skin_ok += 1;
                    } else {
                        *skin_missing.entry(logical.clone()).or_default() += 1;
                    }
                }
            }
            if only.is_some() {
                // Позиция/курс печатаются по одной причине: предмет в руке — визуальная возможность, а кадрировать камеру на тело, действительно несущее винтовку, нужно зная, где оно стоит.
                println!(
                    "{:22} record {:3} at {:7.2},{:7.2},{:7.2} facing={:7.1}deg hands={:22} {:?} \
                     class={:?} skin={}",
                    body.person,
                    body.record,
                    body.position[0],
                    body.position[1],
                    body.position[2],
                    body.facing_degrees,
                    name,
                    item.kind,
                    class,
                    item.skin_logical.as_deref().unwrap_or("(none)")
                );
            }
        }
    }

    println!(
        "== {} levels, {bodies} People bodies (phase {REPORTED_PHASE}) ==",
        levels.len()
    );
    println!("-- animation class (species/*.txt column) --");
    for class in WeaponClass::ALL {
        println!("{:6}  {class:?}", classes.get(&class).copied().unwrap_or(0));
    }
    println!("-- held item --");
    println!("{holding:6}  bodies with something in `hands`");
    println!("{:6}  bodies with empty hands", bodies - holding);
    println!("{skin_ok:6}  held items whose prop .SKIN ships");
    println!(
        "{:6}  held items whose prop .SKIN is MISSING",
        skin_missing.values().sum::<usize>()
    );
    println!(
        "{:6}  held items no item table carries (data rot)",
        unresolved_items.values().sum::<usize>()
    );
    println!(
        "{:6}  held items whose hold_model cell is blank",
        no_hold_model.values().sum::<usize>()
    );
    println!("{multi_item_hands:6}  bodies whose `hands` slot resolved to more than one item");
    println!("-- (SimpleStand, class, Stay) cell in the body's own species file --");
    println!("{cell_ok:6}  bodies whose cell names clips that all ship");
    println!(
        "{:6}  bodies whose cell is BLANK in the data (falls back to that species' Lazy pool)",
        empty_cell.values().sum::<usize>()
    );
    println!(
        "{:6}  bodies whose cell names a clip that does not ship",
        missing_clip.values().sum::<usize>()
    );
    for (what, count) in &empty_cell {
        println!("   blank cell {what} x{count}");
    }
    for (what, count) in &missing_clip {
        println!("   missing clip {what} x{count}");
    }
    for (name, count) in &unresolved_items {
        println!("   unresolved item {name:?} x{count}");
    }
    for (logical, count) in &skin_missing {
        println!("   missing prop skin {logical:?} x{count}");
    }
    for (name, count) in &no_hold_model {
        println!("   blank hold_model {name:?} x{count}");
    }
    if only.is_some() {
        println!("-- distinct items held --");
        for (name, count) in &per_item {
            println!("{count:6}  {name}");
        }
    }
}
