//! Изменение размера кадра в целое число раз: вверх — билинейно, вниз — усреднением блока.
//! Пиксели — слова `0xAARRGGBB`; каналы считаются одинаково.
//!
//! Нужно, чтобы кадр HD-ролика (×2 или ×4 к оригиналу) ложился в холст меню другой плотности без
//! ступенек и без пропуска пикселей. Строки считаются параллельно.
use rayon::prelude::*;

#[inline]
fn channels(px: u32) -> [u32; 4] {
    [px >> 24, (px >> 16) & 0xFF, (px >> 8) & 0xFF, px & 0xFF]
}

/// Увеличить кадр `w × h` в `k` раз билинейно (центры пикселей совпадают, края повторяются). `out` переразмечается под `w·k × h·k`.
pub fn upscale_bilinear(src: &[u32], w: usize, h: usize, k: usize, out: &mut Vec<u32>) {
    assert!(k >= 1 && src.len() == w * h);
    let (dw, dh) = (w * k, h * k);
    out.resize(dw * dh, 0);
    if w == 0 || h == 0 {
        return;
    }
    // Для каждой выходной координаты: левый сосед, правый сосед и вес правого, 0..=255.
    let table = |n_src: usize, n_dst: usize| -> Vec<(usize, usize, u32)> {
        (0..n_dst)
            .map(|i| {
                // Позиция центра выходного пикселя в координатах входных центров, в 1/256.
                let pos = (((2 * i + 1) * 256) / (2 * k)) as i64 - 128;
                let pos = pos.max(0);
                let a = (pos >> 8) as usize;
                let frac = (pos & 255) as u32;
                (a.min(n_src - 1), (a + 1).min(n_src - 1), frac)
            })
            .collect()
    };
    let xs = table(w, dw);
    let ys = table(h, dh);
    crate::pixel_pool().install(|| {
        out.par_chunks_mut(dw).enumerate().for_each(|(y, row)| {
            let (y0, y1, fy) = ys[y];
            let r0 = &src[y0 * w..(y0 + 1) * w];
            let r1 = &src[y1 * w..(y1 + 1) * w];
            for (px, &(x0, x1, fx)) in row.iter_mut().zip(&xs) {
                let (a, b) = (channels(r0[x0]), channels(r0[x1]));
                let (c, d) = (channels(r1[x0]), channels(r1[x1]));
                let mut packed = 0u32;
                for ch in 0..4 {
                    let top = a[ch] * (256 - fx) + b[ch] * fx;
                    let bottom = c[ch] * (256 - fx) + d[ch] * fx;
                    let v = (top * (256 - fy) + bottom * fy + 0x8000) >> 16;
                    packed = (packed << 8) | v.min(255);
                }
                *px = packed;
            }
        })
    });
}

/// Уменьшить кадр `w × h` в `k` раз усреднением блоков `k × k` (`w` и `h` кратны `k`). `out` переразмечается под `w/k × h/k`.
pub fn downscale_box(src: &[u32], w: usize, h: usize, k: usize, out: &mut Vec<u32>) {
    assert!(k >= 1 && w.is_multiple_of(k) && h.is_multiple_of(k) && src.len() == w * h);
    let (dw, dh) = (w / k, h / k);
    out.resize(dw * dh, 0);
    if dw == 0 || dh == 0 {
        return;
    }
    let area = (k * k) as u32;
    crate::pixel_pool().install(|| {
        out.par_chunks_mut(dw).enumerate().for_each(|(y, row)| {
            for (x, px) in row.iter_mut().enumerate() {
                let mut sum = [0u32; 4];
                for dy in 0..k {
                    let base = (y * k + dy) * w + x * k;
                    for &p in &src[base..base + k] {
                        for (s, c) in sum.iter_mut().zip(channels(p)) {
                            *s += c;
                        }
                    }
                }
                *px = sum
                    .iter()
                    .fold(0u32, |acc, s| (acc << 8) | ((s + area / 2) / area));
            }
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_colour_stays_flat_at_any_factor() {
        for k in [1, 2, 4] {
            let src = vec![0xFF10_C85A; 5 * 3];
            let mut out = Vec::new();
            upscale_bilinear(&src, 5, 3, k, &mut out);
            assert_eq!(out.len(), 5 * k * 3 * k);
            assert!(out.iter().all(|&p| p == 0xFF10_C85A), "k={k}");
        }
    }

    #[test]
    fn upscale_blends_between_neighbours() {
        // Чёрный и белый рядом: на границе промежуточные значения, края не тронуты.
        let src = [0xFF00_0000, 0xFFFF_FFFF];
        let mut out = Vec::new();
        upscale_bilinear(&src, 2, 1, 2, &mut out);
        assert_eq!(out.len(), 4 * 2);
        // Первая строка результата: 4 пикселя.
        let blue: Vec<u32> = out.iter().take(4).map(|p| p & 0xFF).collect();
        assert_eq!(blue[0], 0);
        assert_eq!(blue[3], 255);
        assert!(
            blue[1] > 0 && blue[1] < blue[2] && blue[2] < 255,
            "{blue:?}"
        );
        // Каналы считаются одинаково: серый остаётся серым, альфа 255.
        assert!(out.iter().all(|p| p >> 24 == 255));
        assert!(out
            .iter()
            .all(|p| (p >> 16) & 0xFF == p & 0xFF && (p >> 8) & 0xFF == p & 0xFF));
    }

    #[test]
    fn box_down_averages_blocks() {
        // Блок 2x2: два чёрных, два белых — среднее 128 (с округлением вверх).
        let src = [0xFF00_0000, 0xFF00_0000, 0xFFFF_FFFF, 0xFFFF_FFFF];
        let mut out = Vec::new();
        downscale_box(&src, 2, 2, 2, &mut out);
        assert_eq!(out, [0xFF80_8080]);
    }

    #[test]
    fn up_then_down_returns_a_close_image() {
        let src: Vec<u32> = (0..(6 * 4))
            .map(|i| {
                let v = (i * 10) as u32;
                0xFF00_0000 | (v << 16) | ((255 - v) << 8) | (v / 2)
            })
            .collect();
        let (mut big, mut back) = (Vec::new(), Vec::new());
        upscale_bilinear(&src, 6, 4, 2, &mut big);
        downscale_box(&big, 12, 8, 2, &mut back);
        let worst = src
            .iter()
            .zip(&back)
            .flat_map(|(a, b)| channels(*a).into_iter().zip(channels(*b)))
            .map(|(a, b)| a.abs_diff(b))
            .max()
            .unwrap();
        assert!(worst < 40, "расхождение {worst}");
    }
}
