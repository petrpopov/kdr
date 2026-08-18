//! M7: what every spawned body would actually do if it pulled the trigger, on the SHIPPED tables.
//!
//! This exists because of one lesson that cost the project a session: `cargo test` was green on
//! 1100 tests and the emulator oracle matched the original bit for bit, and yet no weapon in the
//! game dealt a single point of damage -- because the base damage slot was typed off the WEAPON
//! instead of the CARTRIDGE, and every test fed the formula its inputs directly. Nothing that
//! checks arithmetic can catch a wrong input. This walks the real path instead: spawn table ->
//! `loadout::equip` -> `carried::carry` -> `carried::weapon_in_hands_with_ammo` ->
//! `attack::resolve_shot`, exactly the chain the `X` key runs, minus the geometry.
//!
//! Usage: `cargo run -q -p kdgame --release --example shot_live [level]` (default `h_house`)

use std::path::PathBuf;

use glam::Vec3;
use kdgame::logic::accuracy::FireMode;
use kdgame::logic::attack::{self, Shooter, ShotRejected, Target};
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
use kdgame::shell::Assets;

/// Point blank, where the accuracy formula's cone gate short-circuits to 100% -- so every line
/// below reports DAMAGE rather than the dice.
const DISTANCE: f32 = 2.0;
const CONE_ANGLE: f32 = 1.0;
const ACCURACY_FALLOFF: f32 = 1.0;
const DAMAGE_FALLOFF: f32 = 0.0;
/// `GameScene::load` runs a fresh campaign at phase 0.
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
    // ONE pass, at the campaign phase -- what `level::scene::load_population` runs. `-1` is the
    // `spawnz` selector for empty-phase rows, not a level-load sentinel
    // (`spawn_runtime::phase_matches`' own doc).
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

        // The target is this same body: whatever it wears and resists, shot at point blank. That
        // keeps the line self-contained -- "if this body were shot by its own weapon".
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
        };
        let ammo_name = ammo.map_or("-- NONE --", |ammo| ammo.common.sys_name.as_str());

        match attack::resolve_shot(
            &inv,
            &shooter,
            &target,
            FireMode::Aimed,
            ACCURACY_FALLOFF,
            DAMAGE_FALLOFF,
            CONE_ANGLE,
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
            Err(ShotRejected::ModeUnavailable) => {
                println!(
                    "{:<16} {:<10} {:<14} {:<20}   aimed fire unavailable",
                    body.person, body.team, weapon.common.sys_name, ammo_name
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
