//! **Летящая модель-трассер на настоящем кадре** — слой `TracerLineModel`/`TracerParabolaModel`: ракета танка, плазменный шар, граната подствольника.
//!
//! ⛔ Причина: владелец (2026-10-16, cityhall, танк `rocket_tank_police`) видел ракеты без тела — дым, пятна и блики летели, а самой ракеты не было: модель слоя (`missile.skel`/`missile.skin`) порт не рисовал вовсе. Оригинал сабмитит её каждый кадр полёта (`sub_4DEE10` → `sub_4969D0`).
//! Кадр пишется в PNG, если задан `KDR_CAPTURE_DIR`.

use crate::common::game_dir;
use crate::common::gpu::test_device;
use kdgame::testkit::gpu::{self, Target};
use std::rc::Rc;

use kdgame::data::Assets;
use kdgame::level::scene::GameScene;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const W: u32 = 960;
const H: u32 = 540;

fn render_pixels(scene: &mut GameScene, device: &wgpu::Device, queue: &wgpu::Queue) -> Vec<u8> {
    gpu::render_pixels(scene, device, queue, Target::new(W, H, FORMAT))
}

fn save(name: &str, pixels: &[u8]) {
    let Some(dir) = std::env::var_os("KDR_CAPTURE_DIR") else {
        return;
    };
    let path = std::path::Path::new(&dir).join(name);
    let file = std::fs::File::create(path).expect("png");
    let mut encoder = png::Encoder::new(file, W, H);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .expect("header")
        .write_image_data(pixels)
        .expect("data");
}

/// Кадр cityhall через 0.2 с после выстрела системой `system` поперёк взгляда камеры; без `system` — контрольный кадр на тех же часах. Вторым — `(моделей в кадре, видов построено)` прохода скинов.
fn frame_after(system: Option<&str>) -> (Vec<u8>, Option<(usize, usize)>) {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let mut scene = GameScene::load(assets, "cityhall").expect("cityhall must load");
    render_pixels(&mut scene, &device, &queue);
    let body = scene
        .selected()
        .or_else(|| scene.body_numbers().next())
        .expect("на cityhall есть тела");
    let hex = scene.body(body).hex;
    let at = scene.body(body).position;
    assert!(scene.debug_camera_to(hex));
    render_pixels(&mut scene, &device, &queue);
    let from = [at[0], at[1] - 10.0, at[2] + 1.2];
    let to = [at[0], at[1] + 10.0, at[2] + 1.2];
    let start = scene.clock_seconds();
    if let Some(system) = system {
        scene.debug_play_tracer_effect(system, from, to);
        scene.debug_tick_effects(start);
    }
    let now = start + 0.2;
    scene.set_clock_seconds(now);
    scene.debug_tick_effects(now);
    let pixels = render_pixels(&mut scene, &device, &queue);
    let stats = scene
        .debug_gpu()
        .and_then(kdgame::level::gpu::GpuLevel::scattered_item_stats);
    (pixels, stats)
}

/// Шипнутая система `model` — единственный слой `TracerLineModel item.skel/what_is.skin` ({ДАН} 3DEffects.txt), ни одного спрайта: всё, что она меняет в кадре, — нарисованная модель. Её отсутствие в кадре = модель-трассер не рисуется.
#[test]
fn a_model_only_tracer_changes_the_frame() {
    let (before, _) = frame_after(None);
    let (after, stats) = frame_after(Some("model"));
    save("tracer_model_before.png", &before);
    save("tracer_model_after.png", &after);
    let changed = before
        .chunks_exact(4)
        .zip(after.chunks_exact(4))
        .filter(|(a, b)| {
            (0..3)
                .map(|c| (i32::from(a[c]) - i32::from(b[c])).abs())
                .sum::<i32>()
                > 30
        })
        .count();
    eprintln!("model: изменилось {changed} пикселей, проход скинов {stats:?}");
    assert!(
        stats.is_some_and(|(models, _)| models >= 1),
        "модель не дошла до прохода скинов: {stats:?}"
    );
    assert!(
        changed >= 20,
        "модель-трассер ничего не нарисовала: {changed} пикселей"
    );
}

/// Ракета танка (`trace_small_tail_black`, слой `TracerLineModel missile.skel/missile.skin`) доходит до прохода скинов: в кадре летящая модель и её вид построен.
#[test]
fn a_tank_rocket_model_reaches_the_skin_pass() {
    let (pixels, stats) = frame_after(Some("trace_small_tail_black"));
    save("tracer_model_rocket.png", &pixels);
    eprintln!("rocket: проход скинов {stats:?}");
    assert!(
        stats.is_some_and(|(models, kinds)| models >= 1 && kinds >= 1),
        "модель ракеты не дошла до прохода скинов: {stats:?}"
    );
}
