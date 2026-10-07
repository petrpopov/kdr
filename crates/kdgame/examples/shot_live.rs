//! Что на самом деле сделало бы каждое поставленное тело, нажми оно на спуск, по ПОСТАВОЧНЫМ таблицам.
//!
//! Существует из-за урока, стоившего проекту сессии: `cargo test` был зелёным на 1100 тестах, оракул эмулятора совпадал с оригиналом бит в бит, а ни одно оружие в игре не наносило ни единой единицы урона — потому что базовый слот урона типизировался по ОРУЖИЮ, а не по ПАТРОНУ, и каждый тест подавал формуле входы напрямую. Ничто, проверяющее арифметику, не поймает неверный вход. Здесь вместо этого идёт настоящий путь: таблица спавна -> `loadout::equip` -> `carried::carry` -> `carried::weapon_in_hands_with_ammo` -> `attack::resolve_shot`, ровно цепочка клавиши `X` без геометрии.
//!
//! Использование: `cargo run -q -p kdgame --release --example shot_live [level]` (по умолчанию `h_house`)

use kdgame::level::assets::LevelAssets;
use std::path::PathBuf;

use glam::Vec3;
use kdgame::data::Assets;
use kdgame::logic::accuracy::FireMode;
use kdgame::logic::attack::{self, Shooter, Target};
use kdgame::logic::carried::{self, Carried};
use kdgame::logic::damage::{self, Resistances};
use kdgame::logic::death::Group;
use kdgame::logic::grid::Grid;
use kdgame::logic::health::Health;
use kdgame::logic::item_sets::ItemSets;
use kdgame::logic::items::ItemTables;
use kdgame::logic::loadout;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::{load_spawn_table, Section};
use kdgame::logic::spawn_runtime::{populate_into, Occupancy};
use kdgame::logic::unit_inv;

/// Упор в упор, где конусный гейт формулы точности замыкается в 100% — так каждая строка ниже сообщает УРОН, а не кости.
const DISTANCE: f32 = 2.0;
/// `GameScene::load` запускает свежую кампанию на фазе 0.
const PHASE: i32 = 0;

fn main() {
    let base = PathBuf::from(
        std::env::var("KDR_GAME_DIR")
            .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned()),
    );
    let level = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "h_house".to_owned());
    let assets = Assets::new(base);

    let people = PeopleTables::load(&assets).expect("Scripts/Logic people tables");
    let tables = ItemTables::load(&assets).expect("Scripts/Logic item tables");
    let sets = ItemSets::load(&assets).expect("Scripts/Logic/item_sets.txt");
    let inv = unit_inv::load(&assets)
        .expect("Scripts/pol/unit_inv.txt")
        .inv;

    let grid_bytes = assets.grid_bytes(&level).expect("grid");
    let grid = Grid::parse(&level, &grid_bytes).expect("grid parse");
    let table = load_spawn_table(&assets, &level).expect("spawn table");
    let mut rng = Lehmer::new(0xC0FF_EE42);
    let mut occupied = Occupancy::new(grid.hexes.len());
    // ОДИН проход на фазе кампании — то, что гоняет `level::scene::load_population`. `-1` — селектор `spawnz` для строк пустой фазы, а не сентинель загрузки уровня (док `spawn_runtime::phase_matches`).
    let this_phase = populate_into(&table, &grid, &people, PHASE, &mut rng, &mut occupied);
    let bodies: Vec<_> = this_phase
        .placed
        .into_iter()
        .filter(|body| body.section == Section::People)
        .collect();

    println!("level {level}: {} people placed", bodies.len());
    println!(
        "{:<16} {:<10} {:<14} {:<20} {:>6} {:>6} {:>6}",
        "person", "team", "weapon", "ammo", "hp-", "total", "mp"
    );
    println!("{}", "-".repeat(88));

    let mut shot_rng = Lehmer::new(1);
    let mut armed = 0;
    let mut harmless = 0;

    for body in &bodies {
        let inventory = carried::carry(&loadout::equip(&sets, &tables, body));
        let Some((weapon, ammo)) = carried::weapon_in_hands_with_ammo(&inventory, &tables) else {
            continue;
        };
        armed += 1;
        let person = people.people.get(&body.person);

        // Цель — это же тело: что бы оно ни носило и чему бы ни сопротивлялось, стреляют упор в упор. Так строка самодостаточна: «если бы это тело застрелили из его же оружия».
        let armor = inventory
            .iter_group(Group::Body)
            .find_map(|(_, item): (usize, &Carried)| item.armor(&tables));
        let health = Health::full(person.map_or(100, |person| person.health));
        let shooter = Shooter {
            muzzle: Vec3::ZERO,
            weapon,
            ammo,
            unit_accuracy: person.map_or(0.0, |person| person.accuracy as f32),
            sitting: false,
            current_mp: 10_000,
            fixed_accuracy: None,
        };
        let target = Target {
            aim: Vec3::new(DISTANCE, 0.0, 0.0),
            armor,
            from_rear: false,
            resistances: person.map_or(Resistances::default(), |person| Resistances {
                shock: person.shock_res,
                electric: person.electric_res,
                flame: person.flame_res,
            }),
            health,
            vehicle: false,
        };
        let ammo_name = ammo.map_or("-- NONE --", |ammo| ammo.common.sys_name.as_str());

        match attack::resolve_shot(
            &inv,
            &shooter,
            &target,
            FireMode::Aimed,
            None,
            &[],
            &mut shot_rng,
        ) {
            Ok(shot) => {
                let block = shot.damage.expect("a point-blank shot always hits");
                if block.health_lost == 0 {
                    harmless += 1;
                }
                let slots: Vec<String> = damage::shot_slots(weapon, ammo)
                    .iter()
                    .map(|slot| format!("{:?}({})", slot.damage_type, slot.amount))
                    .collect();
                println!(
                    "{:<16} {:<10} {:<14} {:<20} {:>6} {:>6} {:>6}   {}",
                    body.person,
                    body.team,
                    weapon.common.sys_name,
                    ammo_name,
                    block.health_lost,
                    block.total,
                    shot.mp_spent,
                    slots.join(" + "),
                );
            }
            Err(other) => println!(
                "{:<16} {:<10} {:<14} {:<20}   rejected: {other:?}",
                body.person, body.team, weapon.common.sys_name, ammo_name
            ),
        }
    }

    println!("{}", "-".repeat(88));
    println!("{armed} bodies armed, {harmless} of them deal no damage at all");
}
