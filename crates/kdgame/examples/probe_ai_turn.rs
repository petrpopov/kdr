//! Временный зонд: чей ход, кто из тел ходит и куда при этом едет камера.
//!
//! Usage: `cargo run -q -p kdgame --example probe_ai_turn -- <level> [rounds]`

use kdgame::level::scene::GameScene;
use kdgame::shell::Assets;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

struct SilentPlayer;
impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

fn main() {
    let mut args = std::env::args().skip(1);
    let level = args.next().unwrap_or_else(|| "h_house".to_owned());
    let rounds: usize = args
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    let base = PathBuf::from(
        std::env::var("KDR_GAME_DIR")
            .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned()),
    );
    let maps = base.join("Data_unpacked/kdr_maps/Maps");
    let assets = Rc::new(Assets::new(base));
    let bytes = std::fs::read(maps.join(format!("{level}.mllev"))).expect("read level");
    let mut scene = GameScene::load_from_bytes(assets, &level, &bytes).expect("load");

    let mut names: Vec<String> = scene
        .population_placements()
        .iter()
        .map(|placement| placement.display_name.clone())
        .collect();

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let frame = Duration::from_millis(16);

    let mut previous_positions: Vec<[f32; 3]> = scene
        .population_placements()
        .iter()
        .map(|placement| placement.position)
        .collect();
    let mut previous_eye = scene.camera().position();

    for round in 1..=rounds {
        println!("\n########## round {round}: player hands the turn over ##########");
        scene.debug_end_turn();
        let mut frames = 0;
        loop {
            let mut ctx = SceneCtx {
                sound: &sound,
                text: &text,
                present: None,
            };
            scene.tick(frame, &mut ctx);
            frames += 1;
            let eye = scene.camera().position();
            if (eye - previous_eye).length() > 2.0 {
                println!("  [f{frames:>5}] camera eye -> {eye:?}");
                previous_eye = eye;
            }
            for (index, placement) in scene.population_placements().iter().enumerate() {
                let now = placement.position;
                if index >= previous_positions.len() {
                    previous_positions.push(now);
                    names.push(placement.display_name.clone());
                    println!(
                        "  [f{frames:>5}] #{index} {} APPEARED at hex {} {now:?}",
                        placement.display_name, placement.hex
                    );
                    continue;
                }
                let before = previous_positions[index];
                let moved = (0..3)
                    .map(|k| (now[k] - before[k]).abs())
                    .fold(0.0, f32::max);
                if moved > 1.5 {
                    println!(
                        "  [f{frames:>5}] #{index} {} moved {before:?} -> {now:?}",
                        names[index]
                    );
                    previous_positions[index] = now;
                }
            }
            if scene.current_turn_side() == Some(kdgame::logic::turn::Side::Player) {
                println!("  turn is back with the player after {frames} frames");
                for (index, placement) in scene.population_placements().iter().enumerate() {
                    println!(
                        "    #{index:<3} {:<20} hex {:>5} pos ({:6.1},{:6.1}) gone={}",
                        placement.display_name,
                        placement.hex,
                        placement.position[0],
                        placement.position[1],
                        placement.is_gone()
                    );
                }
                break;
            }
            if frames > 30000 {
                println!(
                    "  GAVE UP after {frames} frames, side={:?}",
                    scene.current_turn_side()
                );
                break;
            }
        }
    }
}
