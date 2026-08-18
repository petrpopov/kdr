//! Why does no vehicle/robot render? One-shot measurement for M4 item 3.
//!
//! `level::scene::load_population` skips every `Section::Vehicles` body outright, on the stated
//! grounds that "`tech.txt` has no `animations` column -- there is no clip pool to resolve".
//! This walks the same two spawn passes `load_population` runs (phase -1 + the given phase, one
//! shared `Occupancy`, same seed) over every shipped level, and for each placed tech body resolves
//! the chain the way the SHIPPED DATA actually wires it:
//!
//! ```text
//! spawn row .people  ->  tech.txt row (sys_name)
//!                    ->  tech.txt `skin` column                       <- NOT a filename
//!                    ->  species/vehicle.txt row (`vehicle name`)     <- the missing join
//!                    ->  that row's `Skin` column                     <- the real .SKIN basename
//!                    ->  animations/skins/vehicles/<Skin>.skin
//!                    ->  that row's Lazy/Stay cells -> animations/anims/vehicles/<clip>.skel
//! ```
//!
//! Usage: `cargo run -q -p kdgame --example dump_tech --release [phase]` (phase defaults to 0).

use std::collections::BTreeMap;
use std::path::PathBuf;

use kdgame::logic::grid::Grid;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::{load_spawn_table, Section};
use kdgame::logic::spawn_runtime::{populate_into, Occupancy};
use kdgame::logic::table::Table;
use kdgame::model::skel::Skel;
use kdgame::model::skin_mesh::SkinMesh;
use kdgame::model::skn2::Skin;
use kdgame::model::species::VehicleAnim;
use kdgame::shell::Assets;

/// `load_population`'s own seed, copied so the body set this dump reports is the same one the
/// renderer would have been handed.
fn level_population_seed(level: &str) -> u32 {
    let mut hash: u32 = 2_166_136_261;
    for byte in level.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(16_777_619);
    }
    hash | 1
}

fn shipped_levels(base: &std::path::Path) -> Vec<String> {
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

fn load_vehicle_rows(assets: &Assets) -> BTreeMap<String, VehicleAnim> {
    let mut rows: BTreeMap<String, VehicleAnim> = BTreeMap::new();
    for logical in [
        "scripts/species/vehicle.txt",
        "scripts/species/small_rat.txt",
    ] {
        let Ok(bytes) = assets.asset_bytes(logical) else {
            println!("!! cannot read {logical}");
            continue;
        };
        let Ok(table) = Table::parse(logical, &bytes) else {
            println!("!! cannot parse {logical}");
            continue;
        };
        for row in VehicleAnim::from_table(&table) {
            rows.insert(row.name.to_lowercase(), row);
        }
    }
    rows
}

fn main() {
    let base = PathBuf::from(
        std::env::var("KDR_GAME_DIR")
            .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned()),
    );
    let phase: i32 = std::env::args()
        .nth(1)
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let assets = Assets::new(base.clone());
    let people = PeopleTables::load(&assets).expect("people.txt + tech.txt");
    let vehicles = load_vehicle_rows(&assets);
    println!(
        "tech.txt rows: {}   species vehicle rows: {}   phase: {phase}",
        people.tech.len(),
        vehicles.len()
    );

    // sys_name -> bodies placed across the whole corpus
    let mut bodies: BTreeMap<String, usize> = BTreeMap::new();
    let mut per_level: BTreeMap<String, usize> = BTreeMap::new();
    let mut levels_seen = 0usize;
    for level in shipped_levels(&base) {
        let Ok(grid_bytes) = assets.grid_bytes(&level) else {
            continue;
        };
        let Ok(grid) = Grid::parse(&level, &grid_bytes) else {
            continue;
        };
        let Ok(table) = load_spawn_table(&assets, &level) else {
            continue;
        };
        levels_seen += 1;
        let mut rng = Lehmer::new(level_population_seed(&level));
        let mut occupied = Occupancy::new(grid.hexes.len());
        // ONE pass, at the campaign phase -- exactly what `level::scene::load_population` runs. A
        // second pass at `phase == -1` used to run in front of it; `-1` is the `spawnz` selector
        // for empty-phase rows, not a level-load sentinel (`spawn_runtime::phase_matches`' doc).
        let current = populate_into(&table, &grid, &people, phase, &mut rng, &mut occupied);
        for placed in current.placed.iter() {
            if placed.section == Section::Vehicles {
                *bodies.entry(placed.person.to_lowercase()).or_default() += 1;
                *per_level.entry(level.clone()).or_default() += 1;
            }
        }
    }
    let total: usize = bodies.values().sum();
    println!(
        "{levels_seen} levels, {total} Section::Vehicles bodies, {} distinct tech sys_names\n",
        bodies.len()
    );
    let mut ranked: Vec<(&String, &usize)> = per_level.iter().collect();
    ranked.sort_by(|left, right| right.1.cmp(left.1).then(left.0.cmp(right.0)));
    println!("tech bodies per level (descending):");
    for (level, count) in &ranked {
        println!("   {level:<24} {count}");
    }
    println!();

    // Resolve each distinct sys_name all the way to bytes on disk.
    let mut ok_bodies = 0usize;
    let mut ok_rows = 0usize;
    let mut blocked: Vec<String> = Vec::new();
    println!(
        "{:<20} {:>4}  {:<16} {:<16} {:<6} {:<9} note",
        "sys_name", "n", "tech.skin", "species.Skin", ".skin", "idle clip"
    );
    for (sys_name, count) in &bodies {
        let Some(tech) = people.tech.get(sys_name) else {
            blocked.push(format!("{sys_name}: not in tech.txt"));
            continue;
        };
        let vehicle = vehicles.get(&tech.skin.to_lowercase());
        let Some(vehicle) = vehicle else {
            blocked.push(format!(
                "{sys_name}: tech.skin {:?} is no `vehicle name` in species/",
                tech.skin
            ));
            println!(
                "{sys_name:<20} {count:>4}  {:<16} {:<16} {:<6} {:<9} NO SPECIES ROW",
                tech.skin, "-", "-", "-"
            );
            continue;
        };
        let skin_logical = format!("animations/skins/vehicles/{}.skin", vehicle.skin);
        // Not just "the bytes exist": the reader and the mesh builder must both accept them,
        // which is what `resolve_character_kind` really needs.
        let skin_ok = assets.asset_bytes(&skin_logical).is_ok_and(|bytes| {
            Skin::parse(&skin_logical, &bytes).is_ok_and(|skin| SkinMesh::build(&skin).is_ok())
        });
        // The idle pool `load_population` would want: Stay, falling back to Lazy.
        let idle: &[String] = if vehicle.stay.is_empty() {
            &vehicle.lazy
        } else {
            &vehicle.stay
        };
        let clips_ok: Vec<&String> = idle
            .iter()
            .filter(|clip| {
                let logical = format!("animations/anims/vehicles/{clip}.skel");
                assets
                    .asset_bytes(&logical)
                    .is_ok_and(|bytes| Skel::parse(&logical, &bytes).is_ok())
            })
            .collect();
        let note = match (skin_ok, clips_ok.is_empty(), idle.is_empty()) {
            (true, false, _) => {
                ok_bodies += count;
                ok_rows += 1;
                String::new()
            }
            (false, _, _) => {
                blocked.push(format!(
                    "{sys_name}: {skin_logical} not in the VFS ({count} bodies)"
                ));
                "SKIN MISSING".to_owned()
            }
            (true, true, true) => {
                blocked.push(format!(
                    "{sys_name}: species row has no Stay/Lazy clip at all"
                ));
                "NO IDLE CELL".to_owned()
            }
            (true, true, false) => {
                blocked.push(format!(
                    "{sys_name}: none of {idle:?} exists under animations/anims/vehicles/"
                ));
                "CLIPS MISSING".to_owned()
            }
        };
        println!(
            "{sys_name:<20} {count:>4}  {:<16} {:<16} {:<6} {:<9} {note}",
            tech.skin,
            vehicle.skin,
            if skin_ok { "yes" } else { "NO" },
            format!("{}/{}", clips_ok.len(), idle.len()),
        );
    }

    println!(
        "\n== {ok_rows}/{} distinct tech identities resolve skin + at least one idle clip ==",
        bodies.len()
    );
    println!("== {ok_bodies}/{total} placed tech bodies are drawable today ==");
    if blocked.is_empty() {
        println!("nothing is blocked by shipped data");
    } else {
        println!("{} blocked:", blocked.len());
        for line in &blocked {
            println!("   {line}");
        }
    }
}
