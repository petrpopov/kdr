//! ⭐⭐ **Вид из глаз на настоящей карте — `[ДИЗ] sub_4B84E0`, кадровый слот
//! `PersonBoneCameraStrategy`.**
//!
//! Владелец, 2026-08-20 (`china_town`): «включаешь вид из глаз — виден кусок лица (хакера?), а если
//! смотреть вниз, то там как будто тело с полостями».
//!
//! ⛔ Причина: `sub_445B70` — «модель, из глаз которой смотрят, не рисуется» — у порта был, но
//! получал индекс РАЗМЕЩЕНИЯ вместо индекса РИСУЕМОГО тела. На `h_house` списки совпадают (31 и 31)
//! и всё выглядело правильно; на `china_town` их `71` против `68`, пряталось постороннее тело, а
//! собственная голова оставалась перед камерой.
//!
//! Тест идёт настоящим путём целиком: настоящий `GpuScene::render` (тот же вызов, что делает
//! оконный драйвер), настоящая кнопка панели «глаз» (`HudAction::ToggleEyes`), настоящая кость из
//! шипнутого скелета. Проверяется НАБЛЮДАЕМОЕ: куда смотрит камера относительно самого тела.

use std::path::PathBuf;
use std::rc::Rc;

use kdgame::level::scene::GameScene;
use kdgame::logic::pol::world::ScriptWorld;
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
                    label: Some("level-person-camera"),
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
        label: Some("person-camera-color"),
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

/// Камера в режиме «вид из глаз» смотрит туда же, куда СМОТРИТ ТЕЛО, и почти горизонтально.
///
/// Курс тела берётся из его же поворота: модель рисуется как `RotZ(facing)`, а вперёд у неё
/// смотрит собственная `−Y` (`model::attachment::object_world`, `[ДИЗ] sub_449660`/`sub_4B6840`),
/// то есть курс = `facing − 90°`.
#[test]
fn the_eye_view_looks_where_the_body_looks() {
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

    // Первый кадр собирает уровень и позирует тела: без позы у кости нет мировой матрицы.
    render_frame(&mut scene, &device, &queue);

    let Some(index) = scene.selected() else {
        eprintln!("skip: h_house entered with nobody selected");
        return;
    };
    let placement = scene.body(index);
    if placement.view_bone.is_empty() {
        eprintln!("skip: this body names no view_bone");
        return;
    }
    let facing_degrees = placement.facing_degrees;

    // Настоящая кнопка панели, а не внутренний переключатель.
    scene.debug_toggle_person_camera();
    render_frame(&mut scene, &device, &queue);

    let forward = scene.camera().forward();
    assert!(
        forward.z.abs() < 0.35,
        "взгляд из глаз стоящего бойца обязан быть почти горизонтальным, а он {:.3} по вертикали: \
         {forward:?}",
        forward.z
    );

    let heading = (facing_degrees - 90.0).to_radians();
    let body_forward = glam::Vec2::new(heading.cos(), heading.sin());
    let eye_forward = glam::Vec2::new(forward.x, forward.y).normalize_or_zero();
    let cosine = body_forward.dot(eye_forward);
    assert!(
        cosine > 0.5,
        "взгляд из глаз ({eye_forward:?}) обязан смотреть туда же, куда тело \
         ({body_forward:?}, facing {facing_degrees}°), а угол между ними {:.0}°",
        cosine.clamp(-1.0, 1.0).acos().to_degrees()
    );

    // И выключается той же кнопкой.
    scene.debug_toggle_person_camera();
    render_frame(&mut scene, &device, &queue);
    assert_eq!(
        scene.debug_hidden_character(),
        None,
        "режим выключен -- прятать больше некого"
    );
}

/// ⭐⭐ **Тот самый дефект: прячется РИСУЕМОЕ тело, а не размещение.**
///
/// Номера размещения и рисуемого тела расходятся после того, как с карты кого-то сняли
/// (`disappear` -> `undraw_bodies` пересчитывает номера всех, кто был за снятым). Пока они
/// совпадают, ошибка перевода не видна вовсе и тест был бы зелёным при любом коде.
#[test]
fn the_body_whose_eyes_we_borrow_is_hidden_by_its_drawn_index() {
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
    render_frame(&mut scene, &device, &queue);

    // ⭐ Номера расходятся ровно тогда, когда с карты кого-то СНЯЛИ: `undraw_bodies` убирает
    // инстанс и пересчитывает номера всех, кто был за ним. Настоящий путь до этого — глагол
    // скрипта `disappear`, тот самый, которым на `china_town` каждый ход переезжает автобус.
    let taken = scene.disappear("controller");
    assert!(
        taken > 0,
        "h_house обязан нести тела `controller` -- иначе номера не разойдутся и тест слеп"
    );
    render_frame(&mut scene, &device, &queue);

    // Тело, у которого номер размещения и номер рисуемого РАЗОШЛИСЬ, — иначе перевод нечем
    // отличить от его отсутствия.
    let Some((index, drawn)) = scene
        .body_numbers()
        .collect::<Vec<_>>()
        .into_iter()
        .filter(|&index| !scene.body(index).view_bone.is_empty())
        .find_map(|index| {
            let drawn = scene.debug_drawn_body_index(index)?;
            (drawn != index).then_some((index, drawn))
        })
    else {
        eprintln!("skip: nothing on this map got its drawn index shifted");
        return;
    };

    scene.set_possess_any(true);
    assert!(
        scene.debug_select(index),
        "тело обязано выделяться -- иначе кнопка «глаз» откажет"
    );
    scene.debug_toggle_person_camera();
    render_frame(&mut scene, &device, &queue);

    assert_eq!(
        scene.debug_hidden_character(),
        Some(drawn),
        "прятать нужно РИСУЕМОЕ тело #{drawn}, а не размещение #{index}: иначе с экрана пропадает \
         посторонний, а собственная голова остаётся перед камерой"
    );
}
