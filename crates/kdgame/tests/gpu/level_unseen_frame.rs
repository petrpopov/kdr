//! Кадр без зрителя (окно закрыто другими окнами): тела, частицы и очереди продвигаются так же, как при показе.
//!
//! Два одинаковых уровня получают одни и те же часы: один рисуется (`render`), другой «невидим» (`render_unseen`, проходы не кодируются). Что тела делают (клип, действие, место, мировые вершины), от показа зависеть не должно.

use crate::common::game_dir;
use crate::common::gpu::test_device;
use kdgame::data::Assets;
use kdgame::level::gpu::{FloorVisibility, GpuLevel};
use kdgame::level::scene::GameScene;
use skin_ui::scene::GpuFrame;
use std::rc::Rc;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const SIZE: u32 = 128;
/// Кадров на проверку: с запасом на несколько смен клипа у каждого тела.
const FRAMES: u32 = 600;
/// Шаг часов между кадрами, секунды.
const STEP: f32 = 0.01;

fn drive(shown: bool) -> GpuLevel {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let scene = GameScene::load(assets, "h_house").expect("h_house must load");
    let prepared = scene.prepared();
    let camera = scene.camera();
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("unseen-color"),
        size: wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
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
    let mut gpu = {
        let mut encoder = device.create_command_encoder(&Default::default());
        let frame = GpuFrame {
            device: &device,
            queue: &queue,
            encoder: &mut encoder,
            color: &view,
            format: FORMAT,
            width: SIZE,
            height: SIZE,
            scale_factor: 1.0,
        };
        GpuLevel::create(&frame, prepared).expect("create GPU level")
    };
    for index in 0..FRAMES {
        let clock = index as f32 * STEP;
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut frame = GpuFrame {
                device: &device,
                queue: &queue,
                encoder: &mut encoder,
                color: &view,
                format: FORMAT,
                width: SIZE,
                height: SIZE,
                scale_factor: 1.0,
            };
            let result = if shown {
                gpu.render(
                    &mut frame,
                    prepared,
                    camera,
                    FloorVisibility::All,
                    clock,
                    1.0,
                )
            } else {
                gpu.render_unseen(
                    &mut frame,
                    prepared,
                    camera,
                    FloorVisibility::All,
                    clock,
                    1.0,
                )
            };
            result.expect("render");
        }
        queue.submit([encoder.finish()]);
    }
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    gpu
}

/// Клип, действие, место и мировые вершины каждого тела после 600 кадров совпадают побитно.
#[test]
fn an_unseen_frame_advances_every_body_exactly_like_a_shown_one() {
    let shown = drive(true);
    let unseen = drive(false);
    let bodies = shown.character_instance_count();
    assert!(bodies > 0, "на уровне нет тел — проверять нечего");
    assert_eq!(bodies, unseen.character_instance_count());
    for body in 0..bodies {
        assert_eq!(
            shown.character_clip(body),
            unseen.character_clip(body),
            "тело {body}: клип"
        );
        assert_eq!(
            shown.character_action(body),
            unseen.character_action(body),
            "тело {body}: действие"
        );
        assert_eq!(
            shown.character_position(body),
            unseen.character_position(body),
            "тело {body}: место"
        );
        assert_eq!(
            shown.character_world_points(body),
            unseen.character_world_points(body),
            "тело {body}: мировые вершины"
        );
    }
}
