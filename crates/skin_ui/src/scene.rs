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
