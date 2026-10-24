//! Видеокеш текстур между картами: повторный заход на карту берёт залитые текстуры из кеша, а кадр остаётся тем же, пиксель в пиксель.

use crate::common::game_dir;
use crate::common::gpu::test_device;
use kdgame::data::Assets;
use kdgame::level::gpu::{
    cached_texture_count, register_texture_cache, shared_object_build_count, texture_upload_count,
};
use kdgame::level::scene::GameScene;
use kdgame::testkit::gpu::{self, Target};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;

/// Кадр свежезагруженной карты: пиксели, время кадра и сколько текстур он залил на видеокарту.
fn first_frame(
    level: &str,
    assets: &Rc<Assets>,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> (Vec<u8>, std::time::Duration, usize) {
    kdgame::logic::rng::pin_seed(Some(4242));
    let mut scene = GameScene::load(Rc::clone(assets), level).expect("карта грузится");
    let uploads = texture_upload_count(device);
    let started = Instant::now();
    let pixels = gpu::render_pixels(
        &mut scene,
        device,
        queue,
        Target::new(WIDTH, HEIGHT, FORMAT),
    );
    let elapsed = started.elapsed();
    (pixels, elapsed, texture_upload_count(device) - uploads)
}

/// Первый кадр карты, второй заход на ту же карту и заход после другой карты: кадры одинаковы побайтно, а повторный заход почти ничего не заливает.
///
/// Счёт заливок — по кешу своего (зарегистрированного) устройства, другие тесты слоя его не меняют.
#[test]
fn a_second_visit_reuses_cached_textures_and_draws_the_same_frame() {
    let (device, queue) = test_device();
    let device = Arc::new(device);
    register_texture_cache(&device);
    let assets = Rc::new(Assets::new(game_dir()));
    let (first, first_time, first_uploads) = first_frame("china_town", &assets, &device, &queue);
    assert!(
        cached_texture_count(&device) > 0,
        "первая сборка ничего не положила в кеш"
    );
    let builds_before = shared_object_build_count(&device);
    let (second, second_time, second_uploads) = first_frame("china_town", &assets, &device, &queue);
    assert_eq!(
        shared_object_build_count(&device),
        builds_before,
        "повторный заход на ту же карту создал шейдеры, раскладки или конвейеры заново"
    );
    eprintln!(
        "china_town: первый кадр {first_time:?} ({first_uploads} заливок), повторный заход {second_time:?} ({second_uploads})"
    );
    assert!(
        first == second,
        "кадр повторного захода отличается от первого"
    );
    assert!(
        second_uploads * 4 <= first_uploads,
        "повторный заход залил {second_uploads} текстур против {first_uploads} в первый раз"
    );

    // Другая карта: общие текстуры остаются, возврат даёт тот же кадр.
    let _ = first_frame("h_house", &assets, &device, &queue);
    let (third, third_time, third_uploads) = first_frame("china_town", &assets, &device, &queue);
    eprintln!("china_town после h_house: {third_time:?} ({third_uploads} заливок)");
    assert!(
        first == third,
        "кадр после захода на другую карту отличается"
    );
}
