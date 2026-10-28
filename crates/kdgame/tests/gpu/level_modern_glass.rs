//! YOLO «современное стекло» на настоящей карте «Власти Закона» («Перекрёсток 44», труба `cr_glass`): внеэкранный кадр до и после.
//!
//! Проверяется: выключенная галка рисует побайтово как всегда; включённая меняет только стекло, и труба из молочной становится прозрачнее; лучи (что считается сплошным) не меняются.

use crate::common::gpu::test_device;
use kdgame::core::config::YOLO_MODERN_GLASS_KEY;
use kdgame::core::yolo::set_thread_flag;
use kdgame::data::Assets;
use kdgame::level::assets::LevelAssets;
use kdgame::level::gpu::{
    camera_clearance_geometry, gameplay_trace_geometry, vision_trace_geometry,
};
use kdgame::level::scene::GameScene;
use kdgame::testkit::gpu::{self, Target};
use kdgame::testkit::{paths, skip};
use std::rc::Rc;

const WIDTH: u32 = 640;
const HEIGHT: u32 = 360;
/// Поза над трубой (x, y, z, рыскание, наклон в градусах): труба — левая диагональ кадра.
const POSE: [f32; 5] = [42.0, -6.0, 28.0, 90.0, -42.0];

fn frame(modern: bool) -> Option<(Vec<u8>, GameScene)> {
    let stock = skip::unless(paths::stock_dir(), "KDR_STOCK_DIR не задан")?;
    let assets = Rc::new(Assets::new(stock));
    let bytes = skip::unless(assets.level_bytes("c_road44").ok(), "нет c_road44 у ВЗ")?;
    set_thread_flag(YOLO_MODERN_GLASS_KEY, Some(modern));
    let mut scene =
        GameScene::load_from_bytes(assets, "c_road44", &bytes).expect("c_road44 must load");
    set_thread_flag(YOLO_MODERN_GLASS_KEY, None);
    scene.set_camera_pose(POSE);
    let (device, queue) = test_device();
    let target = Target::new(WIDTH, HEIGHT, wgpu::TextureFormat::Rgba8UnormSrgb);
    let _ = gpu::render_pixels(&mut scene, &device, &queue, target);
    let pixels = gpu::render_pixels(&mut scene, &device, &queue, target);
    Some((pixels, scene))
}

fn luma(pixel: &[u8]) -> f32 {
    0.2126 * f32::from(pixel[0]) + 0.7152 * f32::from(pixel[1]) + 0.0722 * f32::from(pixel[2])
}

#[test]
fn the_glass_tube_gets_clearer_and_nothing_else_changes() {
    let Some((off, off_scene)) = frame(false) else {
        return;
    };
    let Some((off_again, _)) = frame(false) else {
        return;
    };
    let Some((on, on_scene)) = frame(true) else {
        return;
    };
    assert_eq!(off, off_again, "галка выключена — кадр тот же");

    // Переписаны только draw'ы стекла; «молочная» труба среди них.
    let modernized = |scene: &GameScene| {
        scene
            .prepared()
            .draws
            .iter()
            .filter(|draw| draw.trace_blocks_override.is_some())
            .count()
    };
    assert_eq!(modernized(&off_scene), 0);
    assert!(
        modernized(&on_scene) > 0,
        "на c_road44 стекло узнаётся по данным"
    );
    // Лучи видят то же: число сплошных треугольников у каждой трассы то же.
    let traces = |scene: &GameScene| {
        let prepared = scene.prepared();
        [
            gameplay_trace_geometry(prepared).triangle_count(),
            vision_trace_geometry(prepared, &[]).triangle_count(),
            camera_clearance_geometry(prepared).triangle_count(),
        ]
    };
    assert_eq!(traces(&off_scene), traces(&on_scene));

    let changed: Vec<usize> = (0..(WIDTH * HEIGHT) as usize)
        .filter(|&index| {
            let (a, b) = (
                &off[index * 4..index * 4 + 3],
                &on[index * 4..index * 4 + 3],
            );
            a.iter().zip(b).any(|(x, y)| x.abs_diff(*y) > 6)
        })
        .collect();
    let share = changed.len() as f32 / (WIDTH * HEIGHT) as f32;
    assert!(
        share > 0.003 && share < 0.25,
        "изменилось только стекло: {:.2}% кадра",
        share * 100.0
    );
    let mean = |pixels: &[u8]| {
        changed
            .iter()
            .map(|&index| luma(&pixels[index * 4..index * 4 + 4]))
            .sum::<f32>()
            / changed.len() as f32
    };
    let (before, after) = (mean(&off), mean(&on));
    assert!(
        after + 40.0 < before,
        "труба была молочной ({before:.0}) и стала прозрачнее ({after:.0})"
    );
    if let Some(dir) = std::env::var_os("KDR_CAPTURE_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("каталог снимков");
        for (name, pixels) in [("glass_off.png", &off), ("glass_on.png", &on)] {
            let file = std::fs::File::create(dir.join(name)).expect("png");
            let mut encoder = png::Encoder::new(file, WIDTH, HEIGHT);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .and_then(|mut writer| writer.write_image_data(pixels))
                .expect("png");
        }
    }
}
