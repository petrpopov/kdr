//! Параллельное перестроение теней тел даёт тот же кадр, что последовательное.
//!
//! Два одинаковых уровня получают одни и те же часы: у одного тени перестраиваются по потокам пула тел, у другого — по порядку в одном потоке. Кадры и счётчики загрузки слоёв силуэтов обязаны совпасть на каждом шаге. Уровни — `KDR_SHADOW_LEVELS=a,b` (по умолчанию `h_house`).

use crate::common::game_dir;
use crate::common::gpu::{read_texture, test_device};
use kdgame::data::Assets;
use kdgame::level::gpu::{FloorVisibility, GpuLevel};
use kdgame::level::scene::GameScene;
use skin_ui::scene::GpuFrame;
use std::rc::Rc;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const WIDTH: u32 = 256;
const HEIGHT: u32 = 192;
/// Шаг часов: при `shadowrate` 0.1 перестроение приходится примерно на каждый десятый кадр.
const STEP: f32 = 0.013;
const FRAMES: u32 = 90;

fn levels() -> Vec<String> {
    match std::env::var("KDR_SHADOW_LEVELS") {
        Ok(list) if !list.trim().is_empty() => {
            list.split(',').map(|name| name.trim().to_owned()).collect()
        }
        _ => vec!["h_house".to_owned()],
    }
}

#[test]
fn parallel_shadow_rebuild_matches_serial() {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    for level in levels() {
        let scene = GameScene::load(assets.clone(), &level)
            .unwrap_or_else(|error| panic!("{level}: не загрузился: {error}"));
        let prepared = scene.prepared();
        let color = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow-parallel-color"),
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
        let build = |parallel: bool| {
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
            let mut gpu = GpuLevel::create(&frame, prepared).expect("create GPU level");
            gpu.set_shadow_parallel(parallel);
            gpu
        };
        let mut parallel = build(true);
        let mut serial = build(false);
        let mut rebuilt_layers = 0;
        for index in 0..FRAMES {
            let clock = index as f32 * STEP;
            let mut frames = Vec::new();
            for gpu in [&mut parallel, &mut serial] {
                let mut encoder = device.create_command_encoder(&Default::default());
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
                        clock,
                        1.0,
                    )
                    .expect("render");
                }
                frames.push(read_texture(
                    &device, &queue, &color, encoder, WIDTH, HEIGHT,
                ));
            }
            assert!(
                frames[0] == frames[1],
                "{level}: кадр {index}: параллельные тени отличаются от последовательных"
            );
            assert_eq!(
                parallel.shadow_uploads(),
                serial.shadow_uploads(),
                "{level}: кадр {index}: загрузки слоёв разошлись"
            );
            rebuilt_layers = parallel.shadow_uploads().map_or(0, |(layers, _, _)| layers);
        }
        println!("{level}: загружено слоёв силуэтов {rebuilt_layers}");
    }
}
