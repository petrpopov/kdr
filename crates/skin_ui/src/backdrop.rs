//! Размытый фон за холстом меню (решение владельца, {ОТСТ}): когда окно шире или выше целого
//! множителя холста, вместо чёрных полей окно заполняет сильно размытая и затемнённая копия самого
//! холста — приём «размытого фона» интерфейсов Apple. Холст по центру остаётся чётким.
//!
//! Строится на CPU из маленькой картинки: холст 800×600 усредняется до ~96 пикселей по длинной
//! стороне (с шагом выборки 2, это ~120 тысяч чтений), три прохода «коробочного» размытия дают
//! гауссово, видеокарта растягивает результат на окно билинейно. Окно с полями есть только у не
//! кратных холсту размеров (на `1600×1200` полей нет — фон не строится вовсе).
use crate::raster::Canvas;

/// Длинная сторона маленькой картинки фона. Чем меньше, тем сильнее размытие после растяжения.
pub const BACKDROP_LONG_SIDE: u32 = 96;
/// Радиус одного прохода коробочного размытия в пикселях маленькой картинки.
const BLUR_RADIUS: i32 = 3;
/// Проходов размытия по каждой оси (три коробки ≈ гауссиана).
const BLUR_PASSES: usize = 3;
/// Яркость фона по умолчанию, в процентах: фон слегка темнее холста, чтобы поля не спорили с ним.
pub const DEFAULT_BRIGHTNESS_PERCENT: u8 = 60;

/// Размер маленькой картинки фона для окна `surface`: длинная сторона — [`BACKDROP_LONG_SIDE`], пропорции окна.
#[must_use]
pub fn backdrop_size(surface: (u32, u32)) -> (u32, u32) {
    let (sw, sh) = (surface.0.max(1), surface.1.max(1));
    if sw >= sh {
        let h = ((u64::from(BACKDROP_LONG_SIDE) * u64::from(sh)) / u64::from(sw)).max(1) as u32;
        (BACKDROP_LONG_SIDE, h)
    } else {
        let w = ((u64::from(BACKDROP_LONG_SIDE) * u64::from(sw)) / u64::from(sh)).max(1) as u32;
        (w, BACKDROP_LONG_SIDE)
    }
}

/// Прямоугольник холста, который «накрывает» окно `surface` (cover): центрированная полоса холста с пропорциями окна. Возвращает `(x, y, w, h)` в пикселях холста.
#[must_use]
pub fn cover_rect(canvas: (u32, u32), surface: (u32, u32)) -> (u32, u32, u32, u32) {
    let (cw, ch) = (u64::from(canvas.0), u64::from(canvas.1));
    let (sw, sh) = (u64::from(surface.0.max(1)), u64::from(surface.1.max(1)));
    // Окно шире холста по пропорциям — берём всю ширину и часть высоты; иначе наоборот.
    if sw * ch >= sh * cw {
        let h = (cw * sh / sw).clamp(1, ch);
        (0, ((ch - h) / 2) as u32, cw as u32, h as u32)
    } else {
        let w = (ch * sw / sh).clamp(1, cw);
        (((cw - w) / 2) as u32, 0, w as u32, ch as u32)
    }
}

/// Размытый затемнённый фон окна `surface` из содержимого `canvas`: картинка [`backdrop_size`], непрозрачная. `percent` — яркость фона относительно холста (`60` — как задумано по умолчанию, `100` — без затемнения).
#[must_use]
pub fn blurred_backdrop(canvas: &Canvas, surface: (u32, u32), percent: u8) -> Canvas {
    let dim = f32::from(percent.min(100)) / 100.0;
    let (ow, oh) = backdrop_size(surface);
    let mut out = Canvas::new(ow, oh);
    if canvas.w == 0 || canvas.h == 0 {
        out.fill(0xFF00_0000);
        return out;
    }
    let (rx, ry, rw, rh) = cover_rect((canvas.w, canvas.h), surface);
    // Три плоскости float: усреднение области → размытие → затемнение.
    let n = (ow * oh) as usize;
    let mut planes = [vec![0f32; n], vec![0f32; n], vec![0f32; n]];
    for oy in 0..oh {
        let y0 = ry + oy * rh / oh;
        let y1 = (ry + (oy + 1) * rh / oh).max(y0 + 1).min(canvas.h);
        for ox in 0..ow {
            let x0 = rx + ox * rw / ow;
            let x1 = (rx + (ox + 1) * rw / ow).max(x0 + 1).min(canvas.w);
            let (mut r, mut g, mut b, mut count) = (0u32, 0u32, 0u32, 0u32);
            // Шаг выборки 2: на клетке ~8×8 это 16 чтений вместо 64.
            let mut y = y0;
            while y < y1 {
                let mut x = x0;
                while x < x1 {
                    let px = canvas.get(x, y);
                    r += (px >> 16) & 0xFF;
                    g += (px >> 8) & 0xFF;
                    b += px & 0xFF;
                    count += 1;
                    x += 2;
                }
                y += 2;
            }
            let count = count.max(1) as f32;
            let i = (oy * ow + ox) as usize;
            planes[0][i] = r as f32 / count;
            planes[1][i] = g as f32 / count;
            planes[2][i] = b as f32 / count;
        }
    }
    for plane in &mut planes {
        for _ in 0..BLUR_PASSES {
            box_blur(plane, ow as usize, oh as usize);
        }
    }
    for i in 0..n {
        let channel = |plane: &Vec<f32>| (plane[i] * dim).round().clamp(0.0, 255.0) as u32;
        out.px[i] = 0xFF00_0000
            | (channel(&planes[0]) << 16)
            | (channel(&planes[1]) << 8)
            | channel(&planes[2]);
    }
    out
}

/// Растянуть маленькую картинку `src` до `w`×`h` билинейно (для хостов, у которых нет билинейной выборки: интерфейсный слой уровня выбирает ближайший пиксель).
#[must_use]
pub fn upscale_bilinear(src: &Canvas, w: u32, h: u32) -> Canvas {
    let mut out = Canvas::new(w.max(1), h.max(1));
    if src.w == 0 || src.h == 0 {
        out.fill(0xFF00_0000);
        return out;
    }
    for y in 0..out.h {
        let fy =
            ((y as f32 + 0.5) * src.h as f32 / out.h as f32 - 0.5).clamp(0.0, (src.h - 1) as f32);
        let (y0, ty) = (fy.floor() as u32, fy.fract());
        let y1 = (y0 + 1).min(src.h - 1);
        for x in 0..out.w {
            let fx = ((x as f32 + 0.5) * src.w as f32 / out.w as f32 - 0.5)
                .clamp(0.0, (src.w - 1) as f32);
            let (x0, tx) = (fx.floor() as u32, fx.fract());
            let x1 = (x0 + 1).min(src.w - 1);
            let mix = |shift: u32| {
                let c = |px: u32| ((px >> shift) & 0xFF) as f32;
                let top = c(src.get(x0, y0)) * (1.0 - tx) + c(src.get(x1, y0)) * tx;
                let bottom = c(src.get(x0, y1)) * (1.0 - tx) + c(src.get(x1, y1)) * tx;
                ((top * (1.0 - ty) + bottom * ty).round() as u32).min(255)
            };
            out.px[(y * out.w + x) as usize] =
                0xFF00_0000 | (mix(16) << 16) | (mix(8) << 8) | mix(0);
        }
    }
    out
}

/// Один проход коробочного размытия радиуса [`BLUR_RADIUS`] по обеим осям с зажимом на краях.
fn box_blur(plane: &mut [f32], w: usize, h: usize) {
    let mut tmp = vec![0f32; plane.len()];
    let span = (2 * BLUR_RADIUS + 1) as f32;
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0.0;
            for d in -BLUR_RADIUS..=BLUR_RADIUS {
                let sx = (x as i32 + d).clamp(0, w as i32 - 1) as usize;
                sum += plane[y * w + sx];
            }
            tmp[y * w + x] = sum / span;
        }
    }
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0.0;
            for d in -BLUR_RADIUS..=BLUR_RADIUS {
                let sy = (y as i32 + d).clamp(0, h as i32 - 1) as usize;
                sum += tmp[sy * w + x];
            }
            plane[y * w + x] = sum / span;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn striped(w: u32, h: u32) -> Canvas {
        let mut canvas = Canvas::new(w, h);
        for y in 0..h {
            for x in 0..w {
                canvas.px[(y * w + x) as usize] = if (x / 8) % 2 == 0 {
                    0xFFFF_FFFF
                } else {
                    0xFF00_0000
                };
            }
        }
        canvas
    }

    #[test]
    fn the_backdrop_has_the_window_aspect_and_a_fixed_long_side() {
        assert_eq!(backdrop_size((2560, 1440)), (96, 54));
        assert_eq!(backdrop_size((1000, 2000)), (48, 96));
        assert_eq!(backdrop_size((0, 0)), (96, 96));
    }

    #[test]
    fn cover_takes_a_strip_that_has_the_window_aspect() {
        // Окно 16:9 на холсте 4:3: вся ширина, часть высоты, по центру.
        assert_eq!(cover_rect((800, 600), (1920, 1080)), (0, 75, 800, 450));
        // Окно уже холста (3:4): вся высота, часть ширины.
        assert_eq!(cover_rect((800, 600), (900, 1200)), (175, 0, 450, 600));
        // Те же пропорции: весь холст.
        assert_eq!(cover_rect((800, 600), (1600, 1200)), (0, 0, 800, 600));
    }

    #[test]
    fn the_backdrop_is_opaque_blurred_and_dimmer_than_the_canvas() {
        let canvas = striped(800, 600);
        let backdrop = blurred_backdrop(&canvas, (1920, 1080), DEFAULT_BRIGHTNESS_PERCENT);
        assert_eq!((backdrop.w, backdrop.h), (96, 54));
        assert!(
            backdrop.px.iter().all(|px| px >> 24 == 0xFF),
            "непрозрачный"
        );
        // Полосы по 8 пикселей холста в маленькой картинке (≈ 1 пиксель) размываются в серое: ни белого, ни чёрного.
        let max = backdrop.px.iter().map(|px| px & 0xFF).max().unwrap();
        let min = backdrop.px.iter().map(|px| px & 0xFF).min().unwrap();
        assert!(max < 0xFF * 6 / 10 + 8, "затемнён: {max}");
        assert!(max - min < 40, "размыт: {min}..{max}");
    }

    #[test]
    fn a_flat_canvas_gives_a_flat_dimmed_backdrop() {
        let mut canvas = Canvas::new(800, 600);
        canvas.fill(0xFF80_4020);
        let backdrop = blurred_backdrop(&canvas, (2560, 1440), DEFAULT_BRIGHTNESS_PERCENT);
        let expected = 0xFF00_0000 | (77 << 16) | (38 << 8) | 19; // 0x80,0x40,0x20 × 0.6
        assert!(
            backdrop.px.iter().all(|px| *px == expected),
            "{:08x}",
            backdrop.px[0]
        );
    }

    #[test]
    fn upscaling_keeps_a_flat_picture_flat_and_blends_between_pixels() {
        let mut flat = Canvas::new(4, 3);
        flat.fill(0xFF10_2030);
        let big = upscale_bilinear(&flat, 40, 30);
        assert!(big.px.iter().all(|px| *px == 0xFF10_2030));
        let mut two = Canvas::new(2, 1);
        two.px[0] = 0xFF00_0000;
        two.px[1] = 0xFFFF_FFFF;
        let wide = upscale_bilinear(&two, 8, 1);
        let reds: Vec<u32> = wide.px.iter().map(|p| (p >> 16) & 0xFF).collect();
        assert!(reds.windows(2).all(|w| w[0] <= w[1]), "{reds:?}");
        assert!(reds[0] == 0 && reds[7] == 255 && reds[3] > 0 && reds[3] < 255);
    }

    #[test]
    fn the_brightness_percent_scales_the_backdrop() {
        let mut canvas = Canvas::new(800, 600);
        canvas.fill(0xFF80_4020);
        let full = blurred_backdrop(&canvas, (2560, 1440), 100);
        assert_eq!(full.px[0], 0xFF80_4020, "100% — без затемнения");
        let dark = blurred_backdrop(&canvas, (2560, 1440), 30);
        let bright = blurred_backdrop(&canvas, (2560, 1440), 90);
        assert!((dark.px[0] >> 16) & 0xFF < (bright.px[0] >> 16) & 0xFF);
    }
}
