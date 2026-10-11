//! SkinnedWindow: owns the skin data + composites a frame. The winit event loop (window.rs)
//! drives it; the compositor itself is pure and unit-tested by rendering to a Canvas.
use crate::raster::Canvas;
use crate::shape::Mask;
use crate::text::TextRenderer;
use crate::widget::{Hotspot, SlideShow, TextPanel};

#[derive(PartialEq, Debug)]
pub enum Flow {
    Continue,
    Close,
}

pub struct SkinnedWindow<A> {
    pub background: Canvas,
    pub mask: Mask,
    pub title: String,
    pub start_sound: Option<std::path::PathBuf>,
    pub slideshow: Option<SlideShow>,
    pub tips: Option<TextPanel>,
    /// Добавочные строки текста поверх скина (например, ссылка порта в окне запуска); рисуются после подсказки.
    pub labels: Vec<TextPanel>,
    pub hotspots: Vec<Hotspot<A>>,
    /// Raw PNG bytes for the app/window icon. Generic: window.rs applies whatever it's given
    /// (winit window/taskbar icon on Windows + Linux/X11, and the macOS Dock icon). `None`
    /// leaves the platform default.
    pub icon_png: Option<Vec<u8>>,
}

impl<A: Clone> SkinnedWindow<A> {
    /// Composite one frame into a fresh Canvas: background → slideshow → hotspots → tips,
    /// all clipped to the polygon mask. Deterministic; used by the visual gate.
    pub fn render(&self, text: &TextRenderer) -> Canvas {
        let mut c = Canvas::new(self.background.w, self.background.h);
        c.blit_opaque(&self.background, 0, 0);
        if let Some(ss) = &self.slideshow {
            if let Some(img) = ss.current() {
                c.blit_alpha(img, ss.origin.0, ss.origin.1);
            }
        }
        for h in &self.hotspots {
            if let Some(img) = h.image() {
                c.blit_alpha(img, h.rect.l, h.rect.t);
            }
        }
        for tp in self.tips.iter().chain(&self.labels) {
            let mut y = tp.rect.t;
            for line in &tp.lines {
                if y + tp.px as i32 > tp.rect.b {
                    break;
                }
                text.draw_str(&mut c, tp.rect.l, y, line, tp.px, tp.color);
                y += (tp.px * 1.2) as i32;
            }
        }
        // Clip to mask: zero out pixels outside the polygon (transparent).
        for y in 0..c.h {
            for x in 0..c.w {
                if !self.mask.contains(x, y) {
                    c.px[(y * c.w + x) as usize] = 0;
                }
            }
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::Canvas;
    use crate::shape::Mask;
    use crate::text::{TextRenderer, BUNDLED_FONT};
    #[test]
    fn render_clips_to_mask() {
        let mut bg = Canvas::new(4, 4);
        bg.fill(0xFFFFFFFF);
        // triangle mask covering top-left
        let mask = Mask::from_polygon(&[(0, 0), (4, 0), (0, 4)], 4, 4);
        let w: SkinnedWindow<()> = SkinnedWindow {
            background: bg,
            mask,
            title: "t".into(),
            start_sound: None,
            slideshow: None,
            tips: None,
            labels: vec![],
            hotspots: vec![],
            icon_png: None,
        };
        let c = w.render(&TextRenderer::from_bytes(BUNDLED_FONT));
        assert_eq!(c.get(0, 0), 0xFFFFFFFF); // inside mask
        assert_eq!(c.get(3, 3) >> 24, 0); // outside mask → transparent
    }
}
