//! Manual smoke test for the live skinned window.
//! Run with: `cargo run -p skin_ui --example demo`
//!
//! Builds a tiny `SkinnedWindow<u8>` (a solid-color background, a triangle-shaped window
//! mask, and a single button hotspot) and drives it through the real winit + wgpu
//! event loop. Clicking the hotspot prints the action and closes the window.
use skin_ui::app::{Flow, SkinnedWindow};
use skin_ui::audio::SilentPlayer;
use skin_ui::raster::Canvas;
use skin_ui::shape::Mask;
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use skin_ui::widget::{Hotspot, HotspotImages, HotspotSounds, Rect};

fn solid(w: u32, h: u32, argb: u32) -> Canvas {
    let mut c = Canvas::new(w, h);
    c.fill(argb);
    c
}

fn main() {
    let (w, h) = (320u32, 240u32);

    // Solid dark-blue background.
    let background = solid(w, h, 0xFF10203A);

    // Triangle-shaped window mask (top-left wedge).
    let mask = Mask::from_polygon(&[(0, 0), (w as i32, 0), (0, h as i32)], w, h);

    // One button hotspot with a normal image (a bright rectangle).
    let images = HotspotImages {
        normal: Some(solid(80, 24, 0xFFCC5522)),
        ..Default::default()
    };
    let hotspot = Hotspot::new(
        Rect::new(20, 20, 100, 44),
        images,
        HotspotSounds::default(),
        7u8, // action id
    );

    let win: SkinnedWindow<u8> = SkinnedWindow {
        background,
        mask,
        title: "skin_ui demo".into(),
        start_sound: None,
        slideshow: None,
        tips: None,
        labels: vec![],
        hotspots: vec![hotspot],
        icon_png: None,
    };

    skin_ui::window::run(
        win,
        TextRenderer::from_bytes(BUNDLED_FONT),
        SilentPlayer,
        |a| {
            println!("action {a}");
            Flow::Close
        },
    )
    .expect("demo window");
}
