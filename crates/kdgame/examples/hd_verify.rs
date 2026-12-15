//! Проверить весь установленный HD-пак реальными загрузчиками без отката на оригинал:
//! cargo run -p kdgame --example hd_verify -- <папка игры>
use kdgame::data::{clip::ClipSource, hd, vfs::HD_MANIFEST_NAME, Assets};
use std::path::PathBuf;

fn main() {
    let game = PathBuf::from(std::env::args_os().nth(1).expect("каталог игры"));
    let assets = Assets::with_mod(game.clone(), "");
    let sub = assets.game_detection().kind.id();
    let path = game.join("kdrport_hd").join(sub).join(HD_MANIFEST_NAME);
    let text = std::fs::read_to_string(path).expect("опись установленного HD-пака");
    let _hd = hd::force_hd_art(true);
    let mut total = 0;
    let mut missing = Vec::new();
    for row in text.lines().filter(|s| !s.starts_with("# ")) {
        let name = row.split('\t').nth(1).expect("строка описи");
        let ok = if name.ends_with(".bik") {
            ClipSource::open_logical(&assets, name, &assets.asset(name)).is_some_and(|c| c.is_hd())
        } else {
            hd::load_checked(&assets, name).is_some()
        };
        total += 1;
        if !ok {
            missing.push(name);
        }
    }
    println!("{sub}: HD {}/{total}", total - missing.len());
    assert!(
        total > 0 && missing.is_empty(),
        "Не загрузились: {missing:?}"
    );
}
