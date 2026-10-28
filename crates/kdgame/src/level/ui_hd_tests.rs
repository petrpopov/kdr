//! HD-картинки интерфейса: раскладка в логических пикселях, варианты иконок блоками `scale`×`scale`, отложенная загрузка тяжёлых картинок.

use super::assets::DecodedTexture;
use super::ui::{
    apply_picture_color_key, diagonal_half, tint_icon_variant, UiBuilder, UiResources,
};
use std::sync::Arc;

const K: u32 = 4;

/// HD-текстура `w*K`×`h*K`: цвет тексселя задаёт `paint(логический x, логический y)`.
fn hd_picture(w: u32, h: u32, paint: impl Fn(u32, u32) -> [u8; 4]) -> DecodedTexture {
    let mut rgba = Vec::new();
    for y in 0..h * K {
        for x in 0..w * K {
            rgba.extend_from_slice(&paint(x / K, y / K));
        }
    }
    let mut texture = DecodedTexture::new(w * K, h * K, rgba).unwrap();
    texture.scale = K;
    texture
}

/// Цвет левого верхнего тексселя блока `K`×`K` логического пикселя `(lx, ly)`.
fn block_sample(texture: &DecodedTexture, lx: u32, ly: u32) -> [u8; 4] {
    let at = (((ly * K) * texture.width + lx * K) * 4) as usize;
    texture.rgba[at..at + 4].try_into().unwrap()
}

#[test]
fn logical_size_is_the_texel_size_over_the_scale() {
    let hd = hd_picture(22, 15, |_, _| [1, 2, 3, 255]);
    assert_eq!((hd.width, hd.height), (88, 60));
    assert_eq!((hd.logical_width(), hd.logical_height()), (22, 15));
    let plain = DecodedTexture::new(22, 15, vec![0; 22 * 15 * 4]).unwrap();
    assert_eq!((plain.logical_width(), plain.logical_height()), (22, 15));
}

/// Раскладка HD-картинки та же, что у оригинала: размер блита, центрирование и обрезка — в логических пикселях, `src` тоже.
#[test]
fn an_hd_picture_lays_out_like_its_original() {
    let mut resources = UiResources::new();
    resources.insert_picture("hd.tga", hd_picture(20, 10, |_, _| [9, 9, 9, 255]));
    resources.insert_picture(
        "plain.tga",
        DecodedTexture::new(20, 10, vec![9; 20 * 10 * 4]).unwrap(),
    );
    assert_eq!(resources.picture_size("hd.tga"), Some((20, 10)));
    assert!(resources.has_hd_pictures());
    let mut builder = UiBuilder::new(&resources);
    let clip = [0, 0, 100, 100];
    builder.picture("hd.tga", 5, 7, clip);
    builder.picture("plain.tga", 5, 7, clip);
    builder.picture_centered("hd.tga", [0, 0, 100, 50], clip);
    builder.picture_centered("plain.tga", [0, 0, 100, 50], clip);
    assert_eq!(
        builder.centered_rect("hd.tga", [0, 0, 100, 50]),
        builder.centered_rect("plain.tga", [0, 0, 100, 50])
    );
    let frame = builder.finish();
    assert_eq!(frame.quads[0].dst, frame.quads[1].dst);
    assert_eq!(frame.quads[0].src, frame.quads[1].src);
    assert_eq!(frame.quads[2].dst, frame.quads[3].dst);
    assert_eq!(frame.quads[0].src, [0, 0, 20, 10]);
}

/// Обрезка работает в логических пикселях: у кромки `src` сдвигается на столько же логических пикселей.
#[test]
fn clipping_an_hd_picture_keeps_logical_source_rectangles() {
    let mut resources = UiResources::new();
    resources.insert_picture("hd.tga", hd_picture(20, 10, |_, _| [9, 9, 9, 255]));
    let mut builder = UiBuilder::new(&resources);
    builder.picture("hd.tga", -3, 0, [0, 0, 8, 10]);
    let frame = builder.finish();
    assert_eq!(frame.quads[0].dst, [0, 0, 8, 10]);
    assert_eq!(frame.quads[0].src, [3, 0, 11, 10]);
}

/// У HD-картинки голубого ключа нет: голубой тексель остаётся видимым.
#[test]
fn the_colour_key_leaves_hd_pictures_alone() {
    let mut resources = UiResources::new();
    resources.insert_picture("hd.tga", hd_picture(2, 2, |_, _| [0, 255, 255, 255]));
    let image = resources.picture("hd.tga").unwrap();
    assert!(image.rgba.chunks_exact(4).all(|texel| texel[3] == 255));
    let mut plain = DecodedTexture::new(1, 1, vec![0, 255, 255, 255]).unwrap();
    apply_picture_color_key(&mut plain);
    assert_eq!(plain.rgba[3], 0, "у 1× ключ по-прежнему прозрачен");
}

/// Шахматка варианта HD — блоками `K`×`K`; уменьшенный в `K` раз, он даёт рисунок варианта оригинала. Прозрачные по альфе тексели не красятся.
#[test]
fn the_hd_icon_variant_matches_the_original_pattern_after_shrinking() {
    let (w, h) = (6, 5);
    // Оригинал: ключ — голубой; в HD тот же тексель прозрачен по альфе.
    let hole = |x: u32, y: u32| (x + 2 * y).is_multiple_of(5);
    let mut plain_rgba = Vec::new();
    for y in 0..h {
        for x in 0..w {
            plain_rgba.extend_from_slice(&if hole(x, y) {
                [0, 255, 255, 255]
            } else {
                [30, 40, 50, 255]
            });
        }
    }
    let plain = DecodedTexture::new(w, h, plain_rgba).unwrap();
    let hd = hd_picture(w, h, |x, y| {
        if hole(x, y) {
            [0, 255, 255, 0]
        } else {
            [30, 40, 50, 255]
        }
    });
    let fill = [255, 255, 0];
    let plain_variant = tint_icon_variant(&plain, fill);
    let hd_variant = tint_icon_variant(&hd, fill);
    assert_eq!(hd_variant.scale, K);
    for y in 0..h {
        for x in 0..w {
            let want = &plain_variant.rgba[((y * w + x) * 4) as usize..][..4];
            let got = block_sample(&hd_variant, x, y);
            assert_eq!(got[..3], want[..3], "({x}, {y})");
            // Во всём блоке K×K одно и то же.
            for dy in 0..K {
                for dx in 0..K {
                    let at = (((y * K + dy) * hd_variant.width + x * K + dx) * 4) as usize;
                    assert_eq!(hd_variant.rgba[at..at + 3], got[..3], "блок ({x}, {y})");
                }
            }
        }
    }
}

/// Половинки кнопки стойки: у HD диагональ идёт теми же 45° в текселях, обе половины на месте, размер и множитель — у `on`.
#[test]
fn the_hd_diagonal_half_takes_the_top_left_from_on_and_the_rest_from_off() {
    let on = hd_picture(8, 8, |_, _| [200, 0, 0, 255]);
    let off = hd_picture(8, 8, |_, _| [0, 0, 200, 255]);
    let half = diagonal_half(&on, Some(&off));
    assert_eq!((half.width, half.height, half.scale), (32, 32, K));
    let texel = |x: u32, y: u32| half.rgba[((y * 32 + x) * 4) as usize..][..4].to_vec();
    assert_eq!(texel(0, 0), vec![200, 0, 0, 255]);
    assert_eq!(texel(31, 31), vec![0, 0, 200, 255]);
    // Линия x + y + 1 = 32: тексель под ней — из `on`, на ней и ниже — из `off`.
    assert_eq!(texel(15, 15), vec![200, 0, 0, 255]);
    assert_eq!(texel(16, 15), vec![0, 0, 200, 255]);
    // `off` другой плотности не смешивается: вторая половина прозрачна.
    let plain_off = DecodedTexture::new(8, 8, vec![7; 8 * 8 * 4]).unwrap();
    let mixed = diagonal_half(&on, Some(&plain_off));
    assert_eq!(mixed.rgba[((31 * 32 + 31) * 4 + 3) as usize], 0);
}

#[test]
fn deferred_pictures_are_reported_loaded_on_demand_and_evicted_oldest_first() {
    let mut resources = UiResources::new();
    resources.defer_picture("a.tga");
    resources.defer_picture("b.tga");
    assert_eq!(resources.deferred_count(), 2);
    let missing = vec!["a.tga".to_owned(), "c.tga".to_owned()];
    assert_eq!(resources.deferred_among(&missing), vec!["a.tga".to_owned()]);
    let image = Arc::new(hd_picture(4, 4, |_, _| [1, 1, 1, 255]));
    resources.insert_lazy_picture("a.tga", Arc::clone(&image));
    assert!(resources.picture("a.tga").is_some());
    assert_eq!(resources.deferred_count(), 1);
    // Вес одной картинки больше бюджета, поэтому вторая вытесняет первую; сама новая остаётся.
    let huge = {
        let mut texture = DecodedTexture::new(8192, 4096, vec![0; 8192 * 4096 * 4]).unwrap();
        texture.scale = K;
        Arc::new(texture)
    };
    resources.insert_lazy_picture("b.tga", huge);
    assert!(resources.picture("b.tga").is_some());
    assert!(resources.picture("a.tga").is_none(), "старейшая выгружена");
    assert_eq!(resources.deferred_among(&["a.tga".to_owned()]).len(), 1);
}
