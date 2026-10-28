//! Mip-цепочка HD-картинок интерфейса под трилинейную выборку ([`super::ui_pass`]).
//!
//! У картинок оригинала цепочки нет (блит 1:1, выборка «ближайший»). У HD-картинки ([`super::assets::DecodedTexture::scale`] больше 1) интерфейс рисуется с дробным множителем, то есть в уменьшенном виде: без mip-уровней текстура мерцала бы и «звенела».
//!
//! Решения порта (у оригинала HD-арта нет, сверять не с чем):
//! * цвет усредняется ПРЕМУЛЬТИПЛИЦИРОВАННЫМ и в ЛИНЕЙНОМ свете: текстура объявлена `Rgba8UnormSrgb`, видеокарта выбирает и смешивает уже линейные значения; средние в гамма-байтах дали бы тёмные края у прозрачных пикселей и светлее/темнее середину, чем видит выборка. Альфа усредняется как есть, цвет затем делится на неё обратно;
//! * размеры уровней — `max(1, база >> n)` (так их требует wgpu), окно усреднения — пропорциональное, так что нечётная сторона не теряет последний столбец.

use super::assets::MipLevel;

/// Таблица sRGB-байт → линейное значение `0.0..=1.0`.
fn decode_table() -> &'static [f32; 256] {
    static TABLE: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0.0f32; 256];
        for (byte, slot) in table.iter_mut().enumerate() {
            let c = byte as f32 / 255.0;
            *slot = if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            };
        }
        table
    })
}

/// Размер таблицы обратного преобразования: 4096 ступеней линейного света дают ошибку в байте не больше единицы и в тёмных тонах.
const ENCODE_STEPS: usize = 4096;

/// Таблица линейное `0.0..=1.0` (по ступеням) → sRGB-байт.
fn encode_table() -> &'static [u8; ENCODE_STEPS + 1] {
    static TABLE: std::sync::OnceLock<[u8; ENCODE_STEPS + 1]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0u8; ENCODE_STEPS + 1];
        for (step, slot) in table.iter_mut().enumerate() {
            let l = step as f32 / ENCODE_STEPS as f32;
            let c = if l <= 0.003_130_8 {
                l * 12.92
            } else {
                1.055 * l.powf(1.0 / 2.4) - 0.055
            };
            *slot = (c * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
        }
        table
    })
}

fn encode(linear: f32) -> u8 {
    let step = (linear.clamp(0.0, 1.0) * ENCODE_STEPS as f32 + 0.5) as usize;
    encode_table()[step.min(ENCODE_STEPS)]
}

/// Один шаг вниз: из `(width, height)` в `(max(1, width / 2), max(1, height / 2))`.
fn halve(width: u32, height: u32, rgba: &[u8]) -> (u32, u32, Vec<u8>) {
    let (next_width, next_height) = ((width / 2).max(1), (height / 2).max(1));
    let decode = decode_table();
    let mut out = vec![0u8; next_width as usize * next_height as usize * 4];
    for y in 0..next_height {
        let y0 = y * height / next_height;
        let y1 = ((y + 1) * height / next_height).max(y0 + 1).min(height);
        for x in 0..next_width {
            let x0 = x * width / next_width;
            let x1 = ((x + 1) * width / next_width).max(x0 + 1).min(width);
            let mut sum = [0.0f32; 3];
            let mut alpha = 0.0f32;
            let count = ((x1 - x0) * (y1 - y0)) as f32;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let at = (sy as usize * width as usize + sx as usize) * 4;
                    let a = f32::from(rgba[at + 3]) / 255.0;
                    alpha += a;
                    for channel in 0..3 {
                        sum[channel] += decode[usize::from(rgba[at + channel])] * a;
                    }
                }
            }
            let to = (y as usize * next_width as usize + x as usize) * 4;
            let mean_alpha = alpha / count;
            if alpha > 0.0 {
                // Цвет = сумма (цвет × альфа) / сумма альф: делится обратно, в уровне хранится прямая (не премультиплицированная) картинка, как в базе.
                for channel in 0..3 {
                    out[to + channel] = encode(sum[channel] / alpha);
                }
            }
            out[to + 3] = (mean_alpha * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
        }
    }
    (next_width, next_height, out)
}

/// Все уровни ПОСЛЕ базового, до 1×1 включительно. Пусто у картинки 1×1 и при несовпадении длины буфера.
#[must_use]
pub fn hd_mip_chain(width: u32, height: u32, rgba: &[u8]) -> Vec<MipLevel> {
    let mut levels: Vec<MipLevel> = Vec::new();
    if width == 0 || height == 0 || rgba.len() != width as usize * height as usize * 4 {
        return levels;
    }
    let (mut w, mut h) = (width, height);
    while w > 1 || h > 1 {
        let source: &[u8] = levels.last().map_or(rgba, |level| level.rgba.as_slice());
        let (next_width, next_height, next) = halve(w, h, source);
        w = next_width;
        h = next_height;
        levels.push(MipLevel {
            width: w,
            height: h,
            rgba: next,
        });
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chain_ends_at_one_texel_with_wgpu_sizes() {
        let rgba = vec![200u8; 12 * 6 * 4];
        let chain = hd_mip_chain(12, 6, &rgba);
        let sizes: Vec<(u32, u32)> = chain.iter().map(|m| (m.width, m.height)).collect();
        assert_eq!(sizes, [(6, 3), (3, 1), (1, 1)]);
        for level in &chain {
            assert_eq!(level.rgba.len(), (level.width * level.height * 4) as usize);
        }
    }

    #[test]
    fn a_flat_opaque_picture_stays_flat() {
        let rgba: Vec<u8> = (0..8 * 8).flat_map(|_| [10u8, 120, 250, 255]).collect();
        for level in hd_mip_chain(8, 8, &rgba) {
            for texel in level.rgba.chunks_exact(4) {
                for (got, want) in texel.iter().zip([10u8, 120, 250, 255]) {
                    assert!(got.abs_diff(want) <= 1, "{texel:?}");
                }
            }
        }
    }

    /// Прозрачный пиксель с «чужим» цветом не пачкает край: средний цвет берётся только по видимым пикселям.
    #[test]
    fn transparent_texels_do_not_tint_the_edge() {
        let mut rgba = vec![0u8; 2 * 2 * 4];
        rgba[0..4].copy_from_slice(&[255, 0, 0, 255]);
        // Остальные три — прозрачные, но с белым цветом (так ложится заливка краёв HD-арта).
        for texel in rgba.chunks_exact_mut(4).skip(1) {
            texel.copy_from_slice(&[255, 255, 255, 0]);
        }
        let chain = hd_mip_chain(2, 2, &rgba);
        let top = &chain[0];
        assert_eq!((top.width, top.height), (1, 1));
        assert_eq!(&top.rgba[..3], &[255, 0, 0], "цвет остался красным");
        assert!(
            top.rgba[3].abs_diff(64) <= 1,
            "альфа — среднее: {}",
            top.rgba[3]
        );
    }

    /// Усреднение в линейном свете: чёрный и белый дают не 128, а светлее (около 188 в sRGB).
    #[test]
    fn averaging_is_done_in_linear_light() {
        let mut rgba = vec![0u8; 2 * 4];
        rgba[0..4].copy_from_slice(&[0, 0, 0, 255]);
        rgba[4..8].copy_from_slice(&[255, 255, 255, 255]);
        let chain = hd_mip_chain(2, 1, &rgba);
        let value = chain[0].rgba[0];
        assert!((185..=190).contains(&value), "{value}");
    }
}
