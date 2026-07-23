//! Live smoke: real cpal output + real game data.
//! Usage: cargo run -p muffle --example play [-- <data_root> <seng> <name>]
//! Defaults: the mounted KDR Data_unpacked, interface.seng, effect CONSOLE.

use muffle::{CpalBackend, DirSource, Sound};
use std::sync::Arc;

fn main() {
    let mut args = std::env::args().skip(1);
    let root = args.next().unwrap_or_else(|| {
        "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_sounds".into()
    });
    let seng = args.next().unwrap_or_else(|| {
        "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_scripts/Scripts/Sound/interface.seng".into()
    });
    let name = args.next().unwrap_or_else(|| "game_menu_click".into());

    let src = std::fs::read(&seng).expect("read .seng");
    let src = String::from_utf8_lossy(&src).into_owned();

    let backend = CpalBackend::default_output().expect("open default output");
    println!("device: {:?}", muffle::Backend::format(&backend));
    Sound::init(Box::new(backend), Arc::new(DirSource::new(&root))).expect("init");
    Sound::with(|s| {
        let n = s.load_script(&src).expect("parse .seng");
        println!("loaded {n} blocks from {seng}");
        s.emit_sound(&name, 1.0);
        println!("playing `{name}` for 3s…");
    });
    std::thread::sleep(std::time::Duration::from_secs(3));
    Sound::shutdown();
}
