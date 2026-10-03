//! Временный зонд: где на уровне лежит зона расстановки и куда порт сажает тела.
//!
//! Использование: `cargo run -q -p kdgame --example probe_spawn_zones -- <level> [phase]`

use kdgame::level::assets::LevelAssets;
use kdgame::logic::grid::Grid;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::load_spawn_table;
use kdgame::logic::spawn_runtime::{populate_into, Occupancy};
use kdgame::shell::Assets;
use std::path::PathBuf;

fn level_population_seed(level_name: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in level_name.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

fn main() {
    let mut args = std::env::args().skip(1);
    let level = args.next().unwrap_or_else(|| "h_house".to_owned());
    let phase: i32 = args
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let base = std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"));
    let assets = Assets::new(base);
    let grid_bytes = assets.grid_bytes(&level).expect("grid");
    let grid = Grid::parse(&level, &grid_bytes).expect("parse grid");
    let people = PeopleTables::load(&assets).expect("people");
    let table = load_spawn_table(&assets, &level).expect("spawn table");

    println!("grid {level}: {}x{}", grid.width, grid.height);
    let regions = grid.regions();
    for (name, hexes) in &regions {
        let coords: Vec<(usize, usize)> =
            hexes.iter().filter_map(|&hex| grid.coords(hex)).collect();
        let min_x = coords.iter().map(|c| c.0).min().unwrap_or(0);
        let max_x = coords.iter().map(|c| c.0).max().unwrap_or(0);
        let min_y = coords.iter().map(|c| c.1).min().unwrap_or(0);
        let max_y = coords.iter().map(|c| c.1).max().unwrap_or(0);
        println!(
            "zone {name:<22} {:>4} hexes  x {min_x}..{max_x}  y {min_y}..{max_y}  {:?}",
            hexes.len(),
            &coords[..coords.len().min(8)]
        );
    }

    if let Ok(name) = std::env::var("KDR_ZONE") {
        if let Some(hexes) = regions.get(name.as_str()) {
            println!("\nzone {name}: {} hexes", hexes.len());
            for &hex in hexes {
                let (x, y) = grid.coords(hex).unwrap_or((0, 0));
                let cell = &grid.hexes[hex];
                println!(
                    "  hex {hex:>5} grid ({x:>3},{y:>3}) world ({:6.1},{:6.1},{:5.2}) costs {:?}",
                    cell.center[0], cell.center[1], cell.center[2], cell.costs
                );
            }
        }
    }

    let mut rng = Lehmer::new(level_population_seed(&level));
    let mut occupied = Occupancy::new(grid.hexes.len());
    let population = populate_into(&table, &grid, &people, phase, &mut rng, &mut occupied);
    println!("\nplaced at phase {phase}: {}", population.placed.len());
    for body in &population.placed {
        let (x, y) = grid.coords(body.hex).unwrap_or((0, 0));
        println!(
            "  {:<18} {:<10} hex {:>5} ({x},{y}) pos {:?} facing {:.1}",
            body.person, body.team, body.hex, body.position, body.facing_degrees
        );
    }
    for problem in &population.problems {
        println!("  problem: {problem}");
    }
}
