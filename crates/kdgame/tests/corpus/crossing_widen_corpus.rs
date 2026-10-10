//! YOLO «Отряд больше шести»: анализ участков выхода по всем картам поставки и проверка дорисовки ([`kdgame::logic::crossing_widen`]).
//! Печатает таблицу `карта / слот / гексов у оригинала / куда ведёт слот / что даст дорисовка до 12 и до предела отряда`; запуск: `cargo test -p kdgame --features corpus --test corpus crossing -- --nocapture`.

use crate::common::game_dir;
use kdgame::data::Assets;
use kdgame::level::assets::LevelAssets;
use kdgame::logic::crossing_widen::widen_crossings;
use kdgame::logic::grid::Grid;
use kdgame::logic::levels::LevelTable;
use kdgame::logic::squad::YOLO_SQUAD_MAX;
use kdgame::logic::transitions::CrossingPoints;

fn all_grids(base: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for dir in [
        "Data_unpacked/kdr_maps/Models",
        "Data_unpacked/kdr_maps/Maps/Models",
    ] {
        if let Ok(read) = std::fs::read_dir(base.join(dir)) {
            for entry in read.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if let Some(stem) = name.strip_suffix(".grid") {
                    if !stem.starts_with("._") {
                        names.push(stem.to_owned());
                    }
                }
            }
        }
    }
    names.sort();
    names.dedup();
    names
}

#[test]
fn crossing_zones_across_the_corpus_and_what_widening_gives() {
    let base = game_dir();
    let assets = Assets::new(base.clone());
    let table = LevelTable::load(&assets).expect("levels.txt");
    let levels = all_grids(&base);
    if levels.is_empty() {
        eprintln!("skip: no .grid files found");
        return;
    }
    let (mut zones, mut exactly_six, mut shortfall12, mut shortfall_max) = (0, 0, 0, 0);
    let mut smallest = usize::MAX;
    println!("CROSSING level\tslot\toriginal\tleads_to\tafter12\tafter_max");
    for level in &levels {
        let Ok(bytes) = assets.grid_bytes(level) else {
            continue;
        };
        let Ok(grid) = Grid::parse(level, &bytes) else {
            continue;
        };
        let before = CrossingPoints::from_grid(&grid);
        let mut g12 = grid.clone();
        let mut gmax = grid.clone();
        widen_crossings(&mut g12, 12);
        widen_crossings(&mut gmax, YOLO_SQUAD_MAX);
        let (c12, cmax) = (
            CrossingPoints::from_grid(&g12),
            CrossingPoints::from_grid(&gmax),
        );
        for slot in before.numbers() {
            let original = before.hexes(slot).len();
            let leads = table
                .get(level)
                .and_then(|entry| entry.exits[usize::from(slot) - 1].clone())
                .unwrap_or_else(|| "-".to_owned());
            let (a12, amax) = (c12.hexes(slot).len(), cmax.hexes(slot).len());
            println!("CROSSING {level}\t{slot}\t{original}\t{leads}\t{a12}\t{amax}");
            zones += 1;
            smallest = smallest.min(original);
            exactly_six += usize::from(original == 6);
            shortfall12 += usize::from(a12 < 12);
            shortfall_max += usize::from(amax < YOLO_SQUAD_MAX);
            // Оригинальные гексы остаются на месте.
            assert!(before
                .hexes(slot)
                .iter()
                .all(|h| cmax.hexes(slot).contains(h)));
        }
    }
    println!(
        "CROSSING итого: участков {zones}, наименьший {smallest}, ровно 6: {exactly_six}, \
         не достроено до 12: {shortfall12}, до {YOLO_SQUAD_MAX}: {shortfall_max}"
    );
    assert!(zones > 0);
}
