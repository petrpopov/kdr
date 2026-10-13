//! YUV 4:2:0 → RGBA по BT.601 в «телевизионном» диапазоне (Y 16..235, цвет 16..240).
//!
//! {ДАН}: замер яркости сюжетного ролика `Video/episode2.bik` (каждый десятый кадр) — нижняя
//! граница ровно 16 (0.1-й и 1-й процентили = 16, ниже 16 — 0.0002 % пикселей), верх ~231..235;
//! то есть ролики кодированы в телевизионном диапазоне, и 16 — это чёрный. Прежний путь через
//! openh264 переводил полным диапазоном (16 → тёмно-серый 16,16,16) — картинка была блёклой.

/// Множители в формате 16.16.
const KY: i32 = 76284; // 255/219
const RV: i32 = 104595; // 1.596
const GU: i32 = 25690; // 0.392
const GV: i32 = 53281; // 0.813
const BU: i32 = 132186; // 2.017

/// `(данные, шаг строки)` плоскости.
pub type PlaneRef<'a> = (&'a [u8], usize);

/// Перевести кадр `width × height` в RGBA (`out` переразмечается под `w·h·4`).
pub fn yuv420_to_rgba(
    width: usize,
    height: usize,
    y: PlaneRef,
    u: PlaneRef,
    v: PlaneRef,
    out: &mut Vec<u8>,
) {
    out.resize(width * height * 4, 0);
    for row in 0..height {
        let yr = &y.0[row * y.1..row * y.1 + width];
        let ur = &u.0[(row / 2) * u.1..];
        let vr = &v.0[(row / 2) * v.1..];
        let dst = &mut out[row * width * 4..(row + 1) * width * 4];
        for col in 0..width {
            let yy = (yr[col] as i32 - 16) * KY + 0x8000;
            let cu = ur[col / 2] as i32 - 128;
            let cv = vr[col / 2] as i32 - 128;
            let r = (yy + RV * cv) >> 16;
            let g = (yy - GU * cu - GV * cv) >> 16;
            let b = (yy + BU * cu) >> 16;
            let px = &mut dst[col * 4..col * 4 + 4];
            px[0] = r.clamp(0, 255) as u8;
            px[1] = g.clamp(0, 255) as u8;
            px[2] = b.clamp(0, 255) as u8;
            px[3] = 255;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studio_black_and_white_map_to_full_range() {
        let y = [16u8, 235, 126, 0];
        let c = [128u8; 1];
        let mut out = Vec::new();
        yuv420_to_rgba(2, 2, (&y, 2), (&c, 1), (&c, 1), &mut out);
        assert_eq!(&out[0..4], &[0, 0, 0, 255], "16 — чёрный");
        assert_eq!(&out[4..8], &[255, 255, 255, 255], "235 — белый");
        assert_eq!(&out[8..12], &[128, 128, 128, 255], "середина — серый");
        assert_eq!(&out[12..16], &[0, 0, 0, 255], "ниже 16 обрезается");
    }

    #[test]
    fn red_chroma_pushes_red_up() {
        let y = [100u8];
        let u = [128u8];
        let v = [200u8];
        let mut out = Vec::new();
        yuv420_to_rgba(1, 1, (&y, 1), (&u, 1), (&v, 1), &mut out);
        assert!(out[0] > 200 && out[1] < 60 && out[2] < 110, "{out:?}");
    }
}
