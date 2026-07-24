//! Generic scene driver + a codec-agnostic frame source. skin_ui knows nothing about H.264/Bink;
//! a decoder crate (e.g. `video`) implements `FrameSource`.
use crate::raster::Canvas;
use crate::text::TextRenderer;
use std::time::Duration;

/// A source of decoded RGBA video frames. `next_rgba` returns the current frame's pixels
/// (tightly packed RGBA8, `w*h*4` bytes) after advancing playback by `dt`, or `None` if no new
/// frame is due this tick. `finished()` is true once the clip ends (non-looping sources).
pub trait FrameSource {
    fn next_rgba(&mut self, dt: Duration) -> Option<(&[u8], u32, u32)>;
    fn finished(&self) -> bool;
}

/// Input events delivered to a scene (window coords are in canvas/skin pixels).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UiEvent {
    MouseMove { x: i32, y: i32 },
    MouseDown,
    MouseUp,
    Key(u32), // winit KeyCode discriminant is mapped in window.rs; scenes match on constants
    Close,
}

/// What a scene asks the driver to do next.
pub enum SceneCmd {
    Continue,
    Redraw,
    Switch(Box<dyn Scene>),
    Quit,
}

/// Per-call context handed to scenes (side-effect capabilities without owning them).
pub struct SceneCtx<'a> {
    pub sound: &'a dyn crate::audio::SoundPlayer,
    pub text: &'a TextRenderer,
}

/// A full-window unit of the UI. Each scene renders an owned `Canvas` (window-sized); the driver
/// presents it through the existing wgpu path. Scenes own their own sub-state (e.g. the menu's
/// screen stack), so the driver stays a thin pump.
pub trait Scene {
    fn tick(&mut self, _dt: Duration, _ctx: &mut SceneCtx) -> SceneCmd {
        SceneCmd::Continue
    }
    fn on_event(&mut self, _ev: UiEvent, _ctx: &mut SceneCtx) -> SceneCmd {
        SceneCmd::Continue
    }
    fn render(&mut self, ctx: &mut SceneCtx) -> Canvas;
}

/// A looping/one-shot video decoration bound to a region. Holds a `FrameSource`, keeps the latest
/// frame in a region-sized ARGB scratch `Canvas` (nearest-scaled), and composites it into a target.
pub struct VideoWidget {
    source: Box<dyn FrameSource>,
    region: (i32, i32, i32, i32), // x0,y0,x1,y1
    scratch: Canvas,
}
impl VideoWidget {
    pub fn new(source: Box<dyn FrameSource>, region: (i32, i32, i32, i32)) -> Self {
        let (w, h) = (
            (region.2 - region.0).max(1) as u32,
            (region.3 - region.1).max(1) as u32,
        );
        Self {
            source,
            region,
            scratch: Canvas::new(w, h),
        }
    }
    /// Pull the next frame (if due) and nearest-scale it into the region-sized scratch canvas.
    pub fn tick(&mut self, dt: Duration) {
        let (rw, rh) = (self.scratch.w, self.scratch.h);
        if let Some((buf, fw, fh)) = self.source.next_rgba(dt) {
            for y in 0..rh {
                for x in 0..rw {
                    let sx = (x * fw / rw).min(fw - 1);
                    let sy = (y * fh / rh).min(fh - 1);
                    let i = ((sy * fw + sx) * 4) as usize;
                    let (r, g, b, a) = (buf[i], buf[i + 1], buf[i + 2], buf[i + 3]);
                    let argb = (a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32;
                    self.scratch.px[(y * rw + x) as usize] = argb;
                }
            }
        }
    }
    pub fn finished(&self) -> bool {
        self.source.finished()
    }
    /// Blit the current frame into `dst` at the region origin (opaque).
    pub fn composite(&self, dst: &mut Canvas) {
        dst.blit_opaque(&self.scratch, self.region.0, self.region.1);
    }
}

#[cfg(test)]
mod widget_tests {
    use super::*;
    use crate::raster::Canvas;
    // A dummy 2×2 red source that yields one frame forever.
    struct Solid;
    impl FrameSource for Solid {
        fn next_rgba(&mut self, _dt: Duration) -> Option<(&[u8], u32, u32)> {
            Some((
                &[
                    255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255,
                ],
                2,
                2,
            ))
        }
        fn finished(&self) -> bool {
            false
        }
    }
    #[test]
    fn composites_scaled_frame_into_canvas() {
        let mut vw = VideoWidget::new(Box::new(Solid), (10, 10, 14, 14)); // 4×4 region
        vw.tick(Duration::from_millis(16));
        let mut c = Canvas::new(20, 20);
        vw.composite(&mut c);
        // centre of the region is red (0xFFFF0000 ARGB)
        assert_eq!(c.get(12, 12) & 0x00FFFFFF, 0x00FF0000);
        assert_eq!(c.get(12, 12) >> 24, 0xFF);
    }
}
