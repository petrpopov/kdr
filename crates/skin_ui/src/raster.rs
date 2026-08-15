//! CPU framebuffer. Pixels are `0xAARRGGBB` (straight alpha).
#[derive(Clone)]
pub struct Canvas {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u32>, // len == w*h, 0xAARRGGBB
}

impl Canvas {
    pub fn new(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            px: vec![0; (w * h) as usize],
        }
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

    /// Copy `src` at (dx,dy), ignoring alpha (dst = src). Clipped to bounds.
    pub fn blit_opaque(&mut self, src: &Canvas, dx: i32, dy: i32) {
        self.blit_with(src, dx, dy, false);
    }
    /// Source-over composite of `src` onto self using src alpha. Clipped to bounds.
    pub fn blit_alpha(&mut self, src: &Canvas, dx: i32, dy: i32) {
        self.blit_with(src, dx, dy, true);
    }

    fn blit_with(&mut self, src: &Canvas, dx: i32, dy: i32, alpha: bool) {
        for sy in 0..src.h {
            let ty = dy + sy as i32;
            if ty < 0 || ty >= self.h as i32 {
                continue;
            }
            for sx in 0..src.w {
                let tx = dx + sx as i32;
                if tx < 0 || tx >= self.w as i32 {
                    continue;
                }
                let s = src.get(sx, sy);
                let out = if alpha {
                    over(s, self.get(tx as u32, ty as u32))
                } else {
                    s
                };
                self.set(tx as u32, ty as u32, out);
            }
        }
    }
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
