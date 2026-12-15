//! Кадр без зрителя (окно закрыто другими окнами): тела, частицы и очереди продвигаются так же, как при показе.
//!
//! Два одинаковых уровня получают одни и те же часы: один рисуется (`render`), другой «невидим» (`render_unseen`, проходы не кодируются). Что тела делают (клип, действие, место, мировые вершины), от показа зависеть не должно.

use crate::common::game_dir;
use crate::common::gpu::{read_texture, test_device};
use kdgame::data::Assets;
use kdgame::level::gpu::{FloorVisibility, GpuLevel};
use kdgame::level::scene::GameScene;
use skin_ui::scene::GpuFrame;
use std::rc::Rc;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const SIZE: u32 = 128;
/// Кадров на проверку: с запасом на несколько смен клипа у каждого тела.
const FRAMES: u32 = 600;
// Сначала 0, 1, 10 и 100 скрытых кадров, затем длинный прогон анимаций.
const CHECKPOINTS: [u32; 5] = [0, 2, 13, 114, FRAMES - 1];
/// Шаг часов между кадрами, секунды.
const STEP: f32 = 0.01;

fn drive(shown: bool) -> (GpuLevel, Vec<Vec<u8>>) {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let scene = GameScene::load(assets, "h_house").expect("h_house must load");
    let prepared = scene.prepared();
    let camera = scene.camera();
    let color = |size| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("unseen-color"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    };
    let colors = [color(SIZE), color(SIZE / 2)];
    let views = colors
        .each_ref()
        .map(|t| t.create_view(&Default::default()));
    let mut images = Vec::new();
    let mut gpu = {
        let mut encoder = device.create_command_encoder(&Default::default());
        let frame = GpuFrame {
            device: &device,
            queue: &queue,
            encoder: &mut encoder,
            color: &views[0],
            format: FORMAT,
            width: SIZE,
            height: SIZE,
            scale_factor: 1.0,
        };
        GpuLevel::create(&frame, prepared).expect("create GPU level")
    };
    use kdgame::level::ui::{UiBlend, UiFrame, UiQuad, UiTexture};
    let mut ui = UiFrame {
        textures: vec![UiTexture {
            key: "unseen-checker".into(),
            image: std::sync::Arc::new(kdgame::level::assets::DecodedTexture::checkerboard()),
        }],
        quads: vec![UiQuad {
            texture: 0,
            src: [0, 0, 4, 4],
            dst: [0, 0, 4, 4],
            color: [1.; 4],
            blend: UiBlend::Picture,
        }],
    };
    let mut cpu = Vec::new();
    for index in 0..FRAMES {
        let clock = index as f32 * STEP;
        let checkpoint = CHECKPOINTS.contains(&index);
        let draw = shown || checkpoint;
        if !checkpoint || index == 0 {
            let x = (index % 32) as i32;
            ui.quads[0].dst = [x, 0, x + 4, 4];
            gpu.set_ui(ui.clone());
        }
        let which = usize::from(index >= 10);
        let size = colors[which].width();
        let gamma = if index < 10 { 1.0 } else { 1.2 };
        let writes = GpuLevel::screen_uniform_writes();
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut frame = GpuFrame {
                device: &device,
                queue: &queue,
                encoder: &mut encoder,
                color: &views[which],
                format: FORMAT,
                width: size,
                height: size,
                scale_factor: 1.0,
            };
            let began = std::time::Instant::now();
            let result = if draw {
                gpu.render(
                    &mut frame,
                    prepared,
                    camera,
                    FloorVisibility::All,
                    clock,
                    gamma,
                )
            } else {
                gpu.render_unseen(
                    &mut frame,
                    prepared,
                    camera,
                    FloorVisibility::All,
                    clock,
                    gamma,
                )
            };
            if !checkpoint {
                cpu.push(began.elapsed());
            }
            result.expect("render");
        }
        assert_eq!(
            GpuLevel::screen_uniform_writes() - writes,
            if draw { 2 } else { 0 },
            "кадр {index}, draw={draw}: лишние записи камеры/blit"
        );
        if checkpoint {
            images.push(read_texture(
                &device,
                &queue,
                &colors[which],
                encoder,
                size,
                size,
            ));
        } else {
            queue.submit([encoder.finish()]);
        }
    }
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    cpu.sort_unstable();
    eprintln!("shown={shown}, render CPU median={:?}", cpu[cpu.len() / 2]);
    (gpu, images)
}

/// Клип, действие, место и мировые вершины каждого тела после 600 кадров совпадают побитно.
#[test]
fn an_unseen_frame_advances_every_body_exactly_like_a_shown_one() {
    let (shown, expected) = drive(true);
    let (unseen, actual) = drive(false);
    for ((a, b), frame) in actual.iter().zip(&expected).zip(CHECKPOINTS) {
        assert!(
            a == b,
            "кадр {frame}: изображение после скрытых кадров отличается"
        );
    }
    let bodies = shown.character_instance_count();
    assert!(bodies > 0, "на уровне нет тел — проверять нечего");
    assert_eq!(bodies, unseen.character_instance_count());
    for body in 0..bodies {
        assert_eq!(
            shown.animation_rng(body),
            unseen.animation_rng(body),
            "тело {body}: RNG"
        );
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
