//! Масштаб 3D (`port.video.scale3d`): мир рисуется в уменьшенную цель и растягивается на кадр.
//!
//! Проверяется наблюдаемое: сто процентов — картинка не отличается от кадра без вызова масштаба; половина — тот же мир (средняя яркость и крупные пятна те же), но с потерей мелких деталей; размер цели считается так, как заявлено.

use crate::common::game_dir;
use crate::common::gpu::{read_texture, test_device};
use kdgame::data::Assets;
use kdgame::level::gpu::{scaled_target_size, world_target_size, FloorVisibility, GpuLevel};
use kdgame::level::scene::GameScene;
use skin_ui::scene::GpuFrame;
use std::rc::Rc;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;

/// Кадр уровня `h_house` в `WIDTH × HEIGHT` при заданном масштабе (`None` — масштаб не трогали).
fn frame_at(scale: Option<u32>) -> Vec<u8> {
    frame_with(scale, None)
}

/// То же с выбранным разрешением мира (полный экран без рамки).
fn frame_with(scale: Option<u32>, resolution: Option<(u32, u32)>) -> Vec<u8> {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let scene = GameScene::load(assets, "h_house").expect("h_house must load");
    let prepared = scene.prepared();
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("render-scale-color"),
        size: wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = color.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut gpu = {
        let frame = GpuFrame {
            device: &device,
            queue: &queue,
            encoder: &mut encoder,
            color: &view,
            format: FORMAT,
            width: WIDTH,
            height: HEIGHT,
            scale_factor: 1.0,
        };
        GpuLevel::create(&frame, prepared).expect("create GPU level")
    };
    if let Some(percent) = scale {
        gpu.set_render_scale(percent);
    }
    gpu.set_world_resolution(resolution);
    {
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
        gpu.render(
            &mut frame,
            prepared,
            scene.camera(),
            FloorVisibility::All,
            0.0,
            1.0,
        )
        .expect("render");
    }
    read_texture(&device, &queue, &color, encoder, WIDTH, HEIGHT)
}

fn mean(pixels: &[u8]) -> f64 {
    let sum: u64 = pixels
        .chunks_exact(4)
        .map(|p| u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]))
        .sum();
    sum as f64 / (pixels.len() / 4 * 3) as f64
}

/// Среднее абсолютное различие каналов двух кадров.
fn difference(a: &[u8], b: &[u8]) -> f64 {
    let sum: u64 = a
        .iter()
        .zip(b)
        .map(|(x, y)| u64::from(x.abs_diff(*y)))
        .sum();
    sum as f64 / a.len() as f64
}

#[test]
fn a_hundred_percent_is_the_frame_nobody_scaled() {
    let plain = frame_at(None);
    let full = frame_at(Some(100));
    assert_eq!(
        plain, full,
        "100% обязан давать ту же картинку, что и без масштаба"
    );
}

#[test]
fn half_scale_draws_the_same_world_blurrier() {
    let full = frame_at(Some(100));
    let half = frame_at(Some(50));
    assert_ne!(
        full, half,
        "половинный масштаб обязан отличаться от полного"
    );
    let (mean_full, mean_half) = (mean(&full), mean(&half));
    assert!(
        (mean_full - mean_half).abs() < 12.0,
        "средняя яркость ушла: {mean_full:.1} против {mean_half:.1}"
    );
    // Тот же мир: различие много меньше, чем у кадра с кадром другой карты (порядок шкалы 0..255).
    let drift = difference(&full, &half);
    assert!(drift < 40.0, "картинка не похожа на полную: {drift:.1}");
}

/// Разрешение мира вдвое меньше кадра — тот же кадр, что масштаб 3D 50%: мир в цели 160×120, растянутой на кадр.
#[test]
fn a_world_resolution_below_the_frame_draws_like_the_matching_scale() {
    assert_eq!(
        frame_with(None, Some((WIDTH / 2, HEIGHT / 2))),
        frame_at(Some(50))
    );
    assert_eq!(
        frame_with(None, Some((WIDTH * 4, HEIGHT * 4))),
        frame_at(None),
        "больше кадра — по кадру"
    );
}

#[test]
fn world_target_size_caps_each_side_then_applies_the_percent() {
    assert_eq!(world_target_size((3456, 2168), None, 100), (3456, 2168));
    assert_eq!(
        world_target_size((3456, 2168), Some((2560, 1440)), 100),
        (2560, 1440)
    );
    assert_eq!(
        world_target_size((3456, 2168), Some((2560, 1440)), 50),
        (1280, 720)
    );
    assert_eq!(
        world_target_size((1920, 1080), Some((2560, 1440)), 100),
        (1920, 1080),
        "больше кадра — по кадру"
    );
}

#[test]
fn target_size_follows_the_percent() {
    assert_eq!(scaled_target_size((1920, 1080), 100), (1920, 1080));
    assert_eq!(scaled_target_size((1920, 1080), 50), (960, 540));
    assert_eq!(scaled_target_size((1920, 1080), 67), (1286, 724));
    assert_eq!(scaled_target_size((3, 3), 25), (1, 1));
    assert_eq!(
        scaled_target_size((1000, 800), 10),
        (250, 200),
        "ниже предела — предел"
    );
    assert_eq!(
        scaled_target_size((1000, 800), 400),
        (1000, 800),
        "выше ста — сто"
    );
}
