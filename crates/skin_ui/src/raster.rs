//! CPU framebuffer. Pixels are `0xAARRGGBB` (straight alpha).
//!
//! Холст имеет множитель `scale` (1 — обычный). `w`/`h` — ФИЗИЧЕСКИЙ размер в пикселях, логический размер — `w / scale`, `h / scale`. Блиты принимают ЛОГИЧЕСКИЕ координаты холста-приёмника; источник и приёмник с разным множителем пересэмплируются: источник грубее (1× в 4×) — увеличение «ближайшим», источник подробнее (4× в 1×) — усреднение блока (по альфе). При равных множителях блит побитово тот же, что был до введения множителя.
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
        let (mut x1, mut y1) = ((ox + dw).min(i64::from(self.w)), (oy + dh).min(i64::from(self.h)));
        if let Some(c) = clip {
            x0 = x0.max(i64::from(c.left) * ds);
            y0 = y0.max(i64::from(c.top) * ds);
            x1 = x1.min(i64::from(c.right) * ds);
            y1 = y1.min(i64::from(c.bottom) * ds);
        }
        if x0 >= x1 || y0 >= y1 {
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
}

/// Пиксель источника для точки `(px, py)` физических координат ПРИЁМНИКА относительно угла картинки.
#[inline]
fn sample(src: &Canvas, px: u32, py: u32, ds: u32, ss: u32) -> u32 {
    if ds == ss {
        return src.get(px, py);
    }
    if ss > ds && ss % ds == 0 {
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

/// Уменьшает `src` до `dw`×`dh` физических пикселей усреднением по ПЛОЩАДИ (каждый пиксель результата — взвешенное среднее всего прямоугольника источника, который он покрывает, с дробными весами на краях). Цвет усредняется с весом альфы. Нужен для вывода HD-холста на окно: билинейный фильтр без мипов при уменьшении в 2 и более раз пропускает пиксели и даёт алиасинг. Результат — холст с множителем 1.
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
    // Накопитель строки источника: A, A*R, A*G, A*B.
    let mut acc = vec![[0f32; 4]; sw];
    for (y, (first, weights)) in rows.iter().enumerate() {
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
        for (x, (cfirst, cweights)) in cols.iter().enumerate() {
            let mut t = [0f32; 4];
            for (k, &wx) in cweights.iter().enumerate() {
                let a = &acc[cfirst + k];
                t[0] += a[0] * wx;
                t[1] += a[1] * wx;
                t[2] += a[2] * wx;
                t[3] += a[3] * wx;
            }
            let px = if t[0] <= 0.0 {
                0
            } else {
                let q = |v: f32| ((v / t[0]) + 0.5).clamp(0.0, 255.0) as u32;
                ((t[0] + 0.5).clamp(0.0, 255.0) as u32) << 24 | q(t[1]) << 16 | q(t[2]) << 8 | q(t[3])
            };
            out.px[y * dw as usize + x] = px;
        }
    }
    out
}

/// Source-over: `s` over `d`, both 0xAARRGGBB straight alpha.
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
