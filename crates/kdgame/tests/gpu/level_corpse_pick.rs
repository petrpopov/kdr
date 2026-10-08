//! **Объём выбора трупа — габарит позированного меша.** Оригинал трассирует позированную сетку: убитый лежит, и ящик его позы плоский, а не стоячий цилиндр (стоячий перекрывал соседние гексы с добычей и делал «активным» курсор рядом с трупом).

use crate::common::game_dir;
use crate::common::gpu::test_device;
use std::rc::Rc;

use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuFrame, GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8UnormSrgb;

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

fn render_frame(scene: &mut GameScene, device: &wgpu::Device, queue: &wgpu::Queue) {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("corpse-pick-color"),
        size: wgpu::Extent3d {
            width: 320,
            height: 240,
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
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let mut frame = GpuFrame {
        device,
        queue,
        encoder: &mut encoder,
        color: &view,
        format: FORMAT,
        width: 320,
        height: 240,
        scale_factor: 1.0,
    };
    scene.render(&mut ctx, &mut frame);
    queue.submit([encoder.finish()]);
    let _ = device.poll(wgpu::Maintain::Wait);
}

/// Убитый человек: после кадра у трупа есть габарит позы, он ниже стоячего роста и по плану не шире тела вдоль пола.
#[test]
fn a_corpse_is_picked_by_the_box_of_its_lying_pose() {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let mut scene = GameScene::load(assets, "h_house").expect("h_house must load");
    render_frame(&mut scene, &device, &queue);

    // Первый нарисованный живой чужой человек.
    let snapshot = scene.debug_snapshot();
    let victim = snapshot
        .bodies
        .iter()
        .filter(|body| !body.is_gone && body.team != "player" && body.hp.is_some())
        .map(|body| body.number)
        .find(|&number| {
            scene.debug_drawn_body_index(number).is_some()
                && scene
                    .debug_drawn_stance_pools(number)
                    .is_some_and(|pools| !pools.death.is_empty())
        })
        .expect("на h_house есть нарисованное чужое живое тело");
    scene.debug_kill_body(victim, None);
    render_frame(&mut scene, &device, &queue);
    // Клип смерти доигран: труп застыл на последнем кадре, лежит.
    let now = scene.clock_seconds();
    scene.set_clock_seconds(now + 10.0);
    render_frame(&mut scene, &device, &queue);

    let Some((low, high)) = scene.debug_corpse_posed_aabb(victim) else {
        panic!(
            "у нарисованного трупа №{victim} нет габарита позы: трупы {:?}, показ {:?}",
            scene.debug_corpse_numbers(),
            scene.debug_corpse_display(victim)
        );
    };
    let size = [high[0] - low[0], high[1] - low[1], high[2] - low[2]];
    assert!(
        size[2] < 1.4,
        "труп лежит: высота ящика {:.2} м должна быть заметно ниже стоячего роста ~1.8 ({size:?})",
        size[2]
    );
    assert!(
        size[0].max(size[1]) > 1.0 && size[0].max(size[1]) < 2.6,
        "вдоль пола лежит фигура человека: {size:?}"
    );
}
