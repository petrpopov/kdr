//! **Ширина трассера выстрела на настоящей карте** — `{ПСК sub_4DE0F0}` квад `LineEffect` и `{ПСК sub_4DEB20}` его UV.
//!
//! ⛔ Причина: шоковый трассер (`trace_shock`, полуширина 0.18) рисовался лучом шириной с тело: порт клал вдоль штриха U, а поперёк V, хотя оригинал наоборот (U поперёк, V вдоль) и текстура `gray_line.tga` — узкая гауссова полоса по U; к тому же поперечина шла от мирового up, а не от направления взгляда камеры.
//! Кадр пишется в PNG, если задан `KDR_CAPTURE_DIR`.

use crate::common::game_dir;
use crate::common::gpu::test_device;
use std::rc::Rc;

use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuFrame, GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const W: u32 = 960;
const H: u32 = 540;

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

fn render_pixels(scene: &mut GameScene, device: &wgpu::Device, queue: &wgpu::Queue) -> Vec<u8> {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("tracer-color"),
        size: wgpu::Extent3d {
            width: W,
            height: H,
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
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    {
        let mut frame = GpuFrame {
            device,
            queue,
            encoder: &mut encoder,
            color: &view,
            format: FORMAT,
            width: W,
            height: H,
            scale_factor: 1.0,
        };
        scene.render(&mut ctx, &mut frame);
    }
    let padded = (W * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("tracer-readback"),
        size: u64::from(padded) * u64::from(H),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::ImageCopyTexture {
            texture: &color,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::ImageCopyBuffer {
            buffer: &buffer,
            layout: wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(H),
            },
        },
        wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    let _ = device.poll(wgpu::Maintain::Wait);
    let mapped = slice.get_mapped_range();
    let mut pixels = Vec::new();
    for row in 0..H {
        let start = (row * padded) as usize;
        pixels.extend_from_slice(&mapped[start..start + (W * 4) as usize]);
    }
    pixels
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

/// Толщина света, добавленного трассером: пиксели, ставшие ярче на `THRESHOLD`, — стандартное отклонение облака по малой главной оси, умноженное на `sqrt(12)` (ширина равномерной полосы).
fn tracer_thickness(before: &[u8], after: &[u8]) -> Option<(f32, f32)> {
    const THRESHOLD: i32 = 45;
    let (mut n, mut sx, mut sy, mut sxx, mut syy, mut sxy) = (0.0_f64, 0.0, 0.0, 0.0, 0.0, 0.0);
    for y in 0..H as usize {
        for x in 0..W as usize {
            let i = (y * W as usize + x) * 4;
            let lum = |p: &[u8]| i32::from(p[i]) + i32::from(p[i + 1]) + i32::from(p[i + 2]);
            if lum(after) - lum(before) > THRESHOLD {
                let (fx, fy) = (x as f64, y as f64);
                n += 1.0;
                sx += fx;
                sy += fy;
                sxx += fx * fx;
                syy += fy * fy;
                sxy += fx * fy;
            }
        }
    }
    if n < 50.0 {
        return None;
    }
    let (mx, my) = (sx / n, sy / n);
    let (cxx, cyy, cxy) = (sxx / n - mx * mx, syy / n - my * my, sxy / n - mx * my);
    let mean = 0.5 * (cxx + cyy);
    let diff = (0.25 * (cxx - cyy).powi(2) + cxy * cxy).sqrt();
    let minor = (mean - diff).max(0.0);
    let major = mean + diff;
    Some(((12.0 * major).sqrt() as f32, (12.0 * minor).sqrt() as f32))
}

/// Кадр сцены через `DT` секунд после выстрела; без `system` — контрольный кадр без трассера на тех же часах (огонь и анимация меняются сами).
fn frame_after(system: Option<&str>) -> Option<Vec<u8>> {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let map = std::env::var("KDR_MAP").unwrap_or_else(|_| "h_house".into());
    let mut scene = GameScene::load(assets, &map).ok()?;
    render_pixels(&mut scene, &device, &queue);
    let body = scene.selected().or_else(|| scene.body_numbers().next())?;
    let hex = scene.body(body).hex;
    let at = scene.body(body).position;
    assert!(scene.debug_camera_to(hex));
    render_pixels(&mut scene, &device, &queue);
    let axis = std::env::var("KDR_TRACER_AXIS").unwrap_or_else(|_| "y".into());
    let (from, to) = if axis == "y" {
        (
            [at[0], at[1] - 10.0, at[2] + 1.2],
            [at[0], at[1] + 10.0, at[2] + 1.2],
        )
    } else {
        (
            [at[0] - 10.0, at[1], at[2] + 1.2],
            [at[0] + 10.0, at[1], at[2] + 1.2],
        )
    };
    let start = scene.clock_seconds();
    if let Some(system) = system {
        scene.debug_play_tracer_effect(system, from, to);
    }
    let now = start + 0.2;
    scene.set_clock_seconds(now);
    scene.debug_tick_effects(now);
    if system.is_some() {
        for (material, sprites) in scene.debug_effect_sprites(now) {
            for sprite in sprites.iter().take(2) {
                eprintln!("{material}: {sprite:?}");
            }
        }
    }
    Some(render_pixels(&mut scene, &device, &queue))
}

fn thickness_of(system: &str) -> Option<(f32, f32)> {
    let before = frame_after(None)?;
    let after = frame_after(Some(system))?;
    save(&format!("tracer_{system}.png"), &after);
    tracer_thickness(&before, &after)
}

/// Шоковый трассер — тонкая линия вдоль выстрела (длина в кадре заметно больше толщины), не толще двух толщин обычного красного (`trace_fiery`, полуширина 0.12 против 0.18) и не «шириной с тело».
#[test]
fn the_shock_tracer_is_a_thin_line_not_a_body_wide_beam() {
    let Some((shock_length, shock)) = thickness_of("trace_shock") else {
        panic!("шоковый трассер ничего не нарисовал");
    };
    let Some((_, fiery)) = thickness_of("trace_fiery") else {
        panic!("обычный трассер ничего не нарисовал");
    };
    eprintln!(
        "shock: длина {shock_length:.1} px, толщина {shock:.1} px; fiery: толщина {fiery:.1} px"
    );
    assert!(
        shock_length >= 25.0,
        "шоковый трассер не вытянут вдоль выстрела: длина {shock_length:.1} px"
    );
    assert!(
        shock <= (fiery * 2.0).max(4.0),
        "шоковый трассер {shock:.1} px толще обычного {fiery:.1} px больше чем вдвое"
    );
    assert!(
        shock < 8.0,
        "шоковый трассер {shock:.1} px — шириной с тело"
    );
}
