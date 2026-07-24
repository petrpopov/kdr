//! Widgets: geometry + hotspot state machine + slideshow + text panel. Render-agnostic.
use crate::raster::Canvas;
pub type Image = Canvas;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}
impl Rect {
    pub fn new(l: i32, t: i32, r: i32, b: i32) -> Self {
        Self { l, t, r, b }
    }
    pub fn w(&self) -> i32 {
        self.r - self.l
    }
    pub fn h(&self) -> i32 {
        self.b - self.t
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.l && x < self.r && y >= self.t && y < self.b
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotspotState {
    Normal,
    Hover,
    Pressed,
    Disabled,
}

#[derive(Default)]
pub struct HotspotImages {
    pub normal: Option<Image>,
    pub selected: Option<Image>,
    pub pressed: Option<Image>,
    pub disabled: Option<Image>,
}
#[derive(Default, Clone)]
pub struct HotspotSounds {
    pub mouse_click: Option<std::path::PathBuf>,
    pub mouse_over: Option<std::path::PathBuf>,
}

pub struct Hotspot<A> {
    pub rect: Rect,
    pub images: HotspotImages,
    pub sounds: HotspotSounds,
    pub action: A,
    pub state: HotspotState,
}

/// Result of feeding an input event to a hotspot: which side effects the app must run.
#[derive(Default, PartialEq, Debug)]
pub struct HotspotFx {
    pub play_over: bool,
    pub play_click: bool,
    pub fire: bool,
    pub redraw: bool,
}

impl<A: Clone> Hotspot<A> {
    pub fn new(rect: Rect, images: HotspotImages, sounds: HotspotSounds, action: A) -> Self {
        Self {
            rect,
            images,
            sounds,
            action,
            state: HotspotState::Normal,
        }
    }
    pub fn image(&self) -> Option<&Image> {
        fn pick<'a>(o: &'a Option<Image>, f: &'a Option<Image>) -> Option<&'a Image> {
            o.as_ref().or(f.as_ref())
        }
        match self.state {
            HotspotState::Normal => self.images.normal.as_ref(),
            HotspotState::Hover => pick(&self.images.selected, &self.images.normal),
            HotspotState::Pressed => {
                pick(&self.images.pressed, &self.images.selected).or(self.images.normal.as_ref())
            }
            HotspotState::Disabled => pick(&self.images.disabled, &self.images.normal),
        }
    }
    /// Mouse moved to (x,y) with button state `down`. Returns side effects.
    pub fn on_mouse(&mut self, x: i32, y: i32, down: bool) -> HotspotFx {
        if self.state == HotspotState::Disabled {
            return HotspotFx::default();
        }
        let inside = self.rect.contains(x, y);
        let mut fx = HotspotFx::default();
        let new = match (inside, down) {
            (true, true) => HotspotState::Pressed,
            (true, false) => HotspotState::Hover,
            (false, _) => HotspotState::Normal,
        };
        if new != self.state {
            if new == HotspotState::Hover && self.state == HotspotState::Normal {
                fx.play_over = true;
            }
            fx.redraw = true;
            self.state = new;
        }
        fx
    }
    /// Button released at (x,y). Fires the action if released inside after a press.
    pub fn on_release(&mut self, x: i32, y: i32) -> HotspotFx {
        if self.state == HotspotState::Disabled {
            return HotspotFx::default();
        }
        let mut fx = HotspotFx::default();
        if self.state == HotspotState::Pressed && self.rect.contains(x, y) {
            fx.play_click = true;
            fx.fire = true;
        }
        self.state = if self.rect.contains(x, y) {
            HotspotState::Hover
        } else {
            HotspotState::Normal
        };
        fx.redraw = true;
        fx
    }
}

pub struct SlideShow {
    pub images: Vec<Image>,
    pub origin: (i32, i32),
    pub delay_secs: u64,
    pub idx: usize,
}
impl SlideShow {
    pub fn new(images: Vec<Image>, origin: (i32, i32), delay_secs: u64) -> Self {
        Self {
            images,
            origin,
            delay_secs,
            idx: 0,
        }
    }
    pub fn advance(&mut self) {
        if !self.images.is_empty() {
            self.idx = (self.idx + 1) % self.images.len();
        }
    }
    pub fn current(&self) -> Option<&Image> {
        self.images.get(self.idx)
    }
}

pub struct TextPanel {
    pub rect: Rect,
    pub lines: Vec<String>,
    pub px: f32,
    pub color: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn img(w: u32, h: u32) -> Image {
        let mut c = Canvas::new(w, h);
        c.fill(0xFF00FF00);
        c
    }
    fn hs() -> Hotspot<u8> {
        let im = HotspotImages {
            normal: Some(img(10, 10)),
            selected: Some(img(10, 10)),
            pressed: Some(img(10, 10)),
            ..Default::default()
        };
        Hotspot::new(Rect::new(0, 0, 10, 10), im, HotspotSounds::default(), 42u8)
    }
    #[test]
    fn hover_plays_over_once() {
        let mut h = hs();
        let fx = h.on_mouse(5, 5, false);
        assert!(fx.play_over && h.state == HotspotState::Hover);
        let fx2 = h.on_mouse(6, 6, false); // still hover
        assert!(!fx2.play_over);
    }
    #[test]
    fn press_then_release_inside_fires() {
        let mut h = hs();
        h.on_mouse(5, 5, false);
        h.on_mouse(5, 5, true);
        assert_eq!(h.state, HotspotState::Pressed);
        let fx = h.on_release(5, 5);
        assert!(fx.fire && fx.play_click);
    }
    #[test]
    fn release_outside_does_not_fire() {
        let mut h = hs();
        h.on_mouse(5, 5, true);
        let fx = h.on_release(50, 50);
        assert!(!fx.fire);
    }
    #[test]
    fn disabled_ignores_input() {
        let mut h = hs();
        h.state = HotspotState::Disabled;
        assert_eq!(h.on_mouse(5, 5, true), HotspotFx::default());
    }
    #[test]
    fn slideshow_cycles() {
        let mut s = SlideShow::new(vec![img(2, 2), img(2, 2)], (0, 0), 60);
        assert_eq!(s.idx, 0);
        s.advance();
        assert_eq!(s.idx, 1);
        s.advance();
        assert_eq!(s.idx, 0);
    }
}
