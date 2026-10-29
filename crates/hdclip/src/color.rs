//! YUV 4:2:0 → пиксели `0xAARRGGBB`, 8 бит (слова `u32`, как у холста интерфейса).
//!
//! Матрица берётся из последовательности AV1: `mtrx = 1` — BT.709, всё остальное (в том числе
//! «не задано», как у роликов, собранных из `.bik` без тегов цвета) — BT.601, как у самого
//! `.bik` (`bink::color`). Диапазон: по флагу последовательности, по умолчанию «телевизионный»
//! (Y 16..235, цвет 16..240) с растяжкой на 0..255.
use rayon::prelude::*;

/// Множители перевода в формате 16.16.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coeffs {
    ky: i32,
    y_off: i32,
    c_off: i32,
    rv: i32,
    gu: i32,
    gv: i32,
    bu: i32,
}

impl Coeffs {
    /// Матрица `kr`/`kb` (весы красного и синего в яркости), `full` — полный диапазон.
    #[must_use]
    pub fn new(kr: f64, kb: f64, full: bool) -> Self {
        let kg = 1.0 - kr - kb;
        let (ky, cs) = if full {
            (1.0, 1.0)
        } else {
            (255.0 / 219.0, 255.0 / 224.0)
        };
        let fix = |v: f64| (v * 65536.0).round() as i32;
        Self {
            ky: fix(ky),
            y_off: if full { 0 } else { 16 },
            c_off: 128,
            rv: fix(2.0 * (1.0 - kr) * cs),
            gu: fix(2.0 * kb * (1.0 - kb) / kg * cs),
            gv: fix(2.0 * kr * (1.0 - kr) / kg * cs),
            bu: fix(2.0 * (1.0 - kb) * cs),
        }
    }

    /// По полям последовательности AV1: `mtrx` (коэффициенты матрицы) и флаг полного диапазона.
    #[must_use]
    pub fn from_sequence(matrix_coefficients: u32, full_range: bool) -> Self {
        // 1 — BT.709; BT.601 (6), BT.470BG (5) и «не задано» (2) — 601.
        if matrix_coefficients == 1 {
            Self::new(0.2126, 0.0722, full_range)
        } else if !full_range {
            // Те же числа, что у перевода `.bik` (`bink::color`): HD-ролик и оригинал дают один цвет.
            Self {
                ky: 76284,
                y_off: 16,
                c_off: 128,
                rv: 104595,
                gu: 25690,
                gv: 53281,
                bu: 132186,
            }
        } else {
            Self::new(0.299, 0.114, full_range)
        }
    }

    #[inline]
    fn rgb(&self, y: u8, cu: i32, cv: i32) -> [u8; 3] {
        let yy = (i32::from(y) - self.y_off) * self.ky + 0x8000;
        let r = (yy + self.rv * cv) >> 16;
        let g = (yy - self.gu * cu - self.gv * cv) >> 16;
        let b = (yy + self.bu * cu) >> 16;
        [
            r.clamp(0, 255) as u8,
            g.clamp(0, 255) as u8,
            b.clamp(0, 255) as u8,
        ]
    }
}

/// Плоскость: данные и шаг строки в байтах.
pub type PlaneRef<'a> = (&'a [u8], usize);

/// Кадр `width × height` в слова `0xAARRGGBB` (`out` переразмечается под `w·h`, альфа 255). Строки считаются параллельно парами (одна строка цвета на две строки яркости).
pub fn yuv420_to_argb(
    width: usize,
    height: usize,
    y: PlaneRef,
    u: PlaneRef,
    v: PlaneRef,
    coeffs: Coeffs,
    out: &mut Vec<u32>,
) {
    out.resize(width * height, 0);
    if width == 0 || height == 0 {
        return;
    }
    out.par_chunks_mut(width * 2)
        .enumerate()
        .for_each(|(pair, rows)| {
            let row0 = pair * 2;
            let ur = &u.0[pair * u.1..];
            let vr = &v.0[pair * v.1..];
            for (k, dst) in rows.chunks_exact_mut(width).enumerate() {
                let yr = &y.0[(row0 + k) * y.1..(row0 + k) * y.1 + width];
                for (col, px) in dst.iter_mut().enumerate() {
                    let cu = i32::from(ur[col >> 1]) - coeffs.c_off;
                    let cv = i32::from(vr[col >> 1]) - coeffs.c_off;
                    let [r, g, b] = coeffs.rgb(yr[col], cu, cv);
                    *px = 0xFF00_0000 | u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Один пиксель как `[r, g, b, a]`.
    fn one(coeffs: Coeffs, y: u8, u: u8, v: u8) -> [u8; 4] {
        let mut out = Vec::new();
        yuv420_to_argb(1, 1, (&[y], 1), (&[u], 1), (&[v], 1), coeffs, &mut out);
        let [a, r, g, b] = out[0].to_be_bytes();
        [r, g, b, a]
    }

    /// Те же числа, что у `bink::color` (BT.601, телевизионный диапазон).
    #[test]
    fn bt601_limited_matches_the_bink_constants() {
        let c = Coeffs::from_sequence(2, false);
        assert_eq!(c.ky, 76284);
        assert_eq!(c.rv, 104595);
        assert_eq!(c.gu, 25690);
        assert_eq!(c.gv, 53281);
        assert_eq!(c.bu, 132186);
        // Вычисление по весам 0,299/0,114 даёт те же числа с точностью до 1/3000.
        let exact = Coeffs::new(0.299, 0.114, false);
        assert!((exact.ky - c.ky).abs() < 40 && (exact.rv - c.rv).abs() < 40);
        assert!((exact.gu - c.gu).abs() < 40 && (exact.gv - c.gv).abs() < 40);
        assert!((exact.bu - c.bu).abs() < 40);
    }

    #[test]
    fn limited_range_black_and_white() {
        let c = Coeffs::from_sequence(2, false);
        assert_eq!(one(c, 16, 128, 128), [0, 0, 0, 255]);
        assert_eq!(one(c, 235, 128, 128), [255, 255, 255, 255]);
        assert_eq!(one(c, 0, 128, 128), [0, 0, 0, 255], "ниже 16 обрезается");
    }

    #[test]
    fn full_range_is_identity_on_grey() {
        let c = Coeffs::from_sequence(2, true);
        assert_eq!(one(c, 0, 128, 128), [0, 0, 0, 255]);
        assert_eq!(one(c, 77, 128, 128), [77, 77, 77, 255]);
        assert_eq!(one(c, 255, 128, 128), [255, 255, 255, 255]);
    }

    #[test]
    fn bt709_differs_from_bt601_on_colour() {
        let p601 = one(Coeffs::from_sequence(6, false), 100, 90, 200);
        let p709 = one(Coeffs::from_sequence(1, false), 100, 90, 200);
        assert_ne!(p601, p709);
    }

    #[test]
    fn odd_sizes_use_shared_chroma() {
        let mut out = Vec::new();
        let y = [16u8, 235, 16, 16, 235, 16, 100, 100, 100];
        let c = [128u8; 4];
        yuv420_to_argb(
            3,
            3,
            (&y, 3),
            (&c, 2),
            (&c, 2),
            Coeffs::from_sequence(2, false),
            &mut out,
        );
        assert_eq!(out.len(), 3 * 3);
        assert_eq!(out[1], 0xFFFF_FFFF);
        assert_eq!(out[4], 0xFFFF_FFFF);
    }
}
