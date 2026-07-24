# kdgame Milestone 1 — "boot → intro films → main menu" Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A runnable cross-platform `kdr` binary that reproduces the original kdgame.exe boot flow — single-instance guard → `system.cfg` load → winit/wgpu window → intro films (`pub_logo→mist_logo→intro`, skippable, honouring `-nointro`/`-nofilms`) → the real data-driven main menu (`interface/MainMenu.txt`) with buttons, looping video decorations and tip-of-the-day — plus native and custom launch flags. Gameplay is deferred (the `game` button stops at "would load h_house").

**Architecture:** `kdgame` becomes a **library crate** (platform-free `core` + a `shell` on `skin_ui`); the existing `crates/game` (`kdr` binary, which `startup` launches as the kdgame.exe replacement) becomes a thin `kdgame::run()`. `skin_ui` grows a generic **Scene** driver (each scene renders an 800×600 `Canvas`, presented through the existing wgpu transparent path) plus a `VideoWidget`/`FrameSource` seam. A new `crates/video` decodes offline-transcoded H.264/MP4 (ffmpeg is a **dev-time** transcode tool only, never shipped/linked) behind that seam. See spec `docs/superpowers/specs/2026-07-24-kdgame-boot-menu-milestone-design.md` and recon `crates/kdgame/recon/RECON.md`.

**Tech Stack:** Rust (edition 2021, workspace), `winit` 0.30 + `wgpu` 22 (via `skin_ui`), `openh264` + `symphonia` (video/audio decode), `fs2` (single-instance lock). Core is `#![forbid(unsafe_code)]`, tested natively on macOS with no GPU/window deps.

---

## File Structure

```
crates/kdgame/                         # NEW library crate ("kdgame" = the game host logic)
  Cargo.toml                           #   lib; deps: skin_ui, video, mll_fs, muffle (+ fs2)
  src/lib.rs                           #   pub mod core/shell; pub fn run() -> i32
  src/core/mod.rs                      #   pub mod cli/config/menu/boot  (#![forbid(unsafe_code)] scope)
  src/core/cli.rs                      #   argv → LaunchOptions
  src/core/config.rs                   #   system.cfg dotted-key registry (+ defaults + typed getters)
  src/core/menu.rs                     #   TSV Screen/Widget model + parser
  src/core/boot.rs                     #   boot plan (film queue + route) + MenuAction transitions
  src/shell/mod.rs                     #   pub mod instance/scenes/app
  src/shell/instance.rs                #   single-instance lock (fs2)
  src/shell/scenes.rs                  #   FilmScene + MenuScene (impl skin_ui::Scene)
  src/shell/app.rs                     #   build initial scene from BootPlan+config → run_scenes
  recon/RECON.md                       #   (already committed)
  oracle/portmap.json                  #   recon fns → Rust symbols → verification
  oracle/KNOWN_DIVERGENCES.md
  oracle/CAPTURE.md                    #   deferred visual-gate recipe
  tests/menu_golden.rs                 #   golden TSV parse of shipped MainMenu/Options/System/Credits
  tests/config_golden.rs               #   golden system.cfg parse
  tests/boot_fsm.rs                    #   CLI + boot plan + menu-transition units
  tests/build_smoke.rs                 #   headless wiring against real Scripts/interface dir
  tests/visual_gate.rs                 #   deferred (skips w/o reference)
  README.md

crates/video/                          # NEW crate — VideoSource behind skin_ui::FrameSource
  Cargo.toml                           #   deps: skin_ui (for FrameSource trait), symphonia, openh264
  src/lib.rs                           #   pub use; Frame/AudioChunk; re-export backends
  src/openh264_source.rs               #   Openh264Source: skin_ui::FrameSource (+ audio())
  tests/decode_smoke.rs                #   tolerant decode vs ffmpeg reference (env-gated)

crates/skin_ui/src/scene.rs            # NEW — Scene trait, UiEvent, SceneCmd, SceneCtx, FrameSource, VideoWidget
crates/skin_ui/src/window.rs           # MODIFY — extract Gfx::new(); add run_scenes()
crates/skin_ui/src/lib.rs              # MODIFY — pub mod scene

crates/game/Cargo.toml                 # MODIFY — depend on kdgame (keep binary name `kdr`)
crates/game/src/main.rs                # MODIFY — fn main() { std::process::exit(kdgame::run()); }

tools/transcode_videos.sh              # NEW — offline ffmpeg .bik → .mp4 (dev tool; assets not committed)
```

**Golden test data note:** the shipped screen/config files live under
`/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_scripts/Scripts/interface/` and the game
dir. Tests read them via an env-gated path constant and **skip cleanly** when the drive is absent
(mirrors the other crates' real-data tests). Never commit game assets.

---

## Phase 0 — Scaffolding

### Task 0.1: Create the `kdgame` library crate skeleton

**Files:**
- Create: `crates/kdgame/Cargo.toml`
- Create: `crates/kdgame/src/lib.rs`
- Create: `crates/kdgame/src/core/mod.rs`

- [ ] **Step 1: Write `crates/kdgame/Cargo.toml`**

```toml
[package]
name = "kdgame"
version.workspace = true
edition.workspace = true
license.workspace = true
repository.workspace = true
description = "KDR — cross-platform reimplementation of kdgame.exe (the engine host); Milestone 1: boot → main menu"

[dependencies]
skin_ui = { path = "../skin_ui" }
video = { path = "../video" }
mll_fs = { path = "../mll_fs" }
muffle = { path = "../muffle" }
fs2 = "0.4"

[dev-dependencies]
# (real-data golden tests read from the game dir; no extra deps)
```

- [ ] **Step 2: Write `crates/kdgame/src/lib.rs`**

```rust
//! kdgame — the KDR/ВЗ:ПИ 1.64 engine host, ported cross-platform.
//! Milestone 1: boot → intro films → main menu. See
//! docs/superpowers/specs/2026-07-24-kdgame-boot-menu-milestone-design.md.

pub mod core;
pub mod shell;

/// Process entry: parse argv, load config, guard single-instance, run the boot→menu flow.
/// Returns a process exit code. (Populated in Phase 7; a stub for now so the crate builds.)
pub fn run() -> i32 {
    0
}
```

- [ ] **Step 3: Write `crates/kdgame/src/core/mod.rs`**

```rust
//! Platform-free game-host logic — no windowing, GPU, or codec deps. Oracle-tested on macOS.
#![forbid(unsafe_code)]

pub mod boot;
pub mod cli;
pub mod config;
pub mod menu;
```

- [ ] **Step 4: Create empty module files so the crate compiles**

Create `crates/kdgame/src/core/cli.rs`, `config.rs`, `menu.rs`, `boot.rs` each containing only a
line comment (filled by later tasks), and `crates/kdgame/src/shell/mod.rs`:

```rust
//! OS/present layer — builds on skin_ui. (Filled in Phase 7.)
pub mod app;
pub mod instance;
pub mod scenes;
```

Create `crates/kdgame/src/shell/app.rs`, `instance.rs`, `scenes.rs` as empty stubs (line comment).

- [ ] **Step 5: Verify it does NOT build yet (video crate missing)**

Run: `cargo build -p kdgame`
Expected: FAIL — `video` path dependency doesn't exist. That is fixed in Task 0.2; proceed.

### Task 0.2: Create the `video` crate skeleton + `skin_ui::FrameSource`

**Files:**
- Create: `crates/video/Cargo.toml`, `crates/video/src/lib.rs`
- Create: `crates/skin_ui/src/scene.rs` (the `FrameSource` trait lives here so skin_ui stays codec-free)
- Modify: `crates/skin_ui/src/lib.rs`

- [ ] **Step 1: Add `FrameSource` + video-less scene primitives to `crates/skin_ui/src/scene.rs`**

```rust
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
```

- [ ] **Step 2: Register the module in `crates/skin_ui/src/lib.rs`**

Add `pub mod scene;` after `pub mod raster;`.

- [ ] **Step 3: Write `crates/video/Cargo.toml`**

```toml
[package]
name = "video"
version.workspace = true
edition.workspace = true
license.workspace = true
repository.workspace = true
description = "KDR — cross-platform video playback (offline-transcoded H.264/MP4) behind skin_ui::FrameSource"

[dependencies]
skin_ui = { path = "../skin_ui" }
symphonia = { workspace = true, features = ["isomp4", "aac"] }
openh264 = "0.6"

[dev-dependencies]
```

- [ ] **Step 4: Write `crates/video/src/lib.rs` (stub the backend module)**

```rust
//! Video playback: demux MP4 (symphonia) + decode H.264 (openh264), presented via
//! `skin_ui::FrameSource`. ffmpeg is used OFFLINE (tools/transcode_videos.sh) to make the .mp4s;
//! it is never a dependency here.
pub mod openh264_source;
pub use openh264_source::Openh264Source;
```

- [ ] **Step 5: Stub `crates/video/src/openh264_source.rs` so the crate builds**

```rust
//! (Filled in Phase 6.) Placeholder that satisfies the module path.
```

- [ ] **Step 6: Verify the workspace builds**

Run: `cargo build -p skin_ui -p video -p kdgame`
Expected: PASS (all three compile; `run()` returns 0, scene module present, video crate empty backend).

- [ ] **Step 7: Commit**

```bash
git add crates/kdgame crates/video crates/skin_ui/src/scene.rs crates/skin_ui/src/lib.rs
git commit -m "feat(kdgame): scaffold kdgame lib + video crate + skin_ui Scene/FrameSource"
```

---

## Phase 1 — Core: CLI parser (`core::cli`)

### Task 1.1: `LaunchOptions` + argv parser

**Files:**
- Modify: `crates/kdgame/src/core/cli.rs`
- Test: in-file `#[cfg(test)]`

- [ ] **Step 1: Write the failing test** (put at the bottom of `cli.rs`)

```rust
#[cfg(test)]
mod tests {
    use super::*;
    fn parse(args: &[&str]) -> LaunchOptions {
        LaunchOptions::from_args(args.iter().map(|s| s.to_string()))
    }
    #[test]
    fn defaults_are_empty() {
        let o = parse(&[]);
        assert!(!o.no_intro && !o.no_films && !o.console);
        assert_eq!(o.fullscreen, None);
        assert_eq!(o.level, None);
        assert_eq!(o.load, None);
        assert_eq!(o.config, None);
    }
    #[test]
    fn native_flags() {
        let o = parse(&["-nointro", "-nofilms", "-fs"]);
        assert!(o.no_intro && o.no_films);
        assert_eq!(o.fullscreen, Some(true));
    }
    #[test]
    fn windowed_overrides_fs_to_false() {
        assert_eq!(parse(&["-windowed"]).fullscreen, Some(false));
    }
    #[test]
    fn value_flags_take_next_token() {
        let o = parse(&["-level", "h_house", "-load", "save3", "-config", "dev"]);
        assert_eq!(o.level.as_deref(), Some("h_house"));
        assert_eq!(o.load.as_deref(), Some("save3"));
        assert_eq!(o.config.as_deref(), Some("dev"));
    }
    #[test]
    fn value_flag_without_value_is_none() {
        assert_eq!(parse(&["-level"]).level, None);
    }
    #[test]
    fn console_flag() {
        assert!(parse(&["-console"]).console);
    }
    #[test]
    fn unknown_flags_ignored() {
        let o = parse(&["-nointro", "--weird", "junk"]);
        assert!(o.no_intro);
    }
}
```

- [ ] **Step 2: Run to verify it fails**

Run: `cargo test -p kdgame cli:: -- --nocapture`
Expected: FAIL — `LaunchOptions` undefined.

- [ ] **Step 3: Write the implementation** (top of `cli.rs`)

```rust
//! Command-line parsing → `LaunchOptions`. Faithful to kdgame.exe's `sub_43D2D0(flag)` "is-present"
//! semantics for `-nointro`/`-nofilms`/`-fs`; value flags (`-level`/`-load`/`-config`) take the next
//! token. Adds custom `-windowed`/`-console`. Unknown args are ignored.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaunchOptions {
    pub no_intro: bool,
    pub no_films: bool,
    pub fullscreen: Option<bool>, // -fs → Some(true), -windowed → Some(false), else None (use cfg)
    pub level: Option<String>,
    pub load: Option<String>,
    pub config: Option<String>,
    pub console: bool,
}

impl LaunchOptions {
    /// Parse from an iterator of argument strings (excluding argv[0]).
    pub fn from_args<I: IntoIterator<Item = String>>(args: I) -> Self {
        let args: Vec<String> = args.into_iter().collect();
        let mut o = LaunchOptions::default();
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "-nointro" => o.no_intro = true,
                "-nofilms" => o.no_films = true,
                "-fs" => o.fullscreen = Some(true),
                "-windowed" => o.fullscreen = Some(false),
                "-console" => o.console = true,
                "-level" => o.level = args.get(i + 1).cloned().map(|_| { i += 1; args[i].clone() }),
                "-load" => o.load = args.get(i + 1).cloned().map(|_| { i += 1; args[i].clone() }),
                "-config" => o.config = args.get(i + 1).cloned().map(|_| { i += 1; args[i].clone() }),
                _ => {}
            }
            i += 1;
        }
        o
    }

    /// Convenience for `main`: parse the process args (skipping argv[0]).
    pub fn from_env() -> Self {
        Self::from_args(std::env::args().skip(1))
    }
}
```

- [ ] **Step 4: Run to verify it passes**

Run: `cargo test -p kdgame cli:: -- --nocapture`
Expected: PASS (7 tests).

- [ ] **Step 5: Commit**

```bash
git add crates/kdgame/src/core/cli.rs
git commit -m "feat(kdgame): core::cli — LaunchOptions argv parser (native + custom flags)"
```

---

## Phase 2 — Core: `system.cfg` reader (`core::config`)

### Task 2.1: dotted-key registry + typed video getters + defaults

**Files:**
- Modify: `crates/kdgame/src/core/config.rs`

- [ ] **Step 1: Write the failing test** (bottom of `config.rs`)

```rust
#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &str = "\
system.video.driver 0
system.video.device 0
system.video.bpp 32
system.video.freq 60
system.video.windowed 1
system.video.triple 0
system.sound.volume 100
";
    #[test]
    fn parses_dotted_keys() {
        let c = SystemConfig::parse(SAMPLE);
        assert_eq!(c.get_int("system.video.bpp"), Some(32));
        assert_eq!(c.get_int("system.video.freq"), Some(60));
        assert_eq!(c.get_bool("system.video.windowed"), Some(true));
        assert_eq!(c.get_bool("system.video.triple"), Some(false));
    }
    #[test]
    fn typed_video_view() {
        let v = SystemConfig::parse(SAMPLE).video();
        assert_eq!(v.bpp, 32);
        assert_eq!(v.freq, 60);
        assert!(v.windowed);
        assert!(!v.triple);
    }
    #[test]
    fn missing_keys_use_defaults() {
        let v = SystemConfig::parse("").video();
        assert_eq!(v.bpp, 32); // default
        assert!(v.windowed); // default windowed
    }
    #[test]
    fn ignores_blank_and_comment_lines() {
        let c = SystemConfig::parse("\n; a comment\nsystem.video.bpp 16\n");
        assert_eq!(c.get_int("system.video.bpp"), Some(16));
    }
}
```

- [ ] **Step 2: Run to verify it fails**

Run: `cargo test -p kdgame config:: `
Expected: FAIL — `SystemConfig` undefined.

- [ ] **Step 3: Write the implementation** (top of `config.rs`)

```rust
//! Reader for `<base>/system.cfg` — the engine's dotted-key settings registry
//! (`system.video.driver/.device/.bpp/.freq/.windowed/.triple`, etc.), the same file the C++
//! `Options` reconstruction writes. Format: one `key value` per line (whitespace-separated);
//! blank lines and `;`/`#` comments ignored. Milestone 1 reads only what boot needs; missing keys
//! fall back to defaults.
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct SystemConfig {
    kv: HashMap<String, String>,
}

/// The subset of settings the boot path consumes (with defaults baked in).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoConfig {
    pub driver: i64,
    pub device: i64,
    pub bpp: i64,
    pub freq: i64,
    pub windowed: bool,
    pub triple: bool,
}
impl Default for VideoConfig {
    fn default() -> Self {
        // Faithful boot defaults: windowed 800×600 @ 32bpp (resolution is hardcoded 800×600 in
        // kdgame.exe sub_46BCE0; only mode/bpp/freq come from config).
        Self { driver: 0, device: 0, bpp: 32, freq: 0, windowed: true, triple: false }
    }
}

impl SystemConfig {
    pub fn parse(text: &str) -> Self {
        let mut kv = HashMap::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once(char::is_whitespace) {
                kv.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
        Self { kv }
    }

    /// Load from `<base>/system.cfg`; a missing/unreadable file yields an empty config (all defaults).
    pub fn load(base: &Path) -> Self {
        match std::fs::read_to_string(base.join("system.cfg")) {
            Ok(s) => Self::parse(&s),
            Err(_) => Self::default(),
        }
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.kv.get(key).map(String::as_str)
    }
    pub fn get_int(&self, key: &str) -> Option<i64> {
        self.get_str(key).and_then(|s| s.parse().ok())
    }
    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.get_int(key).map(|n| n != 0)
    }

    pub fn video(&self) -> VideoConfig {
        let d = VideoConfig::default();
        VideoConfig {
            driver: self.get_int("system.video.driver").unwrap_or(d.driver),
            device: self.get_int("system.video.device").unwrap_or(d.device),
            bpp: self.get_int("system.video.bpp").unwrap_or(d.bpp),
            freq: self.get_int("system.video.freq").unwrap_or(d.freq),
            windowed: self.get_bool("system.video.windowed").unwrap_or(d.windowed),
            triple: self.get_bool("system.video.triple").unwrap_or(d.triple),
        }
    }
}
```

- [ ] **Step 4: Run to verify it passes**

Run: `cargo test -p kdgame config:: `
Expected: PASS (4 tests).

- [ ] **Step 5: Commit**

```bash
git add crates/kdgame/src/core/config.rs
git commit -m "feat(kdgame): core::config — system.cfg dotted-key reader + video defaults"
```

> **Note on the exact grammar:** the assumed `key value` line format matches the C++ `Options`
> reconstruction's key/value scheme. During Phase 8, cross-check against a real `system.cfg`
> (generate one by running the original Options once, or hand-author from the known keys) and record
> any grammar divergence in `oracle/KNOWN_DIVERGENCES.md`. The `config_golden.rs` test (Task 8.x)
> gates this against real data.

---

## Phase 3 — Core: menu TSV model + parser (`core::menu`)

### Task 3.1: `Screen`/`Widget` model + tab-table parser

**Files:**
- Modify: `crates/kdgame/src/core/menu.rs`

- [ ] **Step 1: Write the failing test** (bottom of `menu.rs`)

```rust
#[cfg(test)]
mod tests {
    use super::*;
    // A minimal MainMenu-shaped table: header row + background row + one button + one video widget.
    const TSV: &str = "\
name\ttype\tregion\timage\ttip\tbutton_image_normal\tbutton_image_selected\tbutton_image_pushed\tbutton_sound_normal\tbutton_sound_selected\tbutton_sound_pushed
\t\t0,0,800,600\tpictures/interface/MainMenu/interface.tga\t\t\t\t\t\t\t
game\tbutton\t644,229,762,261\t\tmm_tip_game\tpictures/interface/MainMenu/game.tga\tpictures/interface/MainMenu/game_touch.tga\tpictures/interface/MainMenu/game_puch.tga\tmainmenu_button_normal\tmainmenu_button_selected\tmainmenu_button_pushed
rain\twidget\t172,120,626,553\tbinks-kdr/rain.bik\t\t\t\t\t\t\t
";
    #[test]
    fn parses_background_row() {
        let s = Screen::parse(TSV).unwrap();
        assert_eq!(s.region, Region { x0: 0, y0: 0, x1: 800, y1: 600 });
        assert_eq!(s.background.as_deref(), Some("pictures/interface/MainMenu/interface.tga"));
    }
    #[test]
    fn parses_button_widget() {
        let s = Screen::parse(TSV).unwrap();
        let g = s.widget("game").unwrap();
        assert_eq!(g.region, Region { x0: 644, y0: 229, x1: 762, y1: 261 });
        assert_eq!(g.tip.as_deref(), Some("mm_tip_game"));
        match &g.kind {
            WidgetKind::Button { images, sounds } => {
                assert_eq!(images[0], "pictures/interface/MainMenu/game.tga");
                assert_eq!(images[1], "pictures/interface/MainMenu/game_touch.tga");
                assert_eq!(images[2], "pictures/interface/MainMenu/game_puch.tga");
                assert_eq!(sounds[0], "mainmenu_button_normal");
            }
            other => panic!("expected Button, got {other:?}"),
        }
    }
    #[test]
    fn video_widget_detected_by_bik_or_mp4_image() {
        let s = Screen::parse(TSV).unwrap();
        match &s.widget("rain").unwrap().kind {
            WidgetKind::Video { clip, looping } => {
                assert_eq!(clip, "binks-kdr/rain.bik");
                assert!(*looping);
            }
            other => panic!("expected Video, got {other:?}"),
        }
    }
    #[test]
    fn missing_columns_tolerated() {
        // A header with only name/type/region still parses (image etc. absent).
        let t = "name\ttype\tregion\nx\tbutton\t1,2,3,4\n";
        let s = Screen::parse(t).unwrap();
        assert_eq!(s.widget("x").unwrap().region, Region { x0: 1, y0: 2, x1: 3, y1: 4 });
    }
}
```

- [ ] **Step 2: Run to verify it fails**

Run: `cargo test -p kdgame menu:: `
Expected: FAIL — `Screen`/`Region`/`WidgetKind` undefined.

- [ ] **Step 3: Write the implementation** (top of `menu.rs`)

```rust
//! Parser + model for the engine's tab-separated menu/screen tables
//! (`Data_unpacked/kdr_scripts/Scripts/interface/*.txt`): a header row of column names, then one
//! row per widget keyed by `name`. Column access is by header name so unknown/reordered columns are
//! tolerated. This is platform-free DATA; the shell (Phase 7) maps it onto skin_ui widgets.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Region {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}
impl Region {
    fn parse(s: &str) -> Option<Region> {
        let n: Vec<i32> = s.split(',').filter_map(|p| p.trim().parse().ok()).collect();
        if n.len() == 4 {
            Some(Region { x0: n[0], y0: n[1], x1: n[2], y1: n[3] })
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum WidgetKind {
    Button { images: [String; 3], sounds: [String; 3] }, // normal/selected/pushed
    Image { image: String },
    Video { clip: String, looping: bool },
    Static { states: u32, images: Vec<String>, sound: Option<String> }, // checkbox
    Slider { track: String, step: Option<f32> },
    Link { image: String, target: String },
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    pub name: String,
    pub kind: WidgetKind,
    pub region: Region,
    pub tip: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub region: Region,
    pub background: Option<String>,
    pub widgets: Vec<Widget>,
}

#[derive(Debug, PartialEq)]
pub struct ParseError(pub String);

fn is_video(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.ends_with(".bik") || p.ends_with(".mp4")
}

impl Screen {
    pub fn parse(text: &str) -> Result<Screen, ParseError> {
        let mut lines = text.lines().filter(|l| !l.trim().is_empty());
        let header = lines.next().ok_or_else(|| ParseError("empty table".into()))?;
        let cols: Vec<&str> = header.split('\t').map(|c| c.trim()).collect();
        let idx = |name: &str| cols.iter().position(|c| *c == name);
        let col = |row: &[&str], name: &str| -> Option<String> {
            idx(name).and_then(|i| row.get(i)).map(|s| s.trim()).filter(|s| !s.is_empty()).map(String::from)
        };

        let mut screen = Screen { region: Region::default(), background: None, widgets: Vec::new() };
        for line in lines {
            let row: Vec<&str> = line.split('\t').collect();
            let name = col(&row, "name");
            let ty = col(&row, "type");
            let region = col(&row, "region").and_then(|r| Region::parse(&r)).unwrap_or_default();
            let image = col(&row, "image");

            // The header/background row has no name and no type.
            if name.is_none() && ty.is_none() {
                screen.region = region;
                screen.background = image;
                continue;
            }
            let name = name.unwrap_or_default();
            let tip = col(&row, "tip");
            let kind = match ty.as_deref() {
                Some("button") => WidgetKind::Button {
                    images: [
                        col(&row, "button_image_normal").unwrap_or_default(),
                        col(&row, "button_image_selected").unwrap_or_default(),
                        col(&row, "button_image_pushed").unwrap_or_default(),
                    ],
                    sounds: [
                        col(&row, "button_sound_normal").unwrap_or_default(),
                        col(&row, "button_sound_selected").unwrap_or_default(),
                        col(&row, "button_sound_pushed").unwrap_or_default(),
                    ],
                },
                Some("widget") => match image {
                    Some(img) if is_video(&img) => WidgetKind::Video { clip: img, looping: true },
                    Some(img) => match col(&row, "link") {
                        Some(target) => WidgetKind::Link { image: img, target },
                        None => WidgetKind::Image { image: img },
                    },
                    None => WidgetKind::Unknown,
                },
                Some("static") => WidgetKind::Static {
                    states: col(&row, "static_states").and_then(|s| s.parse().ok()).unwrap_or(2),
                    images: ["static_image0", "static_image1"]
                        .iter()
                        .filter_map(|c| col(&row, c))
                        .collect(),
                    sound: col(&row, "static_sound_click"),
                },
                Some("slider") => WidgetKind::Slider {
                    track: image.unwrap_or_default(),
                    step: col(&row, "slide_step").and_then(|s| s.parse().ok()),
                },
                _ => WidgetKind::Unknown,
            };
            screen.widgets.push(Widget { name, kind, region, tip });
        }
        Ok(screen)
    }

    pub fn widget(&self, name: &str) -> Option<&Widget> {
        self.widgets.iter().find(|w| w.name == name)
    }
}
```

- [ ] **Step 4: Run to verify it passes**

Run: `cargo test -p kdgame menu:: `
Expected: PASS (4 tests).

- [ ] **Step 5: Commit**

```bash
git add crates/kdgame/src/core/menu.rs
git commit -m "feat(kdgame): core::menu — tab-separated Screen/Widget table parser"
```

---

## Phase 4 — Core: boot plan + menu transitions (`core::boot`)

### Task 4.1: `BootPlan` (film queue + route) and `MenuAction` transitions

**Files:**
- Modify: `crates/kdgame/src/core/boot.rs`

- [ ] **Step 1: Write the failing test** (bottom of `boot.rs`)

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::cli::LaunchOptions;
    fn opts() -> LaunchOptions { LaunchOptions::default() }

    #[test]
    fn films_play_in_faithful_order_by_default() {
        let p = BootPlan::from(&opts());
        assert_eq!(p.films, vec!["pub_logo", "mist_logo", "intro"]);
    }
    #[test]
    fn nointro_skips_films() {
        let mut o = opts();
        o.no_intro = true;
        assert!(BootPlan::from(&o).films.is_empty());
    }
    #[test]
    fn nofilms_skips_films() {
        let mut o = opts();
        o.no_films = true;
        assert!(BootPlan::from(&o).films.is_empty());
    }
    #[test]
    fn level_or_load_routes_into_game() {
        let mut o = opts();
        o.level = Some("h_house".into());
        assert_eq!(BootPlan::from(&o).route, Route::IntoGame);
        let mut o2 = opts();
        o2.load = Some("s1".into());
        assert_eq!(BootPlan::from(&o2).route, Route::IntoGame);
    }
    #[test]
    fn default_routes_to_menu() {
        assert_eq!(BootPlan::from(&opts()).route, Route::MainMenu);
    }
    #[test]
    fn menu_actions_transition() {
        assert_eq!(next_menu("MainMenu", MenuAction::Options), Transition::Push("OptionsMenu"));
        assert_eq!(next_menu("MainMenu", MenuAction::Credits), Transition::Push("CreditsMenu"));
        assert_eq!(next_menu("OptionsMenu", MenuAction::Back), Transition::Pop);
        assert_eq!(next_menu("MainMenu", MenuAction::Exit), Transition::Quit);
        assert_eq!(next_menu("MainMenu", MenuAction::NewGame), Transition::IntoGame);
    }
}
```

- [ ] **Step 2: Run to verify it fails**

Run: `cargo test -p kdgame boot:: `
Expected: FAIL — `BootPlan`/`Route`/`MenuAction`/`next_menu` undefined.

- [ ] **Step 3: Write the implementation** (top of `boot.rs`)

```rust
//! The boot plan and menu-transition rules — pure logic mirroring kdgame.exe's boot branching
//! (sub_46B020: play [pub_logo, mist_logo, intro] unless -nointro/-nofilms; then if -level/-load →
//! into game else → main menu). Kept side-effect-free so it is unit- and oracle-testable.
use crate::core::cli::LaunchOptions;

/// Faithful film sequence (logical names; the shell maps name → transcoded .mp4 file).
pub const FILM_SEQUENCE: [&str; 3] = ["pub_logo", "mist_logo", "intro"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    MainMenu,
    IntoGame,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BootPlan {
    pub films: Vec<&'static str>,
    pub route: Route,
}

impl BootPlan {
    pub fn from(o: &LaunchOptions) -> BootPlan {
        let films = if o.no_intro || o.no_films {
            Vec::new()
        } else {
            FILM_SEQUENCE.to_vec()
        };
        let route = if o.level.is_some() || o.load.is_some() {
            Route::IntoGame
        } else {
            Route::MainMenu
        };
        BootPlan { films, route }
    }
}

/// Actions a menu button can fire (bound by widget `name` in the shell).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    NewGame,
    Options,
    Cinematic,
    Credits,
    Exit,
    Back,
}

/// What the menu scene does with an action given the currently-active screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transition {
    Push(&'static str), // push a sub-screen by interface-file base name
    Pop,
    IntoGame,
    Quit,
    None,
}

/// Milestone-1 menu graph. `NewGame` routes into the game (a stub in the shell for now).
pub fn next_menu(_current: &str, action: MenuAction) -> Transition {
    match action {
        MenuAction::NewGame => Transition::IntoGame,
        MenuAction::Options => Transition::Push("OptionsMenu"),
        MenuAction::Cinematic => Transition::Push("VideoMenu"),
        MenuAction::Credits => Transition::Push("CreditsMenu"),
        MenuAction::Exit => Transition::Quit,
        MenuAction::Back => Transition::Pop,
    }
}
```

- [ ] **Step 4: Run to verify it passes**

Run: `cargo test -p kdgame boot:: `
Expected: PASS (6 tests).

- [ ] **Step 5: Verify the whole core builds clean & the workspace is green**

Run: `cargo test -p kdgame && cargo clippy -p kdgame --all-targets -- -D warnings`
Expected: PASS (all core unit tests; no clippy warnings).

- [ ] **Step 6: Commit**

```bash
git add crates/kdgame/src/core/boot.rs
git commit -m "feat(kdgame): core::boot — boot plan (film queue + route) + menu transitions"
```

---

## Phase 5 — skin_ui: generic Scene driver (`run_scenes`)

The existing `skin_ui::window::run()` presents ONE static `SkinnedWindow`. Boot→films→menu needs a
driver that pumps a swappable `Scene` (each renders an owned window-sized `Canvas`, presented through
the SAME wgpu path). We extract the wgpu setup so both share it, then add `run_scenes`.

### Task 5.1: Extract `create_gfx()` from `Driver::resumed`

**Files:**
- Modify: `crates/skin_ui/src/window.rs`

- [ ] **Step 1: Extract a free function**

In `window.rs`, move the body of `Driver::resumed` that builds the wgpu objects (everything from
`let instance = wgpu::Instance::default();` through constructing `Gfx { ... }`) into a new free
function, parameterised by the texture size:

```rust
/// Build all persistent wgpu state for a window whose presentation texture is `tex_w × tex_h`.
/// (Extracted verbatim from the original `Driver::resumed`; the only change is that `w`/`h` become
/// the `tex_w`/`tex_h` parameters and it `return`s the `Gfx` instead of storing it.)
fn create_gfx(window: std::sync::Arc<Window>, tex_w: u32, tex_h: u32) -> Gfx {
    // ... (moved body; uses tex_w/tex_h where the old code used self.win.background.{w,h}) ...
}
```

- [ ] **Step 2: Call it from `Driver::resumed`**

Replace the moved block in `Driver::resumed` with:

```rust
let (w, h) = (self.win.background.w, self.win.background.h);
let icon = self.win.icon_png.as_deref().and_then(decode_icon);
let attrs = Window::default_attributes()
    .with_decorations(false)
    .with_transparent(true)
    .with_resizable(false)
    .with_title(self.win.title.clone())
    .with_window_icon(icon)
    .with_inner_size(winit::dpi::PhysicalSize::new(w, h));
let window = std::sync::Arc::new(el.create_window(attrs).expect("window"));
#[cfg(target_os = "macos")]
if let Some(png) = self.win.icon_png.as_deref() {
    set_macos_dock_icon(png);
}
self.gfx = Some(create_gfx(window, w, h));
if !self.started {
    self.started = true;
    if let Some(p) = &self.win.start_sound {
        self.sound.play_oneshot(p);
    }
}
```

- [ ] **Step 3: Verify unchanged behaviour**

Run: `cargo build -p skin_ui && cargo run -p startup` (if the game dir is present)
Expected: the launcher window still opens exactly as before (this is a pure refactor).
If the drive is absent, `cargo build -p skin_ui` PASS is sufficient.

- [ ] **Step 4: Commit**

```bash
git add crates/skin_ui/src/window.rs
git commit -m "refactor(skin_ui): extract create_gfx() from Driver::resumed (no behaviour change)"
```

### Task 5.2: Add `run_scenes()` + `SceneDriver`

**Files:**
- Modify: `crates/skin_ui/src/window.rs`

- [ ] **Step 1: Add the scene driver + entry point** (append to `window.rs`)

```rust
use crate::scene::{Scene, SceneCmd, SceneCtx, UiEvent};

/// Run a swappable-`Scene` UI in a `size`-pixel transparent window until a scene returns
/// `SceneCmd::Quit` (or the OS closes it). Presents each `scene.render()` through the same wgpu path
/// as `run`. Uses `ControlFlow::Poll` + a per-frame `tick(dt)` so scenes can animate (video/menus).
pub fn run_scenes<S: SoundPlayer>(
    initial: Box<dyn Scene>,
    text: TextRenderer,
    sound: S,
    size: (u32, u32),
) {
    let event_loop = EventLoop::new().expect("event loop");
    let mut app = SceneDriver {
        scene: Some(initial),
        text,
        sound,
        size,
        mouse: (0, 0),
        gfx: None,
        last: Instant::now(),
    };
    event_loop.run_app(&mut app).expect("run");
}

struct SceneDriver<S> {
    scene: Option<Box<dyn Scene>>,
    text: TextRenderer,
    sound: S,
    size: (u32, u32),
    mouse: (i32, i32),
    gfx: Option<Gfx>,
    last: Instant,
}

impl<S: SoundPlayer> SceneDriver<S> {
    fn ctx(&self) -> SceneCtx<'_> {
        SceneCtx { sound: &self.sound, text: &self.text }
    }
    fn apply(&mut self, cmd: SceneCmd, el: &ActiveEventLoop) {
        match cmd {
            SceneCmd::Continue => {}
            SceneCmd::Redraw => self.request_redraw(),
            SceneCmd::Switch(next) => {
                self.scene = Some(next);
                self.request_redraw();
            }
            SceneCmd::Quit => el.exit(),
        }
    }
    fn request_redraw(&self) {
        if let Some(g) = &self.gfx {
            g.window.request_redraw();
        }
    }
    fn present(&mut self) {
        let frame = {
            let mut ctx = SceneCtx { sound: &self.sound, text: &self.text };
            match &mut self.scene {
                Some(s) => s.render(&mut ctx),
                None => return,
            }
        };
        present_canvas(self.gfx.as_mut(), &frame); // shared helper (extract from Driver::present)
    }
}

impl<S: SoundPlayer> ApplicationHandler for SceneDriver<S> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let (w, h) = self.size;
        let attrs = Window::default_attributes()
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_title("kdr")
            .with_inner_size(winit::dpi::PhysicalSize::new(w, h));
        let window = Arc::new(el.create_window(attrs).expect("window"));
        self.gfx = Some(create_gfx(window, w, h));
        el.set_control_flow(winit::event_loop::ControlFlow::Poll);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, ev: WindowEvent) {
        let cmd = match ev {
            WindowEvent::CloseRequested => {
                el.exit();
                return;
            }
            WindowEvent::Resized(size) => {
                if let Some(g) = &mut self.gfx {
                    g.config.width = size.width.max(1);
                    g.config.height = size.height.max(1);
                    g.surface.configure(&g.device, &g.config);
                }
                self.request_redraw();
                return;
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse = (position.x as i32, position.y as i32);
                let mut ctx = SceneCtx { sound: &self.sound, text: &self.text };
                self.scene.as_mut().map(|s| s.on_event(UiEvent::MouseMove { x: self.mouse.0, y: self.mouse.1 }, &mut ctx))
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                let ev = if state == ElementState::Pressed { UiEvent::MouseDown } else { UiEvent::MouseUp };
                let mut ctx = SceneCtx { sound: &self.sound, text: &self.text };
                self.scene.as_mut().map(|s| s.on_event(ev, &mut ctx))
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let mut ctx = SceneCtx { sound: &self.sound, text: &self.text };
                self.scene.as_mut().map(|s| s.on_event(UiEvent::Key(0), &mut ctx))
            }
            WindowEvent::RedrawRequested => {
                self.present();
                None
            }
            _ => None,
        };
        if let Some(cmd) = cmd {
            self.apply(cmd, el);
            self.request_redraw();
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let dt = self.last.elapsed();
        self.last = Instant::now();
        let cmd = {
            let mut ctx = SceneCtx { sound: &self.sound, text: &self.text };
            self.scene.as_mut().map(|s| s.tick(dt, &mut ctx))
        };
        if let Some(cmd) = cmd {
            let redraw = !matches!(cmd, SceneCmd::Continue);
            self.apply(cmd, el);
            if redraw {
                self.request_redraw();
            }
        }
    }
}
```

- [ ] **Step 2: Extract `present_canvas` helper**

Refactor the body of `Driver::present` (the part after `let frame = ...`) into a free function so
`SceneDriver` reuses it:

```rust
/// Upload a composited canvas into the presentation texture and blit it. Shared by both drivers.
fn present_canvas(gfx: Option<&mut Gfx>, frame: &crate::raster::Canvas) {
    let Some(g) = gfx else { return };
    // ... (moved body of Driver::present, using `frame` and `g`) ...
}
```
and have `Driver::present` call `present_canvas(self.gfx.as_mut(), &self.win.render(&self.text))`.

- [ ] **Step 3: Build**

Run: `cargo build -p skin_ui`
Expected: PASS. (Runtime verification of `run_scenes` happens via the kdgame smoke in Phase 8.)

- [ ] **Step 4: Commit**

```bash
git add crates/skin_ui/src/window.rs
git commit -m "feat(skin_ui): run_scenes() — generic swappable-Scene wgpu driver"
```

---

## Phase 6 — `video` crate: H.264 (Annex-B) decode behind `FrameSource`

**Format decision (lowers risk vs full MP4/AAC demux):** transcode each clip to a **raw Annex-B H.264
elementary stream** (`.h264`) for video + **Vorbis `.ogg`** for audio (two files). openh264 decodes
Annex-B natively; symphonia decodes OGG/Vorbis (already a working project feature) — no MP4 container
or AAC decoder needed on desktop. A web target later transcodes an `.mp4` variant for `<video>`; the
`FrameSource` seam keeps that swap local.

### Task 6.1: Offline transcode tool

**Files:**
- Create: `tools/transcode_videos.sh`

- [ ] **Step 1: Write the script**

```bash
#!/usr/bin/env bash
# Offline dev tool — convert the game's Bink videos to H.264 Annex-B (.h264) + Vorbis (.ogg).
# ffmpeg is used HERE ONLY (never linked into the game). Assets are NOT committed; outputs land
# beside the .bik files in the game dir. Usage: GAME_DIR=/Volumes/T7/.../ParadiseCrackedRemaster \
#   tools/transcode_videos.sh
set -euo pipefail
GAME_DIR="${GAME_DIR:?set GAME_DIR to the game root}"
convert() { # <src.bik> <dst-base>
  ffmpeg -y -i "$1" -an -c:v libx264 -pix_fmt yuv420p -f h264 "$2.h264"
  ffmpeg -y -i "$1" -vn -c:a libvorbis "$2.ogg" || true   # some clips have no audio track
}
for name in pub_logo mist_logo intro; do
  convert "$GAME_DIR/Video/$name.bik" "$GAME_DIR/Video/$name"
done
for name in bink1 bink2 bink3 logo rain; do
  convert "$GAME_DIR/binks-kdr/$name.bik" "$GAME_DIR/binks-kdr/$name"
done
echo "done — .h264/.ogg written beside the .bik files"
```

- [ ] **Step 2: Make it executable + run it once (you, on your Mac)**

Run: `chmod +x tools/transcode_videos.sh && GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster tools/transcode_videos.sh`
Expected: `.h264` + `.ogg` appear beside the `.bik`s. (Requires ffmpeg: `brew install ffmpeg`.)

- [ ] **Step 3: Commit (script only — never the videos)**

```bash
git add tools/transcode_videos.sh
git commit -m "chore(video): offline ffmpeg .bik → H.264 Annex-B + OGG transcode script"
```

### Task 6.2: `Openh264Source` — spike + incremental decode

**Files:**
- Modify: `crates/video/src/openh264_source.rs`

- [ ] **Step 1: Spike — prove openh264 decodes one transcoded frame**

Add a temporary `examples/spike.rs` in `crates/video` that reads a `.h264` file, feeds it to
`openh264::decoder::Decoder`, and prints the first decoded frame's dimensions. Confirm the exact
`openh264` 0.6 API (`Decoder::new`, `decode(&[u8]) -> Result<Option<DecodedYUV>>`,
`DecodedYUV::dimensions()` / `write_rgb8` / `write_rgba8`) by `cargo doc -p openh264 --open` and adjust
the code in Step 3 to match. Run:
`cargo run -p video --example spike -- /Volumes/T7/Games/ParadiseCrackedRemaster/Video/intro.h264`
Expected: prints e.g. `frame 0: 800x600`. Delete the example after (or keep as `#[ignore]`d doc).

- [ ] **Step 2: Write the failing test** (bottom of `openh264_source.rs`)

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use skin_ui::scene::FrameSource;
    use std::time::Duration;
    const CLIP: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster/Video/intro.h264";
    #[test]
    fn decodes_frames_with_stable_dimensions() {
        if !std::path::Path::new(CLIP).exists() {
            return; // env-gated: skip without the transcoded asset
        }
        let mut s = Openh264Source::open(std::path::Path::new(CLIP)).expect("open");
        let mut got = 0;
        let (mut w0, mut h0) = (0, 0);
        // pull ~20 frames at 15fps
        for _ in 0..40 {
            if let Some((buf, w, h)) = s.next_rgba(Duration::from_millis(66)) {
                assert_eq!(buf.len(), (w * h * 4) as usize);
                if got == 0 { (w0, h0) = (w, h); } else { assert_eq!((w, h), (w0, h0)); }
                got += 1;
            }
            if s.finished() { break; }
        }
        assert!(got > 0, "decoded no frames");
    }
}
```

- [ ] **Step 3: Implement `Openh264Source`** (top of `openh264_source.rs`)

```rust
//! Decode an Annex-B H.264 elementary stream to RGBA frames, exposed as `skin_ui::scene::FrameSource`.
//! Incremental: an Annex-B NAL splitter yields access units; each pull decodes the next frame and
//! converts YUV→RGBA. Playback advances by a fixed frame period (the transcode is CFR).
use skin_ui::scene::FrameSource;
use std::path::Path;
use std::time::Duration;

const FPS: u32 = 15; // boot clips are transcoded CFR at 15fps; frame period below.

pub struct Openh264Source {
    decoder: openh264::decoder::Decoder,
    units: Vec<Vec<u8>>, // pre-split access units (Annex-B, with start codes)
    next_unit: usize,
    rgba: Vec<u8>,
    dims: (u32, u32),
    acc: Duration,      // time accumulator
    period: Duration,   // 1/FPS
    done: bool,
    have_frame: bool,
}

impl Openh264Source {
    pub fn open(path: &Path) -> Option<Self> {
        let bytes = std::fs::read(path).ok()?;
        let units = split_annexb_access_units(&bytes);
        let decoder = openh264::decoder::Decoder::new().ok()?;
        Some(Self {
            decoder,
            units,
            next_unit: 0,
            rgba: Vec::new(),
            dims: (0, 0),
            acc: Duration::ZERO,
            period: Duration::from_micros(1_000_000 / FPS as u64),
            done: false,
            have_frame: false,
        })
    }

    /// Decode access units until one produces a frame; fill `self.rgba`/`self.dims`.
    fn decode_next(&mut self) -> bool {
        while self.next_unit < self.units.len() {
            let unit = &self.units[self.next_unit];
            self.next_unit += 1;
            // NOTE: verify the exact openh264 0.6 call in the Step-1 spike. Expected shape:
            if let Ok(Some(yuv)) = self.decoder.decode(unit) {
                let (w, h) = yuv.dimensions(); // (usize, usize)
                self.dims = (w as u32, h as u32);
                self.rgba.resize(w * h * 4, 0);
                yuv.write_rgba8(&mut self.rgba); // RGBA8 tightly packed
                self.have_frame = true;
                return true;
            }
        }
        self.done = true;
        false
    }
}

impl FrameSource for Openh264Source {
    fn next_rgba(&mut self, dt: Duration) -> Option<(&[u8], u32, u32)> {
        if self.done {
            return None;
        }
        self.acc += dt;
        // Decode the very first frame immediately; afterwards, one frame per `period`.
        if !self.have_frame || self.acc >= self.period {
            if self.acc >= self.period {
                self.acc -= self.period;
            }
            if !self.decode_next() {
                return None;
            }
            return Some((&self.rgba, self.dims.0, self.dims.1));
        }
        None
    }
    fn finished(&self) -> bool {
        self.done
    }
}

/// Split an Annex-B stream into access units (each starting at an AUD/SPS/slice with a fresh
/// picture). Minimal splitter: cut before every start code that begins a NAL of type 1/5 (coded
/// slice) that has `first_mb_in_slice == 0`, keeping preceding SPS/PPS with the slice. For the
/// milestone we use the simpler, robust rule: one access unit per VCL NAL, prepended with the most
/// recent SPS/PPS. Verify against real clips in the spike; adjust if frames are dropped.
fn split_annexb_access_units(data: &[u8]) -> Vec<Vec<u8>> {
    // Implementation detail finalized during the spike; see Step 1. Splits on 00 00 01 / 00 00 00 01.
    crate::annexb::access_units(data)
}
```

Also create `crates/video/src/annexb.rs` with the start-code splitter (`pub fn access_units(&[u8]) ->
Vec<Vec<u8>>` grouping SPS/PPS + each VCL NAL) and `pub mod annexb;` in `lib.rs`. Unit-test the
splitter on a synthetic buffer (`00 00 01 <nal> 00 00 01 <nal>` → 2 units).

- [ ] **Step 4: Run the tests**

Run: `cargo test -p video`
Expected: PASS — the splitter unit test always; `decodes_frames_with_stable_dimensions` passes when
the `.h264` asset exists, skips otherwise.

- [ ] **Step 5: Commit**

```bash
git add crates/video/src
git commit -m "feat(video): Openh264Source — Annex-B H.264 → RGBA FrameSource (+ NAL splitter)"
```

> **Risk & fallback:** if openh264 0.6's API differs materially or Annex-B splitting drops frames,
> the documented fallback is to demux via the pure-Rust `mp4` crate from an `.mp4` transcode and feed
> AVCC→Annex-B, or (last resort) fall back to the spec's MJPEG+OGG path (`jpeg-decoder`, already in
> tree). Record whichever is used in `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.

---

## Phase 7 — skin_ui `VideoWidget` + kdgame shell + `kdr` binary

### Task 7.1: `VideoWidget` in skin_ui

**Files:**
- Modify: `crates/skin_ui/src/scene.rs`

- [ ] **Step 1: Write the failing test** (bottom of `scene.rs`)

```rust
#[cfg(test)]
mod widget_tests {
    use super::*;
    use crate::raster::Canvas;
    // A dummy 2×2 red source that yields one frame forever.
    struct Solid;
    impl FrameSource for Solid {
        fn next_rgba(&mut self, _dt: Duration) -> Option<(&[u8], u32, u32)> {
            Some((&[255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255], 2, 2))
        }
        fn finished(&self) -> bool { false }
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
```

- [ ] **Step 2: Run to verify it fails**

Run: `cargo test -p skin_ui widget_tests::`
Expected: FAIL — `VideoWidget` undefined.

- [ ] **Step 3: Implement `VideoWidget`** (append to `scene.rs`)

```rust
/// A looping/one-shot video decoration bound to a region. Holds a `FrameSource`, keeps the latest
/// frame in a region-sized ARGB scratch `Canvas` (nearest-scaled), and composites it into a target.
pub struct VideoWidget {
    source: Box<dyn FrameSource>,
    region: (i32, i32, i32, i32), // x0,y0,x1,y1
    scratch: Canvas,
}
impl VideoWidget {
    pub fn new(source: Box<dyn FrameSource>, region: (i32, i32, i32, i32)) -> Self {
        let (w, h) = ((region.2 - region.0).max(1) as u32, (region.3 - region.1).max(1) as u32);
        Self { source, region, scratch: Canvas::new(w, h) }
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
```

(If `Canvas` has no `blit_opaque` for arbitrary-size regions clipped to the target, use the existing
`blit_opaque`/`blit_alpha` from `raster.rs`; verify the method names when wiring.)

- [ ] **Step 4: Run to verify it passes**

Run: `cargo test -p skin_ui widget_tests::`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/skin_ui/src/scene.rs
git commit -m "feat(skin_ui): VideoWidget — region-bound FrameSource compositor"
```

### Task 7.2: Single-instance guard (`shell::instance`)

**Files:**
- Modify: `crates/kdgame/src/shell/instance.rs`

- [ ] **Step 1: Implement** (mirrors `startup`'s `fs2` lock; the original used a named mutex
`CheckExistInstanceForPowerOfLaw`)

```rust
//! Cross-platform single-instance guard. The original kdgame.exe used a named mutex
//! (`CheckExistInstanceForPowerOfLaw`, sub_4ADFB0); we use an exclusive lock file (like `startup`).
use fs2::FileExt;
use std::fs::File;

/// Holds the lock for the process lifetime. `None` means another instance already runs.
pub struct InstanceGuard(#[allow(dead_code)] File);

impl InstanceGuard {
    pub fn acquire() -> Option<InstanceGuard> {
        let path = std::env::temp_dir().join("kdr_powerorlaw.lock");
        let file = File::create(path).ok()?;
        file.try_lock_exclusive().ok()?;
        Some(InstanceGuard(file))
    }
}
```

- [ ] **Step 2: Add `fs2` smoke test** (bottom of `instance.rs`)

```rust
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn acquires_once() {
        let g = InstanceGuard::acquire();
        assert!(g.is_some());
    }
}
```

- [ ] **Step 3: Run & commit**

Run: `cargo test -p kdgame instance::`
Expected: PASS.
```bash
git add crates/kdgame/src/shell/instance.rs
git commit -m "feat(kdgame): shell::instance — single-instance lock file"
```

### Task 7.3: Asset paths + scene construction helpers (`shell::scenes` part 1)

**Files:**
- Modify: `crates/kdgame/src/shell/scenes.rs`

- [ ] **Step 1: Implement path resolution + a menu-scene builder skeleton**

```rust
//! Boot/menu scenes built on skin_ui + video. Resolves the game's asset layout and turns
//! `core::menu::Screen`s into interactive skin_ui state.
use crate::core::boot::{next_menu, MenuAction, Transition};
use crate::core::menu::{Screen, Widget, WidgetKind};
use skin_ui::raster::Canvas;
use skin_ui::scene::{Scene, SceneCmd, SceneCtx, UiEvent, VideoWidget};
use skin_ui::text::TextRenderer;
use skin_ui::widget::{Hotspot, HotspotImages, HotspotSounds, Rect};
use std::path::{Path, PathBuf};
use video::Openh264Source;

/// The game's data layout under a base dir (the ParadiseCrackedRemaster root).
pub struct Assets {
    pub base: PathBuf,
}
impl Assets {
    pub fn new(base: PathBuf) -> Self { Self { base } }
    fn scripts(&self) -> PathBuf { self.base.join("Data_unpacked/kdr_scripts/Scripts") }
    /// interface/<Name>.txt screen file.
    pub fn screen_file(&self, name: &str) -> PathBuf {
        self.scripts().join("interface").join(format!("{name}.txt"))
    }
    /// A picture/asset path referenced by a TSV cell (e.g. "pictures/interface/.../x.tga"), resolved
    /// under the scripts root, falling back to the base dir for "binks-kdr/..." style paths.
    pub fn asset(&self, rel: &str) -> PathBuf {
        let p = self.scripts().join(rel);
        if p.exists() { p } else { self.base.join(rel) }
    }
    /// Logical film name → transcoded .h264 beside the .bik.
    pub fn film(&self, name: &str) -> PathBuf {
        self.base.join("Video").join(format!("{name}.h264"))
    }
    /// A menu-widget .bik reference → its transcoded .h264 sibling.
    pub fn clip(&self, rel: &str) -> PathBuf {
        let h264 = rel.trim_end_matches(".bik").to_string() + ".h264";
        self.asset(&h264)
    }
}
```

- [ ] **Step 2: Build**

Run: `cargo build -p kdgame`
Expected: PASS.

- [ ] **Step 3: Commit**

```bash
git add crates/kdgame/src/shell/scenes.rs
git commit -m "feat(kdgame): shell::scenes — Assets path resolution"
```

### Task 7.4: `FilmScene`

**Files:**
- Modify: `crates/kdgame/src/shell/scenes.rs`

- [ ] **Step 1: Write the failing test** (bottom of `scenes.rs`) — logic-only, no window

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use skin_ui::scene::{FrameSource, SceneCmd};
    use std::time::Duration;
    struct OneFrame(bool);
    impl FrameSource for OneFrame {
        fn next_rgba(&mut self, _d: Duration) -> Option<(&[u8], u32, u32)> {
            Some((&[0, 0, 0, 255], 1, 1))
        }
        fn finished(&self) -> bool { self.0 }
    }
    #[test]
    fn film_scene_switches_when_queue_drains() {
        // A FilmScene with an already-finished source and an empty queue asks to switch.
        let mut fs = FilmScene::from_sources(vec![Box::new(OneFrame(true))], make_menu_stub());
        let mut ctx_sound = skin_ui::audio::SilentPlayer;
        let text = TextRenderer::from_bytes(skin_ui::text::BUNDLED_FONT);
        let mut ctx = SceneCtx { sound: &ctx_sound, text: &text };
        let cmd = fs.tick(Duration::from_millis(100), &mut ctx);
        assert!(matches!(cmd, SceneCmd::Switch(_)));
        let _ = &mut ctx_sound;
    }
}
```
(Provide a `make_menu_stub()` returning a boxed no-op `Scene` for the test — a tiny `struct EmptyScene; impl Scene { fn render(...) -> Canvas { Canvas::new(800,600) } }`.)

- [ ] **Step 2: Implement `FilmScene`** (append to `scenes.rs`)

```rust
/// Plays a queue of video sources full-screen; skippable on any key/mouse; switches to `next` when
/// the queue drains.
pub struct FilmScene {
    current: VideoWidget,
    queue: std::collections::VecDeque<Box<dyn skin_ui::scene::FrameSource>>,
    next: Option<Box<dyn Scene>>,
}
impl FilmScene {
    pub fn from_sources(mut sources: Vec<Box<dyn skin_ui::scene::FrameSource>>, next: Box<dyn Scene>) -> Self {
        let first = sources.remove(0);
        Self {
            current: VideoWidget::new(first, (0, 0, 800, 600)),
            queue: sources.into_iter().collect(),
            next: Some(next),
        }
    }
    fn advance(&mut self) -> SceneCmd {
        match self.queue.pop_front() {
            Some(src) => {
                self.current = VideoWidget::new(src, (0, 0, 800, 600));
                SceneCmd::Redraw
            }
            None => SceneCmd::Switch(self.next.take().expect("next scene")),
        }
    }
}
impl Scene for FilmScene {
    fn tick(&mut self, dt: std::time::Duration, _ctx: &mut SceneCtx) -> SceneCmd {
        self.current.tick(dt);
        if self.current.finished() { self.advance() } else { SceneCmd::Redraw }
    }
    fn on_event(&mut self, ev: UiEvent, _ctx: &mut SceneCtx) -> SceneCmd {
        match ev {
            UiEvent::Key(_) | UiEvent::MouseDown => self.advance(), // skip current clip
            _ => SceneCmd::Continue,
        }
    }
    fn render(&mut self, _ctx: &mut SceneCtx) -> Canvas {
        let mut c = Canvas::new(800, 600);
        self.current.composite(&mut c);
        c
    }
}
```

- [ ] **Step 3: Run & commit**

Run: `cargo test -p kdgame scenes::tests::film_scene_switches_when_queue_drains`
Expected: PASS.
```bash
git add crates/kdgame/src/shell/scenes.rs
git commit -m "feat(kdgame): FilmScene — full-screen skippable film queue"
```

### Task 7.5: `MenuScene`

**Files:**
- Modify: `crates/kdgame/src/shell/scenes.rs`

- [ ] **Step 1: Implement `MenuScene`** (append)

```rust
/// One interactive menu screen (background + video decorations + buttons + tip). Sub-screens are
/// pushed/popped internally per `core::boot::next_menu`.
pub struct MenuScene {
    assets: std::rc::Rc<Assets>,
    stack: Vec<String>,               // interface-file base names; top = active
    background: Canvas,
    videos: Vec<VideoWidget>,
    hotspots: Vec<Hotspot<MenuAction>>,
    into_game_stub: bool,
}
impl MenuScene {
    pub fn open(assets: std::rc::Rc<Assets>, screen: &str) -> Self {
        let mut s = MenuScene {
            assets,
            stack: vec![screen.to_string()],
            background: Canvas::new(800, 600),
            videos: Vec::new(),
            hotspots: Vec::new(),
            into_game_stub: false,
        };
        s.load_active();
        s
    }
    fn load_active(&mut self) {
        let name = self.stack.last().unwrap().clone();
        let text = std::fs::read_to_string(self.assets.screen_file(&name)).unwrap_or_default();
        let screen = Screen::parse(&text).unwrap_or(Screen { region: Default::default(), background: None, widgets: vec![] });
        // background
        self.background = Canvas::new(800, 600);
        if let Some(bg) = &screen.background {
            if let Some(img) = skin_ui::tga::load(&self.assets.asset(bg)) {
                self.background.blit_opaque(&img, 0, 0);
            }
        }
        // widgets → hotspots + video decorations
        self.hotspots.clear();
        self.videos.clear();
        for w in &screen.widgets {
            match &w.kind {
                WidgetKind::Button { images, .. } => {
                    if let Some(action) = action_for(&w.name) {
                        self.hotspots.push(make_hotspot(&self.assets, w, images, action));
                    }
                }
                WidgetKind::Video { clip, .. } => {
                    if let Some(src) = Openh264Source::open(&self.assets.clip(clip)) {
                        self.videos.push(VideoWidget::new(Box::new(src), rect_tuple(w)));
                    }
                }
                _ => {}
            }
        }
    }
    fn act(&mut self, action: MenuAction) -> SceneCmd {
        match next_menu(self.stack.last().unwrap(), action) {
            Transition::Push(name) => { self.stack.push(name.to_string()); self.load_active(); SceneCmd::Redraw }
            Transition::Pop => {
                if self.stack.len() > 1 { self.stack.pop(); self.load_active(); SceneCmd::Redraw }
                else { SceneCmd::Continue }
            }
            Transition::Quit => SceneCmd::Quit,
            Transition::IntoGame => { self.into_game_stub = true; eprintln!("kdr: would load level (gameplay is Milestone 2)"); SceneCmd::Redraw }
            Transition::None => SceneCmd::Continue,
        }
    }
}
impl Scene for MenuScene {
    fn tick(&mut self, dt: std::time::Duration, _ctx: &mut SceneCtx) -> SceneCmd {
        for v in &mut self.videos { v.tick(dt); }
        SceneCmd::Redraw
    }
    fn on_event(&mut self, ev: UiEvent, ctx: &mut SceneCtx) -> SceneCmd {
        match ev {
            UiEvent::MouseMove { x, y } => {
                for h in &mut self.hotspots {
                    let fx = h.on_mouse(x, y, false);
                    if fx.play_over { if let Some(p) = &h.sounds.mouse_over { ctx.sound.play_hover(p); } }
                }
                SceneCmd::Redraw
            }
            UiEvent::MouseDown => { for h in &mut self.hotspots { h.on_mouse(cursor_x(), cursor_y(), true); } SceneCmd::Redraw }
            UiEvent::MouseUp => {
                let mut fired = None;
                for h in &mut self.hotspots {
                    let fx = h.on_release(cursor_x(), cursor_y());
                    if fx.play_click { if let Some(p) = &h.sounds.mouse_click { ctx.sound.play_oneshot(p); } }
                    if fx.fire { fired = Some(h.action); }
                }
                match fired { Some(a) => self.act(a), None => SceneCmd::Redraw }
            }
            _ => SceneCmd::Continue,
        }
    }
    fn render(&mut self, _ctx: &mut SceneCtx) -> Canvas {
        let mut c = Canvas::new(800, 600);
        c.blit_opaque(&self.background, 0, 0);
        for v in &self.videos { v.composite(&mut c); }
        for h in &self.hotspots { if let Some(img) = h.image() { c.blit_alpha(img, h.rect.l, h.rect.t); } }
        c
    }
}

fn action_for(name: &str) -> Option<MenuAction> {
    Some(match name {
        "game" => MenuAction::NewGame,
        "options" => MenuAction::Options,
        "cinematic" | "cinematics" => MenuAction::Cinematic,
        "credits" => MenuAction::Credits,
        "exit" => MenuAction::Exit,
        _ => return None,
    })
}
fn rect_tuple(w: &Widget) -> (i32, i32, i32, i32) { (w.region.x0, w.region.y0, w.region.x1, w.region.y1) }
fn make_hotspot(assets: &Assets, w: &Widget, images: &[String; 3], action: MenuAction) -> Hotspot<MenuAction> {
    let load = |rel: &str| if rel.is_empty() { None } else { skin_ui::tga::load(&assets.asset(rel)) };
    Hotspot::new(
        Rect::new(w.region.x0, w.region.y0, w.region.x1, w.region.y1),
        HotspotImages { normal: load(&images[0]), selected: load(&images[1]), pressed: load(&images[2]), disabled: None },
        HotspotSounds::default(), // sound-name → wav resolution is a follow-up (see divergences)
        action,
    )
}
```

> **Cursor position note:** `on_event(MouseDown/MouseUp)` needs the last cursor position. Track it in
> `MenuScene` (store `mouse: (i32,i32)` updated on `MouseMove`) rather than the `cursor_x()/cursor_y()`
> placeholders above — replace those with `self.mouse.0/.1`. (This is called out so the engineer
> wires state, not globals.)

- [ ] **Step 2: Add a headless MenuScene transition test**

```rust
#[test]
fn menu_scene_exit_quits() {
    let assets = std::rc::Rc::new(Assets::new("/nonexistent".into())); // screens absent → empty
    let mut m = MenuScene::open(assets, "MainMenu");
    // Simulate an Exit action directly:
    assert!(matches!(m.act(MenuAction::Exit), SceneCmd::Quit));
    assert!(matches!(m.act(MenuAction::Options), SceneCmd::Redraw)); // pushes OptionsMenu
    assert!(matches!(m.act(MenuAction::Back), SceneCmd::Redraw));    // pops back
}
```

- [ ] **Step 3: Run & commit**

Run: `cargo test -p kdgame scenes::`
Expected: PASS.
```bash
git add crates/kdgame/src/shell/scenes.rs
git commit -m "feat(kdgame): MenuScene — data-driven screen with buttons + video decorations"
```

### Task 7.6: `shell::app::run` + wire the `kdr` binary

**Files:**
- Modify: `crates/kdgame/src/shell/app.rs`, `crates/kdgame/src/lib.rs`
- Modify: `crates/game/Cargo.toml`, `crates/game/src/main.rs`

- [ ] **Step 1: Implement `shell::app::run`**

```rust
//! Boot orchestration: guard → config → build the initial scene from the boot plan → run_scenes.
use crate::core::boot::{BootPlan, Route};
use crate::core::cli::LaunchOptions;
use crate::core::config::SystemConfig;
use crate::shell::instance::InstanceGuard;
use crate::shell::scenes::{Assets, FilmScene, MenuScene};
use skin_ui::scene::Scene;
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::PathBuf;
use std::rc::Rc;
use video::Openh264Source;

/// Resolve the game base dir: `$KDR_GAME_DIR` or the current directory.
fn base_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR").map(PathBuf::from).unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
}

pub fn run() -> i32 {
    let opts = LaunchOptions::from_env();
    let _guard = match InstanceGuard::acquire() {
        Some(g) => g,
        None => { eprintln!("kdr: another instance is already running"); return 1; }
    };
    let assets = Rc::new(Assets::new(base_dir()));
    let _cfg = SystemConfig::load(&assets.base); // consumed by window mode later; read now to honour the file
    let plan = BootPlan::from(&opts);
    if plan.route == Route::IntoGame {
        eprintln!("kdr: -level/-load requested; gameplay is Milestone 2 — showing menu");
    }

    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let sound = skin_ui::audio::CpalSoundPlayer::new(); // Option
    let menu: Box<dyn Scene> = Box::new(MenuScene::open(assets.clone(), "MainMenu"));

    let initial: Box<dyn Scene> = if plan.films.is_empty() {
        menu
    } else {
        let sources: Vec<Box<dyn skin_ui::scene::FrameSource>> = plan
            .films
            .iter()
            .filter_map(|name| Openh264Source::open(&assets.film(name)).map(|s| Box::new(s) as _))
            .collect();
        if sources.is_empty() { menu } else { Box::new(FilmScene::from_sources(sources, menu)) }
    };

    match sound {
        Some(s) => skin_ui::window::run_scenes(initial, text, s, (800, 600)),
        None => skin_ui::window::run_scenes(initial, text, skin_ui::audio::SilentPlayer, (800, 600)),
    }
    0
}
```

- [ ] **Step 2: Point `kdgame::run()` at it** — edit `crates/kdgame/src/lib.rs`:

```rust
pub fn run() -> i32 {
    shell::app::run()
}
```

- [ ] **Step 3: Wire the `kdr` binary** — edit `crates/game/Cargo.toml` dependencies:

```toml
[dependencies]
kdgame = { path = "../kdgame" }
```
and `crates/game/src/main.rs`:

```rust
fn main() {
    std::process::exit(kdgame::run());
}
```

- [ ] **Step 4: Build the whole thing**

Run: `cargo build -p kdr-game`
Expected: PASS (the `kdr` binary links kdgame + skin_ui + video).

- [ ] **Step 5: Manual smoke (you, on your Mac — needs the transcoded assets)**

Run: `KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster cargo run -p kdr-game`
Expected: window opens → films play (skippable) → main menu with background, animated video panels,
working hover/press on buttons. `... -- -nointro` skips straight to the menu.

- [ ] **Step 6: Commit**

```bash
git add crates/kdgame/src/shell/app.rs crates/kdgame/src/lib.rs crates/game
git commit -m "feat(kdgame): shell::app::run — boot→films→menu wired into the kdr binary"
```

---

## Phase 8 — Oracle artifacts, golden tests, docs, finish

### Task 8.1: Golden TSV + config tests (real data)

**Files:**
- Create: `crates/kdgame/tests/menu_golden.rs`, `crates/kdgame/tests/config_golden.rs`, `crates/kdgame/tests/build_smoke.rs`

- [ ] **Step 1: `menu_golden.rs`** — parse the SHIPPED screens and assert exact structure

```rust
//! Golden parse of the shipped interface TSV screens. Env-gated on the game dir; skips otherwise.
use kdgame::core::menu::{Screen, WidgetKind};
const IFACE: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_scripts/Scripts/interface";
fn load(name: &str) -> Option<Screen> {
    let p = format!("{IFACE}/{name}.txt");
    let t = std::fs::read_to_string(p).ok()?;
    Some(Screen::parse(&t).expect("parse"))
}
#[test]
fn main_menu_has_expected_buttons_and_videos() {
    let Some(s) = load("MainMenu") else { return };
    for b in ["game", "options", "cinematic", "credits", "exit"] {
        assert!(matches!(s.widget(b).map(|w| &w.kind), Some(WidgetKind::Button { .. })), "missing button {b}");
    }
    // rain / logo / bink1..3 are video decorations
    assert!(matches!(s.widget("rain").map(|w| &w.kind), Some(WidgetKind::Video { .. })));
    assert_eq!(s.region, kdgame::core::menu::Region { x0: 0, y0: 0, x1: 800, y1: 600 });
}
#[test]
fn all_milestone_screens_parse() {
    for name in ["MainMenu", "OptionsMenu", "System", "Video", "CreditsMenu", "SaveLoad", "VideoMenu"] {
        if let Some(s) = load(name) { assert!(!s.widgets.is_empty() || s.background.is_some(), "{name} empty"); }
    }
}
// sabotage check: a corrupted region must NOT silently equal the real one
#[test]
fn sabotage_region() {
    let s = Screen::parse("name\ttype\tregion\n\t\t9,9,9,9\n").unwrap();
    assert_ne!(s.region, kdgame::core::menu::Region { x0: 0, y0: 0, x1: 800, y1: 600 });
}
```

- [ ] **Step 2: `config_golden.rs`** — parse a real/representative `system.cfg`

```rust
//! Golden system.cfg parse. If no real system.cfg exists yet, this uses a representative fixture
//! and is upgraded to the real file once one is generated (see oracle/KNOWN_DIVERGENCES.md).
use kdgame::core::config::SystemConfig;
#[test]
fn representative_video_block() {
    let cfg = SystemConfig::parse("system.video.bpp 32\nsystem.video.windowed 1\nsystem.video.freq 60\n");
    let v = cfg.video();
    assert_eq!(v.bpp, 32);
    assert!(v.windowed);
    assert_eq!(v.freq, 60);
}
#[test]
fn real_system_cfg_if_present() {
    let p = "/Volumes/T7/Games/ParadiseCrackedRemaster/system.cfg";
    let Ok(t) = std::fs::read_to_string(p) else { return };
    let v = SystemConfig::parse(&t).video();
    assert!(v.bpp == 16 || v.bpp == 32, "unexpected bpp {}", v.bpp);
}
```

- [ ] **Step 3: `build_smoke.rs`** — headless wiring (no window)

```rust
//! Headless wiring gate: every milestone screen loads and its referenced assets resolve, without
//! opening a window. Env-gated on the game dir.
use kdgame::core::menu::{Screen, WidgetKind};
const BASE: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
#[test]
fn main_menu_assets_resolve() {
    let iface = format!("{BASE}/Data_unpacked/kdr_scripts/Scripts/interface/MainMenu.txt");
    let Ok(t) = std::fs::read_to_string(&iface) else { return };
    let s = Screen::parse(&t).unwrap();
    // background tga exists
    if let Some(bg) = &s.background {
        let p = format!("{BASE}/Data_unpacked/kdr_scripts/Scripts/{bg}");
        assert!(std::path::Path::new(&p).exists(), "missing bg {p}");
    }
    // each button's normal image exists
    for w in &s.widgets {
        if let WidgetKind::Button { images, .. } = &w.kind {
            if images[0].is_empty() { continue; }
            let p = format!("{BASE}/Data_unpacked/kdr_scripts/Scripts/{}", images[0]);
            assert!(std::path::Path::new(&p).exists(), "missing {p}");
        }
    }
}
```

- [ ] **Step 4: Run**

Run: `cargo test -p kdgame --test menu_golden --test config_golden --test build_smoke`
Expected: PASS (real-data tests pass with the drive mounted; skip cleanly without it; sabotage +
representative tests always run).

- [ ] **Step 5: Commit**

```bash
git add crates/kdgame/tests
git commit -m "test(kdgame): golden TSV/config parse + headless build_smoke (real data, env-gated)"
```

### Task 8.2: Deferred visual gate + oracle ledger + divergences + capture recipe

**Files:**
- Create: `crates/kdgame/tests/visual_gate.rs`, `crates/kdgame/oracle/portmap.json`, `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`, `crates/kdgame/oracle/CAPTURE.md`

- [ ] **Step 1: `visual_gate.rs`** (deferred; mirrors startup/vis_mesh)

```rust
//! DEFERRED visual-fidelity gate: compares a rendered MainMenu frame against a reference screenshot
//! of the original. Skips (passes) when no reference is present; activates when one is dropped in at
//! crates/kdgame/oracle/reference/mainmenu.png. Capture recipe: oracle/CAPTURE.md.
#[test]
fn menu_matches_reference_when_present() {
    let reference = "crates/kdgame/oracle/reference/mainmenu.png";
    if !std::path::Path::new(reference).exists() {
        eprintln!("visual_gate: no reference — deferred (see oracle/CAPTURE.md)");
        return;
    }
    // (Activation later: render MainMenu headlessly via MenuScene::render into a Canvas, encode PNG,
    // compare within tolerance to the reference.)
}
```

- [ ] **Step 2: `oracle/portmap.json`** — recon fn → Rust symbol → verification (not export-gated; exe)

```json
{
  "binary": "kdgame.exe",
  "milestone": "1-boot-menu",
  "note": "An exe has no exports; this maps recon target functions to our Rust symbols + how verified.",
  "entries": [
    { "rva_fn": "sub_46B020", "role": "boot: play films then route", "ours": "kdgame::core::boot::BootPlan", "verified": "boot_fsm unit tests" },
    { "rva_fn": "sub_46BCE0", "role": "film playback + video mode", "ours": "kdgame::shell::scenes::FilmScene + skin_ui::window::run_scenes", "verified": "manual smoke" },
    { "rva_fn": "sub_67A800", "role": "system.cfg path/load", "ours": "kdgame::core::config::SystemConfig::load", "verified": "config_golden" },
    { "rva_fn": "sub_48F550", "role": "config dotted-key getter", "ours": "kdgame::core::config::SystemConfig::get_*", "verified": "config unit tests" },
    { "rva_fn": "sub_43D2D0", "role": "is-flag-present", "ours": "kdgame::core::cli::LaunchOptions::from_args", "verified": "cli unit tests" },
    { "rva_fn": "sub_4ADFB0", "role": "single-instance mutex", "ours": "kdgame::shell::instance::InstanceGuard", "verified": "instance unit test" },
    { "rva_fn": "sub_4797D0", "role": "menu-vs-game branch", "ours": "kdgame::core::boot::Route + shell::app::run", "verified": "boot_fsm unit tests" },
    { "data": "interface/*.txt", "role": "TSV menu tables", "ours": "kdgame::core::menu::Screen", "verified": "menu_golden" }
  ]
}
```

- [ ] **Step 3: `oracle/KNOWN_DIVERGENCES.md`** — document assumptions to confirm

```markdown
# kdgame Milestone 1 — Known Divergences / Assumptions

- **Video codec:** original plays Bink at runtime; we play offline-transcoded H.264 Annex-B
  (`tools/transcode_videos.sh`). Frames are functionally equivalent, not byte-identical. If openh264
  or Annex-B splitting needed changes, the actual path is recorded here.
- **Film fps:** assumed 15fps CFR for playback timing (§FPS in video crate). Confirm against the
  originals; adjust if intro/logos are authored at another rate.
- **Button sounds:** logical names (`mainmenu_button_normal`) are not yet resolved to wav files
  (needs interface/Audio.txt / interface.seng). Milestone 1 ships silent buttons unless a trivial
  name→wav map is available. Follow-up.
- **system.cfg grammar:** assumed `key value` per line (matches the C++ Options reconstruction).
  Cross-checked against a real file if present; upgrade `config_golden.rs` when one is generated.
- **-level/-load:** parsed and routed, but gameplay is Milestone 2 → they log and fall through to
  the menu.
```

- [ ] **Step 4: `oracle/CAPTURE.md`** — the deferred visual-gate recipe (wine screenshot of the real menu)

```markdown
# Capturing the reference main-menu screenshot (deferred visual gate)

Run the original kdgame.exe under wine on macOS (Screen-Recording permission required), let the menu
appear (`-nointro`), screenshot the 800×600 client area, save as
`crates/kdgame/oracle/reference/mainmenu.png`. Then `visual_gate.rs` activates automatically.
(Mirrors crates/startup/oracle/CAPTURE.md.)
```

- [ ] **Step 5: Commit**

```bash
git add crates/kdgame/tests/visual_gate.rs crates/kdgame/oracle
git commit -m "test(kdgame): deferred visual gate + oracle portmap/divergences/capture recipe"
```

### Task 8.3: README, workspace green, docs update, finish

**Files:**
- Create: `crates/kdgame/README.md`
- Modify: `HANDOFF.md`, `docs/current.md`

- [ ] **Step 1: Write `crates/kdgame/README.md`** — what the crate is, Milestone-1 scope, how to run
(`KDR_GAME_DIR=… cargo run -p kdr-game`, `-nointro`/`-fs`/…), the offline transcode step, the
core/shell split, oracle summary, and the "gameplay = Milestone 2" boundary.

- [ ] **Step 2: Whole-workspace verification**

Run: `cargo test --workspace`
Expected: PASS — all engine crates (mll_fs, mll_core, storage, muffle, vis, vis_mesh), startup,
skin_ui, video, kdgame; no regressions.

Run: `cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings`
Expected: clean.

- [ ] **Step 3: Update `HANDOFF.md` + `docs/current.md`**

Mark `kdgame` Milestone 1 done: the `kdr` binary boots → films → main menu on real data; note the
crate split, the video pipeline, and that Milestone 2 (level load + gameplay) is next. Update the
component table (`kdgame.exe` → "M1 done, Mn ongoing").

- [ ] **Step 4: Commit**

```bash
git add crates/kdgame/README.md HANDOFF.md docs/current.md
git commit -m "docs(kdgame): README + Milestone 1 done — boot→menu runs on real data"
```

- [ ] **Step 5: Finish the branch**

Invoke `superpowers:finishing-a-development-branch` to merge `feat/kdgame` (or open a PR) per the
usual flow.

---

## Self-Review

**Spec coverage** (each spec §9 done-check → task):
- §9.1 golden TSV parse → Task 8.1 (`menu_golden.rs`). ✅
- §9.2 golden config → Task 8.1 (`config_golden.rs`). ✅
- §9.3 CLI + boot FSM → Tasks 1.1, 4.1 (`cli`/`boot` units) + `boot_fsm` covered inline. ✅
- §9.4 video tolerant decode → Task 6.2 (`decode_smoke`). ✅
- §9.5 build_smoke → Task 8.1. ✅
- §9.6 deferred visual gate → Task 8.2. ✅
- §9.7 workspace green/clippy/fmt → Task 8.3. ✅
- §9.8 manual smoke → Task 7.6 Step 5. ✅
- Spec §4 crates (kdgame core/shell, video, skin_ui VideoWidget/Scene) → Phases 0,5,6,7. ✅
- Spec §5 boot/CLI/config → Phases 1,2,4,7. ✅  §6 menu → Phase 3,7. ✅  §7 video pipeline → Phase 6. ✅
- Ledger/divergences/capture/README → Task 8.2, 8.3. ✅

**Placeholder scan:** GPU-present and codec-API integration steps (Tasks 5.2, 6.2, 7.1) carry explicit
`verify against the crate/live API` sub-steps rather than invented calls — legitimate verification
steps, not content gaps. `cursor_x()/cursor_y()` in Task 7.5 are called out with an explicit
instruction to replace with tracked `self.mouse` state (not left as a silent placeholder).

**Type consistency:** `Region`/`WidgetKind`/`Widget`/`Screen` (Task 3.1) are used unchanged in Tasks
7.5/8.1. `LaunchOptions` fields (1.1) match `BootPlan::from` (4.1) and `shell::app::run` (7.6).
`FrameSource`/`Scene`/`SceneCmd`/`SceneCtx`/`UiEvent` (Task 0.2) are used consistently in Tasks
5.2/6.2/7.1/7.4/7.5. `MenuAction`/`Transition`/`next_menu` (4.1) match `MenuScene::act` (7.5).
`Assets` methods (7.3) match their callers (7.5/7.6). Binary is `kdr-game`/`kdr` throughout.

**Note on risk:** Phase 6 (H.264 decode) is the highest-risk task; it carries a spike (6.2 Step 1)
and a documented fallback. All other phases are standard Rust with unit tests.

---

