# StartUp Launcher Rust Port — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Reimplement `StartUp.exe` (the KDR data-driven skinned launcher) as a cross-platform pure-Rust app on top of a reusable skinned-window toolkit, reading the shipped `Launcher/profile.lsf`.

**Architecture:** Two crates — `crates/skin_ui` (reusable toolkit: CPU 2D blitter, polygon-mask shaped window on winit+softbuffer, TGA decode, text, hotspot widgets, `SoundPlayer` seam) and `crates/startup` (own `profile.lsf` parser + model, install/no-run gate, cross-platform launch, `.reg` export, wiring → `startup` binary). No engine crates, no `muffle`, no registry writes.

**Tech Stack:** Rust 2021, `winit`, `softbuffer`, `fontdue`, `cpal`+`symphonia` (feature-gated), `open` (URLs). Pure safe Rust in logic (`#![forbid(unsafe_code)]`); `unsafe` isolated to the winit/softbuffer surface module with `# Safety` notes.

**Spec:** `docs/superpowers/specs/2026-07-24-startup-launcher-rust-port-design.md`.
**Branch:** `feat/startup`. **Game data (read-only ground truth):** `/Volumes/T7/Games/ParadiseCrackedRemaster/Launcher/`.

---

## File Structure

### `crates/skin_ui/`
```
Cargo.toml
src/lib.rs            # module wiring + #![forbid(unsafe_code)] (except surface)
src/raster.rs         # Canvas (ARGB framebuffer) + blits
src/shape.rs          # Mask + polygon rasterize + point-in-polygon
src/tga.rs            # uncompressed TGA decode (24/32bpp)
src/text.rs           # fontdue wrapper: draw_str + word-wrap
src/audio.rs          # SoundPlayer trait + CpalSoundPlayer (feature "cpal-audio")
src/widget.rs         # Rect, Image, Hotspot<A>, SlideShow, TextPanel
src/window.rs         # winit+softbuffer surface (the ONLY unsafe-allowing module)
src/app.rs            # SkinnedWindow<A> + run()
tests/…               # unit tests per module
```

### `crates/startup/`
```
Cargo.toml
src/main.rs           # entry: load profile → build window → run
src/lib.rs            # re-exports for tests
src/lsf/mod.rs        # parser facade
src/lsf/token.rs      # tokenizer
src/lsf/parse.rs      # recursive-descent → Profile model
src/lsf/model.rs      # Profile + sub-structs
src/strres.rs         # strres.txt loader + StrRef resolve
src/tips.rs           # tips.txt loader
src/gate.rs           # InstallProbe trait + no_run single-instance lock
src/launch.rs         # exec/URL resolution + close flag
src/reg_export.rs     # keys → .reg file
src/app.rs            # Profile → skin_ui::SkinnedWindow<HotspotAction>
recon/RECON.md        # Phase-0 recon note
oracle/portmap.json   # recon-fn → our-symbol map (NOT export-gated)
oracle/map/StartUp.json
oracle/KNOWN_DIVERGENCES.md
tests/…               # golden parser, strres/tips, gate, launch, reg, visual gate
tests/fixtures/       # tiny synthetic .lsf; committed reference screenshot (Phase 3)
```

**Global note on TDD ordering:** every task = write failing test → run (see it fail) → minimal impl → run (pass) → commit. Commit messages use the module prefix (e.g. `feat(skin_ui): …`, `feat(startup): …`).

---

## Phase 0 — Recon finalize + workspace skeleton

### Task 0.1: Finalize recon (registry hive + `.reg` values) → RECON.md

**Files:**
- Create: `crates/startup/recon/RECON.md`
- Create: `crates/startup/oracle/map/StartUp.json`

- [ ] **Step 1: Decompile the registry read/write path**

Run (idalib, on a /tmp copy — matches `docs/00-canonical-module-flow.md`). NOTE: `tools/ida_dump.py`
is driven by **environment variables**, not `--flags`: `TARGET` (binary), `OUTDIR` (out dir),
`DUMP_EAS` (comma-separated addresses to decompile), `DUMP_IMPORTS` (imports to xref → decompile
callers), `DUMP_STRINGS` (strings to xref). Image base `0x400000`.
```bash
cd /Users/petrpopov/Developer/projects/main/kdr
cp "/Volumes/T7/Games/ParadiseCrackedRemaster/StartUp.exe" /tmp/StartUp.exe
# Find who calls the XRegistry RegOpenKeyA wrapper (sub_4146B0) and with which HKEY constant,
# and the value name(s) written by RegSetValueExA (sub_41AA70):
TARGET=/tmp/StartUp.exe OUTDIR=/tmp/su_reg DUMP_IMPORTS=RegOpenKeyA,RegSetValueExA,RegQueryValueExA \
  .venv-ida/bin/python tools/ida_dump.py
TARGET=/tmp/StartUp.exe OUTDIR=/tmp/su_reg2 DUMP_EAS=0x4146b0,0x41aa70,0x41b310 \
  .venv-ida/bin/python tools/ida_dump.py
```
Expected: recover the HIVE constant passed into `RegOpenKeyA` — `HKEY_LOCAL_MACHINE` (`0x80000002`)
or `HKEY_CURRENT_USER` (`0x80000001`) — and the value name(s) (e.g. `install`).

**De-risk (do NOT get stuck):** the hive only affects the generated `.reg` header (registry stays
clean by default; the user imports the `.reg` manually), so it is a minor detail. If idalib is
unavailable or the hive can't be pinned in ONE reasonable attempt, **default to `HKEY_LOCAL_MACHINE`
and record the caveat** ("HKCU possible; re-verify with the command above") in RECON.md. Do not block
the module on this.

- [ ] **Step 2: Write `crates/startup/recon/RECON.md`**

Capture (prose, no code): the 6 imported subsystems, the `LauncherA`/VS2003 identity, the profile.lsf grammar (from spec §2), the 6 hotspots with exact rects/actions, the animation + tips defs, the **registry hive + exact value names** recovered in Step 1, and the "no shared code with the in-game journal" proof (imports table). Reference the spec. Note the target functions: `WinMain@… (sub_41DA60/sub_41D4A0/sub_41D550)`, launch `sub_41A670` (ShellExecute), window build `sub_41CEF0`, XRegistry `sub_4146B0/sub_41AA70/sub_41B310/sub_414240`, config file reader `sub_43BB70/sub_43BDB0`.

- [ ] **Step 3: Write `crates/startup/oracle/map/StartUp.json`**

A JSON list of the target functions with `{rva, name, role, caveat}` (image base `0x400000`): the WinMain trio, `sub_41A670` (launch/ShellExecute), `sub_41CEF0` (skinned-window build), the XRegistry quartet, the config reader pair. Mark entries verified vs recon; caveat any unverified.

- [ ] **Step 4: Commit**

```bash
git add crates/startup/recon/RECON.md crates/startup/oracle/map/StartUp.json
git commit -m "recon(startup): finalize registry hive/values + target-fn map"
```

### Task 0.2: Create both crate skeletons + register in workspace

**Files:**
- Create: `crates/skin_ui/Cargo.toml`, `crates/skin_ui/src/lib.rs`
- Create: `crates/startup/Cargo.toml`, `crates/startup/src/lib.rs`, `crates/startup/src/main.rs`
- Modify: `Cargo.toml` (workspace deps)

- [ ] **Step 1: Add workspace deps**

Modify root `Cargo.toml` `[workspace.dependencies]` — add:
```toml
winit = "0.30"
softbuffer = "0.4"
fontdue = "0.9"
open = "5"
```
(`cpal` and `symphonia` are already present.)

- [ ] **Step 2: `crates/skin_ui/Cargo.toml`**

```toml
[package]
name = "skin_ui"
version.workspace = true
edition.workspace = true
license.workspace = true
repository.workspace = true
description = "KDR — reusable cross-platform skinned shaped-window toolkit (CPU blitter on winit+softbuffer)"

[features]
default = ["cpal-audio"]
cpal-audio = ["dep:cpal", "dep:symphonia"]

[dependencies]
winit.workspace = true
softbuffer.workspace = true
fontdue.workspace = true
cpal = { workspace = true, optional = true }
symphonia = { workspace = true, optional = true }
```

- [ ] **Step 3: `crates/skin_ui/src/lib.rs`**

```rust
//! Reusable cross-platform skinned shaped-window toolkit.
//! Logic is safe Rust; `unsafe` is confined to `window` (the winit/softbuffer surface).
#![cfg_attr(not(feature = "cpal-audio"), forbid(unsafe_code))]

pub mod raster;
pub mod shape;
pub mod tga;
pub mod text;
pub mod widget;
#[cfg(feature = "cpal-audio")]
pub mod audio;
pub mod window;
pub mod app;
```

- [ ] **Step 4: `crates/startup` skeleton**

`crates/startup/Cargo.toml`:
```toml
[package]
name = "startup"
version.workspace = true
edition.workspace = true
license.workspace = true
repository.workspace = true
description = "KDR — cross-platform reimplementation of StartUp.exe (data-driven skinned launcher)"

[[bin]]
name = "startup"
path = "src/main.rs"

[dependencies]
skin_ui = { path = "../skin_ui" }
open.workspace = true
```
`crates/startup/src/lib.rs`:
```rust
#![forbid(unsafe_code)]
pub mod lsf;
pub mod strres;
pub mod tips;
pub mod gate;
pub mod launch;
pub mod reg_export;
pub mod app;
```
`crates/startup/src/main.rs`:
```rust
fn main() {
    // wired in Task 2.8
    eprintln!("startup: not yet wired");
}
```
Create empty module stubs so it compiles: each `pub mod` file with a `//!` doc line (filled by later tasks). For now:
```rust
// src/lsf/mod.rs
pub mod token; pub mod parse; pub mod model;
```
and one-line stub files for the rest.

- [ ] **Step 5: Verify workspace builds**

Run: `cargo build -p skin_ui -p startup`
Expected: PASS (empty crates compile). Note: workspace `members = ["crates/*"]` already globs both in.

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml crates/skin_ui crates/startup
git commit -m "chore(startup,skin_ui): scaffold crates + workspace deps"
```

---

## Phase 1 — `skin_ui` toolkit (bottom-up, TDD)

### Task 1.1: `raster` — Canvas framebuffer + blits

**Files:**
- Create: `crates/skin_ui/src/raster.rs`
- Test: inline `#[cfg(test)]` in the same file

- [ ] **Step 1: Write failing tests**

```rust
//! CPU framebuffer. Pixels are `0xAARRGGBB` (straight alpha).
pub struct Canvas {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u32>, // len == w*h, 0xAARRGGBB
}

impl Canvas {
    pub fn new(w: u32, h: u32) -> Self { Self { w, h, px: vec![0; (w * h) as usize] } }
    pub fn fill(&mut self, argb: u32) { for p in &mut self.px { *p = argb; } }
    #[inline] pub fn get(&self, x: u32, y: u32) -> u32 { self.px[(y * self.w + x) as usize] }
    #[inline] fn set(&mut self, x: u32, y: u32, v: u32) { self.px[(y * self.w + x) as usize] = v; }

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
            if ty < 0 || ty >= self.h as i32 { continue; }
            for sx in 0..src.w {
                let tx = dx + sx as i32;
                if tx < 0 || tx >= self.w as i32 { continue; }
                let s = src.get(sx, sy);
                let out = if alpha { over(s, self.get(tx as u32, ty as u32)) } else { s };
                self.set(tx as u32, ty as u32, out);
            }
        }
    }
}

/// Source-over: `s` over `d`, both 0xAARRGGBB straight alpha.
pub fn over(s: u32, d: u32) -> u32 {
    let sa = (s >> 24) & 0xFF;
    if sa == 0xFF { return s; }
    if sa == 0 { return d; }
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
    #[test] fn opaque_blit_copies() {
        let mut c = Canvas::new(4, 4); c.fill(0xFF000000);
        let mut s = Canvas::new(2, 2); s.fill(0xFFFF0000);
        c.blit_opaque(&s, 1, 1);
        assert_eq!(c.get(0, 0), 0xFF000000);
        assert_eq!(c.get(1, 1), 0xFFFF0000);
        assert_eq!(c.get(2, 2), 0xFFFF0000);
    }
    #[test] fn alpha_blit_composites() {
        let mut c = Canvas::new(1, 1); c.fill(0xFF000000); // opaque black
        let mut s = Canvas::new(1, 1); s.fill(0x80FF0000); // 50% red
        c.blit_alpha(&s, 0, 0);
        let p = c.get(0, 0);
        assert_eq!((p >> 24) & 0xFF, 0xFF);            // opaque result
        assert!(((p >> 16) & 0xFF) > 0x70 && ((p >> 16) & 0xFF) < 0x90); // ~half red
    }
    #[test] fn blit_clips_offscreen() {
        let mut c = Canvas::new(2, 2); c.fill(0);
        let mut s = Canvas::new(2, 2); s.fill(0xFFFFFFFF);
        c.blit_opaque(&s, -1, -1); // only src(1,1) lands at (0,0)
        assert_eq!(c.get(0, 0), 0xFFFFFFFF);
        assert_eq!(c.get(1, 1), 0);
    }
}
```

- [ ] **Step 2: Run — expect FAIL** (module empty). `cargo test -p skin_ui raster`
- [ ] **Step 3: Implement** — paste the non-test code above into `src/raster.rs`.
- [ ] **Step 4: Run — expect PASS.** `cargo test -p skin_ui raster`
- [ ] **Step 5: Commit** — `git add crates/skin_ui/src/raster.rs && git commit -m "feat(skin_ui): raster Canvas + opaque/alpha blits"`

### Task 1.2: `shape` — polygon Mask + point-in-polygon

**Files:** Create `crates/skin_ui/src/shape.rs`

- [ ] **Step 1: Write failing tests + API**

```rust
//! Polygon → pixel mask (window shape) + hit-testing.

/// Even-odd point-in-polygon (ray cast). `pts` = closed polygon vertices (last→first implied).
pub fn point_in_polygon(pts: &[(i32, i32)], x: i32, y: i32) -> bool {
    let n = pts.len();
    if n < 3 { return false; }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = (pts[i].0 as f64, pts[i].1 as f64);
        let (xj, yj) = (pts[j].0 as f64, pts[j].1 as f64);
        let (px, py) = (x as f64, y as f64);
        let intersect = ((yi > py) != (yj > py))
            && (px < (xj - xi) * (py - yi) / (yj - yi) + xi);
        if intersect { inside = !inside; }
        j = i;
    }
    inside
}

/// Bounding box (w,h) of a polygon assuming min corner at origin (profile regions start at 0).
pub fn bbox(pts: &[(i32, i32)]) -> (u32, u32) {
    let maxx = pts.iter().map(|p| p.0).max().unwrap_or(0);
    let maxy = pts.iter().map(|p| p.1).max().unwrap_or(0);
    ((maxx.max(0) + 1) as u32, (maxy.max(0) + 1) as u32)
}

pub struct Mask { pub w: u32, pub h: u32, pub bits: Vec<bool> }

impl Mask {
    /// Rasterize a polygon into a w×h boolean mask (true = inside).
    pub fn from_polygon(pts: &[(i32, i32)], w: u32, h: u32) -> Self {
        let mut bits = vec![false; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                if point_in_polygon(pts, x as i32, y as i32) {
                    bits[(y * w + x) as usize] = true;
                }
            }
        }
        Self { w, h, bits }
    }
    #[inline] pub fn contains(&self, x: u32, y: u32) -> bool {
        x < self.w && y < self.h && self.bits[(y * self.w + x) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SQUARE: &[(i32, i32)] = &[(0, 0), (10, 0), (10, 10), (0, 10)];
    #[test] fn inside_and_outside() {
        assert!(point_in_polygon(SQUARE, 5, 5));
        assert!(!point_in_polygon(SQUARE, 50, 50));
    }
    #[test] fn bbox_from_max() { assert_eq!(bbox(SQUARE), (11, 11)); }
    #[test] fn mask_fills_interior() {
        let m = Mask::from_polygon(SQUARE, 11, 11);
        assert!(m.contains(5, 5));
        assert!(!m.contains(10, 10) || m.contains(1, 1)); // corner boundary is impl-defined; interior true
        assert!(m.contains(1, 1));
    }
}
```

- [ ] **Step 2: Run — FAIL.** `cargo test -p skin_ui shape`
- [ ] **Step 3: Implement** (paste non-test code).
- [ ] **Step 4: Run — PASS.**
- [ ] **Step 5: Commit** — `git commit -am "feat(skin_ui): polygon Mask + point-in-polygon hit-test"`

### Task 1.3: `tga` — uncompressed TGA decode (24/32bpp)

**Files:** Create `crates/skin_ui/src/tga.rs`

- [ ] **Step 1: Write failing tests + API**

```rust
//! Minimal uncompressed TGA decoder (image type 2, 24/32 bpp) → raster::Canvas (ARGB).
use crate::raster::Canvas;

#[derive(Debug)]
pub enum TgaError { TooShort, Unsupported(u8), BadBpp(u8) }

/// Decode an uncompressed (type 2) 24- or 32-bpp TGA. Handles the vertical-flip bit.
pub fn decode(bytes: &[u8]) -> Result<Canvas, TgaError> {
    if bytes.len() < 18 { return Err(TgaError::TooShort); }
    let id_len = bytes[0] as usize;
    let img_type = bytes[2];
    if img_type != 2 { return Err(TgaError::Unsupported(img_type)); }
    let w = u16::from_le_bytes([bytes[12], bytes[13]]) as u32;
    let h = u16::from_le_bytes([bytes[14], bytes[15]]) as u32;
    let bpp = bytes[16];
    let desc = bytes[17];
    let top_down = desc & 0x20 != 0; // bit5: 1 = origin top-left
    let (bpb, has_alpha) = match bpp { 24 => (3usize, false), 32 => (4usize, true), b => return Err(TgaError::BadBpp(b)) };
    let off = 18 + id_len;
    let need = off + (w * h) as usize * bpb;
    if bytes.len() < need { return Err(TgaError::TooShort); }
    let mut c = Canvas::new(w, h);
    for row in 0..h {
        let src_row = if top_down { row } else { h - 1 - row };
        for col in 0..w {
            let i = off + ((src_row * w + col) as usize) * bpb;
            let b = bytes[i] as u32;      // TGA is BGRA
            let g = bytes[i + 1] as u32;
            let r = bytes[i + 2] as u32;
            let a = if has_alpha { bytes[i + 3] as u32 } else { 0xFF };
            c.px[(row * w + col) as usize] = (a << 24) | (r << 16) | (g << 8) | b;
        }
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Build a 1×1 uncompressed 32bpp TGA (BGRA), bottom-up.
    fn tga_1x1_bgra(b: u8, g: u8, r: u8, a: u8) -> Vec<u8> {
        let mut v = vec![0u8; 18];
        v[2] = 2; v[12] = 1; v[14] = 1; v[16] = 32;
        v.extend_from_slice(&[b, g, r, a]);
        v
    }
    #[test] fn decodes_32bpp_pixel() {
        let png = tga_1x1_bgra(0x11, 0x22, 0x33, 0x80);
        let c = decode(&png).unwrap();
        assert_eq!(c.get(0, 0), 0x80_33_22_11);
    }
    #[test] fn rejects_rle() {
        let mut v = tga_1x1_bgra(0, 0, 0, 0); v[2] = 10;
        assert!(matches!(decode(&v), Err(TgaError::Unsupported(10))));
    }
    #[test] fn decodes_real_shipped_tga() {
        // Env-gated on the real game dir; skips cleanly in CI.
        let base = std::path::Path::new("/Volumes/T7/Games/ParadiseCrackedRemaster/Launcher/images");
        let p = base.join("options.tga");
        if !p.exists() { return; }
        let c = decode(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!((c.w, c.h), (144, 29)); // matches hotspot rect {44,334,188,363}
    }
}
```

- [ ] **Step 2: Run — FAIL.** `cargo test -p skin_ui tga`
- [ ] **Step 3: Implement** (paste).
- [ ] **Step 4: Run — PASS** (real-TGA test skips if the drive isn't mounted).
- [ ] **Step 5: Commit** — `git commit -am "feat(skin_ui): uncompressed TGA decoder (24/32bpp)"`

### Task 1.4: `text` — fontdue draw + word-wrap

**Files:** Create `crates/skin_ui/src/text.rs`; add a bundled font at `crates/skin_ui/assets/DejaVuSans.ttf`

- [ ] **Step 1: Add a bundled font**

```bash
# DejaVu Sans is a permissive, widely available cross-platform font.
mkdir -p crates/skin_ui/assets
cp /System/Library/Fonts/Supplemental/DejaVuSans.ttf crates/skin_ui/assets/ 2>/dev/null \
  || cp "$(fc-match -f '%{file}' DejaVuSans 2>/dev/null)" crates/skin_ui/assets/DejaVuSans.ttf
ls -l crates/skin_ui/assets/DejaVuSans.ttf
```
(If neither path exists, download DejaVuSans.ttf from the DejaVu project into that path. It is committed with the crate.)

- [ ] **Step 2: Write failing tests + API**

```rust
//! Text rasterization over a Canvas via fontdue + greedy word-wrap.
use crate::raster::{over, Canvas};
use fontdue::Font;

pub struct TextRenderer { font: Font }

impl TextRenderer {
    pub fn from_bytes(ttf: &[u8]) -> Self {
        Self { font: Font::from_bytes(ttf, fontdue::FontSettings::default()).expect("valid ttf") }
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
                    if cov == 0 { continue; }
                    let a = cov * sa / 255;
                    let tx = pen_x + m.xmin + gx as i32;
                    let ty = y + ascent - m.height as i32 - m.ymin + gy as i32;
                    if tx < 0 || ty < 0 || tx >= canvas.w as i32 || ty >= canvas.h as i32 { continue; }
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
        s.chars().map(|c| self.font.metrics(c, px).advance_width as i32).sum()
    }
    /// Greedy word-wrap into lines no wider than `max_w` px.
    pub fn wrap(&self, s: &str, max_w: i32, px: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut cur = String::new();
        for word in s.split_whitespace() {
            let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
            if self.measure(&cand, px) > max_w && !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
                cur = word.to_string();
            } else {
                cur = cand;
            }
        }
        if !cur.is_empty() { lines.push(cur); }
        lines
    }
}

pub const BUNDLED_FONT: &[u8] = include_bytes!("../assets/DejaVuSans.ttf");

#[cfg(test)]
mod tests {
    use super::*;
    fn tr() -> TextRenderer { TextRenderer::from_bytes(BUNDLED_FONT) }
    #[test] fn measure_is_positive() { assert!(tr().measure("hello", 16.0) > 0); }
    #[test] fn wrap_splits_long_text() {
        let lines = tr().wrap("aaa bbb ccc ddd eee fff", 40, 16.0);
        assert!(lines.len() > 1);
        assert!(lines.iter().all(|l| tr().measure(l, 16.0) <= 40 || !l.contains(' ')));
    }
    #[test] fn draw_marks_pixels() {
        let mut c = Canvas::new(64, 32); c.fill(0xFF000000);
        tr().draw_str(&mut c, 2, 2, "X", 20.0, 0xFFFFFFFF);
        assert!(c.px.iter().any(|&p| p != 0xFF000000)); // something was drawn
    }
}
```

- [ ] **Step 3: Run — FAIL.** `cargo test -p skin_ui text`
- [ ] **Step 4: Implement** (paste).
- [ ] **Step 5: Run — PASS.**
- [ ] **Step 6: Commit** — `git add crates/skin_ui/src/text.rs crates/skin_ui/assets && git commit -m "feat(skin_ui): fontdue text draw + word-wrap (bundled DejaVu)"`

### Task 1.5: `audio` — SoundPlayer trait + CpalSoundPlayer

**Files:** Create `crates/skin_ui/src/audio.rs`

- [ ] **Step 1: Write API + tests (decode-only test; live device is ignored)**

```rust
//! One-shot WAV playback seam. `SoundPlayer` is the toolkit contract; `CpalSoundPlayer`
//! is the default impl (cpal output + symphonia WAV decode). Fire-and-forget UI sounds.
use std::path::Path;

pub trait SoundPlayer {
    /// Play a sound once (button click / intro). Non-blocking.
    fn play_oneshot(&self, path: &Path);
    /// Play the hover sound, stopping any previous hover voice. Default: same as oneshot.
    fn play_hover(&self, path: &Path) { self.play_oneshot(path); }
}

/// A no-op player for headless tests / when audio is disabled.
pub struct SilentPlayer;
impl SoundPlayer for SilentPlayer { fn play_oneshot(&self, _p: &Path) {} }

/// Decode a WAV file to interleaved f32 samples + sample rate. Used by CpalSoundPlayer and tests.
pub fn decode_wav(path: &Path) -> Option<(Vec<f32>, u32, u16)> {
    use symphonia::core::audio::Signal;
    use symphonia::core::codecs::DecoderOptions;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;
    let file = std::fs::File::open(path).ok()?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new(); hint.with_extension("wav");
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default()).ok()?;
    let mut format = probed.format;
    let track = format.default_track()?.clone();
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default()).ok()?;
    let rate = track.codec_params.sample_rate?;
    let ch = track.codec_params.channels.map(|c| c.count() as u16).unwrap_or(1);
    let mut out = Vec::new();
    while let Ok(packet) = format.next_packet() {
        if let Ok(buf) = decoder.decode(&packet) {
            let mut sb = symphonia::core::audio::SampleBuffer::<f32>::new(
                buf.capacity() as u64, *buf.spec());
            sb.copy_interleaved_ref(buf);
            out.extend_from_slice(sb.samples());
        }
    }
    Some((out, rate, ch))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn silent_is_noop() { SilentPlayer.play_oneshot(Path::new("/nope")); }
    #[test] fn decodes_real_wav() {
        let p = Path::new("/Volumes/T7/Games/ParadiseCrackedRemaster/Launcher/sounds/pressed.wav");
        if !p.exists() { return; }
        let (s, rate, ch) = decode_wav(p).expect("decode");
        assert!(!s.is_empty() && rate > 0 && ch >= 1);
    }
}
```

- [ ] **Step 2: Add `CpalSoundPlayer` (live output; not unit-tested)**

Append to `audio.rs`:
```rust
use std::sync::{Arc, Mutex};

/// cpal-backed one-shot player. Mixes queued voices into the default output device.
pub struct CpalSoundPlayer { voices: Arc<Mutex<Vec<Voice>>>, _stream: cpal::Stream, rate: u32, ch: u16 }
struct Voice { samples: Arc<Vec<f32>>, pos: usize, hover: bool }

impl CpalSoundPlayer {
    pub fn new() -> Option<Self> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let device = cpal::default_host().default_output_device()?;
        let cfg = device.default_output_config().ok()?;
        let rate = cfg.sample_rate().0; let ch = cfg.channels();
        let voices: Arc<Mutex<Vec<Voice>>> = Arc::new(Mutex::new(Vec::new()));
        let v2 = voices.clone();
        let stream = device.build_output_stream(
            &cfg.config(),
            move |data: &mut [f32], _| {
                for s in data.iter_mut() { *s = 0.0; }
                let mut vs = v2.lock().unwrap();
                for v in vs.iter_mut() {
                    for s in data.iter_mut() {
                        if v.pos < v.samples.len() { *s += v.samples[v.pos]; v.pos += 1; }
                    }
                }
                vs.retain(|v| v.pos < v.samples.len());
            },
            |e| eprintln!("cpal: {e}"), None).ok()?;
        stream.play().ok()?;
        Some(Self { voices, _stream: stream, rate, ch })
    }
    fn enqueue(&self, path: &Path, hover: bool) {
        if let Some((mut s, r, c)) = decode_wav(path) {
            s = resample_to(&s, r, c, self.rate, self.ch);
            let mut vs = self.voices.lock().unwrap();
            if hover { vs.retain(|v| !v.hover); }
            vs.push(Voice { samples: Arc::new(s), pos: 0, hover });
        }
    }
}
impl SoundPlayer for CpalSoundPlayer {
    fn play_oneshot(&self, p: &Path) { self.enqueue(p, false); }
    fn play_hover(&self, p: &Path) { self.enqueue(p, true); }
}

/// Nearest-neighbour resample + channel adapt (UI beeps: quality is not critical).
fn resample_to(src: &[f32], sr: u32, sc: u16, dr: u32, dc: u16) -> Vec<f32> {
    let frames = src.len() / sc.max(1) as usize;
    let out_frames = (frames as u64 * dr as u64 / sr.max(1) as u64) as usize;
    let mut out = Vec::with_capacity(out_frames * dc as usize);
    for f in 0..out_frames {
        let sf = (f as u64 * sr as u64 / dr as u64) as usize;
        for c in 0..dc {
            let sc_idx = (c as usize).min(sc as usize - 1);
            out.push(src.get(sf * sc as usize + sc_idx).copied().unwrap_or(0.0));
        }
    }
    out
}
```
(`_stream` kept alive in the struct; dropping stops audio.) Add `#[test] #[ignore] fn opens_device()` that constructs `CpalSoundPlayer::new()` — ignored so CI doesn't need a device.

- [ ] **Step 3: Run — FAIL then implement then PASS.** `cargo test -p skin_ui audio`
- [ ] **Step 4: Commit** — `git commit -am "feat(skin_ui): SoundPlayer trait + CpalSoundPlayer (cpal+symphonia)"`

### Task 1.6: `widget` — Rect, Hotspot state machine, SlideShow, TextPanel

**Files:** Create `crates/skin_ui/src/widget.rs`

- [ ] **Step 1: Write API + tests (the state machine is the testable core)**

```rust
//! Widgets: geometry + hotspot state machine + slideshow + text panel. Render-agnostic.
use crate::raster::Canvas;
pub type Image = Canvas;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect { pub l: i32, pub t: i32, pub r: i32, pub b: i32 }
impl Rect {
    pub fn new(l: i32, t: i32, r: i32, b: i32) -> Self { Self { l, t, r, b } }
    pub fn w(&self) -> i32 { self.r - self.l }
    pub fn h(&self) -> i32 { self.b - self.t }
    pub fn contains(&self, x: i32, y: i32) -> bool { x >= self.l && x < self.r && y >= self.t && y < self.b }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotspotState { Normal, Hover, Pressed, Disabled }

#[derive(Default)]
pub struct HotspotImages {
    pub normal: Option<Image>,
    pub selected: Option<Image>,
    pub pressed: Option<Image>,
    pub disabled: Option<Image>,
}
#[derive(Default, Clone)]
pub struct HotspotSounds { pub mouse_click: Option<std::path::PathBuf>, pub mouse_over: Option<std::path::PathBuf> }

pub struct Hotspot<A> {
    pub rect: Rect,
    pub images: HotspotImages,
    pub sounds: HotspotSounds,
    pub action: A,
    pub state: HotspotState,
}

/// Result of feeding an input event to a hotspot: which side effects the app must run.
#[derive(Default, PartialEq, Debug)]
pub struct HotspotFx { pub play_over: bool, pub play_click: bool, pub fire: bool, pub redraw: bool }

impl<A: Clone> Hotspot<A> {
    pub fn new(rect: Rect, images: HotspotImages, sounds: HotspotSounds, action: A) -> Self {
        Self { rect, images, sounds, action, state: HotspotState::Normal }
    }
    pub fn image(&self) -> Option<&Image> {
        let pick = |o: &Option<Image>, f: &Option<Image>| o.as_ref().or(f.as_ref());
        match self.state {
            HotspotState::Normal => self.images.normal.as_ref(),
            HotspotState::Hover => pick(&self.images.selected, &self.images.normal),
            HotspotState::Pressed => pick(&self.images.pressed, &self.images.selected)
                .or(self.images.normal.as_ref()),
            HotspotState::Disabled => pick(&self.images.disabled, &self.images.normal),
        }
    }
    /// Mouse moved to (x,y) with button state `down`. Returns side effects.
    pub fn on_mouse(&mut self, x: i32, y: i32, down: bool) -> HotspotFx {
        if self.state == HotspotState::Disabled { return HotspotFx::default(); }
        let inside = self.rect.contains(x, y);
        let mut fx = HotspotFx::default();
        let new = match (inside, down) {
            (true, true) => HotspotState::Pressed,
            (true, false) => HotspotState::Hover,
            (false, _) => HotspotState::Normal,
        };
        if new != self.state {
            if new == HotspotState::Hover && self.state == HotspotState::Normal { fx.play_over = true; }
            fx.redraw = true;
            self.state = new;
        }
        fx
    }
    /// Button released at (x,y). Fires the action if released inside after a press.
    pub fn on_release(&mut self, x: i32, y: i32) -> HotspotFx {
        if self.state == HotspotState::Disabled { return HotspotFx::default(); }
        let mut fx = HotspotFx::default();
        if self.state == HotspotState::Pressed && self.rect.contains(x, y) {
            fx.play_click = true; fx.fire = true;
        }
        self.state = if self.rect.contains(x, y) { HotspotState::Hover } else { HotspotState::Normal };
        fx.redraw = true;
        fx
    }
}

pub struct SlideShow { pub images: Vec<Image>, pub origin: (i32, i32), pub delay_secs: u64, pub idx: usize }
impl SlideShow {
    pub fn new(images: Vec<Image>, origin: (i32, i32), delay_secs: u64) -> Self {
        Self { images, origin, delay_secs, idx: 0 }
    }
    pub fn advance(&mut self) { if !self.images.is_empty() { self.idx = (self.idx + 1) % self.images.len(); } }
    pub fn current(&self) -> Option<&Image> { self.images.get(self.idx) }
}

pub struct TextPanel { pub rect: Rect, pub lines: Vec<String>, pub px: f32, pub color: u32 }

#[cfg(test)]
mod tests {
    use super::*;
    fn img(w: u32, h: u32) -> Image { let mut c = Canvas::new(w, h); c.fill(0xFF00FF00); c }
    fn hs() -> Hotspot<u8> {
        let mut im = HotspotImages::default();
        im.normal = Some(img(10, 10)); im.selected = Some(img(10, 10)); im.pressed = Some(img(10, 10));
        Hotspot::new(Rect::new(0, 0, 10, 10), im, HotspotSounds::default(), 42u8)
    }
    #[test] fn hover_plays_over_once() {
        let mut h = hs();
        let fx = h.on_mouse(5, 5, false);
        assert!(fx.play_over && h.state == HotspotState::Hover);
        let fx2 = h.on_mouse(6, 6, false); // still hover
        assert!(!fx2.play_over);
    }
    #[test] fn press_then_release_inside_fires() {
        let mut h = hs();
        h.on_mouse(5, 5, false);
        h.on_mouse(5, 5, true);
        assert_eq!(h.state, HotspotState::Pressed);
        let fx = h.on_release(5, 5);
        assert!(fx.fire && fx.play_click);
    }
    #[test] fn release_outside_does_not_fire() {
        let mut h = hs();
        h.on_mouse(5, 5, true);
        let fx = h.on_release(50, 50);
        assert!(!fx.fire);
    }
    #[test] fn disabled_ignores_input() {
        let mut h = hs(); h.state = HotspotState::Disabled;
        assert_eq!(h.on_mouse(5, 5, true), HotspotFx::default());
    }
    #[test] fn slideshow_cycles() {
        let mut s = SlideShow::new(vec![img(2, 2), img(2, 2)], (0, 0), 60);
        assert_eq!(s.idx, 0); s.advance(); assert_eq!(s.idx, 1); s.advance(); assert_eq!(s.idx, 0);
    }
}
```

- [ ] **Step 2: Run — FAIL → implement → PASS.** `cargo test -p skin_ui widget`
- [ ] **Step 3: Commit** — `git commit -am "feat(skin_ui): widgets — Hotspot state machine + SlideShow + TextPanel"`

### Task 1.7: `app` — SkinnedWindow compositor (headless-testable render)

**Files:** Create `crates/skin_ui/src/app.rs`

- [ ] **Step 1: Write API + a headless composite test**

```rust
//! SkinnedWindow: owns the skin data + composites a frame. The winit event loop (window.rs)
//! drives it; the compositor itself is pure and unit-tested by rendering to a Canvas.
use crate::raster::Canvas;
use crate::shape::Mask;
use crate::widget::{Hotspot, SlideShow, TextPanel};
use crate::text::TextRenderer;

#[derive(PartialEq, Debug)]
pub enum Flow { Continue, Close }

pub struct SkinnedWindow<A> {
    pub background: Canvas,
    pub mask: Mask,
    pub title: String,
    pub start_sound: Option<std::path::PathBuf>,
    pub slideshow: Option<SlideShow>,
    pub tips: Option<TextPanel>,
    pub hotspots: Vec<Hotspot<A>>,
}

impl<A: Clone> SkinnedWindow<A> {
    /// Composite one frame into a fresh Canvas: background → slideshow → hotspots → tips,
    /// all clipped to the polygon mask. Deterministic; used by the visual gate.
    pub fn render(&self, text: &TextRenderer) -> Canvas {
        let mut c = Canvas::new(self.background.w, self.background.h);
        c.blit_opaque(&self.background, 0, 0);
        if let Some(ss) = &self.slideshow {
            if let Some(img) = ss.current() { c.blit_alpha(img, ss.origin.0, ss.origin.1); }
        }
        for h in &self.hotspots {
            if let Some(img) = h.image() { c.blit_alpha(img, h.rect.l, h.rect.t); }
        }
        if let Some(tp) = &self.tips {
            let mut y = tp.rect.t;
            for line in &tp.lines {
                if y + tp.px as i32 > tp.rect.b { break; }
                text.draw_str(&mut c, tp.rect.l, y, line, tp.px, tp.color);
                y += (tp.px * 1.3) as i32;
            }
        }
        // Clip to mask: zero out pixels outside the polygon (transparent).
        for y in 0..c.h {
            for x in 0..c.w {
                if !self.mask.contains(x, y) { c.px[(y * c.w + x) as usize] = 0; }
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
    #[test] fn render_clips_to_mask() {
        let mut bg = Canvas::new(4, 4); bg.fill(0xFFFFFFFF);
        // triangle mask covering top-left
        let mask = Mask::from_polygon(&[(0, 0), (4, 0), (0, 4)], 4, 4);
        let w: SkinnedWindow<()> = SkinnedWindow {
            background: bg, mask, title: "t".into(), start_sound: None,
            slideshow: None, tips: None, hotspots: vec![],
        };
        let c = w.render(&TextRenderer::from_bytes(BUNDLED_FONT));
        assert_eq!(c.get(0, 0), 0xFFFFFFFF);     // inside mask
        assert_eq!(c.get(3, 3) >> 24, 0);        // outside mask → transparent
    }
}
```

- [ ] **Step 2: Run — FAIL → implement → PASS.** `cargo test -p skin_ui app`
- [ ] **Step 3: Commit** — `git commit -am "feat(skin_ui): SkinnedWindow deterministic compositor"`

### Task 1.8: `window` — winit + softbuffer live surface + event loop

**Files:** Create `crates/skin_ui/src/window.rs`; add example `crates/skin_ui/examples/demo.rs`

> This is the only module allowed `unsafe` (softbuffer surface from a raw window handle). The GUI
> event loop cannot be meaningfully unit-tested; it is verified by the `demo` example (manual smoke)
> and the deterministic compositor (Task 1.7). Keep logic thin: translate winit events → hotspot
> `on_mouse`/`on_release`, run `SoundPlayer` on `HotspotFx`, call `on_action` on `fire`, present
> `SkinnedWindow::render()`.

- [ ] **Step 1: Implement `window.rs`**

```rust
//! Live winit+softbuffer surface + event loop. `unsafe` confined here.
use crate::app::{Flow, SkinnedWindow};
use crate::audio::SoundPlayer;
use crate::text::TextRenderer;
use std::num::NonZeroU32;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

pub fn run<A: Clone, S: SoundPlayer, F: FnMut(A) -> Flow>(
    win: SkinnedWindow<A>, text: TextRenderer, sound: S, on_action: F,
) {
    let event_loop = EventLoop::new().expect("event loop");
    let mut app = Driver { win, text, sound, on_action, mouse: (0, 0), down: false, gfx: None, started: false };
    event_loop.run_app(&mut app).expect("run");
}

struct Gfx {
    window: std::rc::Rc<Window>,
    surface: softbuffer::Surface<std::rc::Rc<Window>, std::rc::Rc<Window>>,
}
struct Driver<A, S, F> {
    win: SkinnedWindow<A>, text: TextRenderer, sound: S, on_action: F,
    mouse: (i32, i32), down: bool, gfx: Option<Gfx>, started: bool,
}

impl<A: Clone, S: SoundPlayer, F: FnMut(A) -> Flow> ApplicationHandler for Driver<A, S, F> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let (w, h) = (self.win.background.w, self.win.background.h);
        let attrs = Window::default_attributes()
            .with_decorations(false).with_transparent(true).with_resizable(false)
            .with_title(self.win.title.clone())
            .with_inner_size(winit::dpi::PhysicalSize::new(w, h));
        let window = std::rc::Rc::new(el.create_window(attrs).expect("window"));
        let context = softbuffer::Context::new(window.clone()).expect("ctx");
        let mut surface = softbuffer::Surface::new(&context, window.clone()).expect("surface");
        surface.resize(NonZeroU32::new(w).unwrap(), NonZeroU32::new(h).unwrap()).unwrap();
        self.gfx = Some(Gfx { window, surface });
        if !self.started {
            self.started = true;
            if let Some(p) = &self.win.start_sound { self.sound.play_oneshot(p); }
        }
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse = (position.x as i32, position.y as i32);
                self.dispatch_move(); self.request_redraw();
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                self.down = state == ElementState::Pressed;
                if self.down {
                    // window drag if pressed outside all hotspots but inside mask
                    let (x, y) = self.mouse;
                    let on_hotspot = self.win.hotspots.iter().any(|h| h.rect.contains(x, y));
                    if !on_hotspot {
                        if let Some(g) = &self.gfx { let _ = g.window.drag_window(); }
                    }
                    self.dispatch_move();
                } else {
                    self.dispatch_release(el);
                }
                self.request_redraw();
            }
            WindowEvent::RedrawRequested => self.present(),
            _ => {}
        }
    }
}

impl<A: Clone, S: SoundPlayer, F: FnMut(A) -> Flow> Driver<A, S, F> {
    fn request_redraw(&self) { if let Some(g) = &self.gfx { g.window.request_redraw(); } }
    fn dispatch_move(&mut self) {
        let (x, y) = self.mouse; let down = self.down;
        for h in &mut self.win.hotspots {
            let fx = h.on_mouse(x, y, down);
            if fx.play_over { if let Some(p) = &h.sounds.mouse_over { self.sound.play_hover(p); } }
        }
    }
    fn dispatch_release(&mut self, el: &ActiveEventLoop) {
        let (x, y) = self.mouse;
        let mut fired: Option<A> = None;
        let mut click_snd: Option<std::path::PathBuf> = None;
        for h in &mut self.win.hotspots {
            let fx = h.on_release(x, y);
            if fx.play_click { click_snd = h.sounds.mouse_click.clone(); }
            if fx.fire { fired = Some(h.action.clone()); }
        }
        if let Some(p) = click_snd { self.sound.play_oneshot(&p); }
        if let Some(a) = fired { if (self.on_action)(a) == Flow::Close { el.exit(); } }
    }
    fn present(&mut self) {
        let frame = self.win.render(&self.text);
        if let Some(g) = &mut self.gfx {
            let mut buf = g.surface.buffer_mut().unwrap();
            for (i, p) in frame.px.iter().enumerate() { buf[i] = *p; } // 0xAARRGGBB
            buf.present().unwrap();
        }
    }
}
```
(If `softbuffer`/`winit` versions require `unsafe` for surface creation, wrap only that call in `unsafe` with a `// SAFETY:` note; keep everything else safe. `lib.rs` already scopes `forbid(unsafe_code)` off for this build.)

- [ ] **Step 2: Add a smoke example** `crates/skin_ui/examples/demo.rs` that builds a tiny `SkinnedWindow` (a solid-color background, a triangle mask, one hotspot) and runs it, printing on action. Purpose: manual `cargo run -p skin_ui --example demo`.

- [ ] **Step 3: Verify it builds**

Run: `cargo build -p skin_ui --examples`
Expected: PASS.

- [ ] **Step 4: Commit** — `git add crates/skin_ui/src/window.rs crates/skin_ui/examples && git commit -m "feat(skin_ui): winit+softbuffer live window + event loop + demo"`

---

## Phase 2 — `startup` launcher (parser, gate, launch, reg, wiring)

### Task 2.1: `lsf::token` — tokenizer

**Files:** Create `crates/startup/src/lsf/token.rs`

- [ ] **Step 1: Write API + tests**

```rust
//! Tokenizer for the profile.lsf brace-DSL. Handles // comments and "quoted strings".
#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    Ident(String),
    Str(String),
    Num(i64),
    LBrace, RBrace, Eq, Comma, Pipe,
}

pub fn tokenize(src: &str) -> Vec<Token> {
    let b = src.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
        match c {
            b'/' if i + 1 < b.len() && b[i + 1] == b'/' => { // line comment
                while i < b.len() && b[i] != b'\n' { i += 1; }
            }
            b'{' => { out.push(Token::LBrace); i += 1; }
            b'}' => { out.push(Token::RBrace); i += 1; }
            b'=' => { out.push(Token::Eq); i += 1; }
            b',' => { out.push(Token::Comma); i += 1; }
            b'|' => { out.push(Token::Pipe); i += 1; }
            b'"' => {
                i += 1; let start = i;
                while i < b.len() && b[i] != b'"' { i += 1; }
                out.push(Token::Str(src[start..i].to_string()));
                i += 1; // closing quote
            }
            _ if c.is_ascii_whitespace() => { i += 1; }
            _ => {
                let start = i;
                while i < b.len() {
                    let d = b[i];
                    if d.is_ascii_whitespace() || matches!(d, b'{' | b'}' | b'=' | b',' | b'|' | b'"') { break; }
                    if d == b'/' && i + 1 < b.len() && b[i + 1] == b'/' { break; }
                    i += 1;
                }
                let word = &src[start..i];
                // negative/positive integers (region coords, rgb like 0x0c9e4)
                if let Some(hex) = word.strip_prefix("0x").or_else(|| word.strip_prefix("0X")) {
                    if let Ok(n) = i64::from_str_radix(hex, 16) { out.push(Token::Num(n)); continue; }
                }
                if let Ok(n) = word.parse::<i64>() { out.push(Token::Num(n)); }
                else { out.push(Token::Ident(word.to_string())); }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn strips_comments_and_reads_kv() {
        let t = tokenize("// hi\n image = images/main.tga");
        assert_eq!(t, vec![Token::Ident("image".into()), Token::Eq, Token::Ident("images/main.tga".into())]);
    }
    #[test] fn quoted_string_with_spaces() {
        let t = tokenize(r#"path = "http://www.reality413.ru""#);
        assert_eq!(t[2], Token::Str("http://www.reality413.ru".into()));
    }
    #[test] fn numbers_and_hex_and_pipe() {
        let t = tokenize("action = close|execute\n rgb = 0x0c9e4\n n = -12");
        assert!(t.contains(&Token::Ident("close".into())));
        assert!(t.contains(&Token::Pipe));
        assert!(t.contains(&Token::Num(0x0c9e4)));
        assert!(t.contains(&Token::Num(-12)));
    }
}
```

- [ ] **Step 2: Run — FAIL → implement → PASS.** `cargo test -p startup token`
- [ ] **Step 3: Commit** — `git commit -am "feat(startup): profile.lsf tokenizer"`

### Task 2.2: `lsf::model` + `lsf::parse` — recursive-descent → Profile

**Files:** Create `crates/startup/src/lsf/model.rs`, `crates/startup/src/lsf/parse.rs`, fill `crates/startup/src/lsf/mod.rs`

- [ ] **Step 1: Write the model** (`model.rs`)

```rust
//! Typed model of profile.lsf.
#[derive(Debug, Clone, PartialEq)]
pub struct StrRef { pub file: String, pub key: String }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ActionFlags { pub execute: bool, pub close: bool }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Exec { pub path: String, pub workdir: String, pub arguments: String }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImagesDef {
    pub normal: Option<String>, pub selected: Option<String>,
    pub pressed: Option<String>, pub disabled: Option<String>,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SoundsDef { pub mouse_click: Option<String>, pub mouse_over: Option<String> }

#[derive(Debug, Clone, PartialEq)]
pub struct HotspotDef {
    pub rect: (i32, i32, i32, i32),
    pub action: ActionFlags,
    pub exec: Option<Exec>,
    pub images: ImagesDef,
    pub sounds: SoundsDef,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Background {
    pub image: String, pub sound: String, pub title: StrRef, pub region: Vec<(i32, i32)>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct RegistryDef { pub install: String, pub error_message: Option<StrRef> }
#[derive(Debug, Clone, PartialEq)]
pub struct OptionsDef { pub registry: RegistryDef, pub no_run_if_present: Vec<StrRef> }
#[derive(Debug, Clone, PartialEq)]
pub struct AnimDef { pub delay: u64, pub origin: (i32, i32), pub images: Vec<String> }
#[derive(Debug, Clone, PartialEq)]
pub struct FontSpec { pub name: String, pub size: i64, pub rgb: u32 }
#[derive(Debug, Clone, PartialEq)]
pub struct TipsDef { pub rect: (i32, i32, i32, i32), pub source: String, pub font: FontSpec }

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub options: OptionsDef,
    pub background: Background,
    pub hotspots: Vec<HotspotDef>,
    pub animation: Option<AnimDef>,
    pub tips: Option<TipsDef>,
}
```

- [ ] **Step 2: Write failing parser tests + parser** (`parse.rs`)

The parser walks tokens with a cursor. Key helpers: `expect(LBrace/RBrace/Eq)`, `ident()`, `string_or_ident()` (values may be bare or quoted), `int_list_in_braces()` (region/rect/origin), `strref()` (`strres { file , key }`). Grammar per spec §2. Test against a small synthetic profile first:

```rust
//! Recursive-descent parser: tokens → Profile.
use super::model::*;
use super::token::{tokenize, Token};

pub fn parse(src: &str) -> Result<Profile, String> {
    let toks = tokenize(src);
    let mut p = P { t: toks, i: 0 };
    p.profile()
}

struct P { t: Vec<Token>, i: usize }
impl P {
    fn peek(&self) -> Option<&Token> { self.t.get(self.i) }
    fn next(&mut self) -> Option<Token> { let x = self.t.get(self.i).cloned(); self.i += 1; x }
    fn eat(&mut self, want: &Token) -> Result<(), String> {
        match self.next() { Some(ref x) if x == want => Ok(()), other => Err(format!("expected {want:?}, got {other:?}")) }
    }
    fn ident(&mut self) -> Result<String, String> {
        match self.next() { Some(Token::Ident(s)) => Ok(s), other => Err(format!("expected ident, got {other:?}")) }
    }
    /// A value: bare ident, quoted string, or a `strres{…}` (returned as "file,key" sentinel not used here).
    fn value_str(&mut self) -> Result<String, String> {
        match self.next() {
            Some(Token::Ident(s)) => Ok(s),
            Some(Token::Str(s)) => Ok(s),
            Some(Token::Num(n)) => Ok(n.to_string()),
            other => Err(format!("expected value, got {other:?}")),
        }
    }
    fn int(&mut self) -> Result<i64, String> {
        match self.next() { Some(Token::Num(n)) => Ok(n), other => Err(format!("expected number, got {other:?}")) }
    }
    /// `{ n, n, n, ... }` → flat ints (commas optional in the DSL).
    fn brace_ints(&mut self) -> Result<Vec<i64>, String> {
        self.eat(&Token::LBrace)?;
        let mut v = Vec::new();
        loop {
            match self.peek() {
                Some(Token::RBrace) => { self.i += 1; break; }
                Some(Token::Comma) => { self.i += 1; }
                Some(Token::Num(_)) => v.push(self.int()?),
                other => return Err(format!("bad int list near {other:?}")),
            }
        }
        Ok(v)
    }
    /// `strres { file , key }`
    fn strref(&mut self) -> Result<StrRef, String> {
        // caller already consumed the `strres` ident
        self.eat(&Token::LBrace)?;
        let file = self.value_str()?;
        // optional comma
        if self.peek() == Some(&Token::Comma) { self.i += 1; }
        let key = self.value_str()?;
        self.eat(&Token::RBrace)?;
        Ok(StrRef { file, key })
    }
    // … block parsers: options(), background(), hotspot(), animation(), tips_of_the_day() …
    // (full bodies written in this task; each consumes `ident { … }` and fills the model)
    fn profile(&mut self) -> Result<Profile, String> {
        let mut options = None; let mut background = None;
        let mut hotspots = Vec::new(); let mut animation = None; let mut tips = None;
        while let Some(tok) = self.peek().cloned() {
            match tok {
                Token::Ident(k) => {
                    self.i += 1;
                    match k.as_str() {
                        "options" => options = Some(self.options()?),
                        "background" => background = Some(self.background()?),
                        "hotspot" => hotspots.push(self.hotspot()?),
                        "animation" => animation = Some(self.animation()?),
                        "tips_of_the_day" => tips = Some(self.tips()?),
                        other => return Err(format!("unknown top-level block '{other}'")),
                    }
                }
                other => return Err(format!("unexpected {other:?} at top level")),
            }
        }
        Ok(Profile {
            options: options.ok_or("missing options")?,
            background: background.ok_or("missing background")?,
            hotspots, animation, tips,
        })
    }
    // Implement options/background/hotspot/animation/tips here (see spec §2 for fields).
}
```

Full block-parser bodies (write them in this task — `options`, `background`, `hotspot`, `animation`, `tips`): each does `eat(LBrace)`, loops on inner `Ident` keys, dispatches `key = value` / `key { … }`, until `RBrace`. `action = execute|close` reads idents/pipes until a `{` or newline-equivalent (next ident that isn't `execute`/`close`); `action=execute { path=…, workdir=…, arguments=… }` fills `Exec`. `region`/`rectangle`/`origin` use `brace_ints`. Values that start with the ident `strres` call `strref`.

Synthetic test:
```rust
#[cfg(test)]
mod tests {
    use super::*;
    const MINI: &str = r#"
      options { registry { install = "SOFTWARE\X" error_message = strres {locale/strres.txt,broken_installation} }
                no_run_if_present { strres {locale/strres.txt,application} } }
      background { image = images/main.tga  sound = sounds/autorun.wav
                   title = strres {locale/strres.txt,caption}  region = { 0,0, 10,0, 10,10, 0,10 } }
      hotspot { rectangle = {44,334,188,363}  action = execute
                action = execute { path = "options.exe" workdir = "" arguments = "" }
                images { normal = images/options.tga selected = images/options_p.tga }
                sounds { mouse_click = sounds/pressed.wav mouse_over = sounds/selected.wav } }
      hotspot { rectangle = {76,119,204,176} action = close|execute
                action = execute { path = "kdgame.exe" } }
      animation { delay = 60 origin = {253,52} images = { images/picture_01.tga, images/picture_02.tga } }
      tips_of_the_day { rectangle = {287,263,477,434} source = locale/tips.txt font = "Arial",90,0x0c9e4 }
    "#;
    #[test] fn parses_minimal_profile() {
        let p = parse(MINI).expect("parse");
        assert_eq!(p.options.registry.install, "SOFTWARE\\X");
        assert_eq!(p.options.no_run_if_present.len(), 1);
        assert_eq!(p.background.region.len(), 4);
        assert_eq!(p.hotspots.len(), 2);
        assert_eq!(p.hotspots[0].rect, (44, 334, 188, 363));
        assert_eq!(p.hotspots[0].exec.as_ref().unwrap().path, "options.exe");
        assert_eq!(p.hotspots[1].action, ActionFlags { execute: true, close: true });
        assert_eq!(p.hotspots[1].exec.as_ref().unwrap().path, "kdgame.exe");
        let a = p.animation.unwrap();
        assert_eq!((a.delay, a.origin, a.images.len()), (60, (253, 52), 2));
        let t = p.tips.unwrap();
        assert_eq!(t.rect, (287, 263, 477, 434));
        assert_eq!(t.font, FontSpec { name: "Arial".into(), size: 90, rgb: 0x0c9e4 });
    }
}
```
Note: `font = "Arial",90,0x0c9e4` — parse as `Str`, `Comma`, `Num`, `Comma`, `Num`.

- [ ] **Step 3: Fill `lsf/mod.rs`**
```rust
pub mod token; pub mod model; pub mod parse;
pub use model::*;
pub use parse::parse;
```

- [ ] **Step 4: Run — FAIL → implement block bodies → PASS.** `cargo test -p startup parse`
- [ ] **Step 5: Commit** — `git commit -am "feat(startup): profile.lsf recursive-descent parser + model"`

### Task 2.3: `strres` + `tips` loaders

**Files:** Create `crates/startup/src/strres.rs`, `crates/startup/src/tips.rs`

- [ ] **Step 1: `strres.rs` API + tests**

```rust
//! locale/strres.txt loader: tab-separated `sysname<TAB>value<TAB>comment`, CP1251.
use crate::lsf::model::StrRef;
use std::collections::HashMap;

pub struct StrRes { map: HashMap<String, String> }
impl StrRes {
    /// Parse tab-separated content already decoded to UTF-8. Header row `sysname value comment` is skipped.
    pub fn parse(text: &str) -> Self {
        let mut map = HashMap::new();
        for (i, line) in text.lines().enumerate() {
            if line.trim().is_empty() { continue; }
            let mut it = line.split('\t');
            let (Some(k), Some(v)) = (it.next(), it.next()) else { continue; };
            if i == 0 && k == "sysname" { continue; }
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
        Self { map }
    }
    pub fn get(&self, key: &str) -> Option<&str> { self.map.get(key).map(|s| s.as_str()) }
    pub fn resolve(&self, r: &StrRef) -> Option<&str> { self.get(&r.key) }
}

/// Decode CP1251 bytes to a String (Windows-1251 → UTF-8).
pub fn decode_cp1251(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| CP1251[b as usize]).collect()
}
// 0x80..0xFF Windows-1251 → Unicode table (0x00..0x7F identity).
const CP1251: [char; 256] = build_cp1251();
const fn build_cp1251() -> [char; 256] {
    let mut t = ['\u{0}'; 256];
    let mut i = 0; while i < 128 { t[i] = i as u8 as char; i += 1; }
    // High range: Cyrillic. Filled explicitly in the impl (0x410..=0x44F for А..я at 0xC0..0xFF, plus Ё/ё etc.).
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn parses_tab_separated() {
        let s = StrRes::parse("sysname\tvalue\tcomment\napplication\tParadise Cracked Remaster\t\ncaption\tPCR Launcher\t");
        assert_eq!(s.get("application"), Some("Paradise Cracked Remaster"));
        assert_eq!(s.get("caption"), Some("PCR Launcher"));
    }
    #[test] fn cp1251_ascii_identity() { assert_eq!(decode_cp1251(b"abc"), "abc"); }
}
```
> Implementation note: fill `CP1251` high range (0xC0–0xFF → У+0410–У+044F, plus 0xA8→Ё, 0xB8→ё) with the real Windows-1251 mapping. Test the Cyrillic mapping with a known byte (e.g. 0xCF → 'П').

- [ ] **Step 2: `tips.rs` API + tests**

```rust
//! locale/tips.txt loader: one tip per line; CSV-style doubled quotes ("") → ("), surrounding quotes trimmed.
pub fn parse(text: &str) -> Vec<String> {
    text.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).map(unquote).collect()
}
fn unquote(l: &str) -> String {
    let t = l.trim();
    if t.starts_with('"') && t.ends_with('"') && t.len() >= 2 {
        t[1..t.len() - 1].replace("\"\"", "\"")
    } else { t.to_string() }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn strips_quotes_and_unescapes() {
        let v = parse("\"a \"\"b\"\" c\"\nplain line\n");
        assert_eq!(v[0], "a \"b\" c");
        assert_eq!(v[1], "plain line");
    }
}
```

- [ ] **Step 3: Run — FAIL → implement → PASS.** `cargo test -p startup strres tips`
- [ ] **Step 4: Commit** — `git commit -am "feat(startup): strres (CP1251) + tips loaders"`

### Task 2.4: Golden parse of the shipped `profile.lsf` (the oracle)

**Files:** Create `crates/startup/tests/lsf_golden.rs`

- [ ] **Step 1: Write the golden test (env-gated on the real game dir)**

```rust
//! ORACLE: parse the SHIPPED Launcher/profile.lsf and assert its exact model.
//! Ground truth = the file itself (constants hand-verified from spec §2). Skips if drive absent.
use startup::lsf::{parse, ActionFlags};
use startup::strres::decode_cp1251;

fn launcher() -> Option<std::path::PathBuf> {
    let p = std::path::PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster/Launcher");
    p.exists().then_some(p)
}

#[test]
fn shipped_profile_parses_exactly() {
    let Some(dir) = launcher() else { eprintln!("skip: game drive not mounted"); return; };
    let raw = std::fs::read(dir.join("profile.lsf")).unwrap();
    let p = parse(&decode_cp1251(&raw)).expect("parse shipped profile.lsf");

    // options
    assert_eq!(p.options.registry.install, "SOFTWARE\\MiST land\\PowerOfLawMissions");
    assert_eq!(p.options.no_run_if_present.len(), 2);

    // background: region bbox == main.tga (556×487)
    let maxx = p.background.region.iter().map(|r| r.0).max().unwrap();
    let maxy = p.background.region.iter().map(|r| r.1).max().unwrap();
    assert_eq!((maxx + 1, maxy + 1), (556, 487));
    assert_eq!(p.background.image, "images/main.tga");
    assert_eq!(p.background.sound, "sounds/autorun.wav");

    // 6 hotspots, exact rects/paths/actions
    assert_eq!(p.hotspots.len(), 6);
    let by_rect = |r: (i32,i32,i32,i32)| p.hotspots.iter().find(|h| h.rect == r).unwrap();
    assert_eq!(by_rect((44,334,188,363)).exec.as_ref().unwrap().path, "options.exe");
    assert_eq!(by_rect((44,266,188,308)).exec.as_ref().unwrap().path, "http://www.reality413.ru");
    assert_eq!(by_rect((522,74,547,102)).exec.as_ref().unwrap().path, "http://www.catswhoplay.com");
    assert_eq!(by_rect((44,365,188,395)).exec.as_ref().unwrap().path, "http://paradisecracked.ru");
    let game = by_rect((76,119,204,176));
    assert_eq!(game.exec.as_ref().unwrap().path, "kdgame.exe");
    assert_eq!(game.action, ActionFlags { execute: true, close: true });
    assert_eq!(by_rect((311,441,459,487)).action, ActionFlags { execute: false, close: true });

    // animation + tips
    let a = p.animation.as_ref().unwrap();
    assert_eq!((a.delay, a.origin, a.images.len()), (60, (253, 52), 7));
    let t = p.tips.as_ref().unwrap();
    assert_eq!(t.rect, (287, 263, 477, 434));
    assert_eq!(t.font.rgb, 0x0c9e4);
}

#[test]
fn sabotage_check_fails_on_wrong_constant() {
    // Guards the oracle: a wrong expected value MUST fail. We assert the real value is NOT the wrong one.
    let Some(dir) = launcher() else { return; };
    let raw = std::fs::read(dir.join("profile.lsf")).unwrap();
    let p = parse(&decode_cp1251(&raw)).unwrap();
    assert_ne!(p.hotspots.len(), 5); // there are exactly 6; 5 would be a silent parse loss
}
```

- [ ] **Step 2: Run**

Run: `cargo test -p startup --test lsf_golden`
Expected: PASS if drive mounted (parser produces exactly this model), else clean skip. If it fails, the parser (Task 2.2) has a bug in a real-world construct (e.g. tab vs space, the double `action =` line, comma-less int lists) — fix `parse.rs`, not the test.

- [ ] **Step 3: Commit** — `git add crates/startup/tests/lsf_golden.rs && git commit -m "test(startup): golden parse of shipped profile.lsf (oracle + sabotage check)"`

### Task 2.5: `gate` — install probe + single-instance lock

**Files:** Create `crates/startup/src/gate.rs`

- [ ] **Step 1: API + tests**

```rust
//! Launch gate: install check (adapted; no registry read by default) + no_run single-instance lock.
use std::path::{Path, PathBuf};

/// Whether the game is considered installed. Default impl = always installed (we ARE the install),
/// unless an explicit "not installed" marker file is present. A Windows build may swap in a
/// registry-reading impl behind this trait.
pub trait InstallProbe { fn is_installed(&self) -> bool; }

pub struct AssumeInstalled { pub marker: Option<PathBuf> }
impl InstallProbe for AssumeInstalled {
    fn is_installed(&self) -> bool {
        match &self.marker { Some(m) => !m.exists(), None => true }
    }
}

/// Cross-platform single-instance guard via an exclusive lock file. Held for process lifetime.
pub struct SingleInstance { _lock: std::fs::File }
impl SingleInstance {
    /// Returns None if another instance already holds the lock.
    pub fn acquire(dir: &Path) -> Option<Self> {
        use std::io::Write;
        let path = dir.join(".startup.lock");
        // create_new fails if it exists AND is fresh; to be robust across crashes we use try-lock semantics:
        let file = std::fs::OpenOptions::new().create(true).write(true).open(&path).ok()?;
        if !try_lock_exclusive(&file) { return None; }
        let _ = writeln!(&file, "{}", std::process::id());
        Some(Self { _lock: file })
    }
}

#[cfg(unix)]
fn try_lock_exclusive(f: &std::fs::File) -> bool {
    use std::os::unix::io::AsRawFd;
    // flock LOCK_EX|LOCK_NB via libc-free path: use fcntl through std is unavailable; use a sidecar crate `fs2`.
    fs2::FileExt::try_lock_exclusive(f).is_ok()
}
#[cfg(windows)]
fn try_lock_exclusive(f: &std::fs::File) -> bool { fs2::FileExt::try_lock_exclusive(f).is_ok() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn assume_installed_default_true() {
        assert!(AssumeInstalled { marker: None }.is_installed());
    }
    #[test] fn marker_flags_not_installed() {
        let dir = std::env::temp_dir().join(format!("kdr_gate_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let m = dir.join("NOT_INSTALLED"); std::fs::write(&m, b"x").unwrap();
        assert!(!AssumeInstalled { marker: Some(m) }.is_installed());
    }
    #[test] fn second_instance_blocked() {
        let dir = std::env::temp_dir().join(format!("kdr_lock_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = SingleInstance::acquire(&dir).expect("first");
        assert!(SingleInstance::acquire(&dir).is_none()); // second blocked while `a` alive
        drop(a);
    }
}
```
> Add `fs2 = "0.4"` to `crates/startup/Cargo.toml` (cross-platform file locks). Note the Windows `no_run_if_present` window-title check is a documented divergence (deferred behind a `#[cfg(windows)]` seam; not implemented here — the lock covers self-recurrence).

- [ ] **Step 2: Run — FAIL → implement → PASS.** `cargo test -p startup gate`
- [ ] **Step 3: Commit** — `git commit -am "feat(startup): install probe + single-instance lock gate"`

### Task 2.6: `launch` — exec/URL resolution + close flag

**Files:** Create `crates/startup/src/launch.rs`

- [ ] **Step 1: API + tests**

```rust
//! Resolve a hotspot action to a cross-platform side effect: open a URL or spawn a process.
use crate::lsf::model::{ActionFlags, Exec};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub enum Resolved { Url(String), Spawn { program: PathBuf, workdir: PathBuf, args: Vec<String> }, Nothing }

/// Decide what an Exec means without performing it (testable). `base_dir` = game folder;
/// `aliases` maps original exe names (e.g. "kdgame.exe") to our binaries.
pub fn resolve(exec: &Exec, base_dir: &Path, aliases: &HashMap<String, String>) -> Resolved {
    if exec.path.starts_with("http://") || exec.path.starts_with("https://") {
        return Resolved::Url(exec.path.clone());
    }
    if exec.path.is_empty() { return Resolved::Nothing; }
    let prog_name = aliases.get(&exec.path).cloned().unwrap_or_else(|| exec.path.clone());
    let program = base_dir.join(prog_name);
    let workdir = if exec.workdir.is_empty() { base_dir.to_path_buf() } else { base_dir.join(&exec.workdir) };
    let args = exec.arguments.split_whitespace().map(String::from).collect();
    Resolved::Spawn { program, workdir, args }
}

/// Perform a resolved action. URLs via the `open` crate; processes via std::process (detached).
pub fn perform(r: &Resolved) -> std::io::Result<()> {
    match r {
        Resolved::Url(u) => { let _ = open::that(u); Ok(()) }
        Resolved::Spawn { program, workdir, args } => {
            std::process::Command::new(program).current_dir(workdir).args(args).spawn().map(|_| ())
        }
        Resolved::Nothing => Ok(()),
    }
}

/// Whether the launcher should close after this action (`close` or `close|execute`).
pub fn should_close(a: &ActionFlags) -> bool { a.close }

#[cfg(test)]
mod tests {
    use super::*;
    fn aliases() -> HashMap<String, String> {
        HashMap::from([("kdgame.exe".into(), "kdr".into())])
    }
    #[test] fn url_stays_url() {
        let e = Exec { path: "http://www.catswhoplay.com".into(), ..Default::default() };
        assert_eq!(resolve(&e, Path::new("/game"), &aliases()), Resolved::Url("http://www.catswhoplay.com".into()));
    }
    #[test] fn exe_maps_through_alias_and_base() {
        let e = Exec { path: "kdgame.exe".into(), ..Default::default() };
        match resolve(&e, Path::new("/game"), &aliases()) {
            Resolved::Spawn { program, workdir, .. } => {
                assert_eq!(program, Path::new("/game/kdr"));
                assert_eq!(workdir, Path::new("/game"));
            }
            other => panic!("{other:?}"),
        }
    }
    #[test] fn empty_path_is_nothing() {
        assert_eq!(resolve(&Exec::default(), Path::new("/g"), &HashMap::new()), Resolved::Nothing);
    }
    #[test] fn close_flags() {
        assert!(should_close(&ActionFlags { execute: true, close: true }));
        assert!(!should_close(&ActionFlags { execute: true, close: false }));
    }
}
```
> Add `open = { workspace = true }` (already a workspace dep from Task 0.2).

- [ ] **Step 2: Run — FAIL → implement → PASS.** `cargo test -p startup launch`
- [ ] **Step 3: Commit** — `git commit -am "feat(startup): cross-platform launch resolution (URL/exe/alias/close)"`

### Task 2.7: `reg_export` — keys → `.reg` file

**Files:** Create `crates/startup/src/reg_export.rs`

- [ ] **Step 1: API + tests**

```rust
//! Emit a Windows-importable .reg file instead of touching the registry (cross-platform).
//! Keys/values come from recon (Phase 0). Default: registry stays clean; this is opt-in.
use std::fmt::Write as _;
use std::path::Path;

pub struct RegValue { pub name: String, pub data: String } // REG_SZ only (launcher writes strings)

/// Build .reg text for one key (hive+subkey) and its string values.
pub fn build_reg(hive_subkey: &str, values: &[RegValue]) -> String {
    let mut s = String::from("Windows Registry Editor Version 5.00\r\n\r\n");
    let _ = writeln!(s, "[{hive_subkey}]\r");
    for v in values {
        let _ = writeln!(s, "\"{}\"=\"{}\"\r", v.name, escape(&v.data));
    }
    s
}
fn escape(raw: &str) -> String { raw.replace('\\', "\\\\").replace('"', "\\\"") }

pub fn write_reg(path: &Path, hive_subkey: &str, values: &[RegValue]) -> std::io::Result<()> {
    std::fs::write(path, build_reg(hive_subkey, values))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn builds_valid_reg_with_escaping() {
        let out = build_reg(
            "HKEY_LOCAL_MACHINE\\SOFTWARE\\MiST land\\PowerOfLawMissions",
            &[RegValue { name: "install".into(), data: "C:\\Games\\PCR".into() }],
        );
        assert!(out.starts_with("Windows Registry Editor Version 5.00"));
        assert!(out.contains("[HKEY_LOCAL_MACHINE\\SOFTWARE\\MiST land\\PowerOfLawMissions]"));
        assert!(out.contains("\"install\"=\"C:\\\\Games\\\\PCR\"")); // backslashes doubled
    }
}
```
> The exact hive (`HKEY_LOCAL_MACHINE` vs `HKEY_CURRENT_USER`) and value name(s) are pinned by Task 0.1 recon; wire the recon result into `app.rs` (Task 2.8) where the game path is known.

- [ ] **Step 2: Run — FAIL → implement → PASS.** `cargo test -p startup reg_export`
- [ ] **Step 3: Commit** — `git commit -am "feat(startup): .reg export (no registry writes)"`

### Task 2.8: `app` + `main` — wire model → skin_ui, run

**Files:** Create `crates/startup/src/app.rs`, rewrite `crates/startup/src/main.rs`

- [ ] **Step 1: `app.rs` — build a `SkinnedWindow<HotspotAction>` from a `Profile`**

```rust
//! Wire a parsed Profile + on-disk assets into a skin_ui::SkinnedWindow, and provide the
//! action callback that launches / closes.
use crate::lsf::model::{ImagesDef, Profile};
use crate::{launch, strres::{decode_cp1251, StrRes}, tips};
use skin_ui::app::{Flow, SkinnedWindow};
use skin_ui::shape::{bbox, Mask};
use skin_ui::text::TextRenderer;
use skin_ui::widget::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct HotspotAction { pub exec: Option<crate::lsf::model::Exec>, pub close: bool }

fn load_tga(base: &Path, rel: &Option<String>) -> Option<Image> {
    let rel = rel.as_ref()?;
    let bytes = std::fs::read(base.join(rel)).ok()?;
    skin_ui::tga::decode(&bytes).ok()
}
fn imgs(base: &Path, d: &ImagesDef) -> HotspotImages {
    HotspotImages {
        normal: load_tga(base, &d.normal), selected: load_tga(base, &d.selected),
        pressed: load_tga(base, &d.pressed), disabled: load_tga(base, &d.disabled),
    }
}

/// Build the window. `base` = folder containing profile.lsf + images/ + sounds/ + locale/.
pub fn build(profile: &Profile, base: &Path) -> Result<(SkinnedWindow<HotspotAction>, TextRenderer), String> {
    let bg = load_tga(base, &Some(profile.background.image.clone())).ok_or("bg tga")?;
    let (w, h) = bbox(&profile.background.region);
    let mask = Mask::from_polygon(&profile.background.region, w.max(bg.w), h.max(bg.h));

    let hotspots = profile.hotspots.iter().map(|hd| {
        let (l, t, r, b) = hd.rect;
        Hotspot::new(
            Rect::new(l, t, r, b),
            imgs(base, &hd.images),
            HotspotSounds {
                mouse_click: hd.sounds.mouse_click.as_ref().map(|s| base.join(s)),
                mouse_over: hd.sounds.mouse_over.as_ref().map(|s| base.join(s)),
            },
            HotspotAction { exec: hd.exec.clone(), close: hd.action.close },
        )
    }).collect();

    let slideshow = profile.animation.as_ref().map(|a| SlideShow::new(
        a.images.iter().filter_map(|p| load_tga(base, &Some(p.clone()))).collect(),
        a.origin, a.delay,
    ));

    let tips = profile.tips.as_ref().and_then(|t| {
        let raw = std::fs::read(base.join(&t.source)).ok()?;
        let text = TextRenderer::from_bytes(skin_ui::text::BUNDLED_FONT);
        let lines_raw = tips::parse(&decode_cp1251(&raw));
        // wrap the first tip to the panel width (rotation handled by the app later; MVP = first tip)
        let px = 16.0;
        let wrapped = lines_raw.first().map(|first| text.wrap(first, (t.rect.2 - t.rect.0), px)).unwrap_or_default();
        Some(TextPanel { rect: Rect::new(t.rect.0, t.rect.1, t.rect.2, t.rect.3), lines: wrapped, px, color: t.font.rgb | 0xFF00_0000 })
    });

    let strres = StrRes::parse(&decode_cp1251(
        &std::fs::read(base.join(&profile.background.title.file)).unwrap_or_default()));
    let title = strres.resolve(&profile.background.title).unwrap_or("Launcher").to_string();

    let win = SkinnedWindow {
        background: bg, mask, title,
        start_sound: Some(base.join(&profile.background.sound)),
        slideshow, tips, hotspots,
    };
    Ok((win, TextRenderer::from_bytes(skin_ui::text::BUNDLED_FONT)))
}

/// Default alias map: original exe names → our binaries (extend as they land).
pub fn default_aliases() -> HashMap<String, String> {
    HashMap::from([("kdgame.exe".into(), "kdr".into())])
}

/// The action callback used by the event loop.
pub fn on_action(base: PathBuf) -> impl FnMut(HotspotAction) -> Flow {
    let aliases = default_aliases();
    move |a: HotspotAction| {
        if let Some(exec) = &a.exec {
            let r = launch::resolve(exec, &base, &aliases);
            let _ = launch::perform(&r);
        }
        if a.close { Flow::Close } else { Flow::Continue }
    }
}
```

- [ ] **Step 2: `main.rs`**

```rust
//! StartUp launcher entry point.
use std::path::PathBuf;

fn main() {
    // Base dir = folder of the executable's parent game dir, or arg[1], or CWD/Launcher.
    let base = std::env::args().nth(1).map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("Launcher"));
    let raw = match std::fs::read(base.join("profile.lsf")) {
        Ok(b) => b, Err(e) => { eprintln!("cannot read profile.lsf in {}: {e}", base.display()); std::process::exit(2); }
    };
    let text_bytes = startup::strres::decode_cp1251(&raw);
    let profile = match startup::lsf::parse(&text_bytes) {
        Ok(p) => p, Err(e) => { eprintln!("parse error: {e}"); std::process::exit(2); }
    };
    // Single-instance guard (no_run self-recurrence).
    let _lock = startup::gate::SingleInstance::acquire(&base);
    if _lock.is_none() { eprintln!("already running"); return; }

    let (win, text) = match startup::app::build(&profile, &base) {
        Ok(x) => x, Err(e) => { eprintln!("build error: {e}"); std::process::exit(2); }
    };
    let sound = skin_ui::audio::CpalSoundPlayer::new();
    let cb = startup::app::on_action(base.clone());
    match sound {
        Some(s) => skin_ui::window::run(win, text, s, cb),
        None => skin_ui::window::run(win, text, skin_ui::audio::SilentPlayer, cb),
    }
}
```

- [ ] **Step 3: Build + manual smoke**

Run: `cargo build -p startup`
Expected: PASS. Manual (drive mounted): `cargo run -p startup -- "/Volumes/T7/Games/ParadiseCrackedRemaster/Launcher"` → shaped launcher window appears, buttons hover/click, autorun sound plays, clicking a URL opens the browser, exit closes.

- [ ] **Step 4: Commit** — `git add crates/startup/src && git commit -m "feat(startup): wire profile → skin_ui window + launch callback + main"`

---

## Phase 3 — Fidelity gate + finish

### Task 3.1: Offscreen render → PNG helper

**Files:** Create `crates/startup/tests/visual_gate.rs`; add dev-dep `png`

- [ ] **Step 1: Add dev-dependency**

`crates/startup/Cargo.toml`:
```toml
[dev-dependencies]
png = "0.17"
```

- [ ] **Step 2: Write the visual-gate test (env-gated; compares only inside the mask)**

```rust
//! FIDELITY GATE: render the shipped profile offscreen and compare to a reference screenshot of the
//! original StartUp.exe (captured once under wine), comparing ONLY pixels inside the polygon mask,
//! with a documented tolerance. Skips cleanly if either the game drive or the reference is absent.
use startup::{lsf::parse, strres::decode_cp1251};

const REF: &str = "crates/startup/tests/fixtures/startup_reference.png"; // committed once (Phase 3.2)
const MAX_MEAN_DIFF: f64 = 24.0; // per-channel mean abs diff tolerance (font/AA differ — see KNOWN_DIVERGENCES)

#[test]
fn rendered_launcher_matches_reference() {
    let dir = std::path::PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster/Launcher");
    if !dir.exists() || !std::path::Path::new(REF).exists() {
        eprintln!("skip: need game drive + committed reference PNG"); return;
    }
    let raw = std::fs::read(dir.join("profile.lsf")).unwrap();
    let profile = parse(&decode_cp1251(&raw)).unwrap();
    let (win, text) = startup::app::build(&profile, &dir).unwrap();
    let frame = win.render(&text); // deterministic Canvas (ARGB, outside-mask = transparent)

    let (ref_px, rw, rh) = load_png(REF);
    assert_eq!((frame.w, frame.h), (rw, rh), "reference size must match render");

    let (mut sum, mut n) = (0f64, 0u64);
    for y in 0..frame.h {
        for x in 0..frame.w {
            let a = frame.get(x, y);
            if a >> 24 == 0 { continue; } // outside mask: ignore (shape mechanism differs)
            let b = ref_px[(y * frame.w + x) as usize];
            for sh in [16, 8, 0] {
                sum += (((a >> sh) & 0xFF) as i32 - ((b >> sh) & 0xFF) as i32).unsigned_abs() as f64;
                n += 1;
            }
        }
    }
    let mean = sum / n as f64;
    assert!(mean <= MAX_MEAN_DIFF, "mean channel diff {mean:.1} > {MAX_MEAN_DIFF} (tune or investigate)");
}

fn load_png(path: &str) -> (Vec<u32>, u32, u32) {
    let decoder = png::Decoder::new(std::fs::File::open(path).unwrap());
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).unwrap();
    let (w, h) = (info.width, info.height);
    let ch = info.color_type.samples();
    let mut px = vec![0u32; (w * h) as usize];
    for i in 0..(w * h) as usize {
        let (r, g, b) = (buf[i * ch] as u32, buf[i * ch + 1] as u32, buf[i * ch + 2] as u32);
        px[i] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
    }
    (px, w, h)
}
```

- [ ] **Step 3: Run**

Run: `cargo test -p startup --test visual_gate`
Expected: clean skip (no reference committed yet — added in Task 3.2). It must compile and skip.

- [ ] **Step 4: Commit** — `git add crates/startup/tests/visual_gate.rs crates/startup/Cargo.toml && git commit -m "test(startup): visual fidelity gate (mask-scoped, env-gated)"`

### Task 3.2: Capture the reference screenshot under wine

**Files:** Create `crates/startup/tests/fixtures/startup_reference.png`, `crates/startup/oracle/CAPTURE.md`

> Offline, one-time, manual. Not part of the daily loop.

- [ ] **Step 1: Run the original under wine and screenshot the client area**

```bash
# Launch the original launcher under wine (see docs/02-run-and-debug.md).
cd "/Volumes/T7/Games/ParadiseCrackedRemaster"
WINEDEBUG=-all "/Applications/Wine Stable.app/Contents/Resources/wine/bin/wine" StartUp.exe &
# Capture the launcher window's client area (556×487) to a PNG. Crop to exactly the shaped content
# bbox so it aligns pixel-for-pixel with our render (origin at the window's top-left content pixel).
```
Save the cropped 556×487 image to `crates/startup/tests/fixtures/startup_reference.png`. Document the exact crop origin + method in `crates/startup/oracle/CAPTURE.md`. Commit the PNG **byte-verbatim** (add `crates/startup/tests/fixtures/*.png binary` to `.gitattributes` so autocrlf never touches it).

- [ ] **Step 2: Re-run the gate against the real reference**

Run: `cargo test -p startup --test visual_gate`
Expected: PASS with `mean ≤ 24`. If it fails: inspect the diff — likely font (documented divergence) or a blit offset bug. Tune `MAX_MEAN_DIFF` ONLY for font/AA; a structural mismatch (wrong image/offset) must be fixed in code, not hidden by tolerance.

- [ ] **Step 3: Commit** — `git add crates/startup/tests/fixtures crates/startup/oracle/CAPTURE.md .gitattributes && git commit -m "test(startup): commit reference screenshot + capture notes; visual gate green"`

### Task 3.3: Docs, ledger, divergences, finish

**Files:** Create `crates/skin_ui/README.md`, `crates/startup/README.md`, `crates/startup/oracle/KNOWN_DIVERGENCES.md`, `crates/startup/oracle/portmap.json`; Modify `HANDOFF.md`, `docs/current.md`, `crates/game/Cargo.toml`

- [ ] **Step 1: `KNOWN_DIVERGENCES.md`** — the 5 documented divergences (spec §8): registry→.reg + assume-installed; bundled font vs Arial; transparent-window+mask vs `SetWindowRgn`; `no_run_if_present` window-title check Windows-only; `ShellExecute`→cross-platform spawn/open. Each with rationale + why it doesn't mask a real bug.

- [ ] **Step 2: `oracle/portmap.json`** — the recon-fn → our-symbol map (NOT export-gated; note this in a header field). Entries: `sub_41A670`→`launch::{resolve,perform}`; `sub_41CEF0`→`skin_ui::app::SkinnedWindow`+`window::run`; `sub_4146B0/sub_41B310/sub_41AA70/sub_414240`→`gate::InstallProbe`+`reg_export`; config reader `sub_43BB70/sub_43BDB0`→`lsf::parse`; each with `verified_by` = the test that covers it.

- [ ] **Step 3: READMEs** — `skin_ui` (what it is, the toolkit API, `SoundPlayer` seam, "reusable for a future poweroflawenc-style journal window") and `startup` (what it is, how to run, the oracle, divergences).

- [ ] **Step 4: Add `startup` awareness to `crates/game`** — the `kdr` game binary is what `startup` launches. No code dep needed; just note in `crates/game/Cargo.toml` a comment that `startup` (sibling bin) launches `kdr`. (Do not add a dependency — they are separate binaries.)

- [ ] **Step 5: Update `HANDOFF.md` + `docs/current.md`** — mark StartUp DONE: 2 crates (`skin_ui` reusable toolkit + `startup`), cross-platform, no registry (→.reg), no muffle, oracle = golden parser + visual gate, `skin_ui` earmarked for the future journal emulator. Update the executables table (`StartUp.exe` ✅; `kdgame.exe` remains).

- [ ] **Step 6: Full verification**

Run:
```bash
cargo test -p skin_ui -p startup
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```
Expected: all green (env-gated real-data + visual tests skip cleanly without the drive/reference; pass with them). `#![forbid(unsafe_code)]` holds in `startup` and in `skin_ui` except the isolated `window` surface call.

- [ ] **Step 7: Commit + finish**

```bash
git add -A && git commit -m "docs(startup): READMEs + KNOWN_DIVERGENCES + portmap + HANDOFF/current (module DONE)"
```
Then invoke `superpowers:finishing-a-development-branch` to merge `feat/startup` → `main` (re-test on the merged tree; the project merges `--no-ff` and pushes only on the user's request).

---

## Self-Review (done by the plan author)

**Spec coverage:** options/registry/no_run (Tasks 2.2/2.5/2.7), background+region shaped window (1.2/2.2/2.8), 6 hotspots+actions (2.2/2.4/2.6/2.8), animation slideshow (1.6/2.8), tips (1.4/2.8), sounds without muffle (1.5), TGA 24/32 (1.3), `.reg` (2.7), golden parser oracle (2.4), visual gate (3.1/3.2), reusable toolkit for the journal (1.1–1.8 generic `<A>`), divergences+ledger+docs (3.3). All spec §§ mapped.

**Placeholder scan:** no "TBD/implement later" in code steps; the two knowingly-deferred data points (registry hive; reference PNG) are explicit recon/capture tasks (0.1, 3.2), not placeholders. The CP1251 high-range table is flagged as a fill-in with a concrete test to gate it — acceptable (mechanical, test-driven).

**Type consistency:** `Canvas`, `Mask`, `Hotspot<A>`/`HotspotFx`/`HotspotState`, `SkinnedWindow<A>`, `Flow`, `Profile` + sub-structs, `Exec`/`ActionFlags`, `Resolved`, `SoundPlayer`/`CpalSoundPlayer`/`SilentPlayer` — names are used identically across tasks. `render()` (skin_ui) is the single deterministic entry the visual gate and the live loop both call.
