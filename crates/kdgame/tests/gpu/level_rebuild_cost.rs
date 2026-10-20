//! Рывок от пересборки уровня на видеокарте. Скриптовый `spawnz`/`disappear` (`_bus_turn.act`
//! возит трамваи china_town каждый ход), посадка, высадка, разрушение роняли собранный уровень
//! целиком: следующий кадр заново компилировал шейдеры, заливал все текстуры с уменьшенными
//! копиями, строил всю геометрию карты. Меняются же только тела — общая часть уровня обязана
//! пережить пересборку.

use crate::common::game_dir;
use crate::common::gpu::test_device;
use std::rc::Rc;
use std::time::Instant;

use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::pol::world::ScriptWorld;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuFrame, GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

/// Один настоящий кадр сцены — тот же `GpuScene::render`, что зовёт оконный драйвер.
fn render_frame(scene: &mut GameScene, device: &wgpu::Device, queue: &wgpu::Queue) {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("rebuild-cost-color"),
        size: wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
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
        width: WIDTH,
        height: HEIGHT,
        scale_factor: 1.0,
    };
    scene.render(&mut ctx, &mut frame);
    queue.submit([encoder.finish()]);
    let _ = device.poll(wgpu::Maintain::Wait);
}

/// `spawnz`/`disappear` трамвая три круга подряд: уровень на видеокарте ни разу не собирается
/// целиком заново, а поставленный трамвай рисуется там, где стоит его запись.
#[test]
fn a_scripted_spawn_and_disappear_do_not_rebuild_the_whole_level() {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let mut scene = GameScene::load(assets, "china_town").expect("china_town грузится");
    let started = Instant::now();
    render_frame(&mut scene, &device, &queue);
    eprintln!("первая сборка уровня: {:?}", started.elapsed());
    let builds = scene.debug_gpu_full_builds();
    assert_eq!(builds, 1, "первый кадр собирает уровень");
    for round in 0..3 {
        assert_eq!(
            ScriptWorld::spawn_by_sys_id(&mut scene, "city_bus_02a"),
            1,
            "трамвай встал"
        );
        let started = Instant::now();
        render_frame(&mut scene, &device, &queue);
        eprintln!("кадр после spawnz {round}: {:?}", started.elapsed());
        let bus = scene
            .bodies()
            .find(|(_, placement)| placement.sys_name == "city_bus_02a")
            .map(|(number, _)| number)
            .expect("spawnz поставил city_bus_02a");
        let placed = scene
            .debug_body_world_position(bus)
            .expect("у трамвая есть место");
        let drawn = scene
            .debug_drawn_body_position(bus)
            .expect("трамвай рисуется после пересборки");
        assert!(
            (drawn[0] - placed[0]).abs() < 1e-3 && (drawn[1] - placed[1]).abs() < 1e-3,
            "круг {round}: фигура трамвая {drawn:?} не там, где запись {placed:?}"
        );
        assert_eq!(
            ScriptWorld::disappear(&mut scene, "city_bus_02a"),
            1,
            "трамвай снят"
        );
        let started = Instant::now();
        render_frame(&mut scene, &device, &queue);
        eprintln!("кадр после disappear {round}: {:?}", started.elapsed());
    }
    assert_eq!(
        scene.debug_gpu_full_builds(),
        builds,
        "spawnz/disappear собирали уровень на видеокарте целиком заново"
    );
}

/// Разрушение стекла меняет только геометрию: тела не пересобираются (их поза и движение
/// переживают пересборку), уровень целиком не собирается ни при разрушении, ни когда осколки
/// истекают (3.5 с у стекла).
#[test]
fn a_broken_glass_rebuilds_neither_the_level_nor_the_bodies() {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let mut scene = GameScene::load(assets, "china_town").expect("china_town грузится");
    render_frame(&mut scene, &device, &queue);
    let builds = scene.debug_gpu_full_builds();
    let body = scene
        .bodies()
        .map(|(number, _)| number)
        .find(|&number| scene.debug_drawn_body_position(number).is_some())
        .expect("на china_town есть нарисованное тело");
    let drawn = scene.debug_drawn_body_index(body).expect("тело рисуется");
    let action = scene.debug_gpu_action(drawn).expect("тело играет движение");
    assert!(
        scene.debug_destroy_object("toruneon_14"),
        "стекло toruneon_14 разрушается"
    );
    let started = Instant::now();
    render_frame(&mut scene, &device, &queue);
    eprintln!("кадр после разрушения: {:?}", started.elapsed());
    assert_eq!(
        scene.debug_gpu_action(drawn),
        Some(action),
        "проход тел пережил пересборку: движение и его начало те же"
    );
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    for _ in 0..150 {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        scene.tick(std::time::Duration::from_secs_f32(1.0 / 30.0), &mut ctx);
        render_frame(&mut scene, &device, &queue);
    }
    assert_eq!(
        scene.debug_gpu_full_builds(),
        builds,
        "разрушение и истечение осколков собирали уровень целиком"
    );
}
