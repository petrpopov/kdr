//! Замер полного кадра (тик + `render`) на h_house: `cargo test -p kdgame --features gpu --test gpu
//! --release perf_frame -- --ignored --nocapture`. Без проверок: печатает мс/кадр, отдельно CPU-часть
//! (сборка команд) и ожидание GPU.
use crate::common::game_dir;
use crate::common::gpu::test_device;
use std::rc::Rc;
use std::time::{Duration, Instant};

use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuFrame, GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

#[test]
#[ignore = "замер, не проверка"]
fn frame_h_house() {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let mut scene = GameScene::load(assets, "h_house").expect("h_house loads");
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("perf-color"),
        size: wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = color.create_view(&Default::default());
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let one_frame = |scene: &mut GameScene| -> Duration {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        scene.tick(Duration::from_millis(16), &mut ctx);
        let start = Instant::now();
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut frame = GpuFrame {
            device: &device,
            queue: &queue,
            encoder: &mut encoder,
            color: &view,
            format: FORMAT,
            width: WIDTH,
            height: HEIGHT,
            scale_factor: 1.0,
        };
        scene.render(&mut ctx, &mut frame);
        let cpu = start.elapsed();
        queue.submit([encoder.finish()]);
        let _ = device.poll(wgpu::Maintain::Wait);
        cpu
    };
    // Первый кадр собирает уровень.
    one_frame(&mut scene);
    let frames = 3000u32;
    let start = Instant::now();
    let mut cpu = Duration::ZERO;
    for _ in 0..frames {
        cpu += one_frame(&mut scene);
    }
    let total = start.elapsed();
    let per = |d: Duration| d.as_secs_f64() * 1000.0 / f64::from(frames);
    println!(
        "perf_frame: {frames} кадров h_house {WIDTH}x{HEIGHT}: {:.3} мс/кадр всего, {:.3} мс render-CPU",
        per(total),
        per(cpu)
    );
}
