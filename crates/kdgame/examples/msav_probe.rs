//! Зонд импорта `.sav`: гонит настоящие сейвы через полный перевод с каталогом игры и печатает итог.
//!
//! `cargo run -p kdgame --example msav_probe -- crates/kdgame/tests/fixtures/msav/save2.sav ...`
//! Флаг `-v` в начале списка — печатать каждое тело.
use kdgame::data::Assets;
use kdgame::level::scene::import_original_save;

fn main() {
    let game = std::env::var("KDR_GAME_DIR")
        .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned());
    let assets = Assets::new(game.into());
    let mut verbose = false;
    for path in std::env::args().skip(1) {
        if path == "-v" {
            verbose = true;
            continue;
        }
        let bytes = std::fs::read(&path).expect("файл");
        match import_original_save(&bytes, &assets) {
            Ok(imported) => {
                let (data, report) = (imported.data, imported.report);
                println!("== {path}");
                println!(
                    "level {} episode {} phase {} description {:?}",
                    data.header.level,
                    data.header.episode,
                    data.header.phase,
                    data.header.description
                );
                println!("imported {}", report.imported.len());
                for (name, len, why) in &report.skipped {
                    println!("  skipped {name} ({len}): {why}");
                }
                for note in &report.notes {
                    println!("  note: {note}");
                }
                if let Some(bodies) = &data.entities {
                    println!("bodies {}", bodies.len());
                    if verbose {
                        for body in bodies {
                            let p = &body.placement;
                            println!(
                                "  #{} {} word={:x} hex={} pos={:?} face={:.1} hp={:?} mp={:?} turn_start_mp={:?} exp={:?} team={} label={} zone={} items={}",
                                body.number,
                                p.sys_name,
                                body.word,
                                p.hex,
                                p.position,
                                p.facing_degrees,
                                p.health,
                                p.current_mp,
                                p.movement.as_ref().map(|m| m.turn_start_mp),
                                p.experience,
                                p.team,
                                p.label,
                                p.spawn_zone,
                                p.inventory.iter_items().count()
                            );
                        }
                    }
                }
                println!(
                    "corpses {:?} ground {:?} squad {:?}",
                    data.corpses.as_ref().map(Vec::len),
                    data.ground.as_ref().map(|g| g.iter().count()),
                    data.squad.as_ref().map(|s| s.members.len())
                );
            }
            Err(error) => println!("== {path}: ОШИБКА {error}"),
        }
    }
}
