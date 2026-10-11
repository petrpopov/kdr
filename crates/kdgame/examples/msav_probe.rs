//! Зонд импорта `.sav`: гонит настоящие сейвы через `msav::import` с каталогом игры и печатает итог.
//!
//! `cargo run -p kdgame --example msav_probe -- crates/kdgame/tests/fixtures/msav/save2.sav ...`
use kdgame::data::Assets;
use kdgame::logic::saves::msav;

fn main() {
    let game = std::env::var("KDR_GAME_DIR")
        .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned());
    let assets = Assets::new(game.into());
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).expect("файл");
        match msav::import(&bytes, &assets) {
            Ok((data, report)) => {
                println!("== {path}");
                println!(
                    "level {} episode {} phase {}",
                    data.header.level, data.header.episode, data.header.phase
                );
                if let Some(campaign) = &data.campaign {
                    println!(
                        "alignment_overrides {:?} runtime {:?}",
                        campaign.alignment_overrides, campaign.enemy_detector
                    );
                }
                println!("imported {}", report.imported.len());
                for (name, len, why) in &report.skipped {
                    println!("  skipped {name} ({len}): {why}");
                }
                for note in &report.notes {
                    println!("  note: {note}");
                }
            }
            Err(error) => println!("== {path}: ОШИБКА {error}"),
        }
    }
}
