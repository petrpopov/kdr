//! Сплющивание кадра интерфейсных квадов ([`UiFrame`]) на CPU-холст: общий для окон меню, которые собираются на [`Canvas`] (вопрос выхода, панель сейвов).
//!
//! Квады лежат в ЛОГИЧЕСКИХ пикселях ([`crate::level::ui::UiQuad`]). Холст с множителем `s` получает каждый квад в физических пикселях: картинка берётся из HD-версии ([`UiResources::hd_picture`]), если она есть и её множитель равен множителю холста, иначе оригинал увеличивается «ближайшим»; глиф — из HD-атласа шрифта ([`crate::model::font::Font::hd_atlas`]) при том же условии. На холсте с множителем 1 результат побитово прежний.

use crate::level::ui::{UiBlend, UiFrame, UiResources};
use skin_ui::raster::Canvas;

/// Кладёт `frame` на `canvas` (source-over, с обрезкой по холсту).
pub fn composite_frame(frame: &UiFrame, resources: &UiResources, canvas: &mut Canvas) {
    let scale = canvas.scale.max(1) as i32;
    for quad in &frame.quads {
        let Some(texture) = frame.textures.get(quad.texture) else {
            continue;
        };
        let [left, top, right, bottom] = quad.dst;
        let (width, height) = (right - left, bottom - top);
        if width <= 0 || height <= 0 {
            continue;
        }
        match quad.blend {
            UiBlend::Picture => {
                let hd = resources
                    .hd_picture(&texture.key)
                    .filter(|picture| scale > 1 && picture.scale as i32 == scale);
                for row in 0..height * scale {
                    for column in 0..width * scale {
                        let source = match hd {
                            Some(picture) => {
                                let (sx, sy) =
                                    (quad.src[0] * scale + column, quad.src[1] * scale + row);
                                if sx < 0
                                    || sy < 0
                                    || sx >= picture.w as i32
                                    || sy >= picture.h as i32
                                {
                                    continue;
                                }
                                picture.px[(sy as u32 * picture.w + sx as u32) as usize]
                            }
                            None => {
                                let (sx, sy) =
                                    (quad.src[0] + column / scale, quad.src[1] + row / scale);
                                let (w, h) =
                                    (texture.image.width as i32, texture.image.height as i32);
                                if sx < 0 || sy < 0 || sx >= w || sy >= h {
                                    continue;
                                }
                                let at = ((sy * w + sx) * 4) as usize;
                                let rgba = texture.image.rgba.as_slice();
                                (u32::from(rgba[at + 3]) << 24)
                                    | (u32::from(rgba[at + 2]) << 16)
                                    | (u32::from(rgba[at + 1]) << 8)
                                    | u32::from(rgba[at])
                            }
                        };
                        canvas.over_physical(left * scale + column, top * scale + row, source);
                    }
                }
            }
            UiBlend::Glyph => {
                let atlas = texture
                    .key
                    .strip_prefix("font:")
                    .and_then(|face| resources.font(face))
                    .and_then(|font| {
                        (scale > 1)
                            .then(|| font.font.hd_atlas(scale as u32))
                            .filter(|atlas| atlas.scale as i32 == scale)
                    });
                let channel = |value: f32, coverage: f32| {
                    ((value * coverage) * crate::core::consts::BYTE_CHANNEL_MAX + 0.5) as u32
                };
                for row in 0..height * scale {
                    for column in 0..width * scale {
                        let coverage = match atlas {
                            Some(atlas) => {
                                let (sx, sy) =
                                    (quad.src[0] * scale + column, quad.src[1] * scale + row);
                                if sx < 0
                                    || sy < 0
                                    || sx >= atlas.width as i32
                                    || sy >= atlas.height as i32
                                {
                                    continue;
                                }
                                atlas.coverage[(sy as u32 * atlas.width + sx as u32) as usize]
                            }
                            None => {
                                let (sx, sy) =
                                    (quad.src[0] + column / scale, quad.src[1] + row / scale);
                                let (w, h) =
                                    (texture.image.width as i32, texture.image.height as i32);
                                if sx < 0 || sy < 0 || sx >= w || sy >= h {
                                    continue;
                                }
                                texture.image.rgba[((sy * w + sx) * 4) as usize]
                            }
                        };
                        let coverage = crate::core::consts::byte_to_unit(coverage);
                        let source = (channel(quad.color[3], coverage) << 24)
                            | (channel(quad.color[0], coverage) << 16)
                            | (channel(quad.color[1], coverage) << 8)
                            | channel(quad.color[2], coverage);
                        canvas.over_physical(left * scale + column, top * scale + row, source);
                    }
                }
            }
        }
    }
}

/// Загружает HD-версии картинок `logicals` в `resources` (только то, что есть и ровно в [`crate::shell::HD_SCALE`] раз больше оригинала; опция выключена — ничего).
pub fn load_hd_pictures<'a>(
    assets: &crate::data::vfs::Assets,
    resources: &mut UiResources,
    logicals: impl IntoIterator<Item = &'a str>,
) {
    for logical in logicals {
        if logical.is_empty() || resources.hd_picture(logical).is_some() {
            continue;
        }
        if let Some(picture) = crate::shell::load_picture_hd(assets, logical) {
            if picture.scale > 1 {
                resources.insert_hd_picture(logical, picture);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::assets::DecodedTexture;
    use crate::level::ui::{UiBlend, UiQuad, UiTexture};
    use std::sync::Arc;

    /// Картинка 2x1 (красный, зелёный) одним квадом: на холсте 1x — как было, на холсте 4x — блоки 4x4, а HD-версия картинки того же множителя берётся вместо увеличения.
    #[test]
    fn a_picture_quad_is_enlarged_or_taken_from_its_hd_version() {
        // `rgba` в порядке B, G, R, A.
        let image = DecodedTexture::new(2, 1, vec![0, 0, 255, 255, 0, 255, 0, 255]).unwrap();
        let frame = UiFrame {
            textures: vec![UiTexture {
                key: "pictures/x.tga".to_owned(),
                image: Arc::new(image),
            }],
            quads: vec![UiQuad {
                texture: 0,
                dst: [1, 1, 3, 2],
                src: [0, 0, 2, 1],
                color: [1.0; 4],
                blend: UiBlend::Picture,
            }],
        };
        let mut resources = UiResources::new();
        let mut plain = Canvas::new(4, 3);
        composite_frame(&frame, &resources, &mut plain);
        assert_eq!(plain.get(1, 1), 0xFFFF_0000);
        assert_eq!(plain.get(2, 1), 0xFF00_FF00);
        let mut big = Canvas::with_scale(4, 3, 4);
        composite_frame(&frame, &resources, &mut big);
        assert_eq!(big.get(4, 4), 0xFFFF_0000);
        assert_eq!(big.get(7, 7), 0xFFFF_0000);
        assert_eq!(big.get(8, 4), 0xFF00_FF00);
        assert_eq!(big.get(3, 4), 0, "левее блока");
        // HD-версия: синяя вся.
        let mut hd = Canvas::with_scale(2, 1, 4);
        hd.fill(0xFF00_00FF);
        resources.insert_hd_picture("pictures/x.tga", hd);
        let mut big = Canvas::with_scale(4, 3, 4);
        composite_frame(&frame, &resources, &mut big);
        assert_eq!(big.get(5, 5), 0xFF00_00FF);
        assert_eq!(big.get(11, 7), 0xFF00_00FF);
    }
}
