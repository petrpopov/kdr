//! Замер загрузки уровня с HD-картинками интерфейса и без них, без окна: время `GameScene::load` и память интерфейса (видеопамять после заливки: RGBA8 с mip-цепочкой HD-текстур).
//! HD-файлы берутся из `kdrport_hd/` каталога игры (`KDR_GAME_DIR`).
//!
//! `cargo run -p kdgame --release --example level_hd_bench -- <уровень> <hd: 0|1> [повторов]`
//! Для пикового объёма памяти процесса: `/usr/bin/time -l cargo ...` (macOS) или `/usr/bin/time -v` (Linux) на собранном бинарнике.
use kdgame::data::Assets;
use kdgame::level::scene::GameScene;

use std::rc::Rc;
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let level = args.next().unwrap_or_else(|| "h_house".to_owned());
    let hd = args.next().is_none_or(|value| value != "0");
    let repeats: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(3);
    let _guard = kdgame::shell::force_hd_art(hd);
    let game = std::path::PathBuf::from(
        std::env::var_os("KDR_GAME_DIR").expect("задайте KDR_GAME_DIR: каталог игры"),
    );
    println!(
        "уровень {level}, HD {}, игра {}",
        if hd { "вкл" } else { "выкл" },
        game.display()
    );
    for run in 0..repeats {
        // Новый `Assets` на каждый прогон: кеш запуска (`Assets::memo`) пуст, как при первом заходе.
        let assets = Rc::new(Assets::new(game.clone()));
        let started = Instant::now();
        let scene = match GameScene::load(assets, &level) {
            Ok(scene) => scene,
            Err(error) => {
                eprintln!("уровень не загрузился: {error}");
                std::process::exit(1);
            }
        };
        let elapsed = started.elapsed();
        let footprint = scene.debug_interface_footprint();
        let mib = |bytes: usize| bytes as f64 / (1024.0 * 1024.0);
        println!(
            "прогон {run}: загрузка {:.0} мс; картинок 1x {} ({:.1} МиБ), HD {} ({:.1} МиБ с mip); шрифтов {} (HD {}, {:.1} МиБ); всего видеопамяти интерфейса {:.1} МиБ",
            elapsed.as_secs_f64() * 1000.0,
            footprint.plain_pictures,
            mib(footprint.plain_picture_bytes),
            footprint.hd_pictures,
            mib(footprint.hd_picture_bytes),
            footprint.fonts,
            footprint.hd_fonts,
            mib(footprint.font_bytes),
            mib(footprint.plain_picture_bytes + footprint.hd_picture_bytes + footprint.font_bytes),
        );
        if run == 0 && std::env::var_os("KDR_BENCH_TOP").is_some() {
            for (name, bytes) in scene.debug_interface_picture_weights().iter().take(40) {
                println!("    {:7.2} МиБ  {name}", mib(*bytes));
            }
        }
    }
}
