//! Отсечение геометрии уровня по пирамиде видимости: кадр с отсечением побитно равен кадру без него.
//!
//! Уровни по умолчанию — `h_house` и `cityhall`; список можно заменить `KDR_CULL_LEVELS=a,b` (карты «Власти Закона» с большим числом объектов: `to_mars01,m_ship` при `KDR_GAME_DIR` на ту игру). На каждой карте — несколько ракурсов (в центре во все стороны, из углов, снаружи в сторону от уровня) и оба режима этажей, плюс переопределённые матрицы (двери и лифты). Заодно проверяется, что отсечение не вхолостую: хоть на одном ракурсе draw'ов отброшено, а вызовов стало меньше.

use crate::common::game_dir;
use crate::common::gpu::{read_texture, test_device};
use glam::Vec3;
use kdgame::data::Assets;
use kdgame::level::camera::{Camera, CameraPose};
use kdgame::level::gpu::{DrawCounters, FloorVisibility, GpuLevel};
use kdgame::level::scene::GameScene;
use skin_ui::scene::GpuFrame;
use std::rc::Rc;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const WIDTH: u32 = 256;
const HEIGHT: u32 = 192;

fn levels() -> Vec<String> {
    match std::env::var("KDR_CULL_LEVELS") {
        Ok(list) if !list.trim().is_empty() => {
            list.split(',').map(|name| name.trim().to_owned()).collect()
        }
        _ => vec!["h_house".to_owned(), "cityhall".to_owned()],
    }
}

/// Ракурсы: центр и четыре стороны света, два угла сверху, взгляд наружу и вплотную к краю.
fn poses(center: Vec3, half: Vec3) -> Vec<CameraPose> {
    let mut poses = Vec::new();
    for quarter in 0..4 {
        poses.push(CameraPose {
            position: center,
            yaw_radians: (quarter as f32 * 90.0).to_radians(),
            pitch_radians: (-20.0f32).to_radians(),
        });
    }
    for (sx, sy) in [(1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
        let position = center + Vec3::new(sx * half.x * 0.9, sy * half.y * 0.9, half.z * 0.5);
        poses.push(CameraPose {
            position,
            yaw_radians: (sx * sy * 135.0f32).to_radians(),
            pitch_radians: (-35.0f32).to_radians(),
        });
    }
    poses.push(CameraPose {
        position: center + Vec3::new(half.x * 1.6, 0.0, half.z),
        yaw_radians: (90.0f32).to_radians(),
        pitch_radians: 0.0,
    });
    poses.push(CameraPose {
        position: center + Vec3::new(0.0, 0.0, half.z * 3.0),
        yaw_radians: 0.0,
        pitch_radians: (-80.0f32).to_radians(),
    });
    poses
}

fn render(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    color: &wgpu::Texture,
    view: &wgpu::TextureView,
    gpu: &mut GpuLevel,
    scene: &GameScene,
    camera: &Camera,
    floors: FloorVisibility,
) -> (Vec<u8>, DrawCounters) {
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
        gpu.render(&mut frame, scene.prepared(), camera, floors, 0.0, 1.0)
            .expect("render");
    }
    let pixels = read_texture(device, queue, color, encoder, WIDTH, HEIGHT);
    (pixels, gpu.draw_counters())
}

#[test]
fn a_culled_frame_equals_the_unculled_frame() {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("culling-color"),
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
    let mut culled_somewhere = false;
    for level in levels() {
        let scene = GameScene::load(assets.clone(), &level)
            .unwrap_or_else(|error| panic!("{level}: не загрузился: {error}"));
        let prepared = scene.prepared();
        let mut gpu = {
            let mut encoder = device.create_command_encoder(&Default::default());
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
        let center = Vec3::from_array(prepared.bounds.center);
        let half = Vec3::from_array(prepared.bounds.half);
        let mut cameras: Vec<Camera> = vec![scene.camera().clone()];
        cameras.extend(
            poses(center, half)
                .into_iter()
                .map(|pose| Camera::from_pose(&prepared.bounds, pose)),
        );
        // Двери и лифты: часть матриц переопределена сдвигом — ящик обязан следовать за ней.
        for round in 0..2 {
            if round == 1 {
                for index in (0..prepared.draws.len()).step_by(7) {
                    let mut model = glam::Mat4::from_cols_array(&prepared.draws[index].model);
                    model = glam::Mat4::from_translation(Vec3::new(half.x * 0.4, 0.0, 0.0)) * model;
                    gpu.set_draw_model_override(index, model.to_cols_array());
                }
            }
            for floors in [FloorVisibility::All, FloorVisibility::GroundOnly] {
                for (pose_index, camera) in cameras.iter().enumerate() {
                    gpu.set_view_culling(false);
                    let (plain, plain_counters) = render(
                        &device, &queue, &color, &view, &mut gpu, &scene, camera, floors,
                    );
                    gpu.set_view_culling(true);
                    let (culled, culled_counters) = render(
                        &device, &queue, &color, &view, &mut gpu, &scene, camera, floors,
                    );
                    assert_eq!(plain_counters.culled, 0);
                    assert!(
                        plain == culled,
                        "{level}: кадр с отсечением отличается (ракурс {pose_index}, этажи {floors:?}, \
                         переопределения {round}, отброшено {})",
                        culled_counters.culled
                    );
                    if round == 0 && pose_index == 0 && floors == FloorVisibility::All {
                        println!("{level}: старт {plain_counters:?} -> {culled_counters:?}");
                    }
                    if culled_counters.culled > 0 {
                        culled_somewhere = true;
                        assert!(culled_counters.draw_calls < plain_counters.draw_calls);
                    }
                }
            }
        }
    }
    assert!(
        culled_somewhere,
        "отсечение не сработало ни на одном ракурсе"
    );
}
