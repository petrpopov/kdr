//! Замер времени тика на настоящем уровне (h_house): `cargo test -p kdgame --features scene --test scene
//! --release perf_frame -- --ignored --nocapture`. Без проверок: печатает мс/кадр.
use crate::common::game_dir;
use std::rc::Rc;
use std::time::{Duration, Instant};

use kdgame::core::config::SystemConfig;
use kdgame::data::Assets;
use kdgame::level::scene::{DebugOptions, GameScene, LevelSource, LoadRequest};
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{SceneCmd, SceneCtx, SceneNode};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};

#[test]
#[ignore = "замер, не проверка"]
fn tick_h_house_frames() {
    kdgame::logic::rng::pin_seed(Some(4242));
    let options = DebugOptions::default();
    let mut node = GameScene::open_node(
        Rc::new(Assets::new(game_dir())),
        LoadRequest::new(LevelSource::Name("h_house"))
            .debug(&options)
            .config(&SystemConfig::default()),
    );
    let SceneNode::Gpu(scene) = &mut node else {
        panic!("h_house must load as a Gpu scene");
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let frames = 2000u32;
    let start = Instant::now();
    for _ in 0..frames {
        let cmd = scene.tick(Duration::from_millis(16), &mut ctx);
        assert!(!matches!(cmd, SceneCmd::Switch(_)));
    }
    let total = start.elapsed();
    println!(
        "perf_frame: {frames} тиков h_house за {total:?} = {:.3} мс/кадр",
        total.as_secs_f64() * 1000.0 / f64::from(frames)
    );
}
