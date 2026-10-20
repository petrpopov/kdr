//! **Снимок сцены (`F11`): блок `kdr DUMP` и PNG кадра.**
//!
//! Инструмент отладки «тело в полу» и «остаток танка»: один скриншот и строки журнала под одним номером должны сразу показывать причину. Проверяется настоящий путь — запрос снимка, обычный `GpuScene::render`, файл на диске и текст блока.

use crate::common::game_dir;
use crate::common::gpu::test_device;
use std::rc::Rc;

use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuFrame, GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8UnormSrgb;
const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

fn render_frame(scene: &mut GameScene, device: &wgpu::Device, queue: &wgpu::Queue) {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene-dump-test-color"),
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

/// Запрос снимка → следующий кадр пишет PNG нужного размера, а блок несёт поля, по которым ищется причина.
#[test]
fn a_scene_dump_writes_a_png_and_a_block_with_the_diagnostic_fields() {
    let dir = std::env::temp_dir().join(format!("kdr_dump_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::env::set_var("KDR_SNAPSHOT_DIR", &dir);

    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let mut scene = GameScene::load(assets, "h_house").expect("h_house must load");
    render_frame(&mut scene, &device, &queue);

    scene.debug_request_scene_dump(true);
    render_frame(&mut scene, &device, &queue);

    let png_path = std::fs::read_dir(&dir)
        .expect("каталог снимков")
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("kdr_snapshot_") && n.ends_with("_h_house.png"))
        })
        .expect("имя снимка несёт номер и имя карты");
    let bytes = std::fs::read(&png_path).expect("снимок кадра обязан лечь на диск");
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let reader = decoder.read_info().expect("PNG разбирается");
    assert_eq!(
        (reader.info().width, reader.info().height),
        (WIDTH, HEIGHT),
        "размер PNG совпадает с кадром"
    );

    let body = scene.body_numbers().next().expect("на h_house есть тела");
    let center = scene.body(body).position;
    let text = scene.scene_dump(7, center, Some(40.0), Some(&png_path));
    for needle in [
        "kdrport DUMP #7 begin level=h_house",
        "png=",
        "inst#",
        "гекс_z=",
        "трасса_z=",
        "ящик=",
        "клип=",
        "kdrport DUMP #7 end",
    ] {
        assert!(text.contains(needle), "в блоке нет `{needle}`:\n{text}");
    }
    assert!(
        text.contains(&scene.body(body).sys_name),
        "тело рядом с центром обязано быть в блоке:\n{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
