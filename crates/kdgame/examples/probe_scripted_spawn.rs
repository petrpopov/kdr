//! Временный зонд: куда садятся два `armored_vechicle` из `spawnz`, если прогнать посадку множеством разных зёрен. Показывает, сколько раз оба автобуса попадают в ОДИН кусок зоны.
//!
//! Использование: `cargo run -q -p kdgame --example probe_scripted_spawn -- <level> <sys_id> [seeds]`

use kdgame::level::assets::LevelAssets;
use kdgame::logic::grid::Grid;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::load_spawn_table;
use kdgame::logic::spawn_runtime::{spawn_by_sys_id, Occupancy};
use kdgame::shell::Assets;
use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let level = args.next().unwrap_or_else(|| "h_house".to_owned());
    let sys_id = args.next().unwrap_or_else(|| "armored_vechicle".to_owned());
    let seeds: u32 = args
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(200);
    let base = std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"));
    let assets = Assets::new(base);
    let grid = Grid::parse(&level, &assets.grid_bytes(&level).expect("grid")).expect("parse");
    let people = PeopleTables::load(&assets).expect("people");
    let table = load_spawn_table(&assets, &level).expect("spawn table");

    let mut near = 0u32;
    let mut runs = 0u32;
    for seed in 1..=seeds {
        let mut rng = Lehmer::new(seed.wrapping_mul(2_654_435_761));
        let mut occupied = Occupancy::new(grid.hexes.len());
        let population = spawn_by_sys_id(&table, &grid, &people, &sys_id, &mut rng, &mut occupied);
        if population.placed.len() < 2 {
            continue;
        }
        runs += 1;
        let a = population.placed[0].position;
        let b = population.placed[1].position;
        let distance = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
        if distance < 6.0 {
            near += 1;
        }
        if seed <= 12 || distance < 6.0 {
            let ca = grid.coords(population.placed[0].hex).unwrap_or((0, 0));
            let cb = grid.coords(population.placed[1].hex).unwrap_or((0, 0));
            println!("seed {seed:>3}: {ca:?} и {cb:?}  расстояние {distance:5.1}");
        }
    }
    println!(
        "\n{sys_id} на {level}: из {runs} посадок {near} раз оба тела оказались ближе 6 единиц \
         ({:.0} %)",
        100.0 * f64::from(near) / f64::from(runs.max(1))
    );
}
