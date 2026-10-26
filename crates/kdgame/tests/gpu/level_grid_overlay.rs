//! Тактические гексы (красные точки выхода, зелёная зона хода) реально попадают в кадр на картах верхнего города.
//! Кадр с оверлеем сравнивается с кадром без него: разница в пикселях = видимые гексы.

use crate::common::game_dir;
use crate::common::gpu::test_device;
use kdgame::data::Assets;
use kdgame::level::gpu::{FloorVisibility, GpuLevel};
use kdgame::level::grid_pass::GridOverlayLayers;
use kdgame::level::scene::GameScene;
use skin_ui::scene::GpuFrame;
use std::rc::Rc;

const W: u32 = 640;
const H: u32 = 480;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

fn frame_pixels(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scene: &GameScene,
    camera: &kdgame::level::camera::Camera,
    layers: GridOverlayLayers,
) -> Vec<u8> {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("overlay-color"),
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
    let mut encoder = device.create_command_encoder(&Default::default());
    let prepared = scene.prepared();
    let mut gpu = {
        let frame = GpuFrame {
            device,
            queue,
            encoder: &mut encoder,
            color: &view,
            format: FORMAT,
            width: W,
            height: H,
            scale_factor: 1.0,
        };
        GpuLevel::create(&frame, prepared).expect("create GPU level")
    };
    gpu.set_grid_overlay(layers);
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
        gpu.render(
            &mut frame,
            prepared,
            camera,
            FloorVisibility::GroundOnly,
            0.0,
            1.0,
        )
        .expect("render");
    }
    let padded = (W * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("overlay-readback"),
        size: u64::from(padded) * u64::from(H),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &color,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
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
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let mapped = slice.get_mapped_range().expect("буфер отображён");
    let mut pixels = Vec::new();
    for row in 0..H {
        let start = (row * padded) as usize;
        pixels.extend_from_slice(&mapped[start..start + (W * 4) as usize]);
    }
    pixels
}

fn differing(a: &[u8], b: &[u8]) -> usize {
    a.chunks(4).zip(b.chunks(4)).filter(|(x, y)| x != y).count()
}

/// Сколько пикселей меняет слой `joint` на виде сверху, поставленном по очереди на каждый N-й его гекс с открытым небом над полом: (лучший снимок, число открытых гексов, всего гексов, снимков).
fn layer_pixels(level: &str, front: bool) -> (usize, usize, usize, usize) {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let mut scene = GameScene::load(assets, level).expect("load level");
    let layers = scene.grid_overlay_layers();
    let joint = layers.joint;
    assert!(!joint.is_empty(), "{level}: joint-слой пуст");
    // Гекс с настоящим полом под собой и открытым небом: часть точек выхода лежит за краем геометрии или под крышей.
    let open: Vec<[f32; 3]> = joint
        .iter()
        .copied()
        .filter(|c| {
            scene
                .world_trace()
                .cast([c[0], c[1], c[2] + 200.0], [0.0, 0.0, -1.0], 400.0)
                .is_some_and(|hit| (hit.point[2] - c[2]).abs() < 0.3)
        })
        .collect();
    let empty_layers = GridOverlayLayers::default();
    let mut best = 0;
    let mut shots = 0;
    let step = (open.len() / 6).max(1);
    for &pick in open.iter().step_by(step) {
        let c = glam::Vec3::from(pick);
        let camera = kdgame::level::camera::Camera::from_pose(
            &scene.prepared().bounds,
            kdgame::level::camera::CameraPose {
                position: c + glam::Vec3::new(0.0, -2.0, 12.0),
                yaw_radians: 0.0,
                pitch_radians: -80f32.to_radians(),
            },
        );
        let empty = frame_pixels(&device, &queue, &scene, &camera, empty_layers.clone());
        let with = frame_pixels(
            &device,
            &queue,
            &scene,
            &camera,
            if front {
                GridOverlayLayers {
                    front: joint.clone(),
                    ..GridOverlayLayers::default()
                }
            } else {
                GridOverlayLayers {
                    joint: joint.clone(),
                    ..GridOverlayLayers::default()
                }
            },
        );
        shots += 1;
        let changed = differing(&empty, &with);
        if changed > best {
            best = changed;
            if let Some(dir) = std::env::var_os("KDR_OVERLAY_DUMP") {
                std::fs::write(
                    std::path::Path::new(&dir).join(format!("{level}.rgba")),
                    &with,
                )
                .unwrap();
            }
        }
    }
    (best, open.len(), joint.len(), shots)
}

/// Пол многих карт (гигамаркет, наука, зал) лежит в прозрачной корзине; накладка, нарисованная до неё, исчезала почти целиком (146 пикселей из ~40000).
const UPPER_CITY: [&str; 6] = [
    "h_house",
    "china_town",
    "gigamarket",
    "science",
    "stone_park",
    "hall",
];

fn assert_visible(front: bool) {
    for level in UPPER_CITY {
        let (pixels, open, hexes, shots) = layer_pixels(level, front);
        eprintln!(
            "OVERLAY {level} front={front}: hexes={hexes} open={open} shots={shots} best changed pixels={pixels}"
        );
        assert!(
            pixels > 20_000,
            "{level}: хексы слоя (front={front}) не видны ({pixels} пикселей)"
        );
    }
}

#[test]
fn red_exit_hexes_reach_the_frame_on_every_checked_map() {
    assert_visible(false);
}

#[test]
fn green_range_hexes_reach_the_frame_on_every_checked_map() {
    assert_visible(true);
}
