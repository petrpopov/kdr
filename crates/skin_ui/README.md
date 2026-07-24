# skin_ui — reusable cross-platform skinned shaped-window toolkit

A small, self-contained toolkit for building **skinned, non-rectangular ("shaped") windows** driven
by image assets + hotspots — the kind of UI old MiST Land launchers/tools use. It is a CPU
compositor (ARGB software blitter) whose frames are presented through a transparent borderless
**winit + wgpu** window (a composite `alpha_mode` makes the OS honour per-pixel alpha, so the skin
is truly shaped — softbuffer was dropped because its macOS backend ignores alpha). A polygon **mask**
gives the window its silhouette and its hit-testing. Portable Rust that is safe throughout except for
**one small `#[cfg(target_os = "macos")]` `unsafe` block** that sets the Dock icon via AppKit
(`objc2`); the compositor, widgets, and the winit + wgpu presentation are all safe (`#![forbid(unsafe_code)]`
is enforced in the audio-free build; wgpu's safe surface API means the live window otherwise needs none).

Built as the shared foundation for the KDR port's `StartUp.exe` reimplementation
(`crates/startup/`), but deliberately **generic** — it knows nothing about launchers, `profile.lsf`,
or the game. See "Designed reusable" below.

## Module layout

| Module | Role |
|---|---|
| `raster` | `Canvas` (ARGB `Vec<u32>`) + `blit_opaque` / `blit_alpha` (source-over) + `fill`/`get` |
| `shape` | `point_in_polygon`, `bbox`, and `Mask` (rasterized polygon → per-pixel `contains`, the window silhouette + hit-test) |
| `tga` | uncompressed TGA decode (24 / 32 bpp, type 2) → `Canvas` |
| `text` | `TextRenderer` (fontdue) — `draw_str`, `measure`, `wrap` (word-wrap); ships a bundled DejaVu Sans (`BUNDLED_FONT`) |
| `audio` | `SoundPlayer` seam (trait) + `SilentPlayer` (no-op) + `CpalSoundPlayer` (cpal output + symphonia WAV/OGG decode + a tiny mixer); `decode_wav` helper |
| `widget` | `Rect`, `Hotspot<A>` (a Normal/Hover/Pressed/Disabled state machine returning `HotspotFx` side effects), `SlideShow`, `TextPanel` |
| `app` | `SkinnedWindow<A>` — owns the skin data and does the deterministic `render()` compositor (pure, unit-tested) |
| `window` | `run(...)` — the live winit event loop: input → hotspot transitions → sound effects → `on_action` → present `render()` |

`examples/demo.rs` is a runnable standalone demo (`cargo run -p skin_ui --example demo`).

## Public API sketch

```rust
// The skin: owns background/mask/hotspots/slideshow/tips; A = your action type.
pub struct SkinnedWindow<A> {
    pub background: Canvas,
    pub mask: Mask,
    pub title: String,
    pub start_sound: Option<PathBuf>,
    pub slideshow: Option<SlideShow>,
    pub tips: Option<TextPanel>,
    pub hotspots: Vec<Hotspot<A>>,
}
impl<A: Clone> SkinnedWindow<A> {
    // Deterministic compositor: bg → slideshow → hotspots → tips, all clipped to the mask.
    // Pure; returns a fresh Canvas. This is what the visual gate / offscreen tests render.
    pub fn render(&self, text: &TextRenderer) -> Canvas;
}

// A clickable region with per-state images + sounds + your action payload.
pub struct Hotspot<A> { pub rect: Rect, /* images, sounds, */ pub action: A, /* state */ }
impl<A: Clone> Hotspot<A> {
    pub fn on_mouse(&mut self, x: i32, y: i32, down: bool) -> HotspotFx; // hover/press transitions
    pub fn on_release(&mut self, x: i32, y: i32) -> HotspotFx;           // fires the action if inside
}

// Audio is a seam, not a hard dependency — swap in any backend (or SilentPlayer for headless).
pub trait SoundPlayer {
    fn play_oneshot(&self, path: &Path);
    fn play_hover(&self, path: &Path) { self.play_oneshot(path) }
}

// Drive it live: winit loop until an action returns Flow::Close (or the OS closes the window).
pub fn run<A: Clone, S: SoundPlayer, F: FnMut(A) -> Flow>(
    win: SkinnedWindow<A>, text: TextRenderer, sound: S, on_action: F,
);
```

The split is the point: `SkinnedWindow::render()` is a **pure** function (deterministic, no I/O, no
window) so it can be rendered offscreen and diffed pixel-for-pixel in tests; `window::run` is the thin
live glue. Audio is behind the `SoundPlayer` trait so headless tests use `SilentPlayer` and consumers
can pick any backend. The action type `A` is generic, so the toolkit carries no app semantics.

## Designed reusable — second consumer earmarked

This toolkit was factored out precisely so it is **not** launcher-specific. The intended **second
consumer** is a future **`poweroflawenc`-style in-game journal window** for the `kdgame` port: the
same shaped-window + hotspot + skinned-asset pattern (a non-rectangular framed panel with clickable
regions over image assets), just fed a different skin. Keeping `skin_ui` free of any `startup` /
`profile.lsf` / registry knowledge is a deliberate constraint that keeps that second use cheap — a new
consumer supplies its own `Canvas`/`Mask`/`Hotspot<A>` set and reuses `render()` + `run()` unchanged.

## Tests

`cargo test -p skin_ui` — 20 tests, hermetic (raster blits, polygon-mask clip + point-in-polygon, TGA
decode, text wrap, hotspot state machine, slideshow cycle, mask-clipped `render()`), plus a couple of
env-gated audio checks (`decodes_real_wav` against a real Launcher WAV when the drive is mounted). One
`#[ignore]`d test opens a live cpal device (`opens_device`) — it stays ignored in CI (no audio device
assumption).
