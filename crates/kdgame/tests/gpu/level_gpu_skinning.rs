//! Скиннинг тел на видеокарте даёт тот же кадр, что на процессоре: два одинаковых уровня получают одни и те же часы и камеры, один скинит на видеокарте, другой на процессоре (`GpuLevel::set_gpu_skinning`).
//!
//! Расхождение допускается только на округление float: доля пикселей с разницей больше `TOLERANCE` на канал должна быть ничтожной (край треугольника на сотую долю пикселя иногда переворачивает один пиксель), а общая доля отличающихся пикселей — малой. Фактические числа печатаются (`--nocapture`).
//!
//! Уровни по умолчанию — `h_house`; список можно заменить `KDR_SKIN_LEVELS=a,b` (карты «Власти Закона»: `to_mars01,m_ship` при `KDR_GAME_DIR` на ту игру). Ракурсы: камера сцены и по четыре вокруг шести тел, равномерно взятых из населения.
//!
//! Второй тест: вершины тел по требованию (тени, курсор, пуля) не зависят от режима скиннинга побитно.

use crate::common::game_dir;
use crate::common::gpu::{read_texture, test_device};
use glam::Vec3;
use kdgame::data::Assets;
use kdgame::level::camera::{Camera, CameraPose};
use kdgame::level::gpu::{FloorVisibility, GpuLevel};
use kdgame::level::scene::GameScene;
use skin_ui::scene::GpuFrame;
use std::rc::Rc;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const WIDTH: u32 = 384;
const HEIGHT: u32 = 288;
/// Разница на канал, выше которой пиксель считается настоящим расхождением, а не округлением.
const TOLERANCE: u8 = 2;
/// Допустимая доля пикселей с разницей выше [`TOLERANCE`] (краевые перевороты).
const MAX_BAD_FRACTION: f64 = 0.001;
/// Допустимая доля пикселей с любой ненулевой разницей.
const MAX_ANY_FRACTION: f64 = 0.01;

fn levels() -> Vec<String> {
    match std::env::var("KDR_SKIN_LEVELS") {
        Ok(list) if !list.trim().is_empty() => {
            list.split(',').map(|name| name.trim().to_owned()).collect()
        }
        _ => vec!["h_house".to_owned()],
    }
}

fn create_level(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    view: &wgpu::TextureView,
    scene: &GameScene,
) -> GpuLevel {
    let mut encoder = device.create_command_encoder(&Default::default());
    let frame = GpuFrame {
        device,
        queue,
        encoder: &mut encoder,
        color: view,
        format: FORMAT,
        width: WIDTH,
        height: HEIGHT,
        scale_factor: 1.0,
    };
    GpuLevel::create(&frame, scene.prepared()).expect("create GPU level")
}

fn render(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    color: &wgpu::Texture,
    view: &wgpu::TextureView,
    gpu: &mut GpuLevel,
    scene: &GameScene,
    camera: &Camera,
    clock: f32,
) -> Vec<u8> {
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut frame = GpuFrame {
            device,
            queue,
            encoder: &mut encoder,
            color: view,
            format: FORMAT,
            width: WIDTH,
            height: HEIGHT,
            scale_factor: 1.0,
        };
        gpu.render(
            &mut frame,
            scene.prepared(),
            camera,
            FloorVisibility::All,
            clock,
            1.0,
        )
        .expect("render");
    }
    read_texture(device, queue, color, encoder, WIDTH, HEIGHT)
}

/// Четыре ракурса на тело `position`: взгляд сверху-сбоку с разных сторон.
fn poses_around(position: Vec3) -> Vec<CameraPose> {
    let pitch = (-25.0f32).to_radians();
    (0..4)
        .map(|quarter| {
            let yaw = (quarter as f32 * 90.0 + 20.0).to_radians();
            let forward = Vec3::new(
                yaw.sin() * pitch.cos(),
                yaw.cos() * pitch.cos(),
                pitch.sin(),
            );
            CameraPose {
                position: position + Vec3::Z * 1.0 - forward * 4.5,
                yaw_radians: yaw,
                pitch_radians: pitch,
            }
        })
        .collect()
}

fn color_target(device: &wgpu::Device) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("gpu-skinning-color"),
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
    })
}

#[test]
fn a_gpu_skinned_frame_equals_the_cpu_skinned_frame_up_to_rounding() {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let color = color_target(&device);
    let view = color.create_view(&Default::default());
    for level in levels() {
        let scene = GameScene::load(assets.clone(), &level)
            .unwrap_or_else(|error| panic!("{level}: не загрузился: {error}"));
        let mut on_gpu = create_level(&device, &queue, &view, &scene);
        let mut on_cpu = create_level(&device, &queue, &view, &scene);
        assert!(
            on_gpu.set_gpu_skinning(true),
            "{level}: нет скиннинга на видеокарте"
        );
        assert!(!on_cpu.set_gpu_skinning(false));
        let bodies = on_gpu.character_instance_count();
        assert!(bodies > 0, "{level}: на уровне нет тел");
        let mut cameras: Vec<Camera> = vec![scene.camera().clone()];
        let wanted = bodies.min(6);
        for pick in 0..wanted {
            let index = pick * bodies / wanted;
            let Some(position) = on_gpu.character_position(index) else {
                continue;
            };
            cameras.extend(
                poses_around(position)
                    .into_iter()
                    .map(|pose| Camera::from_pose(&scene.prepared().bounds, pose)),
            );
        }
        let mut clock = 0.0f32;
        let (mut worst_bad, mut worst_any, mut worst_max) = (0.0f64, 0.0f64, 0u8);
        let mut visible_body_pixels = 0usize;
        for (pose_index, camera) in cameras.iter().enumerate() {
            // Несколько кадров подряд: клипы идут, смешиваются и переключаются.
            for _ in 0..3 {
                clock += 0.11;
                render(
                    &device,
                    &queue,
                    &color,
                    &view,
                    &mut on_gpu,
                    &scene,
                    camera,
                    clock,
                );
                render(
                    &device,
                    &queue,
                    &color,
                    &view,
                    &mut on_cpu,
                    &scene,
                    camera,
                    clock,
                );
            }
            clock += 0.11;
            let gpu_pixels = render(
                &device,
                &queue,
                &color,
                &view,
                &mut on_gpu,
                &scene,
                camera,
                clock,
            );
            let cpu_pixels = render(
                &device,
                &queue,
                &color,
                &view,
                &mut on_cpu,
                &scene,
                camera,
                clock,
            );
            let total = (WIDTH * HEIGHT) as f64;
            let (mut any, mut bad, mut max) = (0usize, 0usize, 0u8);
            for (a, b) in gpu_pixels.chunks_exact(4).zip(cpu_pixels.chunks_exact(4)) {
                let diff = a
                    .iter()
                    .zip(b)
                    .map(|(x, y)| x.abs_diff(*y))
                    .max()
                    .unwrap_or(0);
                any += usize::from(diff > 0);
                bad += usize::from(diff > TOLERANCE);
                max = max.max(diff);
            }
            // Без тел (все под туманом) тот же кадр: разница с ним и есть видимые тела (и их тени).
            let everyone: Vec<usize> = (0..bodies).collect();
            on_gpu.set_unseen_characters(&everyone);
            on_cpu.set_unseen_characters(&everyone);
            clock += 0.11;
            let bare = render(
                &device,
                &queue,
                &color,
                &view,
                &mut on_gpu,
                &scene,
                camera,
                clock,
            );
            render(
                &device,
                &queue,
                &color,
                &view,
                &mut on_cpu,
                &scene,
                camera,
                clock,
            );
            on_gpu.set_unseen_characters(&[]);
            on_cpu.set_unseen_characters(&[]);
            let body_pixels = gpu_pixels
                .chunks_exact(4)
                .zip(bare.chunks_exact(4))
                .filter(|(a, b)| a != b)
                .count();
            visible_body_pixels = visible_body_pixels.max(body_pixels);
            let (any_fraction, bad_fraction) = (any as f64 / total, bad as f64 / total);
            println!(
                "{level} ракурс {pose_index}: отличается {any} px ({:.4} %), больше {TOLERANCE}: {bad} px ({:.4} %), максимум {max}",
                any_fraction * 100.0,
                bad_fraction * 100.0
            );
            worst_bad = worst_bad.max(bad_fraction);
            worst_any = worst_any.max(any_fraction);
            worst_max = worst_max.max(max);
            assert!(
                bad_fraction <= MAX_BAD_FRACTION && any_fraction <= MAX_ANY_FRACTION,
                "{level}: ракурс {pose_index}: кадр видеокарты расходится с процессорным"
            );
        }
        assert!(
            visible_body_pixels > 500,
            "{level}: тела не видны ни на одном ракурсе ({visible_body_pixels} px) — сравнивать нечего"
        );
        println!(
            "{level}: тела занимают до {visible_body_pixels} px кадра; ракурсов {}, тел {bodies}; худший: любое отличие {:.4} %, больше {TOLERANCE}: {:.4} %, максимум на канал {worst_max}",
            cameras.len(),
            worst_any * 100.0,
            worst_bad * 100.0
        );
    }
}

#[test]
fn on_demand_cpu_vertices_do_not_depend_on_the_skinning_mode() {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let color = color_target(&device);
    let view = color.create_view(&Default::default());
    for level in levels() {
        let scene = GameScene::load(assets.clone(), &level)
            .unwrap_or_else(|error| panic!("{level}: не загрузился: {error}"));
        let mut on_gpu = create_level(&device, &queue, &view, &scene);
        let mut on_cpu = create_level(&device, &queue, &view, &scene);
        assert!(on_gpu.set_gpu_skinning(true));
        assert!(!on_cpu.set_gpu_skinning(false));
        let camera = scene.camera();
        let mut clock = 0.0f32;
        for _ in 0..40 {
            clock += 0.11;
            render(
                &device,
                &queue,
                &color,
                &view,
                &mut on_gpu,
                &scene,
                camera,
                clock,
            );
            render(
                &device,
                &queue,
                &color,
                &view,
                &mut on_cpu,
                &scene,
                camera,
                clock,
            );
            for body in 0..on_gpu.character_instance_count() {
                assert_eq!(
                    on_gpu.character_world_points(body),
                    on_cpu.character_world_points(body),
                    "{level}: тело {body}: мировые вершины по требованию"
                );
                assert_eq!(
                    on_gpu.character_clip(body),
                    on_cpu.character_clip(body),
                    "{level}: тело {body}: клип"
                );
            }
        }
    }
}
