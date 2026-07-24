//! Text rasterization over a Canvas via fontdue + greedy word-wrap.
use crate::raster::{over, Canvas};
use fontdue::Font;

pub struct TextRenderer {
    font: Font,
}

impl TextRenderer {
    pub fn from_bytes(ttf: &[u8]) -> Self {
        Self {
            font: Font::from_bytes(ttf, fontdue::FontSettings::default()).expect("valid ttf"),
        }
    }
    /// Draw `s` with baseline top-left at (x,y). `argb` is 0xAARRGGBB (alpha modulates coverage).
    pub fn draw_str(&self, canvas: &mut Canvas, x: i32, y: i32, s: &str, px: f32, argb: u32) {
        let mut pen_x = x;
        let ascent = (px * 0.8) as i32;
        for ch in s.chars() {
            let (m, bitmap) = self.font.rasterize(ch, px);
            let base = argb & 0x00FF_FFFF;
            let sa = (argb >> 24) & 0xFF;
            for gy in 0..m.height {
                for gx in 0..m.width {
                    let cov = bitmap[gy * m.width + gx] as u32;
                    if cov == 0 {
                        continue;
                    }
                    let a = cov * sa / 255;
                    let tx = pen_x + m.xmin + gx as i32;
                    let ty = y + ascent - m.height as i32 - m.ymin + gy as i32;
                    if tx < 0 || ty < 0 || tx >= canvas.w as i32 || ty >= canvas.h as i32 {
                        continue;
                    }
                    let src = (a << 24) | base;
                    let d = canvas.get(tx as u32, ty as u32);
                    canvas.px[(ty as u32 * canvas.w + tx as u32) as usize] = over(src, d);
                }
            }
            pen_x += m.advance_width as i32;
        }
    }
    /// Pixel advance width of `s` at size `px`.
    pub fn measure(&self, s: &str, px: f32) -> i32 {
        s.chars()
            .map(|c| self.font.metrics(c, px).advance_width as i32)
            .sum()
    }
    /// Greedy word-wrap into lines no wider than `max_w` px.
    pub fn wrap(&self, s: &str, max_w: i32, px: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut cur = String::new();
        for word in s.split_whitespace() {
            let cand = if cur.is_empty() {
                word.to_string()
            } else {
                format!("{cur} {word}")
            };
            if self.measure(&cand, px) > max_w && !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
                cur = word.to_string();
            } else {
                cur = cand;
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
        lines
    }
}

pub const BUNDLED_FONT: &[u8] = include_bytes!("../assets/DejaVuSans.ttf");

#[cfg(test)]
mod tests {
    use super::*;
    fn tr() -> TextRenderer {
        TextRenderer::from_bytes(BUNDLED_FONT)
    }
    #[test]
    fn measure_is_positive() {
        assert!(tr().measure("hello", 16.0) > 0);
    }
    #[test]
    fn wrap_splits_long_text() {
        let lines = tr().wrap("aaa bbb ccc ddd eee fff", 40, 16.0);
        assert!(lines.len() > 1);
        assert!(lines
            .iter()
            .all(|l| tr().measure(l, 16.0) <= 40 || !l.contains(' ')));
    }
    #[test]
    fn draw_marks_pixels() {
        let mut c = Canvas::new(64, 32);
        c.fill(0xFF000000);
        tr().draw_str(&mut c, 2, 2, "X", 20.0, 0xFFFFFFFF);
        assert!(c.px.iter().any(|&p| p != 0xFF000000)); // something was drawn
    }
}
