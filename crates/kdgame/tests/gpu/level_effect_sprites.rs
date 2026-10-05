//! **Спрайты ранения и взрыва на настоящей карте** — размер относительно тела и прозрачные края.
//!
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
pub(super) const W: u32 = 960;
pub(super) const H: u32 = 540;

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

pub(super) fn render_pixels(scene: &mut GameScene, device: &wgpu::Device, queue: &wgpu::Queue) -> Vec<u8> {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("effect-color"),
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
        label: Some("effect-readback"),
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

pub(super) fn save(name: &str, pixels: &[u8]) {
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

/// Сцена и позиция выбранного тела.
fn setup(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<(GameScene, [f32; 3])> {
    let assets = Rc::new(Assets::new(game_dir()));
    let map = std::env::var("KDR_MAP").unwrap_or_else(|_| "h_house".into());
    let mut scene = GameScene::load(assets, &map).ok()?;
    render_pixels(&mut scene, device, queue);
    let body = scene.selected().or_else(|| scene.body_numbers().next())?;
    let at = scene.body(body).position;
    Some((scene, at))
}

fn advance(scene: &mut GameScene, seconds: f32) {
    let now = scene.clock_seconds();
    scene.set_clock_seconds(now + seconds);
}

#[test]
fn capture_wound_and_explosion_sprites() {
    let (device, queue) = test_device();
    let Some((mut scene, at)) = setup(&device, &queue) else {
        eprintln!("skip: no scene");
        return;
    };
    let hex = scene
        .body(
            scene
                .selected()
                .or_else(|| scene.body_numbers().next())
                .unwrap(),
        )
        .hex;
    assert!(scene.debug_camera_to(hex));
    let shot = [at[0], at[1] - 0.3, at[2] + 1.2];
    let victim = [at[0] + 1.0, at[1], at[2]];
    for system in ["hit_small_blood", "hit_large_blood"] {
        scene.debug_play_body_hit_effect(system, shot, victim);
    }
    advance(&mut scene, 0.2);
    let pixels = render_pixels(&mut scene, &device, &queue);
    save("wound.png", &pixels);
    // Рост персонажа ~1.8 м: ни один спрайт ранения не крупнее человека, и ни один не режет текстуру на полоски/четверти.
    let scale = kdgame::level::particles::SPRITE_SCALE;
    let sprites = scene.debug_effect_sprites(scene.clock_seconds());
    assert!(!sprites.is_empty(), "ранение породило спрайты");
    for (material, group) in &sprites {
        for sprite in group {
            assert!(
                sprite.size * scale * 2.0 < 1.8,
                "{material}: спрайт {:.2} м шире человека",
                sprite.size * scale * 2.0
            );
            assert_eq!(
                sprite.uv,
                [0.0, 0.0, 1.0, 1.0],
                "{material}: кадр на всю текстуру"
            );
        }
    }
}

/// Искры попадания: каждый квад хвоста — тысячные доли метра (`(LifeTime - 0.8 t) * SizeBegin`), а не прежние 0.02 с яркими краями полоски.
#[test]
fn hit_sparks_are_tiny_full_texture_quads() {
    let (device, queue) = test_device();
    let Some((mut scene, at)) = setup(&device, &queue) else {
        eprintln!("skip: no scene");
        return;
    };
    let shot = [at[0], at[1] - 0.3, at[2] + 1.2];
    let wall = [at[0] + 1.0, at[1], at[2] + 1.2];
    scene.debug_play_body_hit_effect("hit_small_sparks", shot, wall);
    advance(&mut scene, 0.1);
    let scale = kdgame::level::particles::SPRITE_SCALE;
    let sprites = scene.debug_effect_sprites(scene.clock_seconds());
    let spark = sprites
        .iter()
        .find(|(material, _)| material == "hit_spark")
        .expect("искры попадания рисуются материалом hit_spark");
    assert!(!spark.1.is_empty());
    for sprite in &spark.1 {
        assert!(
            sprite.size * scale * 2.0 < 0.05,
            "искра крупнее 5 см: {sprite:?}"
        );
        assert_eq!(sprite.uv, [0.0, 0.0, 1.0, 1.0]);
    }
}

#[test]
fn capture_explosion_sprites() {
    let (device, queue) = test_device();
    let Some((mut scene, at)) = setup(&device, &queue) else {
        eprintln!("skip: no scene");
        return;
    };
    let hex = scene
        .body(
            scene
                .selected()
                .or_else(|| scene.body_numbers().next())
                .unwrap(),
        )
        .hex;
    assert!(scene.debug_camera_to(hex));
    let point = [at[0] + 1.0, at[1], at[2]];
    let system = std::env::var("KDR_EFFECT").unwrap_or_else(|_| "hit_small_g_explosion".into());
    scene.debug_play_effect(&system, point);
    let dts: Vec<f32> = std::env::var("KDR_DTS")
        .map(|v| v.split(',').map(|x| x.parse().unwrap()).collect())
        .unwrap_or_else(|_| vec![0.15, 0.3, 0.6]);
    for (i, dt) in dts.into_iter().enumerate() {
        advance(&mut scene, dt);
        let pixels = render_pixels(&mut scene, &device, &queue);
        save(&format!("explosion{i}.png"), &pixels);
        for (material, sprites) in scene.debug_effect_sprites(scene.clock_seconds()) {
            let max = sprites.iter().map(|s| s.size).fold(0.0_f32, f32::max);
            let color = sprites.first().map(|s| s.color);
            eprintln!(
                "t{i} {material}: n={} max_size={max:.3} color0={color:?}",
                sprites.len()
            );
        }
    }
    eprintln!("live: {:?}", scene.debug_effect_systems());
}
