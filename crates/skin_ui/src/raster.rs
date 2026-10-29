//! CPU framebuffer. Pixels are `0xAARRGGBB` (straight alpha).
//!
//! Холст имеет множитель `scale` (1 — обычный). `w`/`h` — ФИЗИЧЕСКИЙ размер в пикселях, логический размер — `w / scale`, `h / scale`. Блиты принимают ЛОГИЧЕСКИЕ координаты холста-приёмника; источник и приёмник с разным множителем пересэмплируются: источник грубее (1× в 4×) — увеличение «ближайшим», источник подробнее (4× в 1×) — усреднение блока (по альфе). При равных множителях блит побитово тот же, что был до введения множителя.
use rayon::prelude::*;

#[derive(Clone)]
pub struct Canvas {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u32>, // len == w*h, 0xAARRGGBB
    /// Физических пикселей на логический; `1` для всего, что не HD.
    pub scale: u32,
}

/// Прямоугольник отсечения в ЛОГИЧЕСКИХ координатах приёмника: `left`/`top` включительно, `right`/`bottom` — нет.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl std::fmt::Debug for Canvas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Canvas({}x{} x{})", self.w, self.h, self.scale)
    }
}

impl Canvas {
    /// Холст `w`×`h` физических пикселей, множитель 1.
    pub fn new(w: u32, h: u32) -> Self {
        Self::with_scale(w, h, 1)
    }

    /// Холст логического размера `logical_w`×`logical_h` с множителем `scale` (физический размер — произведения).
    pub fn with_scale(logical_w: u32, logical_h: u32, scale: u32) -> Self {
        let scale = scale.max(1);
        let (w, h) = (logical_w * scale, logical_h * scale);
        Self {
            w,
            h,
            px: vec![0; (w * h) as usize],
            scale,
        }
    }

    /// Логическая ширина: `w / scale`.
    #[must_use]
    pub fn logical_w(&self) -> u32 {
        self.w / self.scale.max(1)
    }

    /// Логическая высота: `h / scale`.
    #[must_use]
    pub fn logical_h(&self) -> u32 {
        self.h / self.scale.max(1)
    }

    pub fn fill(&mut self, argb: u32) {
        for p in &mut self.px {
            *p = argb;
        }
    }
    #[inline]
    pub fn get(&self, x: u32, y: u32) -> u32 {
        self.px[(y * self.w + x) as usize]
    }
    #[inline]
    fn set(&mut self, x: u32, y: u32, v: u32) {
        self.px[(y * self.w + x) as usize] = v;
    }

    /// Copy `src` at logical (dx,dy), ignoring alpha (dst = src). Clipped to bounds.
    pub fn blit_opaque(&mut self, src: &Canvas, dx: i32, dy: i32) {
        self.blit_with(src, dx, dy, false, None);
    }
    /// Source-over composite of `src` onto self using src alpha. Clipped to bounds.
    pub fn blit_alpha(&mut self, src: &Canvas, dx: i32, dy: i32) {
        self.blit_with(src, dx, dy, true, None);
    }
    /// [`Canvas::blit_alpha`], дополнительно обрезанный прямоугольником `clip` (логические координаты приёмника).
    pub fn blit_alpha_clip(&mut self, src: &Canvas, dx: i32, dy: i32, clip: ClipRect) {
        self.blit_with(src, dx, dy, true, Some(clip));
    }

    fn blit_with(&mut self, src: &Canvas, dx: i32, dy: i32, alpha: bool, clip: Option<ClipRect>) {
        let ds = i64::from(self.scale.max(1));
        let ss = i64::from(src.scale.max(1));
        // Физический прямоугольник источника на приёмнике.
        let ox = i64::from(dx) * ds;
        let oy = i64::from(dy) * ds;
        let dw = i64::from(src.w) * ds / ss;
        let dh = i64::from(src.h) * ds / ss;
        let (mut x0, mut y0) = (ox.max(0), oy.max(0));
        let (mut x1, mut y1) = (
            (ox + dw).min(i64::from(self.w)),
            (oy + dh).min(i64::from(self.h)),
        );
        if let Some(c) = clip {
            x0 = x0.max(i64::from(c.left) * ds);
            y0 = y0.max(i64::from(c.top) * ds);
            x1 = x1.min(i64::from(c.right) * ds);
            y1 = y1.min(i64::from(c.bottom) * ds);
        }
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let dst_w = self.w as usize;
        let (n, src_w) = ((x1 - x0) as usize, src.w as usize);
        if ds == ss {
            // Равные множители: строка источника кладётся строкой приёмника.
            for ty in y0..y1 {
                let sy = (ty - oy) as usize;
                let sx = (x0 - ox) as usize;
                let from = &src.px[sy * src_w + sx..sy * src_w + sx + n];
                let at = ty as usize * dst_w + x0 as usize;
                let to = &mut self.px[at..at + n];
                if !alpha || from.iter().fold(u32::MAX, |acc, &s| acc & s) >> 24 == 0xFF {
                    to.copy_from_slice(from);
                } else {
                    for (d, &s) in to.iter_mut().zip(from) {
                        *d = over(s, *d);
                    }
                }
            }
            return;
        }
        if ds > ss && ds % ss == 0 {
            // Увеличение целым отношением «ближайшим»: каждый пиксель источника — отрезок приёмника.
            let k = ds / ss;
            let aligned = (x0 - ox) % k == 0;
            for ty in y0..y1 {
                let sy = (((ty - oy) / k) as usize).min(src.h as usize - 1);
                let row = &src.px[sy * src_w..(sy + 1) * src_w];
                let at = ty as usize * dst_w;
                let fill = |to: &mut [u32], s: u32| match s >> 24 {
                    0xFF => to.fill(s),
                    _ if !alpha => to.fill(s),
                    0 => {}
                    _ => to.iter_mut().for_each(|d| *d = over(s, *d)),
                };
                if aligned {
                    let first = ((x0 - ox) / k) as usize;
                    let to = &mut self.px[at + x0 as usize..at + x1 as usize];
                    for (run, &s) in to.chunks_mut(k as usize).zip(&row[first..]) {
                        fill(run, s);
                    }
                } else {
                    let mut tx = x0;
                    while tx < x1 {
                        let sx = (((tx - ox) / k) as usize).min(src_w - 1);
                        let run_end = (ox + (sx as i64 + 1) * k).min(x1);
                        fill(
                            &mut self.px[at + tx as usize..at + run_end as usize],
                            row[sx],
                        );
                        tx = run_end;
                    }
                }
            }
            return;
        }
        for ty in y0..y1 {
            for tx in x0..x1 {
                let (px, py) = ((tx - ox) as u32, (ty - oy) as u32);
                let s = sample(src, px, py, ds as u32, ss as u32);
                let (tx, ty) = (tx as u32, ty as u32);
                let out = if alpha { over(s, self.get(tx, ty)) } else { s };
                self.set(tx, ty, out);
            }
        }
    }

    /// Source-over одного пикселя `src` в ФИЗИЧЕСКУЮ точку `(x, y)` холста; за границами — ничего. Единственный путь для рисовальщиков, кладущих пиксели поштучно (глифы, CPU-квады): координаты физические, поэтому их раскладка не знает про множитель.
    #[inline]
    pub fn over_physical(&mut self, x: i32, y: i32, src: u32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let at = y as usize * self.w as usize + x as usize;
        self.px[at] = over(src, self.px[at]);
    }
}

/// Пиксель источника для точки `(px, py)` физических координат ПРИЁМНИКА относительно угла картинки.
#[inline]
fn sample(src: &Canvas, px: u32, py: u32, ds: u32, ss: u32) -> u32 {
    if ds == ss {
        return src.get(px, py);
    }
    if ss > ds && ss.is_multiple_of(ds) {
        return box_average(src, px, py, ss / ds);
    }
    // Увеличение (и редкое нецелое отношение): ближайший пиксель.
    let sx = (u64::from(px) * u64::from(ss) / u64::from(ds)).min(u64::from(src.w) - 1) as u32;
    let sy = (u64::from(py) * u64::from(ss) / u64::from(ds)).min(u64::from(src.h) - 1) as u32;
    src.get(sx, sy)
}

/// Среднее блока `f`×`f` источника с началом в `(px*f, py*f)`: цвет взвешен альфой, чтобы прозрачные пиксели не окрашивали край.
fn box_average(src: &Canvas, px: u32, py: u32, f: u32) -> u32 {
    let (bx, by) = (px * f, py * f);
    let (mut sa, mut sr, mut sg, mut sb) = (0u64, 0u64, 0u64, 0u64);
    let mut n = 0u64;
    for y in by..(by + f).min(src.h) {
        for x in bx..(bx + f).min(src.w) {
            let p = src.get(x, y);
            let a = u64::from(p >> 24);
            sa += a;
            sr += a * u64::from((p >> 16) & 0xFF);
            sg += a * u64::from((p >> 8) & 0xFF);
            sb += a * u64::from(p & 0xFF);
            n += 1;
        }
    }
    if n == 0 || sa == 0 {
        return 0;
    }
    let half = sa / 2;
    let a = (sa + n / 2) / n;
    let r = (sr + half) / sa;
    let g = (sg + half) / sa;
    let b = (sb + half) / sa;
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

/// Уменьшает `src` до `dw`×`dh` физических пикселей усреднением по ПЛОЩАДИ (каждый пиксель результата — взвешенное среднее всего прямоугольника источника, который он покрывает, с дробными весами на краях). Цвет усредняется с весом альфы. Нужен для вывода HD-холста на окно: билинейный фильтр без мипов при уменьшении в 2 и более раз пропускает пиксели и даёт алиасинг. По оси, где результат БОЛЬШЕ источника (HD-фильм на окне больше его кадра), берётся линейная интерполяция. Результат — холст с множителем 1.
#[must_use]
pub fn downscale_area(src: &Canvas, dw: u32, dh: u32) -> Canvas {
    let (dw, dh) = (dw.max(1), dh.max(1));
    let mut out = Canvas::new(dw, dh);
    if src.w == 0 || src.h == 0 {
        return out;
    }
    let (sw, sh) = (src.w as usize, src.h as usize);
    // Для каждого столбца результата: диапазон столбцов источника и вес (доля покрытия, сумма = 1).
    let spans = |n_src: usize, n_dst: u32| -> Vec<(usize, Vec<f32>)> {
        let ratio = n_src as f64 / f64::from(n_dst);
        if ratio < 1.0 {
            // Увеличение по этой оси: линейная интерполяция между центрами двух соседних пикселей источника (усреднение по площади тут давало бы ступеньки).
            return (0..n_dst)
                .map(|i| {
                    let centre = (f64::from(i) + 0.5) * ratio - 0.5;
                    let left = centre.floor();
                    let t = (centre - left) as f32;
                    let last = n_src as i64 - 1;
                    let a = (left as i64).clamp(0, last) as usize;
                    let b = (left as i64 + 1).clamp(0, last) as usize;
                    if a == b {
                        (a, vec![1.0])
                    } else {
                        (a, vec![1.0 - t, t])
                    }
                })
                .collect();
        }
        (0..n_dst)
            .map(|i| {
                let a = f64::from(i) * ratio;
                let b = (f64::from(i) + 1.0) * ratio;
                let first = a.floor() as usize;
                let last = ((b.ceil() as usize).max(first + 1)).min(n_src);
                let weights: Vec<f32> = (first..last)
                    .map(|k| {
                        let lo = a.max(k as f64);
                        let hi = b.min(k as f64 + 1.0);
                        ((hi - lo).max(0.0) / ratio) as f32
                    })
                    .collect();
                (first, weights)
            })
            .collect()
    };
    let cols = spans(sw, dw);
    let rows = spans(sh, dh);
    // Строки результата независимы: каждая считается своим потоком со своим накопителем строки источника (A, A*R, A*G, A*B). Порядок сложения внутри строки не зависит от разбиения, результат тот же, что в один поток.
    out.px
        .par_chunks_mut(dw as usize)
        .zip(rows.par_iter())
        .for_each_init(
            || vec![[0f32; 4]; sw],
            |acc, (row_out, (first, weights))| {
                acc.iter_mut().for_each(|a| *a = [0.0; 4]);
                for (k, &wy) in weights.iter().enumerate() {
                    let row = &src.px[(first + k) * sw..(first + k + 1) * sw];
                    for (a, &p) in acc.iter_mut().zip(row) {
                        let al = ((p >> 24) & 0xFF) as f32 * wy;
                        a[0] += al;
                        a[1] += al * ((p >> 16) & 0xFF) as f32;
                        a[2] += al * ((p >> 8) & 0xFF) as f32;
                        a[3] += al * (p & 0xFF) as f32;
                    }
                }
                for (px_out, (cfirst, cweights)) in row_out.iter_mut().zip(&cols) {
                    let mut t = [0f32; 4];
                    for (k, &wx) in cweights.iter().enumerate() {
                        let a = &acc[cfirst + k];
                        t[0] += a[0] * wx;
                        t[1] += a[1] * wx;
                        t[2] += a[2] * wx;
                        t[3] += a[3] * wx;
                    }
                    *px_out = if t[0] <= 0.0 {
                        0
                    } else {
                        let q = |v: f32| ((v / t[0]) + 0.5).clamp(0.0, 255.0) as u32;
                        ((t[0] + 0.5).clamp(0.0, 255.0) as u32) << 24
                            | q(t[1]) << 16
                            | q(t[2]) << 8
                            | q(t[3])
                    };
                }
            },
        );
    out
}

/// Source-over: `s` over `d`, both 0xAARRGGBB straight alpha.
#[inline]
pub fn over(s: u32, d: u32) -> u32 {
    let sa = (s >> 24) & 0xFF;
    if sa == 0xFF {
        return s;
    }
    if sa == 0 {
        return d;
    }
    let blend = |sc: u32, dc: u32| ((sc * sa + dc * (255 - sa)) / 255) & 0xFF;
    let (sr, sg, sb) = ((s >> 16) & 0xFF, (s >> 8) & 0xFF, s & 0xFF);
    let (dr, dg, db) = ((d >> 16) & 0xFF, (d >> 8) & 0xFF, d & 0xFF);
    let da = (d >> 24) & 0xFF;
    let oa = sa + da * (255 - sa) / 255;
    (oa << 24) | (blend(sr, dr) << 16) | (blend(sg, dg) << 8) | blend(sb, db)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opaque_blit_copies() {
        let mut c = Canvas::new(4, 4);
        c.fill(0xFF000000);
        let mut s = Canvas::new(2, 2);
        s.fill(0xFFFF0000);
        c.blit_opaque(&s, 1, 1);
        assert_eq!(c.get(0, 0), 0xFF000000);
        assert_eq!(c.get(1, 1), 0xFFFF0000);
        assert_eq!(c.get(2, 2), 0xFFFF0000);
    }
    #[test]
    fn alpha_blit_composites() {
        let mut c = Canvas::new(1, 1);
        c.fill(0xFF000000); // opaque black
        let mut s = Canvas::new(1, 1);
        s.fill(0x80FF0000); // 50% red
        c.blit_alpha(&s, 0, 0);
        let p = c.get(0, 0);
        assert_eq!((p >> 24) & 0xFF, 0xFF); // opaque result
        assert!(((p >> 16) & 0xFF) > 0x70 && ((p >> 16) & 0xFF) < 0x90); // ~half red
    }
    #[test]
    fn a_one_x_source_is_enlarged_nearest_onto_a_scaled_canvas() {
        // Приёмник 4× (логические 4×3), источник 1× 2×1: два пикселя, каждый — блок 4×4, положенный в логические (1,1).
        let mut c = Canvas::with_scale(4, 3, 4);
        c.fill(0xFF000000);
        let mut s = Canvas::new(2, 1);
        s.px = vec![0xFFFF0000, 0xFF00FF00];
        c.blit_alpha(&s, 1, 1);
        assert_eq!((c.w, c.h, c.logical_w(), c.logical_h()), (16, 12, 4, 3));
        assert_eq!(c.get(4, 4), 0xFFFF0000);
        assert_eq!(c.get(7, 7), 0xFFFF0000);
        assert_eq!(c.get(8, 4), 0xFF00FF00);
        assert_eq!(c.get(11, 7), 0xFF00FF00);
        assert_eq!(c.get(3, 4), 0xFF000000, "левее блока");
        assert_eq!(c.get(12, 4), 0xFF000000, "правее блока");
        assert_eq!(c.get(4, 8), 0xFF000000, "ниже блока");
    }

    #[test]
    fn a_four_x_source_is_averaged_onto_a_one_x_canvas() {
        // Источник 4× логического размера 1×1: блок 4×4, левая половина красная, правая синяя, все непрозрачные.
        let mut src = Canvas::with_scale(1, 1, 4);
        for y in 0..4 {
            for x in 0..4 {
                src.px[y * 4 + x] = if x < 2 { 0xFFFF_0000 } else { 0xFF00_00FF };
            }
        }
        let mut c = Canvas::new(2, 2);
        c.fill(0xFF00_0000);
        c.blit_alpha(&src, 1, 0);
        assert_eq!(c.get(1, 0), 0xFF80_0080, "среднее красного и синего");
        assert_eq!(c.get(0, 0), 0xFF00_0000);
        assert_eq!(c.get(1, 1), 0xFF00_0000);
    }

    #[test]
    fn averaging_ignores_the_colour_of_transparent_pixels() {
        // Половина блока прозрачна и «красная», половина непрозрачна и зелёная: цвет результата зелёный, альфа ~ половина.
        let mut src = Canvas::with_scale(1, 1, 2);
        src.px = vec![0x00FF_0000, 0xFF00_FF00, 0x00FF_0000, 0xFF00_FF00];
        let mut c = Canvas::new(1, 1);
        c.blit_opaque(&src, 0, 0);
        let p = c.get(0, 0);
        assert_eq!(p & 0x00FF_FFFF, 0x0000_FF00);
        assert_eq!(p >> 24, 128);
    }

    #[test]
    fn equal_scales_copy_one_to_one_at_logical_offsets() {
        let mut c = Canvas::with_scale(4, 4, 2);
        let mut s = Canvas::with_scale(1, 1, 2);
        s.fill(0xFFAB_CDEF);
        c.blit_opaque(&s, 2, 3);
        let lit: Vec<(u32, u32)> = (0..c.h)
            .flat_map(|y| (0..c.w).map(move |x| (x, y)))
            .filter(|&(x, y)| c.get(x, y) == 0xFFAB_CDEF)
            .collect();
        assert_eq!(lit, vec![(4, 6), (5, 6), (4, 7), (5, 7)]);
    }

    #[test]
    fn a_clip_rect_in_logical_coordinates_trims_a_scaled_blit() {
        let mut c = Canvas::with_scale(4, 2, 4);
        c.fill(0xFF00_0000);
        let mut s = Canvas::with_scale(4, 2, 4);
        s.fill(0xFFFF_FFFF);
        let clip = ClipRect {
            left: 1,
            top: 0,
            right: 3,
            bottom: 1,
        };
        c.blit_alpha_clip(&s, 0, 0, clip);
        let white = c.px.iter().filter(|&&p| p == 0xFFFF_FFFF).count();
        assert_eq!(
            white,
            8 * 4,
            "два логических столбца и одна строка = 8x4 физических"
        );
        assert_eq!(c.get(4, 0), 0xFFFF_FFFF);
        assert_eq!(c.get(3, 0), 0xFF00_0000);
        assert_eq!(c.get(12, 0), 0xFF00_0000);
        assert_eq!(c.get(4, 4), 0xFF00_0000);
    }

    #[test]
    fn downscale_area_averages_every_covered_source_pixel() {
        // 4x2 -> 2x1: каждый результат — среднее блока 2x2.
        let mut src = Canvas::new(4, 2);
        src.px = vec![
            0xFF00_0000,
            0xFF00_0000,
            0xFFFF_FFFF,
            0xFFFF_FFFF, //
            0xFFFF_FFFF,
            0xFFFF_FFFF,
            0xFFFF_FFFF,
            0xFFFF_FFFF,
        ];
        let out = downscale_area(&src, 2, 1);
        assert_eq!((out.w, out.h, out.scale), (2, 1, 1));
        assert_eq!(out.px[0], 0xFF80_8080);
        assert_eq!(out.px[1], 0xFFFF_FFFF);
    }

    #[test]
    fn downscale_area_by_a_fractional_ratio_keeps_a_flat_colour_flat() {
        let mut src = Canvas::with_scale(8, 6, 4);
        src.fill(0xFF12_3456);
        let out = downscale_area(&src, 14, 11);
        assert!(out.px.iter().all(|&p| p == 0xFF12_3456));
        // Градиент по ширине остаётся монотонным: пиксели не перескакиваются.
        let mut ramp = Canvas::new(30, 2);
        for y in 0..2 {
            for x in 0..30u32 {
                ramp.px[(y * 30 + x) as usize] = 0xFF00_0000 | (x * 8) << 16;
            }
        }
        let out = downscale_area(&ramp, 13, 1);
        let reds: Vec<u32> = out.px.iter().map(|p| (p >> 16) & 0xFF).collect();
        assert!(reds.windows(2).all(|w| w[0] < w[1]), "{reds:?}");
    }

    #[test]
    fn downscale_area_enlarges_linearly() {
        // 2x1 -> 6x1: чёрный и белый плавно переходят друг в друга, края остаются собой.
        let mut src = Canvas::new(2, 1);
        src.px = vec![0xFF00_0000, 0xFFFF_FFFF];
        let out = downscale_area(&src, 6, 1);
        let reds: Vec<u32> = out.px.iter().map(|p| (p >> 16) & 0xFF).collect();
        assert_eq!(reds[0], 0);
        assert_eq!(reds[5], 255);
        assert!(reds.windows(2).all(|w| w[0] <= w[1]), "{reds:?}");
        assert!(
            reds[2] > 0 && reds[2] < 255 && reds[3] > reds[2],
            "{reds:?}"
        );
        // Одноцветный холст при увеличении остаётся одноцветным.
        let mut flat = Canvas::new(3, 2);
        flat.fill(0xFF33_6699);
        assert!(downscale_area(&flat, 9, 7)
            .px
            .iter()
            .all(|&p| p == 0xFF33_6699));
    }

    #[test]
    fn blit_clips_offscreen() {
        let mut c = Canvas::new(2, 2);
        c.fill(0);
        let mut s = Canvas::new(2, 2);
        s.fill(0xFFFFFFFF);
        c.blit_opaque(&s, -1, -1); // only src(1,1) lands at (0,0)
        assert_eq!(c.get(0, 0), 0xFFFFFFFF);
        assert_eq!(c.get(1, 1), 0);
    }
}
