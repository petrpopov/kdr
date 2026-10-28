//! Какие картинки интерфейса игра реально открывает: первая строка `# <подкаталог HD-слоя игры>`,
//! дальше `логическое имя<TAB>путь к файлу` для `pictures/interface/**/*.tga` — тем же VFS, что у
//! игры (все паки, обновления, перевод 1.8). Вход для `tools/hd/upscale.py --list`: собирать HD из
//! распакованных паков вручную нельзя — рамка меню ремастера лежит в `kdr_scripts`, а не в
//! `kdr_pictures`, и HD-рамка получилась из ВЗ.
//! `cargo run -p kdgame --release --example hd_sources -- <папка игры>`
use std::path::PathBuf;

fn main() {
    let game = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .expect("аргумент: папка игры");
    let assets = kdgame::data::Assets::with_mod(game, "");
    let kind = assets.game_detection().kind;
    let subdir = kind.update_subdirs().last().expect("подкаталог игры");
    println!("# {subdir}");
    for logical in assets.logical_names_under("pictures/interface") {
        if logical.ends_with(".tga") {
            println!("{logical}\t{}", assets.asset(&logical).display());
        }
    }
}
