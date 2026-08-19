//! ⭐⭐ **Живой прогон 2026-08-19, находка 3.3: «фигурка хакера пропала с места, где стоит кольцо,
//! и торчит из-под HUD в точке высадки; пошёл — вернулась».**
//!
//! Порт хранит место тела ДВАЖДЫ: логически в `PopulationPlacement::position` (по нему рисуется
//! кольцо выделения, по нему считается путь) и в рендере, в инстансах, построенных из
//! `PreparedLevel::characters` — а это слепок ЗАГРУЗКИ. Скриптовый спавн и снятие тела роняют
//! `GameScene::gpu`, следующий кадр собирает уровень заново, и все фигуры возвращаются туда, где
//! стояли при загрузке. Ходьба этого не показывала только потому, что она каждый кадр пушит
//! трансформ заново.
//!
//! ⛔ У оригинала такого расхождения нет по устройству: модель — часть сущности (`GraphHuman`), у
//! сущности одно место. Значит порт обязан заново сообщать рендеру живые места после пересборки.
//!
//! Тест идёт настоящим путём: `GpuScene::render` (тот же вызов, что делает оконный драйвер), между
//! кадрами — настоящая ходьба, и настоящая пересборка через скриптовый спавн.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use kdgame::level::scene::GameScene;
use kdgame::logic::path::PassField;
use kdgame::shell::Assets;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuFrame, GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn corpus_available() -> bool {
    if game_dir().is_dir() {
        return true;
    }
    if std::env::var_os("KDR_GAME_DIR").is_some() {
        panic!("KDR_GAME_DIR points at something that is not a game install");
    }
    false
}

fn test_device() -> Option<(wgpu::Device, wgpu::Queue)> {
    pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
            })
            .await?;
        adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("level-rebuild-transforms"),
                    required_features: wgpu::Features::empty(),
                    required_limits: adapter.limits(),
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                },
                None,
            )
            .await
            .ok()
    })
}

/// Один настоящий кадр сцены — тот же `GpuScene::render`, что зовёт оконный драйвер.
fn render_frame(scene: &mut GameScene, device: &wgpu::Device, queue: &wgpu::Queue) {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("rebuild-color"),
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
    };
    scene.render(&mut ctx, &mut frame);
    queue.submit([encoder.finish()]);
    let _ = device.poll(wgpu::Maintain::Wait);
}

#[test]
fn a_rebuilt_level_keeps_every_body_where_the_game_thinks_it_is() {
    if !corpus_available() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    let assets = Rc::new(Assets::new(game_dir()));
    let Ok(mut scene) = GameScene::load(assets, "h_house") else {
        eprintln!("skip: h_house did not load");
        return;
    };

    // Первый кадр собирает уровень.
    render_frame(&mut scene, &device, &queue);

    // Тело, у которого есть чем ходить — тот же отбор, что у `tests/logic_movement.rs`.
    let Some((index, start_hex)) = scene
        .population_placements()
        .iter()
        .enumerate()
        .find(|(_, placement)| placement.movement.is_some() && placement.walk_speed.is_some())
        .map(|(index, placement)| (index, placement.hex))
    else {
        eprintln!("skip: h_house offered no body with a walk speed");
        return;
    };
    let start = scene
        .debug_body_world_position(index)
        .expect("у тела есть место");

    // Самая далёкая достижимая клетка ЕГО собственного поля проходимости — на той же таблице,
    // которую читает настоящий клик (`GameScene::debug_sealed_grid`).
    let sealed = scene
        .debug_sealed_grid()
        .expect("у уровня есть сетка")
        .clone();
    let grid = scene.debug_grid().expect("у уровня есть сетка").clone();
    let field = PassField::compute(&sealed, start_hex, |_| None);
    let Some(target_hex) = (0..grid.hexes.len())
        .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
        .max_by_key(|&(distance, hex)| (distance, hex))
        .map(|(_, hex)| hex)
        .filter(|&hex| hex != start_hex)
    else {
        eprintln!("skip: nowhere to walk on h_house");
        return;
    };
    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex), "тело выделяется");
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    for _ in 0..2000 {
        scene.debug_advance_movement(Duration::from_millis(16));
        if scene.active_movement_transform().is_none() {
            break;
        }
    }
    let walked = scene
        .debug_body_world_position(index)
        .expect("у тела есть место");
    let moved = (walked[0] - start[0]).hypot(walked[1] - start[1]);
    assert!(
        moved > 1.0,
        "тест бессмыслен, если тело не сдвинулось: было {start:?}, стало {walked:?}"
    );

    // Кадр после ходьбы: фигура обязана стоять там, где тело.
    render_frame(&mut scene, &device, &queue);
    let drawn = scene
        .debug_drawn_body_position(index)
        .expect("тело рисуется");
    assert!(
        (drawn[0] - walked[0]).abs() < 1e-3 && (drawn[1] - walked[1]).abs() < 1e-3,
        "фигура и тело разошлись сразу после ходьбы: тело {walked:?}, фигура {drawn:?}"
    );

    // ⭐ А теперь ПЕРЕСБОРКА — то, что делает скриптовый спавн: `GameScene::gpu` роняется, и
    // следующий кадр строит инстансы заново из слепка загрузки.
    scene.debug_rebuild_level_next_frame();
    render_frame(&mut scene, &device, &queue);
    let after = scene
        .debug_drawn_body_position(index)
        .expect("тело рисуется и после пересборки");
    assert!(
        (after[0] - walked[0]).abs() < 1e-3 && (after[1] - walked[1]).abs() < 1e-3,
        "после пересборки фигура уехала туда, где тело стояло при ЗАГРУЗКЕ: тело {walked:?}, \
         фигура {after:?} (при загрузке было {start:?})"
    );
}
