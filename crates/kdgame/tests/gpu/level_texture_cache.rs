//! Видеокеш текстур между картами: повторный заход на карту берёт залитые текстуры из кеша, а кадр остаётся тем же, пиксель в пиксель.

use crate::common::game_dir;
use crate::common::gpu::test_device;
use kdgame::data::Assets;
use kdgame::level::gpu::cached_texture_count;
use kdgame::level::scene::GameScene;
use kdgame::testkit::gpu::{self, Target};
use std::rc::Rc;
use std::time::Instant;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;

fn first_frame(
    level: &str,
    assets: &Rc<Assets>,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> (Vec<u8>, std::time::Duration) {
    kdgame::logic::rng::pin_seed(Some(4242));
    let mut scene = GameScene::load(Rc::clone(assets), level).expect("карта грузится");
    let started = Instant::now();
    let pixels = gpu::render_pixels(
        &mut scene,
        device,
        queue,
        Target::new(WIDTH, HEIGHT, FORMAT),
    );
    (pixels, started.elapsed())
}

/// Первый кадр карты, второй заход на ту же карту и заход после другой карты: кадры одинаковы побайтно, повторный заход не заливает ничего нового.
#[test]
fn a_second_visit_reuses_cached_textures_and_draws_the_same_frame() {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let (first, first_time) = first_frame("china_town", &assets, &device, &queue);
    let cached = cached_texture_count(&device);
    assert!(cached > 0, "первая сборка ничего не положила в кеш");
    let (second, second_time) = first_frame("china_town", &assets, &device, &queue);
    eprintln!("china_town: первый кадр {first_time:?}, повторный заход {second_time:?}");
    assert_eq!(
        cached_texture_count(&device),
        cached,
        "повторный заход залил новые текстуры вместо кеша"
    );
    assert!(
        first == second,
        "кадр повторного захода отличается от первого"
    );

    // Другая карта: общие текстуры остаются, возврат даёт тот же кадр.
    let _ = first_frame("h_house", &assets, &device, &queue);
    let (third, third_time) = first_frame("china_town", &assets, &device, &queue);
    eprintln!("china_town после h_house: {third_time:?}");
    assert!(
        first == third,
        "кадр после захода на другую карту отличается"
    );
}
