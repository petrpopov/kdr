# muffle (audio engine) — Rust Port Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port `muffle.dll` (the engine's audio engine, 12 exports, `Muffle::ISound` façade) to a cross-platform Rust crate `crates/muffle/` — `.seng` parser + symphonia decode + our mixer + cpal output — verified by the layered oracle (golden `.seng` parse, sample-exact WAV, tolerant OGG, behavioral mixer).

**Architecture:** Keep the `ISound` contract (`Sound` singleton: init/instance/shutdown, `emit_sound`, `create_emitter`, themes); everything behind it is a thin layer delegating to `symphonia` (WAV+OGG/Vorbis→PCM) and `cpal` (output pull-callback). The mixer/voices (gain law `script.volume × api_vol × fade × distance_atten`, pan, loop, lifecycle) are ours. Resampling to the device rate happens OFF the audio callback (at load for SFX, on the streaming thread for themes) — the callback only sums pre-normalized stereo sources; no allocation/locking beyond bounded `mpsc::try_recv`/`try_iter`.

**Tech Stack:** Rust (workspace member), `symphonia` 0.5 (features `wav,pcm,ogg,vorbis`), `cpal` 0.15, `mll_fs` (VFS adapter), std threads/mpsc. `#![forbid(unsafe_code)]` — cpal's public API is safe, so the whole crate stays forbid-clean (the spec's anticipated local `allow` is NOT needed).

**Authoritative spec:** `docs/superpowers/specs/2026-07-23-muffle-audio-port-design.md`. Recon facts: `crates/muffle/recon/RECON.md` (Phase 0 + 0.5 — gain law, IEmitter 10-slot vtable, full `.seng` token set, 0x3000-frame streaming blocks).

---

## Design decisions locked for this plan (refinements of the spec, grounded in the corpus)

The 8 real `.seng` (`/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_scripts/Scripts/Sound/`) contain **52 blocks**: sound=6, debug=1, logic=3, effects=3, gamelevel=6, character=4, music=6, interface=23. Key corpus facts that shape the model:

1. **`repeat` forms:** bare `repeat` → `Some(-1)` (infinite loop); `repeat 0` → `Some(0)` = **play once** (evidence: blocks named `amb_onetime`/`lodinamic2d` use `repeat 0`); `loops()` is true only for `Some(-1)`. Documented in `KNOWN_DIVERGENCES.md`.
2. **File-less blocks exist** (`logic_2d`, gamelevel `lodinamic`/`lodinamiccycled`/`loambient`, all 4 `speech character*`): the file arrives at call time — the proven "2nd string = variant, empty → default" maps to **variant = the VFS file path** when non-empty (it overrides/supplies `def.file`). Documented as a grounded interpretation, to re-pin at the `kdgame` port.
3. **Oddities parsed as-is:** `distance 15.0 9.0` (min>max → step attenuation), `file "bad.wav"` (broken ref → resolve fails at play time, logged no-op), themes both `.ogg` (interface) and `.wav` (music.seng `sounds/mp3/*.wav`).
4. **Fixtures are hermetic:** the 8 `.seng` are tiny text files — copied into `crates/muffle/tests/fixtures/seng/` so the parser oracle ALWAYS runs; an env-gated freshness test compares fixture bytes to the real files when the volume is mounted.
5. **`PcmSource` contract:** `read(&mut [f32]) -> usize` interleaved; `0` + `ended()==false` = underrun (fill silence), `ended()==true` = true EOF; `rewind() -> bool` for loops (streams return false — the streaming thread loops by re-decoding).
6. **Resample = offline `Resampler`** (linear interp + mono→stereo dup / >2ch → take first two) applied to whole buffers at decode time (SFX) or per-chunk on the streaming thread (themes). Identity when rates match (exact passthrough — regression-tested).
7. **Pan:** `right = cross(UP, front)`, `pan = dot(normalize(to), right)` ∈ [-1,1]; gains `(min(1,1-pan), min(1,1+pan))` (center = unity, like DS balance). Behavioral, documented.
8. **Concurrency:** control side (`Kernel`/`Emitter`/`ThemeSession`) → `mpsc::Sender<Command>` → `Mixer` (owns `Receiver`, drains in `render`). Emitter liveness via shared `Arc<AtomicUsize>` live-count. Streaming = one `std::thread` per streaming voice feeding a `sync_channel(4)` of 0x3000-frame chunks (original: single Worker; observable behavior identical — documented).
9. **`cpal::Stream` is `!Send`** (macOS) → `CpalBackend::start` spawns a dedicated thread that builds/owns the stream and parks on a stop-channel. No unsafe.
10. **Singleton:** `static INSTANCE: Mutex<Option<Sound>>`; access via `Sound::with(|s| …)` (idiomatic; the spec's `instance() -> &'static` sketch can't be borrowed out of a Mutex).
11. **Error paths log via `eprintln!`** (`mll_core`'s Reporter/Log are instance-objects with no global fn; wiring to the engine reporter happens at `kdgame` integration). `mll_core` is NOT a dependency yet (added when actually used — YAGNI; the original's only coupling was one logging import).
12. **Themes force non-spatial** at playback (ThemeManager played no3D regardless; `interface.seng` `theme MAINMENU` lacks `no3D` yet is music).

## File structure (final)

```
crates/muffle/
  Cargo.toml
  README.md                      (Task 21)
  recon/                         (exists: RECON.md, muffle_recon.py)
  src/
    lib.rs                       crate root, #![forbid(unsafe_code)], re-exports
    script/mod.rs                ParseError + pub parse_str()
    script/model.rs              Category, Lifecycle, Cone, SoundDef
    script/lexer.rs              Token + tokenize()
    script/parser.rs             recursive-descent parser
    pcm.rs                       AudioFormat, PcmSource, DecodedPcm, MemorySource, ChunkSource, Resampler
    decode.rs                    symphonia wrapper: PacketDecoder + decode_bytes()
    math.rs                      Vec3, Listener, distance_atten, pan_of, pan_gains
    voice.rs                     Fader, Spatial, Voice (render_add)
    mixer.rs                     Command, Mixer
    backend.rs                   Backend trait, RenderFn, BackendError
    backends/mod.rs
    backends/capture.rs          CaptureBackend/-Handle, NullBackend (tests)
    backends/cpal.rs             CpalBackend (thread-owned stream)
    kernel.rs                    FileSource, DirSource, MllFsSource, Kernel (script DB, cache, emit_sound, streaming)
    emitter.rs                   Emitter
    theme.rs                     ThemeSession, ThemeManager
    api.rs                       Sound singleton (the ISound contract)
    testutil.rs                  #[doc(hidden)] synth-WAV writer for tests
  tests/
    fixtures/seng/*.seng         the 8 real scripts (hermetic golden corpus)
    seng_parse.rs                golden parse + sabotage + freshness
    wav_decode.rs                sample-exact vs RIFF reference (env-gated) + hermetic sabotage
    ogg_decode.rs                tolerant vs ffmpeg (env-gated)
    sound_api.rs                 end-to-end singleton test (CaptureBackend + DirSource)
  examples/play.rs               live cpal smoke (Task 21)
  oracle/
    portmap.json                 12 exports → muffle::api::Sound ledger
    map/Muffle.json              informational ABI map (RVAs)
    KNOWN_DIVERGENCES.md
Modified: Cargo.toml (root — workspace.dependencies), tools/check_exports.py (Muffle namespace),
          HANDOFF.md, docs/current.md (Task 22).
```

Execution conventions: every task ends with `cargo test -p muffle` green + a commit on `feat/muffle`. Run commands from the repo root `/Users/petrpopov/Developer/projects/main/kdr`. Env-gated tests print a skip line and pass when `/Volumes/T7` (or `ffmpeg`) is absent.

---

# Phase 1 — crate skeleton + `.seng` parser (spec §8.1)

### Task 1: Crate skeleton + workspace wiring

**Files:**
- Modify: `Cargo.toml` (root, `[workspace.dependencies]`)
- Create: `crates/muffle/Cargo.toml`
- Create: `crates/muffle/src/lib.rs`

- [ ] **Step 1: Add shared dependency versions to the root workspace**

In root `Cargo.toml`, extend `[workspace.dependencies]`:

```toml
[workspace.dependencies]
miniz_oxide = "0.8"
regex = "1"
symphonia = { version = "0.5", default-features = false, features = ["wav", "pcm", "ogg", "vorbis"] }
cpal = "0.15"
```

- [ ] **Step 2: Create `crates/muffle/Cargo.toml`**

```toml
[package]
name = "muffle"
description = "Port of the engine's muffle.dll — the audio engine behind the Muffle::ISound façade (cpal output + symphonia decode + our mixer + .seng sound-script parser)"
version.workspace = true
edition.workspace = true
license.workspace = true
repository.workspace = true

[dependencies]
mll_fs = { path = "../mll_fs" }
symphonia.workspace = true
cpal.workspace = true
```

- [ ] **Step 3: Create `crates/muffle/src/lib.rs`**

```rust
#![forbid(unsafe_code)]
//! `muffle` — the engine's audio engine (port of `muffle.dll`).
//! Public contract = the original `Muffle::ISound` façade; internals are a thin
//! layer over `symphonia` (decode) + `cpal` (output) + our mixer.
//! See `recon/RECON.md` and `docs/superpowers/specs/2026-07-23-muffle-audio-port-design.md`.
```

- [ ] **Step 4: Verify the workspace builds with the new member**

Run: `source ~/.cargo/env && cargo build -p muffle`
Expected: compiles (downloads symphonia/cpal), no warnings.

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml crates/muffle/Cargo.toml crates/muffle/src/lib.rs
git commit -m "feat(muffle): crate skeleton + workspace deps (symphonia, cpal)"
```

### Task 2: `.seng` data model (`script/model.rs`)

**Files:**
- Create: `crates/muffle/src/script/mod.rs` (minimal: module decls + ParseError)
- Create: `crates/muffle/src/script/model.rs`
- Modify: `crates/muffle/src/lib.rs`

- [ ] **Step 1: Write the failing test** — create `crates/muffle/src/script/model.rs` with tests first:

```rust
//! Parsed `.seng` model. Grammar/token set proven from the lexer literals table
//! (RECON.md Phase 0.5): 6 categories, 7 properties, 4 lifecycle flags.

/// Block category (token ids 13–18 in the original lexer).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Effect,
    Theme,
    Ambient,
    Speech,
    Debug,
    Menu,
}

/// Lifecycle hint (`permanent` / `discard` / `precache`; default = none given).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lifecycle {
    #[default]
    Default,
    Permanent,
    Discard,
    Precache,
}

/// `cone <numbers...>;` — DS3D sound-cone parameters, stored losslessly
/// (no shipped script uses it; runtime effect deferred — YAGNI).
#[derive(Debug, Clone, PartialEq)]
pub struct Cone {
    pub params: Vec<f32>,
}

/// One parsed block: `<category> <name> { <property>; ... }`.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundDef {
    pub category: Category,
    pub name: String,
    /// `file "vfs/path"` — `None` => supplied at call time (the variant string).
    pub file: Option<String>,
    /// `None` = no repeat; `Some(-1)` = bare `repeat` (infinite loop);
    /// `Some(0)` = `repeat 0` (play once — corpus evidence: `amb_onetime`).
    pub repeat: Option<i64>,
    /// `use3D`/`no3D`; default true (3D on).
    pub spatial: bool,
    /// `distance <min> <max>` — 3D rolloff range.
    pub distance: Option<(f32, f32)>,
    pub cone: Option<Cone>,
    /// `volume <f>` — base gain, multiplied by the API volume arg. Default 1.0.
    pub volume: f32,
    pub lifecycle: Lifecycle,
}

impl SoundDef {
    pub fn new(category: Category, name: impl Into<String>) -> Self {
        SoundDef {
            category,
            name: name.into(),
            file: None,
            repeat: None,
            spatial: true,
            distance: None,
            cone: None,
            volume: 1.0,
            lifecycle: Lifecycle::Default,
        }
    }

    /// True only for bare `repeat` (`Some(-1)`); `repeat 0` plays once.
    pub fn loops(&self) -> bool {
        self.repeat == Some(-1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_engine() {
        let d = SoundDef::new(Category::Effect, "bullet");
        assert_eq!(d.volume, 1.0);
        assert!(d.spatial);
        assert_eq!(d.repeat, None);
        assert_eq!(d.file, None);
        assert_eq!(d.lifecycle, Lifecycle::Default);
        assert!(!d.loops());
    }

    #[test]
    fn repeat_semantics() {
        let mut d = SoundDef::new(Category::Ambient, "amb_onetime");
        d.repeat = Some(-1);
        assert!(d.loops());
        d.repeat = Some(0); // `repeat 0` = play once (corpus: amb_onetime/lodinamic2d)
        assert!(!d.loops());
    }
}
```

- [ ] **Step 2: Create `crates/muffle/src/script/mod.rs`**

```rust
//! The `.seng` sound-script DSL (parser + model). Self-contained on purpose —
//! extractable into a shared `scriptparse` crate if a 2nd consumer appears (YAGNI).

pub mod model;

pub use model::{Category, Cone, Lifecycle, SoundDef};

/// Parse failure with a 1-based source line.
#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub line: u32,
    pub msg: String,
}

impl ParseError {
    pub(crate) fn new(line: u32, msg: impl Into<String>) -> Self {
        ParseError { line, msg: msg.into() }
    }
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "seng parse error at line {}: {}", self.line, self.msg)
    }
}

impl std::error::Error for ParseError {}
```

Add to `lib.rs`: `pub mod script;`

- [ ] **Step 3: Run the tests**

Run: `cargo test -p muffle`
Expected: PASS (2 tests).

- [ ] **Step 4: Commit**

```bash
git add crates/muffle/src
git commit -m "feat(muffle): .seng model (SoundDef, full keyword set incl. repeat-0 semantics)"
```

### Task 3: `.seng` lexer (`script/lexer.rs`)

**Files:**
- Create: `crates/muffle/src/script/lexer.rs`
- Modify: `crates/muffle/src/script/mod.rs` (add `pub(crate) mod lexer;`)

- [ ] **Step 1: Write the failing tests** — bottom of the new `lexer.rs` (see Step 2 for the full file; write tests first, stub `tokenize` with `todo!()` if you want a strict red step)

Test list: idents/braces/semis, quoted strings, numbers (`20.0`, `0`, `-3.5`), `//` comments (incl. `//****` banners), CRLF + tabs, line numbers, unterminated string error, CP1251 bytes (≥0x80) accepted inside identifiers.

- [ ] **Step 2: Full implementation `crates/muffle/src/script/lexer.rs`**

```rust
//! Tokenizer for `.seng`. Whitespace-insensitive, CRLF-tolerant, `//` line
//! comments; bytes >= 0x80 (CP1251) are accepted as identifier characters.

use super::ParseError;

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Ident(String),
    Number(f64),
    Str(String),
    LBrace,
    RBrace,
    Semi,
}

/// Tokenize the whole source; each token carries its 1-based line.
pub fn tokenize(src: &str) -> Result<Vec<(Token, u32)>, ParseError> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut line: u32 = 1;
    let mut i = 0usize;
    while i < b.len() {
        match b[i] {
            b'\n' => {
                line += 1;
                i += 1;
            }
            b' ' | b'\t' | b'\r' => i += 1,
            b'/' if i + 1 < b.len() && b[i + 1] == b'/' => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'{' => {
                out.push((Token::LBrace, line));
                i += 1;
            }
            b'}' => {
                out.push((Token::RBrace, line));
                i += 1;
            }
            b';' => {
                out.push((Token::Semi, line));
                i += 1;
            }
            b'"' => {
                i += 1;
                let start = i;
                while i < b.len() && b[i] != b'"' && b[i] != b'\n' {
                    i += 1;
                }
                if i >= b.len() || b[i] != b'"' {
                    return Err(ParseError::new(line, "unterminated string"));
                }
                let s = String::from_utf8_lossy(&b[start..i]).into_owned();
                out.push((Token::Str(s), line));
                i += 1;
            }
            c if c == b'-' || c.is_ascii_digit() => {
                let start = i;
                i += 1;
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                    i += 1;
                }
                let s = std::str::from_utf8(&b[start..i]).unwrap();
                let n: f64 = s
                    .parse()
                    .map_err(|_| ParseError::new(line, format!("bad number `{s}`")))?;
                out.push((Token::Number(n), line));
            }
            c if c.is_ascii_alphabetic() || c == b'_' || c >= 0x80 => {
                let start = i;
                while i < b.len()
                    && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] >= 0x80)
                {
                    i += 1;
                }
                let s = String::from_utf8_lossy(&b[start..i]).into_owned();
                out.push((Token::Ident(s), line));
            }
            other => {
                return Err(ParseError::new(line, format!("unexpected byte 0x{other:02x}")))
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(src: &str) -> Vec<Token> {
        tokenize(src).unwrap().into_iter().map(|(t, _)| t).collect()
    }

    #[test]
    fn basic_block_tokens() {
        assert_eq!(
            toks("effect bullet { file \"a/b.wav\"; }"),
            vec![
                Token::Ident("effect".into()),
                Token::Ident("bullet".into()),
                Token::LBrace,
                Token::Ident("file".into()),
                Token::Str("a/b.wav".into()),
                Token::Semi,
                Token::RBrace,
            ]
        );
    }

    #[test]
    fn numbers_including_negative_and_int() {
        assert_eq!(
            toks("distance 20.0 100.0; repeat 0; volume -3.5;"),
            vec![
                Token::Ident("distance".into()),
                Token::Number(20.0),
                Token::Number(100.0),
                Token::Semi,
                Token::Ident("repeat".into()),
                Token::Number(0.0),
                Token::Semi,
                Token::Ident("volume".into()),
                Token::Number(-3.5),
                Token::Semi,
            ]
        );
    }

    #[test]
    fn comments_crlf_tabs_and_banners() {
        let src = "//**** banner ****\r\n\teffect x // trailing\r\n{\r\n}\r\n";
        assert_eq!(
            toks(src),
            vec![
                Token::Ident("effect".into()),
                Token::Ident("x".into()),
                Token::LBrace,
                Token::RBrace,
            ]
        );
    }

    #[test]
    fn line_numbers_are_tracked() {
        let t = tokenize("effect a\n{\n}\n").unwrap();
        assert_eq!(t[0].1, 1);
        assert_eq!(t[2].1, 2);
        assert_eq!(t[3].1, 3);
    }

    #[test]
    fn unterminated_string_is_an_error() {
        let e = tokenize("file \"oops;\n").unwrap_err();
        assert_eq!(e.line, 1);
    }

    #[test]
    fn cp1251_bytes_allowed_in_idents() {
        // 0xC0.. bytes (CP1251 letters) must lex as one ident, not error.
        let src_bytes: Vec<u8> = b"effect \xC0\xC1 {}".to_vec();
        let src = String::from_utf8_lossy(&src_bytes).into_owned();
        let t = toks(&src);
        assert_eq!(t.len(), 4);
        assert!(matches!(&t[1], Token::Ident(_)));
    }
}
```

Add to `script/mod.rs`: `pub(crate) mod lexer;`

- [ ] **Step 3: Run the tests**

Run: `cargo test -p muffle script::lexer`
Expected: PASS (6 tests).

- [ ] **Step 4: Commit**

```bash
git add crates/muffle/src/script
git commit -m "feat(muffle): .seng lexer (comments, CRLF, CP1251 idents, line tracking)"
```

### Task 4: `.seng` parser (`script/parser.rs` + `parse_str`)

**Files:**
- Create: `crates/muffle/src/script/parser.rs`
- Modify: `crates/muffle/src/script/mod.rs`

- [ ] **Step 1: Full implementation `crates/muffle/src/script/parser.rs`** (tests at the bottom drive it — write them first if you prefer a strict red step)

```rust
//! Recursive-descent parser: `<category> <name> { <property>; ... }`.
//! Accepts the FULL keyword set from the original lexer literals table
//! (RECON.md Phase 0.5) even where the shipped corpus uses a subset.

use super::lexer::{tokenize, Token};
use super::model::{Category, Cone, Lifecycle, SoundDef};
use super::ParseError;

pub fn parse_str(src: &str) -> Result<Vec<SoundDef>, ParseError> {
    let toks = tokenize(src)?;
    let mut p = Parser { toks, pos: 0 };
    let mut defs = Vec::new();
    while !p.at_end() {
        defs.push(p.block()?);
    }
    Ok(defs)
}

struct Parser {
    toks: Vec<(Token, u32)>,
    pos: usize,
}

impl Parser {
    fn at_end(&self) -> bool {
        self.pos >= self.toks.len()
    }

    fn line(&self) -> u32 {
        self.toks
            .get(self.pos)
            .or_else(|| self.toks.last())
            .map(|t| t.1)
            .unwrap_or(1)
    }

    fn peek(&self) -> Option<&Token> {
        self.toks.get(self.pos).map(|t| &t.0)
    }

    fn next(&mut self) -> Option<(Token, u32)> {
        let t = self.toks.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn expect_ident(&mut self, what: &str) -> Result<String, ParseError> {
        match self.next() {
            Some((Token::Ident(s), _)) => Ok(s),
            other => Err(ParseError::new(
                other.map(|t| t.1).unwrap_or_else(|| self.line()),
                format!("expected {what}"),
            )),
        }
    }

    fn expect_number(&mut self, what: &str) -> Result<f64, ParseError> {
        match self.next() {
            Some((Token::Number(n), _)) => Ok(n),
            other => Err(ParseError::new(
                other.map(|t| t.1).unwrap_or_else(|| self.line()),
                format!("expected number for {what}"),
            )),
        }
    }

    fn expect_str(&mut self, what: &str) -> Result<String, ParseError> {
        match self.next() {
            Some((Token::Str(s), _)) => Ok(s),
            other => Err(ParseError::new(
                other.map(|t| t.1).unwrap_or_else(|| self.line()),
                format!("expected quoted string for {what}"),
            )),
        }
    }

    fn expect_semi(&mut self) -> Result<(), ParseError> {
        match self.next() {
            Some((Token::Semi, _)) => Ok(()),
            other => Err(ParseError::new(
                other.map(|t| t.1).unwrap_or_else(|| self.line()),
                "expected `;`",
            )),
        }
    }

    fn block(&mut self) -> Result<SoundDef, ParseError> {
        let line = self.line();
        let cat = self.expect_ident("block category")?;
        let category = match cat.as_str() {
            "effect" => Category::Effect,
            "theme" => Category::Theme,
            "ambient" => Category::Ambient,
            "speech" => Category::Speech,
            "debug" => Category::Debug,
            "menu" => Category::Menu,
            other => {
                return Err(ParseError::new(line, format!("unknown block category `{other}`")))
            }
        };
        let name = self.expect_ident("block name")?;
        match self.next() {
            Some((Token::LBrace, _)) => {}
            _ => return Err(ParseError::new(self.line(), "expected `{`")),
        }
        let mut def = SoundDef::new(category, name);
        loop {
            match self.peek() {
                Some(Token::RBrace) => {
                    self.pos += 1;
                    break;
                }
                Some(Token::Ident(_)) => self.property(&mut def)?,
                _ => return Err(ParseError::new(self.line(), "expected property or `}`")),
            }
        }
        Ok(def)
    }

    fn property(&mut self, def: &mut SoundDef) -> Result<(), ParseError> {
        let line = self.line();
        let key = self.expect_ident("property")?;
        match key.as_str() {
            "file" => def.file = Some(self.expect_str("file")?),
            "repeat" => {
                if matches!(self.peek(), Some(Token::Number(_))) {
                    def.repeat = Some(self.expect_number("repeat count")? as i64);
                } else {
                    def.repeat = Some(-1);
                }
            }
            "use3D" => def.spatial = true,
            "no3D" => def.spatial = false,
            "distance" => {
                let min = self.expect_number("distance min")? as f32;
                let max = self.expect_number("distance max")? as f32;
                def.distance = Some((min, max));
            }
            "cone" => {
                let mut params = Vec::new();
                while matches!(self.peek(), Some(Token::Number(_))) {
                    params.push(self.expect_number("cone param")? as f32);
                }
                def.cone = Some(Cone { params });
            }
            "volume" => def.volume = self.expect_number("volume")? as f32,
            "permanent" => def.lifecycle = Lifecycle::Permanent,
            "discard" => def.lifecycle = Lifecycle::Discard,
            "precache" => def.lifecycle = Lifecycle::Precache,
            "except" => {
                // parse-and-discard until `;` (semantics unused by the corpus)
                while !matches!(self.peek(), Some(Token::Semi) | None) {
                    self.pos += 1;
                }
            }
            other => return Err(ParseError::new(line, format!("unknown property `{other}`"))),
        }
        self.expect_semi()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimal_effect() {
        let d = parse_str("effect bullet { file \"sounds/weapons/bullet.wav\"; distance 20.0 100.0; }")
            .unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].category, Category::Effect);
        assert_eq!(d[0].name, "bullet");
        assert_eq!(d[0].file.as_deref(), Some("sounds/weapons/bullet.wav"));
        assert_eq!(d[0].distance, Some((20.0, 100.0)));
        assert!(d[0].spatial);
        assert_eq!(d[0].repeat, None);
    }

    #[test]
    fn repeat_bare_vs_zero() {
        let d = parse_str("effect a { repeat; } ambient b { repeat 0; }").unwrap();
        assert_eq!(d[0].repeat, Some(-1));
        assert!(d[0].loops());
        assert_eq!(d[1].repeat, Some(0));
        assert!(!d[1].loops());
        assert_eq!(d[1].category, Category::Ambient);
    }

    #[test]
    fn all_categories_and_full_keyword_set() {
        let src = "menu m { volume 0.5; cone 30 60 0.2; permanent; } \
                   speech s { no3D; } debug d { use3D; } \
                   theme t { precache; } effect e { discard; except foo 1 2; }";
        let d = parse_str(src).unwrap();
        assert_eq!(d[0].category, Category::Menu);
        assert_eq!(d[0].volume, 0.5);
        assert_eq!(d[0].cone.as_ref().unwrap().params, vec![30.0, 60.0, 0.2]);
        assert_eq!(d[0].lifecycle, Lifecycle::Permanent);
        assert!(!d[1].spatial);
        assert!(d[2].spatial);
        assert_eq!(d[3].lifecycle, Lifecycle::Precache);
        assert_eq!(d[4].lifecycle, Lifecycle::Discard); // `except` swallowed
    }

    #[test]
    fn errors_carry_lines() {
        assert!(parse_str("bogus x { }").is_err());
        let e = parse_str("effect a {\n  file \"x\"\n}").unwrap_err(); // missing `;`
        assert_eq!(e.line, 3);
        assert!(parse_str("effect a { unknownprop; }").is_err());
        assert!(parse_str("effect a { file \"x\";").is_err()); // missing `}`
    }
}
```

- [ ] **Step 2: Wire `parse_str` into `script/mod.rs`**

Add to `crates/muffle/src/script/mod.rs`:

```rust
pub(crate) mod parser;

/// Parse a whole `.seng` source into its blocks.
pub fn parse_str(src: &str) -> Result<Vec<SoundDef>, ParseError> {
    parser::parse_str(src)
}
```

- [ ] **Step 3: Run the tests**

Run: `cargo test -p muffle script::`
Expected: PASS (lexer 6 + parser 4 + model 2).

- [ ] **Step 4: Commit**

```bash
git add crates/muffle/src/script
git commit -m "feat(muffle): .seng recursive-descent parser (full original keyword set)"
```

### Task 5: Golden-corpus oracle for the parser

**Files:**
- Create: `crates/muffle/tests/fixtures/seng/` (copy the 8 real files)
- Create: `crates/muffle/tests/seng_parse.rs`

- [ ] **Step 1: Copy the corpus into hermetic fixtures**

```bash
mkdir -p crates/muffle/tests/fixtures/seng
cp "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_scripts/Scripts/Sound/"*.seng \
   crates/muffle/tests/fixtures/seng/
ls crates/muffle/tests/fixtures/seng   # expect 8 files
```

- [ ] **Step 2: Write `crates/muffle/tests/seng_parse.rs`**

```rust
//! Golden-corpus oracle: parse the 8 real `.seng` (hermetic fixtures) and assert
//! the structured model. Deep-asserts the 13 blocks of the 4 small files;
//! count/name/category asserts for the rest; sabotage + freshness checks.

use muffle::script::{parse_str, Category, Lifecycle, SoundDef};

fn fixture(name: &str) -> String {
    let p = format!("{}/tests/fixtures/seng/{name}", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&p).unwrap_or_else(|e| panic!("read {p}: {e}"));
    String::from_utf8_lossy(&bytes).into_owned()
}

fn parse_fixture(name: &str) -> Vec<SoundDef> {
    parse_str(&fixture(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn sound_seng_deep() {
    let d = parse_fixture("sound.seng");
    assert_eq!(d.len(), 6);
    let bullet = &d[0];
    assert_eq!(bullet.name, "bullet");
    assert_eq!(bullet.category, Category::Effect);
    assert_eq!(bullet.file.as_deref(), Some("sounds/weapons/bullet.wav"));
    assert_eq!(bullet.distance, Some((20.0, 100.0)));
    assert!(bullet.spatial && bullet.repeat.is_none());
    assert_eq!(bullet.volume, 1.0);
    let fiery = &d[1];
    assert_eq!(fiery.name, "fierytrace");
    assert_eq!(fiery.repeat, Some(-1));
    assert!(fiery.loops());
    assert_eq!(fiery.file.as_deref(), Some("sounds/weapons/rockfly.wav"));
    let fin = &d[3];
    assert_eq!(fin.name, "finallevel");
    assert!(!fin.spatial);
    assert_eq!(fin.distance, None);
    assert_eq!(d[4].file.as_deref(), Some("sounds/explosions/expl_01.wav"));
    assert_eq!(d[5].name, "orbitalstation");
}

#[test]
fn debug_seng_deep() {
    let d = parse_fixture("debug.seng");
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].category, Category::Debug);
    assert_eq!(d[0].name, "dbg_fire_looped");
    assert_eq!(d[0].file.as_deref(), Some("sounds/readyeffects/fire.wav"));
    assert_eq!(d[0].distance, Some((24.0, 100.0)));
    assert_eq!(d[0].repeat, Some(-1));
}

#[test]
fn logic_seng_deep() {
    let d = parse_fixture("logic.seng");
    assert_eq!(d.len(), 3);
    // logic_2d has NO file — supplied at call time (the variant string).
    assert_eq!(d[0].name, "logic_2d");
    assert_eq!(d[0].file, None);
    assert!(!d[0].spatial);
    assert_eq!(d[1].file.as_deref(), Some("sounds/Interface/no.wav")); // case preserved
    assert_eq!(d[2].file.as_deref(), Some("sounds/Interface/leveluplast.wav"));
}

#[test]
fn effects_seng_deep() {
    let d = parse_fixture("effects.seng");
    assert_eq!(d.len(), 3);
    let amb = &d[0];
    assert_eq!(amb.category, Category::Ambient);
    assert_eq!(amb.name, "amb_onetime");
    assert_eq!(amb.repeat, Some(0)); // `repeat 0` = play once
    assert!(!amb.loops());
    assert!(amb.spatial); // explicit use3D
    assert_eq!(d[2].name, "looping");
    assert!(d[2].loops());
}

#[test]
fn gamelevel_character_music_interface_shape() {
    let g = parse_fixture("gamelevel.seng");
    assert_eq!(g.len(), 6);
    // 3 file-less 3D templates + 2d ambients; degenerate distance kept as-is
    let l2d = g.iter().find(|d| d.name == "lodinamic2d").unwrap();
    assert_eq!(l2d.category, Category::Ambient);
    assert_eq!(l2d.distance, Some((15.0, 9.0))); // min > max, parsed verbatim
    assert_eq!(l2d.repeat, Some(0));
    assert!(!l2d.spatial);
    assert!(g.iter().all(|d| d.file.is_none()));

    let c = parse_fixture("character.seng");
    assert_eq!(c.len(), 4);
    assert!(c.iter().all(|d| d.category == Category::Speech && d.file.is_none()));
    let cc2d = c.iter().find(|d| d.name == "charactercycled2d").unwrap();
    assert_eq!(cc2d.distance, Some((20.0, 49.0)));
    assert!(cc2d.loops() && !cc2d.spatial);

    let m = parse_fixture("music.seng");
    assert_eq!(m.len(), 6);
    assert!(m.iter().all(|d| d.category == Category::Theme && d.loops() && !d.spatial));
    let logo = m.iter().find(|d| d.name == "MIST_LOGO").unwrap();
    assert_eq!(logo.file.as_deref(), Some("sounds/mp3/mist.wav")); // themes can be WAV

    let i = parse_fixture("interface.seng");
    assert_eq!(i.len(), 23);
    let themes: Vec<_> = i.iter().filter(|d| d.category == Category::Theme).collect();
    assert_eq!(themes.len(), 2);
    let mm = i.iter().find(|d| d.name == "MAINMENU").unwrap();
    assert_eq!(mm.file.as_deref(), Some("sounds/themes/nightcity.ogg"));
    assert!(mm.spatial); // no no3D in the block — spatial default kept; themes force no3D at PLAY time
    let common = i.iter().find(|d| d.name == "COMMON").unwrap();
    assert_eq!(common.file.as_deref(), Some("bad.wav")); // broken ref shipped in the game
    assert_eq!(i.iter().filter(|d| d.category == Category::Effect).count(), 21);
}

#[test]
fn whole_corpus_totals() {
    let files = [
        ("character.seng", 4), ("debug.seng", 1), ("effects.seng", 3),
        ("gamelevel.seng", 6), ("interface.seng", 23), ("logic.seng", 3),
        ("music.seng", 6), ("sound.seng", 6),
    ];
    let mut total = 0;
    for (f, n) in files {
        let d = parse_fixture(f);
        assert_eq!(d.len(), n, "{f}");
        // names unique within a file
        let mut names: Vec<_> = d.iter().map(|x| x.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), d.len(), "{f}: duplicate block names");
        total += d.len();
    }
    assert_eq!(total, 52);
}

#[test]
fn sabotage_mutated_corpus_must_fail() {
    let good = fixture("sound.seng");
    let no_brace = good.replacen('}', " ", 1);
    assert!(parse_str(&no_brace).is_err(), "dropping `}}` must fail");
    let no_semi = good.replacen(';', " ", 1);
    assert!(parse_str(&no_semi).is_err(), "dropping `;` must fail");
}

/// Env-gated freshness: fixtures must be byte-identical to the real game files.
#[test]
fn fixtures_match_real_data_when_mounted() {
    let root = std::env::var("KDR_SENG_DIR").unwrap_or_else(|_| {
        "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_scripts/Scripts/Sound"
            .to_string()
    });
    if !std::path::Path::new(&root).is_dir() {
        eprintln!("skip: {root} not mounted");
        return;
    }
    for f in [
        "character.seng", "debug.seng", "effects.seng", "gamelevel.seng",
        "interface.seng", "logic.seng", "music.seng", "sound.seng",
    ] {
        let real = std::fs::read(format!("{root}/{f}")).unwrap();
        let fix = std::fs::read(format!(
            "{}/tests/fixtures/seng/{f}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        assert_eq!(real, fix, "{f}: fixture is stale — recopy from the game data");
    }
}
```

- [ ] **Step 3: Run**

Run: `cargo test -p muffle --test seng_parse`
Expected: PASS (8 tests; freshness runs for real since /Volumes/T7 is mounted).

- [ ] **Step 4: Commit**

```bash
git add crates/muffle/tests
git commit -m "test(muffle): golden .seng corpus oracle (52 blocks, deep+sabotage+freshness)"
```

---

# Phase 2 — decode (`symphonia`) + PCM types (spec §8.2)

### Task 6: PCM types (`pcm.rs`) + test-WAV helper (`testutil.rs`)

**Files:**
- Create: `crates/muffle/src/pcm.rs`
- Create: `crates/muffle/src/testutil.rs`
- Modify: `crates/muffle/src/lib.rs`

- [ ] **Step 1: Create `crates/muffle/src/pcm.rs`** (tests at the bottom)

```rust
//! PCM primitives: format, the pull `PcmSource` contract, in-memory and
//! streaming sources, and the offline `Resampler` (rate + channel normalize).
//! The audio callback only ever consumes DEVICE-RATE STEREO sources; all
//! resampling happens off the callback (at load for SFX, on the streaming
//! thread for themes).

use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioFormat {
    pub rate: u32,
    pub channels: u16,
}

/// Fully-decoded interleaved PCM.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedPcm {
    pub format: AudioFormat,
    pub samples: Vec<f32>,
}

/// Pull source of interleaved f32 samples.
/// `read` may return less than requested; `0` with `ended() == false` means
/// underrun (caller emits silence and retries later); `ended() == true` means
/// no more data will ever come. `rewind` restarts (false if unsupported).
pub trait PcmSource: Send {
    fn format(&self) -> AudioFormat;
    fn read(&mut self, out: &mut [f32]) -> usize;
    fn ended(&self) -> bool;
    fn rewind(&mut self) -> bool;
}

/// Shared fully-decoded buffer (SFX cache entries). Always device-rate stereo
/// by the time it reaches a voice (see `Resampler`).
pub struct MemorySource {
    data: Arc<DecodedPcm>,
    pos: usize,
}

impl MemorySource {
    pub fn new(data: Arc<DecodedPcm>) -> Self {
        MemorySource { data, pos: 0 }
    }
}

impl PcmSource for MemorySource {
    fn format(&self) -> AudioFormat {
        self.data.format
    }
    fn read(&mut self, out: &mut [f32]) -> usize {
        let left = self.data.samples.len() - self.pos;
        let n = left.min(out.len());
        out[..n].copy_from_slice(&self.data.samples[self.pos..self.pos + n]);
        self.pos += n;
        n
    }
    fn ended(&self) -> bool {
        self.pos >= self.data.samples.len()
    }
    fn rewind(&mut self) -> bool {
        self.pos = 0;
        true
    }
}

/// Receiving end of a streaming decode thread (themes). Chunks are already
/// device-rate stereo. `try_recv` in the callback is bounded and uncontended.
pub struct ChunkSource {
    format: AudioFormat,
    rx: Receiver<Vec<f32>>,
    cur: Vec<f32>,
    pos: usize,
    disconnected: bool,
}

impl ChunkSource {
    pub fn new(format: AudioFormat, rx: Receiver<Vec<f32>>) -> Self {
        ChunkSource { format, rx, cur: Vec::new(), pos: 0, disconnected: false }
    }
}

impl PcmSource for ChunkSource {
    fn format(&self) -> AudioFormat {
        self.format
    }
    fn read(&mut self, out: &mut [f32]) -> usize {
        let mut written = 0;
        while written < out.len() {
            if self.pos < self.cur.len() {
                let n = (self.cur.len() - self.pos).min(out.len() - written);
                out[written..written + n].copy_from_slice(&self.cur[self.pos..self.pos + n]);
                self.pos += n;
                written += n;
            } else {
                match self.rx.try_recv() {
                    Ok(chunk) => {
                        self.cur = chunk;
                        self.pos = 0;
                    }
                    Err(TryRecvError::Empty) => break, // underrun
                    Err(TryRecvError::Disconnected) => {
                        self.disconnected = true;
                        break;
                    }
                }
            }
        }
        written
    }
    fn ended(&self) -> bool {
        self.disconnected && self.pos >= self.cur.len()
    }
    fn rewind(&mut self) -> bool {
        false // the streaming thread handles looping by re-decoding
    }
}

/// Offline linear resampler + channel normalizer (any rate/ch -> dst-rate stereo).
/// Feed arbitrary interleaved slices via `process`; call `finish` at EOF.
/// Identity (same rate, stereo in) is an exact passthrough.
pub struct Resampler {
    src: AudioFormat,
    dst_rate: u32,
    step: f64,
    frac: f64,
    prev: Option<[f32; 2]>,
}

impl Resampler {
    pub fn new(src: AudioFormat, dst_rate: u32) -> Self {
        Resampler {
            src,
            dst_rate,
            step: src.rate as f64 / dst_rate as f64,
            frac: 0.0,
            prev: None,
        }
    }

    fn adapt(&self, input: &[f32]) -> Vec<[f32; 2]> {
        let ch = self.src.channels.max(1) as usize;
        input
            .chunks_exact(ch)
            .map(|f| if ch == 1 { [f[0], f[0]] } else { [f[0], f[1]] })
            .collect()
    }

    /// Consume an interleaved src-format slice, produce dst-rate stereo samples.
    pub fn process(&mut self, input: &[f32]) -> Vec<f32> {
        let mut frames = self.adapt(input);
        if let Some(p) = self.prev.take() {
            frames.insert(0, p);
        }
        if frames.len() < 2 {
            self.prev = frames.pop();
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut pos = self.frac;
        while pos + 1.0 < frames.len() as f64 {
            let i = pos as usize;
            let t = (pos - i as f64) as f32;
            let a = frames[i];
            let b = frames[i + 1];
            out.push(a[0] + (b[0] - a[0]) * t);
            out.push(a[1] + (b[1] - a[1]) * t);
            pos += self.step;
        }
        let last = frames.len() - 1;
        self.prev = Some(frames[last]);
        self.frac = pos - last as f64;
        out
    }

    /// Flush the held tail frame at end of stream.
    pub fn finish(&mut self) -> Vec<f32> {
        match self.prev.take() {
            Some(p) if self.frac < 1.0 => vec![p[0], p[1]],
            _ => Vec::new(),
        }
    }

    pub fn dst_format(&self) -> AudioFormat {
        AudioFormat { rate: self.dst_rate, channels: 2 }
    }
}

/// Convenience: normalize a whole decoded buffer to device-rate stereo.
pub fn normalize(pcm: &DecodedPcm, dst_rate: u32) -> DecodedPcm {
    if pcm.format.rate == dst_rate && pcm.format.channels == 2 {
        return pcm.clone();
    }
    let mut r = Resampler::new(pcm.format, dst_rate);
    let mut samples = r.process(&pcm.samples);
    samples.extend(r.finish());
    DecodedPcm { format: r.dst_format(), samples }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::sync_channel;

    fn fmt(rate: u32, channels: u16) -> AudioFormat {
        AudioFormat { rate, channels }
    }

    #[test]
    fn memory_source_read_ended_rewind() {
        let d = Arc::new(DecodedPcm { format: fmt(48000, 2), samples: vec![1.0, 2.0, 3.0, 4.0] });
        let mut s = MemorySource::new(d);
        let mut buf = [0.0f32; 3];
        assert_eq!(s.read(&mut buf), 3);
        assert!(!s.ended());
        assert_eq!(s.read(&mut buf), 1);
        assert!(s.ended());
        assert_eq!(s.read(&mut buf), 0);
        assert!(s.rewind());
        assert!(!s.ended());
        assert_eq!(s.read(&mut buf), 3);
    }

    #[test]
    fn chunk_source_underrun_vs_eof() {
        let (tx, rx) = sync_channel::<Vec<f32>>(4);
        let mut s = ChunkSource::new(fmt(48000, 2), rx);
        let mut buf = [0.0f32; 4];
        assert_eq!(s.read(&mut buf), 0); // underrun: empty but NOT ended
        assert!(!s.ended());
        tx.send(vec![1.0, 2.0]).unwrap();
        assert_eq!(s.read(&mut buf), 2);
        drop(tx);
        assert_eq!(s.read(&mut buf), 0);
        assert!(s.ended()); // disconnected + drained = true EOF
        assert!(!s.rewind());
    }

    #[test]
    fn resampler_identity_is_exact() {
        let src: Vec<f32> = (0..64).map(|i| i as f32).collect(); // 32 stereo frames
        let mut r = Resampler::new(fmt(48000, 2), 48000);
        let mut out = r.process(&src[..30]);
        out.extend(r.process(&src[30..]));
        out.extend(r.finish());
        assert_eq!(out, src);
    }

    #[test]
    fn resampler_mono_to_stereo_dup() {
        let mut r = Resampler::new(fmt(48000, 1), 48000);
        let mut out = r.process(&[0.25, 0.5]);
        out.extend(r.finish());
        assert_eq!(out, vec![0.25, 0.25, 0.5, 0.5]);
    }

    #[test]
    fn resampler_2x_upsample_inserts_midpoints() {
        let mut r = Resampler::new(fmt(24000, 1), 48000);
        let mut out = r.process(&[0.0, 1.0]);
        out.extend(r.finish());
        // positions 0.0, 0.5 between src frames 0..1, then the flushed tail
        assert_eq!(out, vec![0.0, 0.0, 0.5, 0.5, 1.0, 1.0]);
    }

    #[test]
    fn resampler_length_ratio_downsample() {
        let src: Vec<f32> = (0..1000).map(|i| (i as f32).sin()).collect();
        let mut r = Resampler::new(fmt(44100, 1), 22050);
        let mut out = r.process(&src);
        out.extend(r.finish());
        let frames = out.len() / 2;
        assert!((frames as i64 - 500).abs() <= 2, "got {frames} frames");
    }
}
```

- [ ] **Step 2: Create `crates/muffle/src/testutil.rs`** — minimal RIFF/PCM writer shared by integration tests:

```rust
//! Test-only helpers (public so integration tests can use them).
#![doc(hidden)]

/// Build a minimal PCM16 RIFF/WAVE file in memory.
pub fn wav_i16(rate: u32, channels: u16, data: &[i16]) -> Vec<u8> {
    let byte_rate = rate * channels as u32 * 2;
    let block_align = channels * 2;
    let data_len = (data.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + data.len() * 2);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVE");
    v.extend_from_slice(b"fmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&channels.to_le_bytes());
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&byte_rate.to_le_bytes());
    v.extend_from_slice(&block_align.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for s in data {
        v.extend_from_slice(&s.to_le_bytes());
    }
    v
}
```

- [ ] **Step 3: Register modules in `lib.rs`**

```rust
pub mod pcm;
pub mod script;
#[doc(hidden)]
pub mod testutil;
```

- [ ] **Step 4: Run**

Run: `cargo test -p muffle pcm::`
Expected: PASS (6 tests).

- [ ] **Step 5: Commit**

```bash
git add crates/muffle/src
git commit -m "feat(muffle): PCM types — PcmSource contract, Memory/Chunk sources, offline Resampler"
```

### Task 7: Decode via symphonia (`decode.rs`)

**Files:**
- Create: `crates/muffle/src/decode.rs`
- Modify: `crates/muffle/src/lib.rs` (add `pub mod decode;`)

- [ ] **Step 1: Create `crates/muffle/src/decode.rs`**

`PacketDecoder` is the reusable pull pump (also used by the streaming thread in Task 18); `decode_bytes` collects it fully.

```rust
//! symphonia wrapper. WAV (PCM) + OGG/Vorbis -> interleaved f32, mirroring the
//! original's pull decoders (RECON: WaveDecoder/OggDecoder, 0x3000-frame blocks).

use crate::pcm::{AudioFormat, DecodedPcm};
use std::io::Cursor;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

#[derive(Debug)]
pub enum DecodeError {
    Unsupported(String),
    Symphonia(SymError),
    Empty,
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodeError::Unsupported(s) => write!(f, "unsupported audio: {s}"),
            DecodeError::Symphonia(e) => write!(f, "decode error: {e}"),
            DecodeError::Empty => write!(f, "no audio frames decoded"),
        }
    }
}
impl std::error::Error for DecodeError {}
impl From<SymError> for DecodeError {
    fn from(e: SymError) -> Self {
        DecodeError::Symphonia(e)
    }
}

/// Incremental packet-by-packet decoder over an in-memory file.
pub struct PacketDecoder {
    reader: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    sbuf: Option<SampleBuffer<f32>>,
    format: Option<AudioFormat>,
}

impl PacketDecoder {
    pub fn new(bytes: Vec<u8>, ext: Option<&str>) -> Result<Self, DecodeError> {
        let mss = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
        let mut hint = Hint::new();
        if let Some(e) = ext {
            hint.with_extension(e);
        }
        let probed = symphonia::default::get_probe().format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )?;
        let reader = probed.format;
        let track = reader
            .default_track()
            .ok_or_else(|| DecodeError::Unsupported("no default track".into()))?;
        let track_id = track.id;
        let decoder = symphonia::default::get_codecs()
            .make(&track.codec_params, &DecoderOptions::default())?;
        Ok(PacketDecoder { reader, decoder, track_id, sbuf: None, format: None })
    }

    /// Source format (known after the first successful `next_chunk`, or from
    /// the codec params when present).
    pub fn format(&self) -> Option<AudioFormat> {
        self.format
    }

    /// Decode the next packet -> interleaved f32 chunk. `Ok(None)` = EOF.
    pub fn next_chunk(&mut self) -> Result<Option<Vec<f32>>, DecodeError> {
        loop {
            let packet = match self.reader.next_packet() {
                Ok(p) => p,
                Err(SymError::IoError(e))
                    if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(None)
                }
                Err(SymError::ResetRequired) => return Ok(None),
                Err(e) => return Err(e.into()),
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            let decoded = match self.decoder.decode(&packet) {
                Ok(d) => d,
                Err(SymError::DecodeError(_)) => continue, // skip corrupt packet
                Err(e) => return Err(e.into()),
            };
            let spec = *decoded.spec();
            self.format.get_or_insert(AudioFormat {
                rate: spec.rate,
                channels: spec.channels.count() as u16,
            });
            let sbuf = self
                .sbuf
                .get_or_insert_with(|| SampleBuffer::new(decoded.capacity() as u64, spec));
            sbuf.copy_interleaved_ref(decoded);
            return Ok(Some(sbuf.samples().to_vec()));
        }
    }
}

/// Decode a whole in-memory file (SFX path; themes stream via `PacketDecoder`).
pub fn decode_bytes(bytes: Vec<u8>, ext: Option<&str>) -> Result<DecodedPcm, DecodeError> {
    let mut pd = PacketDecoder::new(bytes, ext)?;
    let mut samples = Vec::new();
    while let Some(chunk) = pd.next_chunk()? {
        samples.extend_from_slice(&chunk);
    }
    let format = pd.format().ok_or(DecodeError::Empty)?;
    Ok(DecodedPcm { format, samples })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::wav_i16;

    #[test]
    fn decodes_synth_wav_i16_mono() {
        let wav = wav_i16(22050, 1, &[0, 16384, -16384, 32767, -32768]);
        let d = decode_bytes(wav, Some("wav")).unwrap();
        assert_eq!(d.format, AudioFormat { rate: 22050, channels: 1 });
        assert_eq!(d.samples.len(), 5);
        let expect = [0.0, 0.5, -0.5, 32767.0 / 32768.0, -1.0];
        for (got, want) in d.samples.iter().zip(expect) {
            assert!((got - want).abs() < 1e-6, "{got} vs {want}");
        }
    }

    #[test]
    fn decodes_synth_wav_stereo_interleaved() {
        let wav = wav_i16(44100, 2, &[100, -100, 200, -200]);
        let d = decode_bytes(wav, Some("wav")).unwrap();
        assert_eq!(d.format, AudioFormat { rate: 44100, channels: 2 });
        assert_eq!(d.samples.len(), 4);
        assert!(d.samples[0] > 0.0 && d.samples[1] < 0.0);
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(decode_bytes(vec![0u8; 64], Some("wav")).is_err());
    }
}
```

NOTE for the implementer: if a symphonia 0.5 API detail differs from the code above (e.g. the `Error::ResetRequired` arm or `SampleBuffer::new` signature), fix per compiler guidance keeping the contract (chunk pull, EOF => `Ok(None)`) intact.

- [ ] **Step 2: Run**

Run: `cargo test -p muffle decode::`
Expected: PASS (3 tests).

- [ ] **Step 3: Commit**

```bash
git add crates/muffle/src
git commit -m "feat(muffle): symphonia decode — PacketDecoder pull pump + decode_bytes"
```

### Task 8: WAV oracle — sample-exact vs a RIFF reference (`tests/wav_decode.rs`)

**Files:**
- Create: `crates/muffle/tests/wav_decode.rs`

- [ ] **Step 1: Write the test file**

```rust
//! WAV decode oracle: symphonia output must be SAMPLE-EXACT vs an independent
//! minimal RIFF/PCM parser over the real game assets (2752 .wav). WAV *is* raw
//! PCM, so this is the byte-grounded ground truth for the decode path.
//! Env-gated (KDR_DATA_UNPACKED); hermetic sabotage check always runs.

use muffle::decode::decode_bytes;
use muffle::pcm::AudioFormat;
use muffle::testutil::wav_i16;

/// Independent reference: walk RIFF chunks, parse fmt (PCM only) + data.
/// Returns None for non-PCM (compressed) files — those are skipped.
fn riff_pcm_reference(bytes: &[u8]) -> Option<(AudioFormat, Vec<f32>)> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let u16le = |o: usize| u16::from_le_bytes([bytes[o], bytes[o + 1]]);
    let u32le = |o: usize| u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
    let (mut fmt, mut data): (Option<(u16, u16, u32)>, Option<&[u8]>) = (None, None);
    let mut off = 12usize;
    while off + 8 <= bytes.len() {
        let id = &bytes[off..off + 4];
        let sz = u32le(off + 4) as usize;
        let body = off + 8;
        if body + sz > bytes.len() {
            break;
        }
        match id {
            b"fmt " if sz >= 16 => {
                fmt = Some((u16le(body), u16le(body + 2), u32le(body + 4)));
            }
            b"data" => data = Some(&bytes[body..body + sz]),
            _ => {}
        }
        off = body + sz + (sz & 1); // chunks are word-aligned
    }
    let ((tag, channels, rate), data) = (fmt?, data?);
    if tag != 1 {
        return None; // not plain PCM
    }
    let bits = u16le({
        // re-find fmt body to read bits (offset 14 into fmt)
        let mut o = 12usize;
        loop {
            let sz = u32le(o + 4) as usize;
            if &bytes[o..o + 4] == b"fmt " {
                break o + 8 + 14;
            }
            o += 8 + sz + (sz & 1);
        }
    });
    let samples: Vec<f32> = match bits {
        16 => data
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
            .collect(),
        8 => data.iter().map(|&b| (b as f32 - 128.0) / 128.0).collect(),
        _ => return None,
    };
    Some((AudioFormat { rate, channels }, samples))
}

fn compare(bytes: &[u8], name: &str) -> Result<(), String> {
    let Some((rfmt, rsamples)) = riff_pcm_reference(bytes) else {
        return Ok(()); // non-PCM/odd container: out of scope, skip
    };
    let d = decode_bytes(bytes.to_vec(), Some("wav")).map_err(|e| format!("{name}: {e}"))?;
    if d.format != rfmt {
        return Err(format!("{name}: format {:?} != {:?}", d.format, rfmt));
    }
    if d.samples.len() != rsamples.len() {
        return Err(format!("{name}: len {} != {}", d.samples.len(), rsamples.len()));
    }
    for (i, (a, b)) in d.samples.iter().zip(&rsamples).enumerate() {
        if a != b {
            return Err(format!("{name}: sample {i}: {a} != {b}"));
        }
    }
    Ok(())
}

#[test]
fn hermetic_synth_wav_matches_reference() {
    let wav = wav_i16(22050, 1, &[0, 1000, -1000, 32767, -32768, 12345]);
    compare(&wav, "synth").unwrap();
}

#[test]
fn hermetic_sabotage_detects_payload_flip() {
    let wav = wav_i16(22050, 1, &[0, 1000, -1000, 32767]);
    let mut bad = wav.clone();
    let last = bad.len() - 1;
    bad[last] ^= 0x40; // flip a bit inside the PCM payload
    // reference(original) vs symphonia(mutated) must mismatch:
    let (rf, rs) = riff_pcm_reference(&wav).unwrap();
    let d = decode_bytes(bad, Some("wav")).unwrap();
    assert_eq!(d.format, rf);
    assert!(
        d.samples.iter().zip(&rs).any(|(a, b)| a != b),
        "sabotage NOT detected — the comparator is broken"
    );
}

/// Env-gated: sample-exact over the first 40 real game WAVs (sorted paths).
#[test]
fn real_game_wavs_sample_exact() {
    let root = std::env::var("KDR_DATA_UNPACKED")
        .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked".into());
    if !std::path::Path::new(&root).is_dir() {
        eprintln!("skip: {root} not mounted");
        return;
    }
    let mut wavs: Vec<std::path::PathBuf> = Vec::new();
    let mut stack = vec![std::path::PathBuf::from(&root)];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|e| e.to_str()).unwrap_or("").eq_ignore_ascii_case("wav") {
                wavs.push(p);
            }
        }
    }
    wavs.sort();
    assert!(!wavs.is_empty(), "no .wav found under {root}");
    let mut checked = 0;
    for p in wavs.iter().take(40) {
        let bytes = std::fs::read(p).unwrap();
        compare(&bytes, &p.display().to_string()).unwrap();
        checked += 1;
    }
    eprintln!("wav oracle: {checked} files sample-exact");
}
```

- [ ] **Step 2: Run**

Run: `cargo test -p muffle --test wav_decode -- --nocapture`
Expected: PASS (3 tests; the env-gated one prints `wav oracle: 40 files sample-exact`). If a real file legitimately diverges, STOP and investigate (do not weaken the comparator) — document only proven container quirks in `oracle/KNOWN_DIVERGENCES.md`.

- [ ] **Step 3: Commit**

```bash
git add crates/muffle/tests/wav_decode.rs
git commit -m "test(muffle): WAV oracle — sample-exact vs independent RIFF reference (+sabotage)"
```

### Task 9: OGG oracle — tolerant vs ffmpeg (`tests/ogg_decode.rs`)

**Files:**
- Create: `crates/muffle/tests/ogg_decode.rs`

- [ ] **Step 1: Write the test file**

```rust
//! OGG/Vorbis oracle: symphonia vs ffmpeg (independent reference decoder),
//! per-sample within epsilon (Vorbis is spec-deterministic; implementations
//! differ by ULPs — the user-chosen tolerant compare, see KNOWN_DIVERGENCES).
//! Env-gated: skips cleanly without /Volumes/T7 or ffmpeg.

use muffle::decode::decode_bytes;
use std::process::Command;

const EPS: f32 = 2e-4;
const LEN_SLACK_SAMPLES: usize = 8192; // codec-delay trim differences

fn ffmpeg_f32le(path: &std::path::Path) -> Option<Vec<f32>> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-f", "f32le", "-"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(
        out.stdout
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect(),
    )
}

#[test]
fn real_game_oggs_match_ffmpeg_within_eps() {
    let root = std::env::var("KDR_DATA_UNPACKED")
        .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked".into());
    if !std::path::Path::new(&root).is_dir() {
        eprintln!("skip: {root} not mounted");
        return;
    }
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        eprintln!("skip: ffmpeg not in PATH");
        return;
    }
    let mut oggs: Vec<std::path::PathBuf> = Vec::new();
    let mut stack = vec![std::path::PathBuf::from(&root)];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|e| e.to_str()).unwrap_or("").eq_ignore_ascii_case("ogg") {
                oggs.push(p);
            }
        }
    }
    oggs.sort();
    assert!(!oggs.is_empty(), "no .ogg found under {root}");
    for p in oggs.iter().take(6) {
        let bytes = std::fs::read(p).unwrap();
        let ours = decode_bytes(bytes, Some("ogg")).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        let theirs = ffmpeg_f32le(p).unwrap_or_else(|| panic!("{}: ffmpeg failed", p.display()));
        let dl = ours.samples.len().abs_diff(theirs.len());
        assert!(
            dl <= LEN_SLACK_SAMPLES,
            "{}: length {} vs {} (diff {dl})",
            p.display(), ours.samples.len(), theirs.len()
        );
        let n = ours.samples.len().min(theirs.len());
        let mut max_d = 0.0f32;
        for i in 0..n {
            let d = (ours.samples[i] - theirs[i]).abs();
            if d > max_d {
                max_d = d;
            }
        }
        assert!(max_d <= EPS, "{}: max sample diff {max_d} > {EPS}", p.display());
        eprintln!("{}: {} samples, max diff {max_d:e}", p.display(), n);
    }
}
```

- [ ] **Step 2: Run**

Run: `cargo test -p muffle --test ogg_decode -- --nocapture`
Expected: PASS; prints per-file max diffs (expect < 1e-5 typically). If a file exceeds EPS, investigate before touching the threshold; any raised tolerance must be justified in `oracle/KNOWN_DIVERGENCES.md` with the measured value.

- [ ] **Step 3: Commit**

```bash
git add crates/muffle/tests/ogg_decode.rs
git commit -m "test(muffle): OGG oracle — tolerant per-sample compare vs ffmpeg reference"
```

---

# Phase 3 — mixer + voices (spec §8.3)

### Task 10: 3D math (`math.rs`)

**Files:**
- Create: `crates/muffle/src/math.rs`
- Modify: `crates/muffle/src/lib.rs` (add `pub mod math;`)

- [ ] **Step 1: Create `crates/muffle/src/math.rs`**

```rust
//! Minimal 3D helpers for the audio engine: distance attenuation (the "muffle"
//! effect = `distance min max` rolloff) and azimuth->pan. Curves are BEHAVIORAL
//! (we do not byte-match DS3D's inverse rolloff) — see KNOWN_DIVERGENCES.md.

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 0.0 };
    pub const UP: Vec3 = Vec3 { x: 0.0, y: 1.0, z: 0.0 };

    pub fn new(x: f32, y: f32, z: f32) -> Self {
        Vec3 { x, y, z }
    }
    pub fn dot(a: Vec3, b: Vec3) -> f32 {
        a.x * b.x + a.y * b.y + a.z * b.z
    }
    pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
        Vec3::new(
            a.y * b.z - a.z * b.y,
            a.z * b.x - a.x * b.z,
            a.x * b.y - a.y * b.x,
        )
    }
    pub fn length(self) -> f32 {
        Vec3::dot(self, self).sqrt()
    }
    pub fn normalized(self) -> Vec3 {
        let l = self.length();
        if l > 0.0 {
            Vec3::new(self.x / l, self.y / l, self.z / l)
        } else {
            Vec3::ZERO
        }
    }
}

impl std::ops::Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Listener {
    pub position: Vec3,
    pub front: Vec3,
}

impl Default for Listener {
    fn default() -> Self {
        Listener { position: Vec3::ZERO, front: Vec3::new(0.0, 0.0, 1.0) }
    }
}

/// `distance min max` rolloff: 1.0 at d<=min, 0.0 at d>=max, linear between.
/// Degenerate ranges (max<=min, e.g. the shipped `distance 15.0 9.0`) become a
/// step at `min`.
pub fn distance_atten(d: f32, min: f32, max: f32) -> f32 {
    if d <= min {
        1.0
    } else if max <= min || d >= max {
        0.0
    } else {
        1.0 - (d - min) / (max - min)
    }
}

/// Pan in [-1,1] (right positive): projection of the direction-to-source onto
/// the listener's right vector (`cross(UP, front)`).
pub fn pan_of(l: &Listener, pos: Vec3) -> f32 {
    let to = (pos - l.position).normalized();
    if to == Vec3::ZERO {
        return 0.0;
    }
    let right = Vec3::cross(Vec3::UP, l.front).normalized();
    Vec3::dot(to, right).clamp(-1.0, 1.0)
}

/// Linear balance gains (center = unity on both, like DirectSound balance).
pub fn pan_gains(pan: f32) -> (f32, f32) {
    ((1.0 - pan).min(1.0), (1.0 + pan).min(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atten_endpoints_and_midpoint() {
        assert_eq!(distance_atten(0.0, 20.0, 100.0), 1.0);
        assert_eq!(distance_atten(20.0, 20.0, 100.0), 1.0);
        assert_eq!(distance_atten(100.0, 20.0, 100.0), 0.0);
        assert_eq!(distance_atten(500.0, 20.0, 100.0), 0.0);
        assert!((distance_atten(60.0, 20.0, 100.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn atten_degenerate_range_is_a_step() {
        // shipped corpus: `distance 15.0 9.0`
        assert_eq!(distance_atten(9.0, 15.0, 9.0), 1.0);
        assert_eq!(distance_atten(15.0, 15.0, 9.0), 1.0);
        assert_eq!(distance_atten(15.1, 15.0, 9.0), 0.0);
    }

    #[test]
    fn pan_center_right_left() {
        let l = Listener::default(); // at origin facing +Z; right = +X
        assert_eq!(pan_of(&l, Vec3::new(0.0, 0.0, 5.0)), 0.0);
        assert!((pan_of(&l, Vec3::new(5.0, 0.0, 0.0)) - 1.0).abs() < 1e-6);
        assert!((pan_of(&l, Vec3::new(-5.0, 0.0, 0.0)) + 1.0).abs() < 1e-6);
        assert_eq!(pan_of(&l, l.position), 0.0); // source at the listener
    }

    #[test]
    fn pan_gains_balance() {
        assert_eq!(pan_gains(0.0), (1.0, 1.0));
        assert_eq!(pan_gains(1.0), (0.0, 1.0));
        assert_eq!(pan_gains(-1.0), (1.0, 0.0));
        let (l, r) = pan_gains(0.5);
        assert!((l - 0.5).abs() < 1e-6 && r == 1.0);
    }
}
```

- [ ] **Step 2: Run**

Run: `cargo test -p muffle math::`
Expected: PASS (4 tests).

- [ ] **Step 3: Commit**

```bash
git add crates/muffle/src
git commit -m "feat(muffle): 3D math — distance attenuation (the muffle effect) + azimuth pan"
```

### Task 11: Voice + Fader (`voice.rs`)

**Files:**
- Create: `crates/muffle/src/voice.rs`
- Modify: `crates/muffle/src/lib.rs` (add `pub mod voice;`)

- [ ] **Step 1: Create `crates/muffle/src/voice.rs`**

```rust
//! A playing voice: source + the proven gain law
//! `script.volume * api_vol * fade * distance_atten`, pan, loop, lifecycle.
//! Sources are ALWAYS device-rate stereo by construction (see pcm::normalize).

use crate::math::{distance_atten, pan_gains, pan_of, Listener, Vec3};
use crate::pcm::PcmSource;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// Short declick ramp applied on start/stop (behavioral; the original used
/// `Fader` ramps — exact window unknown, unobservable in data).
pub const DECLICK_SECONDS: f32 = 0.005;

/// Linear volume ramp toward a target.
pub struct Fader {
    gain: f32,
    target: f32,
    step: f32,
}

impl Fader {
    pub fn new_at(gain: f32) -> Self {
        Fader { gain, target: gain, step: 0.0 }
    }

    pub fn fade_to(&mut self, target: f32, seconds: f32, rate: u32) {
        self.target = target;
        let frames = (seconds * rate as f32).max(1.0);
        self.step = (target - self.gain) / frames;
        if self.step == 0.0 {
            self.gain = target;
        }
    }

    pub fn next(&mut self) -> f32 {
        if self.step != 0.0 {
            self.gain += self.step;
            if (self.step > 0.0 && self.gain >= self.target)
                || (self.step < 0.0 && self.gain <= self.target)
            {
                self.gain = self.target;
                self.step = 0.0;
            }
        }
        self.gain
    }

    pub fn settled_at(&self, v: f32) -> bool {
        self.step == 0.0 && self.gain == v
    }
}

/// 3D state of a spatial voice.
#[derive(Debug, Clone, Copy)]
pub struct Spatial {
    pub position: Vec3,
    pub velocity: Vec3,
    pub orientation: Vec3,
    /// distance min/max; (f32::MAX, f32::MAX) when the def has no `distance`
    /// (=> attenuation is always 1.0).
    pub min: f32,
    pub max: f32,
}

impl Spatial {
    pub fn at_origin(distance: Option<(f32, f32)>) -> Self {
        let (min, max) = distance.unwrap_or((f32::MAX, f32::MAX));
        Spatial {
            position: Vec3::ZERO,
            velocity: Vec3::ZERO,
            orientation: Vec3::ZERO,
            min,
            max,
        }
    }
}

pub struct Voice {
    pub id: u64,
    /// Owning emitter id, if any (targets of SetEmitter* commands).
    pub emitter: Option<u64>,
    source: Box<dyn PcmSource>,
    /// script.volume * the API volume arg (fixed at spawn).
    pub base_gain: f32,
    /// Runtime volume (Emitter::set_volume / ThemeSession::set_volume).
    pub volume: f32,
    looped: bool,
    pub spatial: Option<Spatial>,
    fader: Fader,
    stopping: bool,
    finished: bool,
    /// Emitter live-count: incremented at spawn, decremented by the mixer on removal.
    pub live: Option<Arc<AtomicUsize>>,
    scratch: Vec<f32>,
    rate: u32,
}

impl Voice {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: u64,
        emitter: Option<u64>,
        source: Box<dyn PcmSource>,
        base_gain: f32,
        looped: bool,
        spatial: Option<Spatial>,
        live: Option<Arc<AtomicUsize>>,
        rate: u32,
    ) -> Self {
        let mut fader = Fader::new_at(0.0);
        fader.fade_to(1.0, DECLICK_SECONDS, rate);
        Voice {
            id,
            emitter,
            source,
            base_gain,
            volume: 1.0,
            looped,
            spatial,
            fader,
            stopping: false,
            finished: false,
            live,
            scratch: vec![0.0; 2 * 0x3000],
            rate,
        }
    }

    pub fn stop(&mut self, fade_seconds: f32) {
        self.stopping = true;
        self.fader.fade_to(0.0, fade_seconds.max(DECLICK_SECONDS), self.rate);
    }

    pub fn fade_to(&mut self, target: f32, seconds: f32) {
        self.fader.fade_to(target, seconds.max(DECLICK_SECONDS), self.rate);
    }

    pub fn finished(&self) -> bool {
        self.finished
    }

    /// Mix this voice into `out` (interleaved stereo, ADDITIVE).
    pub fn render_add(&mut self, out: &mut [f32], listener: &Listener) {
        if self.finished {
            return;
        }
        let frames = out.len() / 2;
        if self.scratch.len() < out.len() {
            self.scratch.resize(out.len(), 0.0); // grows once, then steady-state
        }
        let (atten, pan) = match &self.spatial {
            Some(s) => {
                let d = (s.position - listener.position).length();
                (distance_atten(d, s.min, s.max), pan_of(listener, s.position))
            }
            None => (1.0, 0.0),
        };
        let (gl, gr) = pan_gains(pan);
        let g = self.base_gain * self.volume * atten;
        let mut done = 0usize;
        while done < frames {
            let want = (frames - done) * 2;
            let n = self.source.read(&mut self.scratch[..want]);
            if n == 0 {
                if self.source.ended() {
                    if self.looped && self.source.rewind() {
                        continue;
                    }
                    self.finished = true;
                }
                break; // underrun or end: rest of the block stays silent
            }
            let got = n / 2;
            for f in 0..got {
                let fg = self.fader.next() * g;
                let o = (done + f) * 2;
                out[o] += self.scratch[f * 2] * fg * gl;
                out[o + 1] += self.scratch[f * 2 + 1] * fg * gr;
            }
            done += got;
        }
        if self.stopping && self.fader.settled_at(0.0) {
            self.finished = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pcm::{AudioFormat, DecodedPcm, MemorySource};

    const RATE: u32 = 1000; // tiny rate => declick = 5 frames

    fn const_source(frames: usize, value: f32) -> Box<MemorySource> {
        Box::new(MemorySource::new(Arc::new(DecodedPcm {
            format: AudioFormat { rate: RATE, channels: 2 },
            samples: vec![value; frames * 2],
        })))
    }

    fn render(v: &mut Voice, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; frames * 2];
        v.render_add(&mut out, &Listener::default());
        out
    }

    #[test]
    fn gain_law_base_times_volume() {
        // base_gain = script.volume * api_vol = 0.5; runtime volume 0.8 => 0.4
        let mut v = Voice::new(1, None, const_source(64, 1.0), 0.5, false, None, None, RATE);
        v.volume = 0.8;
        let out = render(&mut v, 32);
        // after the 5-frame declick ramp the level must be exactly 0.4
        for f in 8..32 {
            assert!((out[f * 2] - 0.4).abs() < 1e-6, "frame {f}: {}", out[f * 2]);
            assert!((out[f * 2 + 1] - 0.4).abs() < 1e-6);
        }
        assert!(out[0].abs() < 0.4); // ramp started below target
    }

    #[test]
    fn distance_attenuation_applies() {
        let mk = |pos_x: f32| {
            let mut v = Voice::new(
                1, None, const_source(64, 1.0), 1.0, false,
                Some(Spatial { position: Vec3::new(pos_x, 0.0, 0.0), ..Spatial::at_origin(Some((10.0, 20.0))) }),
                None, RATE,
            );
            render(&mut v, 32)[31 * 2].abs()
        };
        assert!(mk(5.0) > 0.9); // inside min: full (right-panned but summed abs>0)
        assert_eq!(mk(50.0), 0.0); // beyond max: silent
        let mid = mk(15.0);
        assert!(mid > 0.0 && mid < 0.9); // between: attenuated
    }

    #[test]
    fn spatial_without_distance_is_full_gain() {
        let mut v = Voice::new(
            1, None, const_source(64, 1.0), 1.0, false,
            Some(Spatial { position: Vec3::new(0.0, 0.0, 999.0), ..Spatial::at_origin(None) }),
            None, RATE,
        );
        let out = render(&mut v, 32);
        assert!((out[31 * 2] - 1.0).abs() < 1e-6); // centered ahead, no atten
    }

    #[test]
    fn one_shot_finishes_and_loop_wraps() {
        let mut v = Voice::new(1, None, const_source(8, 1.0), 1.0, false, None, None, RATE);
        render(&mut v, 32);
        assert!(v.finished(), "one-shot must finish after its 8 frames");

        let mut l = Voice::new(2, None, const_source(8, 1.0), 1.0, true, None, None, RATE);
        let out = render(&mut l, 32);
        assert!(!l.finished(), "looped voice must keep playing");
        assert!(out[30 * 2] > 0.9, "loop wrapped and kept producing samples");
    }

    #[test]
    fn stop_fades_to_finish() {
        let mut v = Voice::new(1, None, const_source(4000, 1.0), 1.0, false, None, None, RATE);
        render(&mut v, 16); // past declick
        v.stop(0.005); // 5-frame fade-out
        let out = render(&mut v, 32);
        assert!(v.finished(), "stopped voice must finish after the fade");
        assert!(out[0].abs() > out[8 * 2].abs() || out[8 * 2] == 0.0); // ramped down
    }
}
```

- [ ] **Step 2: Run**

Run: `cargo test -p muffle voice::`
Expected: PASS (5 tests).

- [ ] **Step 3: Commit**

```bash
git add crates/muffle/src
git commit -m "feat(muffle): Voice + Fader — proven gain law, distance/pan, loop, declick, lifecycle"
```

### Task 12: Mixer + Command (`mixer.rs`)

**Files:**
- Create: `crates/muffle/src/mixer.rs`
- Modify: `crates/muffle/src/lib.rs` (add `pub mod mixer;`)

- [ ] **Step 1: Create `crates/muffle/src/mixer.rs`**

```rust
//! The mixer: drains the control-command queue, sums active voices into the
//! output buffer, applies master volume, retires finished voices. Runs inside
//! the backend's render callback — no allocation (steady-state) and no locks
//! (mpsc try_iter only).

use crate::math::{Listener, Vec3};
use crate::voice::Voice;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;

pub enum Command {
    Add(Voice),
    Stop { voice: u64, fade: f32 },
    FadeVoice { voice: u64, target: f32, seconds: f32 },
    SetVoiceVolume { voice: u64, volume: f32 },
    StopEmitter { emitter: u64, fade: f32 },
    SetEmitterPos(u64, Vec3),
    SetEmitterVel(u64, Vec3),
    SetEmitterOri(u64, Vec3),
    SetEmitterVolume(u64, f32),
    SetMaster(f32),
    SetListener(Listener),
    StopAll { fade: f32 },
}

pub struct Mixer {
    rx: Receiver<Command>,
    voices: Vec<Voice>,
    master: f32,
    listener: Listener,
    pending: Vec<Command>,
}

impl Mixer {
    pub fn new(rx: Receiver<Command>) -> Self {
        Mixer {
            rx,
            voices: Vec::with_capacity(64),
            master: 1.0,
            listener: Listener::default(),
            pending: Vec::with_capacity(64),
        }
    }

    fn apply(&mut self, c: Command) {
        match c {
            Command::Add(v) => self.voices.push(v),
            Command::Stop { voice, fade } => {
                if let Some(v) = self.voices.iter_mut().find(|v| v.id == voice) {
                    v.stop(fade);
                }
            }
            Command::FadeVoice { voice, target, seconds } => {
                if let Some(v) = self.voices.iter_mut().find(|v| v.id == voice) {
                    v.fade_to(target, seconds);
                }
            }
            Command::SetVoiceVolume { voice, volume } => {
                if let Some(v) = self.voices.iter_mut().find(|v| v.id == voice) {
                    v.volume = volume;
                }
            }
            Command::StopEmitter { emitter, fade } => {
                for v in self.voices.iter_mut().filter(|v| v.emitter == Some(emitter)) {
                    v.stop(fade);
                }
            }
            Command::SetEmitterPos(e, p) => self.each_emitter(e, |s| s.position = p),
            Command::SetEmitterVel(e, p) => self.each_emitter(e, |s| s.velocity = p),
            Command::SetEmitterOri(e, p) => self.each_emitter(e, |s| s.orientation = p),
            Command::SetEmitterVolume(e, g) => {
                for v in self.voices.iter_mut().filter(|v| v.emitter == Some(e)) {
                    v.volume = g;
                }
            }
            Command::SetMaster(g) => self.master = g,
            Command::SetListener(l) => self.listener = l,
            Command::StopAll { fade } => {
                for v in self.voices.iter_mut() {
                    v.stop(fade);
                }
            }
        }
    }

    fn each_emitter(&mut self, emitter: u64, f: impl Fn(&mut crate::voice::Spatial)) {
        for v in self.voices.iter_mut().filter(|v| v.emitter == Some(emitter)) {
            if let Some(s) = v.spatial.as_mut() {
                f(s);
            }
        }
    }

    /// Render one block (interleaved stereo). Called by the backend callback.
    pub fn render(&mut self, out: &mut [f32]) {
        self.pending.extend(self.rx.try_iter());
        for c in std::mem::take(&mut self.pending) {
            self.apply(c);
        }
        out.fill(0.0);
        let listener = self.listener;
        for v in self.voices.iter_mut() {
            v.render_add(out, &listener);
        }
        if self.master != 1.0 {
            for s in out.iter_mut() {
                *s *= self.master;
            }
        }
        self.voices.retain_mut(|v| {
            if v.finished() {
                if let Some(live) = v.live.take() {
                    live.fetch_sub(1, Ordering::Release);
                }
                false
            } else {
                true
            }
        });
    }

    #[cfg(test)]
    pub fn voice_count(&self) -> usize {
        self.voices.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pcm::{AudioFormat, DecodedPcm, MemorySource};
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc::channel;
    use std::sync::Arc;

    const RATE: u32 = 1000;

    fn voice(id: u64, emitter: Option<u64>, frames: usize, live: Option<Arc<AtomicUsize>>) -> Voice {
        let src = Box::new(MemorySource::new(Arc::new(DecodedPcm {
            format: AudioFormat { rate: RATE, channels: 2 },
            samples: vec![1.0; frames * 2],
        })));
        Voice::new(id, emitter, src, 1.0, false, None, live, RATE)
    }

    #[test]
    fn mix_is_deterministic_and_additive() {
        let run = || {
            let (tx, rx) = channel();
            let mut m = Mixer::new(rx);
            tx.send(Command::Add(voice(1, None, 64, None))).unwrap();
            tx.send(Command::Add(voice(2, None, 64, None))).unwrap();
            let mut out = vec![0.0f32; 64];
            m.render(&mut out);
            out
        };
        let a = run();
        let b = run();
        assert_eq!(a, b, "same inputs must produce bit-identical output");
        assert!((a[20 * 2] - 2.0).abs() < 1e-6, "two unit voices sum to 2.0");
    }

    #[test]
    fn master_volume_scales_the_mix() {
        let (tx, rx) = channel();
        let mut m = Mixer::new(rx);
        tx.send(Command::Add(voice(1, None, 64, None))).unwrap();
        tx.send(Command::SetMaster(0.25)).unwrap();
        let mut out = vec![0.0f32; 64];
        m.render(&mut out);
        assert!((out[20 * 2] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn finished_voices_are_retired_and_live_count_drops() {
        let (tx, rx) = channel();
        let mut m = Mixer::new(rx);
        let live = Arc::new(AtomicUsize::new(1));
        tx.send(Command::Add(voice(1, Some(7), 8, Some(live.clone())))).unwrap();
        let mut out = vec![0.0f32; 64];
        m.render(&mut out); // 8-frame source ends inside the block
        assert_eq!(m.voice_count(), 0);
        assert_eq!(live.load(Ordering::Acquire), 0);
    }

    #[test]
    fn emitter_commands_target_all_its_voices() {
        let (tx, rx) = channel();
        let mut m = Mixer::new(rx);
        let mk = |id| {
            let mut v = voice(id, Some(9), 512, None);
            v.spatial = Some(crate::voice::Spatial::at_origin(Some((10.0, 20.0))));
            v
        };
        tx.send(Command::Add(mk(1))).unwrap();
        tx.send(Command::Add(mk(2))).unwrap();
        tx.send(Command::SetEmitterPos(9, Vec3::new(100.0, 0.0, 0.0))).unwrap();
        let mut out = vec![0.0f32; 64];
        m.render(&mut out);
        assert!(out.iter().all(|s| *s == 0.0), "both voices moved beyond max => silent");
        tx.send(Command::SetEmitterPos(9, Vec3::ZERO)).unwrap();
        m.render(&mut out);
        assert!(out.iter().any(|s| s.abs() > 0.5), "moved back => audible");
    }

    #[test]
    fn stop_and_stop_all_fade_out() {
        let (tx, rx) = channel();
        let mut m = Mixer::new(rx);
        tx.send(Command::Add(voice(1, None, 4000, None))).unwrap();
        tx.send(Command::Add(voice(2, None, 4000, None))).unwrap();
        let mut out = vec![0.0f32; 64];
        m.render(&mut out);
        assert_eq!(m.voice_count(), 2);
        tx.send(Command::Stop { voice: 1, fade: 0.005 }).unwrap();
        m.render(&mut out);
        assert_eq!(m.voice_count(), 1);
        tx.send(Command::StopAll { fade: 0.005 }).unwrap();
        m.render(&mut out);
        assert_eq!(m.voice_count(), 0);
    }
}
```

- [ ] **Step 2: Run**

Run: `cargo test -p muffle mixer::`
Expected: PASS (5 tests).

- [ ] **Step 3: Commit**

```bash
git add crates/muffle/src
git commit -m "feat(muffle): Mixer + Command queue — deterministic sum, emitter targeting, retire"
```

---

# Phase 4 — Backend trait + backends, Kernel, Emitter (spec §8.4 + §8.5 part)

### Task 13: `Backend` trait + Capture/Null backends

**Files:**
- Create: `crates/muffle/src/backend.rs`
- Create: `crates/muffle/src/backends/mod.rs`
- Create: `crates/muffle/src/backends/capture.rs`
- Modify: `crates/muffle/src/lib.rs`

- [ ] **Step 1: Create `crates/muffle/src/backend.rs`**

```rust
//! The output seam (≙ the original's injected `SndServices`): something that
//! owns an output stream and pulls interleaved stereo f32 from a render fn.

use crate::pcm::AudioFormat;

pub type RenderFn = Box<dyn FnMut(&mut [f32]) + Send>;

#[derive(Debug)]
pub struct BackendError(pub String);

impl std::fmt::Display for BackendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "audio backend error: {}", self.0)
    }
}
impl std::error::Error for BackendError {}

pub trait Backend: Send {
    /// Device output format (rate + 2 channels), known BEFORE start —
    /// the Kernel normalizes all sources to this rate.
    fn format(&self) -> AudioFormat;
    fn start(&mut self, render: RenderFn) -> Result<(), BackendError>;
    fn stop(&mut self);
}
```

- [ ] **Step 2: Create `crates/muffle/src/backends/mod.rs`**

```rust
pub mod capture;
pub mod cpal;

pub use capture::{CaptureBackend, CaptureHandle, NullBackend};
pub use cpal::CpalBackend;
```

(The `cpal` module arrives in Task 14 — until then keep the two `cpal` lines commented out so this task builds, and uncomment them in Task 14.)

- [ ] **Step 3: Create `crates/muffle/src/backends/capture.rs`**

```rust
//! Test backends: `CaptureBackend` drives the render fn synchronously from the
//! test thread (deterministic, no device); `NullBackend` discards everything.

use crate::backend::{Backend, BackendError, RenderFn};
use crate::pcm::AudioFormat;
use std::sync::{Arc, Mutex};

struct Shared {
    render: Option<RenderFn>,
    captured: Vec<f32>,
}

pub struct CaptureBackend {
    format: AudioFormat,
    shared: Arc<Mutex<Shared>>,
}

#[derive(Clone)]
pub struct CaptureHandle {
    shared: Arc<Mutex<Shared>>,
}

impl CaptureBackend {
    pub fn new(format: AudioFormat) -> (Self, CaptureHandle) {
        let shared = Arc::new(Mutex::new(Shared { render: None, captured: Vec::new() }));
        (
            CaptureBackend { format, shared: shared.clone() },
            CaptureHandle { shared },
        )
    }
}

impl Backend for CaptureBackend {
    fn format(&self) -> AudioFormat {
        self.format
    }
    fn start(&mut self, render: RenderFn) -> Result<(), BackendError> {
        self.shared.lock().unwrap().render = Some(render);
        Ok(())
    }
    fn stop(&mut self) {
        self.shared.lock().unwrap().render = None;
    }
}

impl CaptureHandle {
    /// Pull one block of `frames` stereo frames through the render fn.
    pub fn render_block(&self, frames: usize) -> Vec<f32> {
        let mut s = self.shared.lock().unwrap();
        let mut buf = vec![0.0f32; frames * 2];
        if let Some(r) = s.render.as_mut() {
            r(&mut buf);
        }
        s.captured.extend_from_slice(&buf);
        buf
    }

    pub fn captured(&self) -> Vec<f32> {
        self.shared.lock().unwrap().captured.clone()
    }

    pub fn started(&self) -> bool {
        self.shared.lock().unwrap().render.is_some()
    }
}

pub struct NullBackend {
    pub format: AudioFormat,
}

impl NullBackend {
    pub fn new(format: AudioFormat) -> Self {
        NullBackend { format }
    }
}

impl Backend for NullBackend {
    fn format(&self) -> AudioFormat {
        self.format
    }
    fn start(&mut self, _render: RenderFn) -> Result<(), BackendError> {
        Ok(())
    }
    fn stop(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_backend_pulls_and_records() {
        let fmt = AudioFormat { rate: 48000, channels: 2 };
        let (mut be, handle) = CaptureBackend::new(fmt);
        assert!(!handle.started());
        let mut counter = 0.0f32;
        be.start(Box::new(move |out| {
            for s in out.iter_mut() {
                *s = counter;
                counter += 1.0;
            }
        }))
        .unwrap();
        assert!(handle.started());
        let b1 = handle.render_block(2);
        assert_eq!(b1, vec![0.0, 1.0, 2.0, 3.0]);
        let b2 = handle.render_block(1);
        assert_eq!(b2, vec![4.0, 5.0]);
        assert_eq!(handle.captured().len(), 6);
        be.stop();
        assert!(!handle.started());
    }
}
```

- [ ] **Step 4: Register in `lib.rs`**

```rust
pub mod backend;
pub mod backends;
```

- [ ] **Step 5: Run + commit**

Run: `cargo test -p muffle backends::`
Expected: PASS (1 test).

```bash
git add crates/muffle/src
git commit -m "feat(muffle): Backend trait + Capture/Null test backends"
```

### Task 14: `CpalBackend` (`backends/cpal.rs`)

**Files:**
- Create: `crates/muffle/src/backends/cpal.rs`
- Modify: `crates/muffle/src/backends/mod.rs` (uncomment the cpal lines)

`cpal::Stream` is `!Send` on macOS, so the stream is built and owned by a
dedicated thread; `start` returns after the stream is confirmed playing.
cpal's public API is safe — the crate-wide `#![forbid(unsafe_code)]` stays.

- [ ] **Step 1: Create `crates/muffle/src/backends/cpal.rs`**

```rust
//! Production output backend over cpal (WASAPI/CoreAudio incl. iOS/ALSA/AAudio).

use crate::backend::{Backend, BackendError, RenderFn};
use crate::pcm::AudioFormat;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::mpsc;
use std::thread::JoinHandle;

pub struct CpalBackend {
    format: AudioFormat,
    stop_tx: Option<mpsc::Sender<()>>,
    join: Option<JoinHandle<()>>,
}

impl CpalBackend {
    /// Open the default output device (format queried up front — the Kernel
    /// needs the rate before any voice is built).
    pub fn default_output() -> Result<Self, BackendError> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| BackendError("no default output device".into()))?;
        let cfg = device
            .default_output_config()
            .map_err(|e| BackendError(e.to_string()))?;
        Ok(CpalBackend {
            format: AudioFormat { rate: cfg.sample_rate().0, channels: 2 },
            stop_tx: None,
            join: None,
        })
    }
}

impl Backend for CpalBackend {
    fn format(&self) -> AudioFormat {
        self.format
    }

    fn start(&mut self, mut render: RenderFn) -> Result<(), BackendError> {
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let join = std::thread::Builder::new()
            .name("muffle-cpal".into())
            .spawn(move || {
                let built = (|| -> Result<cpal::Stream, String> {
                    let host = cpal::default_host();
                    let device = host
                        .default_output_device()
                        .ok_or("no default output device")?;
                    let default = device.default_output_config().map_err(|e| e.to_string())?;
                    if default.sample_format() != cpal::SampleFormat::F32 {
                        return Err(format!(
                            "unsupported device sample format {:?} (f32 required)",
                            default.sample_format()
                        ));
                    }
                    let channels = default.channels() as usize;
                    let config: cpal::StreamConfig = default.into();
                    let mut mix: Vec<f32> = Vec::new();
                    let stream = device
                        .build_output_stream(
                            &config,
                            move |data: &mut [f32], _| {
                                let frames = data.len() / channels;
                                if channels == 2 {
                                    render(data);
                                } else {
                                    // adapt our stereo mix to the device layout
                                    if mix.len() < frames * 2 {
                                        mix.resize(frames * 2, 0.0);
                                    }
                                    render(&mut mix[..frames * 2]);
                                    for f in 0..frames {
                                        for c in 0..channels {
                                            data[f * channels + c] = mix[f * 2 + c.min(1)];
                                        }
                                    }
                                }
                            },
                            |e| eprintln!("muffle: cpal stream error: {e}"),
                            None,
                        )
                        .map_err(|e| e.to_string())?;
                    stream.play().map_err(|e| e.to_string())?;
                    Ok(stream)
                })();
                match built {
                    Ok(stream) => {
                        let _ = ready_tx.send(Ok(()));
                        let _ = stop_rx.recv(); // park until stop/drop
                        drop(stream);
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| BackendError(e.to_string()))?;
        ready_rx
            .recv()
            .map_err(|_| BackendError("cpal thread died during start".into()))?
            .map_err(BackendError)?;
        self.stop_tx = Some(stop_tx);
        self.join = Some(join);
        Ok(())
    }

    fn stop(&mut self) {
        self.stop_tx.take(); // dropping the sender unparks the thread
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Drop for CpalBackend {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Live smoke: opens the real default device for ~100ms of silence.
    /// `#[ignore]` — run manually: cargo test -p muffle backends::cpal -- --ignored
    #[test]
    #[ignore = "opens a real audio device"]
    fn live_start_stop() {
        let mut be = CpalBackend::default_output().expect("default output");
        assert!(be.format().rate >= 8000);
        be.start(Box::new(|out| out.fill(0.0))).expect("start");
        std::thread::sleep(std::time::Duration::from_millis(100));
        be.stop();
    }
}
```

- [ ] **Step 2: Uncomment in `backends/mod.rs`**: `pub mod cpal;` + `pub use cpal::CpalBackend;`

- [ ] **Step 3: Build + run**

Run: `cargo test -p muffle` (compile is the check; then manually once: `cargo test -p muffle backends::cpal -- --ignored --nocapture`)
Expected: everything green; the ignored live test PASSes on the Mac (opens CoreAudio, silence, closes).

- [ ] **Step 4: Commit**

```bash
git add crates/muffle/src/backends
git commit -m "feat(muffle): CpalBackend — thread-owned stream (Stream is !Send), channel adapt"
```

### Task 15: Kernel part 1 — FileSource, script DB, resolve, cache, `emit_sound` (`kernel.rs`)

**Files:**
- Create: `crates/muffle/src/kernel.rs`
- Modify: `crates/muffle/src/lib.rs` (add `pub mod kernel;`)

- [ ] **Step 1: Create `crates/muffle/src/kernel.rs`**

```rust
//! The Kernel (≙ Muffle2::Kernel): script DB, name->SoundDef resolve (variant
//! semantics per RECON: 2nd string, empty => default; grounded here as "the
//! variant supplies/overrides the file path" — see KNOWN_DIVERGENCES), decode
//! cache (device-rate stereo), voice construction, one-shot emitSound.

use crate::decode::decode_bytes;
use crate::mixer::Command;
use crate::pcm::{normalize, AudioFormat, DecodedPcm, MemorySource};
use crate::script::{parse_str, ParseError, SoundDef};
use crate::voice::{Spatial, Voice};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

/// File access seam (the original's SndServices open-callback role).
/// Production = the game VFS via mll_fs; tests = a plain directory.
pub trait FileSource: Send + Sync {
    fn read(&self, vfs_path: &str) -> Option<Vec<u8>>;
}

/// Reads VFS paths under a root directory (Data_unpacked layout, tests).
pub struct DirSource {
    root: std::path::PathBuf,
}

impl DirSource {
    pub fn new(root: impl Into<std::path::PathBuf>) -> Self {
        DirSource { root: root.into() }
    }
}

impl FileSource for DirSource {
    fn read(&self, vfs_path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.root.join(vfs_path)).ok()
    }
}

/// The engine VFS adapter (paks + disk mounts via our mll_fs port).
pub struct MllFsSource {
    system: Mutex<mll_fs::System>,
}

impl MllFsSource {
    pub fn new(system: mll_fs::System) -> Self {
        MllFsSource { system: Mutex::new(system) }
    }
}

impl FileSource for MllFsSource {
    fn read(&self, vfs_path: &str) -> Option<Vec<u8>> {
        let path = mll_fs::FsPath::new(vfs_path);
        self.system.lock().unwrap().read(&path).ok()
    }
}

/// A resolved (def, effective file) pair ready to play.
#[derive(Debug, Clone)]
pub struct ResolvedSound {
    pub def: SoundDef,
    pub file: String,
}

pub struct Kernel {
    defs: HashMap<String, SoundDef>,
    cache: Mutex<HashMap<String, Arc<DecodedPcm>>>,
    files: Arc<dyn FileSource>,
    tx: Sender<Command>,
    device: AudioFormat,
    next_id: Arc<AtomicU64>,
}

impl Kernel {
    pub fn new(tx: Sender<Command>, files: Arc<dyn FileSource>, device: AudioFormat) -> Self {
        Kernel {
            defs: HashMap::new(),
            cache: Mutex::new(HashMap::new()),
            files,
            tx,
            device,
            next_id: Arc::new(AtomicU64::new(1)),
        }
    }

    pub fn tx(&self) -> Sender<Command> {
        self.tx.clone()
    }

    pub fn device(&self) -> AudioFormat {
        self.device
    }

    pub fn next_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    pub fn id_counter(&self) -> Arc<AtomicU64> {
        self.next_id.clone()
    }

    /// Load one script source; later defs with the same name win.
    /// Returns the number of blocks loaded.
    pub fn load_script(&mut self, src: &str) -> Result<usize, ParseError> {
        let defs = parse_str(src)?;
        let n = defs.len();
        for d in defs {
            self.defs.insert(d.name.clone(), d);
        }
        Ok(n)
    }

    pub fn def(&self, name: &str) -> Option<&SoundDef> {
        self.defs.get(name)
    }

    /// name + variant -> the sound to play. Variant semantics (RECON Phase 0.5
    /// + the file-less corpus blocks): empty => the def's own file; non-empty
    /// => the variant IS the VFS file path (supplies/overrides `file`).
    pub fn resolve(&self, name: &str, variant: &str) -> Option<ResolvedSound> {
        let def = self.defs.get(name)?.clone();
        let file = if variant.is_empty() {
            def.file.clone()?
        } else {
            variant.to_string()
        };
        Some(ResolvedSound { def, file })
    }

    /// Decode-and-normalize with caching (keyed by file path; entries are
    /// already at the device rate, stereo).
    pub fn pcm(&self, file: &str) -> Option<Arc<DecodedPcm>> {
        if let Some(hit) = self.cache.lock().unwrap().get(file) {
            return Some(hit.clone());
        }
        let bytes = self.files.read(file).or_else(|| {
            eprintln!("muffle: file not found: {file}");
            None
        })?;
        let ext = file.rsplit('.').next();
        let decoded = match decode_bytes(bytes, ext) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("muffle: decode failed for {file}: {e}");
                return None;
            }
        };
        let norm = Arc::new(normalize(&decoded, self.device.rate));
        self.cache.lock().unwrap().insert(file.to_string(), norm.clone());
        Some(norm)
    }

    /// Build the Spatial block for a def (spawned at the origin; positioned
    /// sounds use emitters).
    pub fn spatial_of(def: &SoundDef) -> Option<Spatial> {
        def.spatial.then(|| Spatial::at_origin(def.distance))
    }

    /// One-shot fire-and-forget (≙ ISound::emitSound). Missing/broken sounds
    /// log and no-op (the shipped data contains e.g. `file "bad.wav"`).
    pub fn emit_sound(&self, name: &str, variant: &str, vol: f32) {
        let Some(r) = self.resolve(name, variant) else {
            eprintln!("muffle: emitSound: cannot resolve `{name}`/`{variant}`");
            return;
        };
        let Some(pcm) = self.pcm(&r.file) else { return };
        let voice = Voice::new(
            self.next_id(),
            None,
            Box::new(MemorySource::new(pcm)),
            r.def.volume * vol, // the proven gain law
            r.def.loops(),
            Self::spatial_of(&r.def),
            None,
            self.device.rate,
        );
        let _ = self.tx.send(Command::Add(voice));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mixer::Mixer;
    use crate::testutil::wav_i16;
    use std::sync::mpsc::channel;

    const RATE: u32 = 8000;

    // No tempdir crate: std::env::temp_dir() + pid-unique names, cleaned at test end.
    fn temp_dir_with_wav(name: &str, frames: usize) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "muffle-kernel-test-{}-{}",
            name,
            std::process::id()
        ));
        std::fs::create_dir_all(dir.join("sounds")).unwrap();
        let wav = wav_i16(RATE, 1, &vec![16384i16; frames]); // 0.5 amplitude mono
        std::fs::write(dir.join("sounds/tone.wav"), wav).unwrap();
        dir
    }

    fn kernel_with(script: &str, dir: &std::path::Path) -> (Kernel, Mixer) {
        let (tx, rx) = channel();
        let mixer = Mixer::new(rx);
        let mut k = Kernel::new(
            tx,
            Arc::new(DirSource::new(dir)),
            AudioFormat { rate: RATE, channels: 2 },
        );
        k.load_script(script).unwrap();
        (k, mixer)
    }

    #[test]
    fn emit_sound_end_to_end_gain_law() {
        let dir = temp_dir_with_wav("gain", 4096);
        let (k, mut m) = kernel_with(
            "effect tone { no3D; file \"sounds/tone.wav\"; volume 0.5; }",
            &dir,
        );
        k.emit_sound("tone", "", 0.8); // script 0.5 * api 0.8 = 0.4 on a 0.5 sample
        let mut out = vec![0.0f32; 256];
        m.render(&mut out);
        // steady-state after declick: 0.5 (sample) * 0.4 (gain) = 0.2
        let tail = out[200];
        assert!((tail - 0.2).abs() < 1e-3, "got {tail}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn variant_supplies_the_file_for_fileless_defs() {
        let dir = temp_dir_with_wav("variant", 512);
        let (k, mut m) = kernel_with("speech character { no3D; distance 20.0 100.0; }", &dir);
        assert!(k.resolve("character", "").is_none(), "file-less + empty variant");
        let r = k.resolve("character", "sounds/tone.wav").unwrap();
        assert_eq!(r.file, "sounds/tone.wav");
        k.emit_sound("character", "sounds/tone.wav", 1.0);
        let mut out = vec![0.0f32; 128];
        m.render(&mut out);
        assert!(out.iter().any(|s| s.abs() > 0.1), "variant-file voice audible");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_and_broken_files_no_op() {
        let dir = temp_dir_with_wav("missing", 64);
        let (k, mut m) = kernel_with(
            "effect bad { no3D; file \"bad.wav\"; } effect nodef { no3D; }",
            &dir,
        );
        k.emit_sound("bad", "", 1.0); // file doesn't exist (shipped data has this)
        k.emit_sound("unknown_name", "", 1.0);
        k.emit_sound("nodef", "", 1.0); // no file, no variant
        let mut out = vec![0.0f32; 64];
        m.render(&mut out);
        assert!(out.iter().all(|s| *s == 0.0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cache_returns_the_same_arc() {
        let dir = temp_dir_with_wav("cache", 64);
        let (k, _m) = kernel_with("effect t { file \"sounds/tone.wav\"; }", &dir);
        let a = k.pcm("sounds/tone.wav").unwrap();
        let b = k.pcm("sounds/tone.wav").unwrap();
        assert!(Arc::ptr_eq(&a, &b));
        assert_eq!(a.format.channels, 2, "cache entries are normalized stereo");
        assert_eq!(a.format.rate, RATE);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn later_script_defs_override() {
        let dir = temp_dir_with_wav("override", 64);
        let (mut k, _m) = kernel_with("effect t { volume 0.1; file \"a.wav\"; }", &dir);
        k.load_script("effect t { volume 0.9; file \"b.wav\"; }").unwrap();
        assert_eq!(k.def("t").unwrap().volume, 0.9);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
```

- [ ] **Step 2: Run**

Run: `cargo test -p muffle kernel::`
Expected: PASS (5 tests).

- [ ] **Step 3: Commit**

```bash
git add crates/muffle/src
git commit -m "feat(muffle): Kernel — script DB, resolve (variant=file), decode cache, emitSound"
```

### Task 16: `Emitter` (`emitter.rs`)

**Files:**
- Create: `crates/muffle/src/emitter.rs`
- Modify: `crates/muffle/src/kernel.rs` (add `create_emitter`)
- Modify: `crates/muffle/src/lib.rs` (add `pub mod emitter;`)

- [ ] **Step 1: Create `crates/muffle/src/emitter.rs`** — the 9-method IEmitter set from RECON (play/stop/setPosition/setVelocity/setOrientation/setVolume/isPlaying):

```rust
//! Persistent controllable source (≙ Muffle::IEmitter via EmitterProxy).
//! Each `play()` spawns a voice bound to this emitter (the original spawns a
//! PlayingSound per play; isPlaying scans them — ours uses a shared live-count).
//! Dropping the Emitter stops its voices (owning auto_ptr semantics).

use crate::math::Vec3;
use crate::mixer::Command;
use crate::pcm::{DecodedPcm, MemorySource};
use crate::script::SoundDef;
use crate::voice::{Spatial, Voice, DECLICK_SECONDS};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

pub struct Emitter {
    emitter_id: u64,
    tx: Sender<Command>,
    live: Arc<AtomicUsize>,
    pcm: Arc<DecodedPcm>,
    def: SoundDef,
    device_rate: u32,
    ids: Arc<AtomicU64>,
    position: Vec3,
    velocity: Vec3,
    orientation: Vec3,
    volume: f32,
}

impl Emitter {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        emitter_id: u64,
        tx: Sender<Command>,
        pcm: Arc<DecodedPcm>,
        def: SoundDef,
        device_rate: u32,
        ids: Arc<AtomicU64>,
    ) -> Self {
        Emitter {
            emitter_id,
            tx,
            live: Arc::new(AtomicUsize::new(0)),
            pcm,
            def,
            device_rate,
            ids,
            position: Vec3::ZERO,
            velocity: Vec3::ZERO,
            orientation: Vec3::ZERO,
            volume: 1.0,
        }
    }

    /// Spawn a voice bound to this emitter at its current 3D state.
    pub fn play(&mut self) {
        let spatial = self.def.spatial.then(|| Spatial {
            position: self.position,
            velocity: self.velocity,
            orientation: self.orientation,
            ..Spatial::at_origin(self.def.distance)
        });
        let mut voice = Voice::new(
            self.ids.fetch_add(1, Ordering::Relaxed),
            Some(self.emitter_id),
            Box::new(MemorySource::new(self.pcm.clone())),
            self.def.volume, // createEmitter has no float arg; runtime volume is separate
            self.def.loops(),
            spatial,
            Some(self.live.clone()),
            self.device_rate,
        );
        voice.volume = self.volume;
        self.live.fetch_add(1, Ordering::Release);
        let _ = self.tx.send(Command::Add(voice));
    }

    pub fn stop(&mut self) {
        let _ = self.tx.send(Command::StopEmitter {
            emitter: self.emitter_id,
            fade: DECLICK_SECONDS,
        });
    }

    pub fn set_position(&mut self, p: Vec3) {
        self.position = p;
        let _ = self.tx.send(Command::SetEmitterPos(self.emitter_id, p));
    }

    pub fn set_velocity(&mut self, v: Vec3) {
        self.velocity = v;
        let _ = self.tx.send(Command::SetEmitterVel(self.emitter_id, v));
    }

    pub fn set_orientation(&mut self, o: Vec3) {
        self.orientation = o;
        let _ = self.tx.send(Command::SetEmitterOri(self.emitter_id, o));
    }

    pub fn set_volume(&mut self, g: f32) {
        self.volume = g;
        let _ = self.tx.send(Command::SetEmitterVolume(self.emitter_id, g));
    }

    pub fn is_playing(&self) -> bool {
        self.live.load(Ordering::Acquire) > 0
    }
}

impl Drop for Emitter {
    fn drop(&mut self) {
        self.stop();
    }
}
```

- [ ] **Step 2: Add `create_emitter` to `Kernel`** (in `kernel.rs`, inside `impl Kernel`):

```rust
    /// Persistent controllable source (≙ ISound::createEmitter). Decodes
    /// eagerly (precache semantics); None if the sound can't resolve/decode.
    pub fn create_emitter(&self, name: &str, variant: &str) -> Option<crate::emitter::Emitter> {
        let r = self.resolve(name, variant).or_else(|| {
            eprintln!("muffle: createEmitter: cannot resolve `{name}`/`{variant}`");
            None
        })?;
        let pcm = self.pcm(&r.file)?;
        Some(crate::emitter::Emitter::new(
            self.next_id(),
            self.tx.clone(),
            pcm,
            r.def,
            self.device.rate,
            self.id_counter(),
        ))
    }
```

- [ ] **Step 3: Add emitter tests** (append to `kernel.rs` tests module):

```rust
    #[test]
    fn emitter_play_stop_position_lifecycle() {
        let dir = temp_dir_with_wav("emitter", 4096);
        let (k, mut m) = kernel_with(
            "effect fierytrace { repeat; file \"sounds/tone.wav\"; distance 10.0 20.0; }",
            &dir,
        );
        let mut e = k.create_emitter("fierytrace", "").unwrap();
        assert!(!e.is_playing());
        e.play();
        let mut out = vec![0.0f32; 256];
        m.render(&mut out);
        assert!(e.is_playing());
        assert!(out.iter().any(|s| s.abs() > 0.1), "at origin = audible");

        e.set_position(Vec3::new(100.0, 0.0, 0.0)); // beyond max
        m.render(&mut out);
        assert!(out.iter().all(|s| *s == 0.0), "moved out of range = silent");

        e.set_position(Vec3::ZERO);
        e.set_volume(0.5);
        m.render(&mut out);
        assert!(out.iter().any(|s| s.abs() > 0.05));

        e.stop();
        m.render(&mut out); // fade-out completes inside this block
        m.render(&mut out);
        assert!(!e.is_playing(), "stopped emitter has no live voices");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_shot_emitter_voice_expires_by_itself() {
        let dir = temp_dir_with_wav("oneshot", 64); // 64 frames only
        let (k, mut m) = kernel_with("effect blip { no3D; file \"sounds/tone.wav\"; }", &dir);
        let mut e = k.create_emitter("blip", "").unwrap();
        e.play();
        let mut out = vec![0.0f32; 512];
        m.render(&mut out); // source ends inside the block
        assert!(!e.is_playing());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dropping_emitter_stops_its_voices() {
        let dir = temp_dir_with_wav("dropstop", 4096);
        let (k, mut m) = kernel_with(
            "effect looped { repeat; no3D; file \"sounds/tone.wav\"; }",
            &dir,
        );
        let mut e = k.create_emitter("looped", "").unwrap();
        e.play();
        let mut out = vec![0.0f32; 256];
        m.render(&mut out);
        drop(e); // sends StopEmitter
        m.render(&mut out);
        m.render(&mut out);
        assert!(out.iter().all(|s| *s == 0.0), "voices faded out after drop");
    }
```

(Add `use crate::math::Vec3;` to the test module's imports.)

- [ ] **Step 4: Run**

Run: `cargo test -p muffle kernel::`
Expected: PASS (8 tests).

- [ ] **Step 5: Commit**

```bash
git add crates/muffle/src
git commit -m "feat(muffle): Emitter — the 9-method IEmitter set (play/stop/3D setters/isPlaying)"
```

---

# Phase 5 — streaming, themes, the `Sound` façade (spec §8.4/§8.5 rest)

### Task 17: Streaming decode thread + `ThemeManager`/`ThemeSession` (`theme.rs` + kernel)

**Files:**
- Create: `crates/muffle/src/theme.rs`
- Modify: `crates/muffle/src/kernel.rs` (add `spawn_stream` + `play_theme` support)
- Modify: `crates/muffle/src/lib.rs` (add `pub mod theme;`)

- [ ] **Step 1: Add streaming to `kernel.rs`** (new code, inside `impl Kernel` + one free struct):

```rust
/// Handle keeping a streaming decode thread alive; signalling stop makes the
/// thread exit, which disconnects the chunk channel => the voice ends.
pub struct StreamCtl {
    pub stop: Arc<std::sync::atomic::AtomicBool>,
}

impl StreamCtl {
    pub fn stop(&self) {
        self.stop.store(true, std::sync::atomic::Ordering::Release);
    }
}
```

```rust
    /// Spawn a background decode thread for a streamed (theme) file.
    /// Chunks are 0x3000 frames (the original Worker's block size), already
    /// device-rate stereo; `sync_channel(4)` gives natural backpressure.
    /// `looped` => the thread re-decodes from the start at EOF.
    pub fn spawn_stream(
        &self,
        file: &str,
        looped: bool,
    ) -> Option<(crate::pcm::ChunkSource, StreamCtl)> {
        use crate::decode::PacketDecoder;
        use crate::pcm::{ChunkSource, Resampler};
        use std::sync::atomic::{AtomicBool, Ordering};

        let bytes = self.files.read(file).or_else(|| {
            eprintln!("muffle: theme file not found: {file}");
            None
        })?;
        let ext = file.rsplit('.').next().map(|s| s.to_string());
        let dst_rate = self.device.rate;
        let stop = Arc::new(AtomicBool::new(false));
        let stop_t = stop.clone();
        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<f32>>(4);
        let label = file.to_string();
        std::thread::Builder::new()
            .name("muffle-stream".into())
            .spawn(move || loop {
                let mut pd = match PacketDecoder::new(bytes.clone(), ext.as_deref()) {
                    Ok(p) => p,
                    Err(e) => {
                        eprintln!("muffle: stream decode failed for {label}: {e}");
                        return;
                    }
                };
                let mut rs: Option<Resampler> = None;
                const CHUNK: usize = 0x3000 * 2; // frames -> stereo samples
                let mut acc: Vec<f32> = Vec::with_capacity(CHUNK);
                loop {
                    if stop_t.load(Ordering::Acquire) {
                        return;
                    }
                    match pd.next_chunk() {
                        Ok(Some(raw)) => {
                            let r = rs.get_or_insert_with(|| {
                                Resampler::new(pd.format().unwrap(), dst_rate)
                            });
                            acc.extend(r.process(&raw));
                            while acc.len() >= CHUNK {
                                let rest = acc.split_off(CHUNK);
                                if tx.send(std::mem::replace(&mut acc, rest)).is_err() {
                                    return; // receiver (voice) is gone
                                }
                            }
                        }
                        Ok(None) => {
                            if let Some(r) = rs.as_mut() {
                                acc.extend(r.finish());
                            }
                            if !acc.is_empty() && tx.send(std::mem::take(&mut acc)).is_err() {
                                return;
                            }
                            break; // EOF of one pass
                        }
                        Err(e) => {
                            eprintln!("muffle: stream error in {label}: {e}");
                            return;
                        }
                    }
                }
                if !looped {
                    return; // channel drops => ChunkSource::ended()
                }
            })
            .ok()?;
        Some((
            ChunkSource::new(crate::pcm::AudioFormat { rate: dst_rate, channels: 2 }, rx),
            StreamCtl { stop },
        ))
    }
```

- [ ] **Step 2: Create `crates/muffle/src/theme.rs`**

```rust
//! Music layer (≙ Muffle2::ThemeManager / IThemeSession, 6-slot vtable:
//! play/stop/setVolume/fade/isPlaying). One active theme; starting a new one
//! crossfades the old out. Themes always play NON-spatial and streamed.

use crate::kernel::{Kernel, StreamCtl};
use crate::mixer::Command;
use crate::voice::Voice;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

/// Crossfade window when switching themes (behavioral; see KNOWN_DIVERGENCES).
pub const THEME_FADE_SECONDS: f32 = 0.5;

pub struct ThemeSession {
    voice_id: u64,
    tx: Sender<Command>,
    ctl: StreamCtl,
    live: Arc<AtomicUsize>,
}

impl ThemeSession {
    pub fn stop(&self, fade: f32) {
        self.ctl.stop();
        let _ = self.tx.send(Command::Stop { voice: self.voice_id, fade });
    }

    pub fn set_volume(&self, g: f32) {
        let _ = self.tx.send(Command::SetVoiceVolume { voice: self.voice_id, volume: g });
    }

    pub fn fade(&self, target: f32, seconds: f32) {
        let _ = self.tx.send(Command::FadeVoice {
            voice: self.voice_id,
            target,
            seconds,
        });
    }

    pub fn is_playing(&self) -> bool {
        self.live.load(Ordering::Acquire) > 0
    }
}

impl Drop for ThemeSession {
    fn drop(&mut self) {
        self.stop(THEME_FADE_SECONDS);
    }
}

#[derive(Default)]
pub struct ThemeManager {
    current: Option<ThemeSession>,
}

impl ThemeManager {
    pub fn new() -> Self {
        ThemeManager { current: None }
    }

    /// Resolve + start a theme; the previous one fades out. False if the name
    /// can't resolve or the file can't stream.
    pub fn play(&mut self, kernel: &Kernel, name: &str) -> bool {
        let Some(r) = kernel.resolve(name, "") else {
            eprintln!("muffle: playTheme: cannot resolve `{name}`");
            return false;
        };
        let Some((source, ctl)) = kernel.spawn_stream(&r.file, r.def.loops()) else {
            return false;
        };
        let live = Arc::new(AtomicUsize::new(1));
        let voice = {
            let mut v = Voice::new(
                kernel.next_id(),
                None,
                Box::new(source),
                r.def.volume,
                false, // looping happens in the streaming thread
                None,  // themes are forced non-spatial
                Some(live.clone()),
                kernel.device().rate,
            );
            v.fade_to(1.0, THEME_FADE_SECONDS); // fade the new theme in
            v
        };
        let voice_id = voice.id;
        if kernel.tx().send(Command::Add(voice)).is_err() {
            return false;
        }
        let session = ThemeSession { voice_id, tx: kernel.tx(), ctl, live };
        if let Some(old) = self.current.replace(session) {
            old.stop(THEME_FADE_SECONDS);
        }
        true
    }

    pub fn stop(&mut self) {
        if let Some(s) = self.current.take() {
            s.stop(THEME_FADE_SECONDS);
        }
    }

    pub fn current(&self) -> Option<&ThemeSession> {
        self.current.as_ref()
    }
}
```

- [ ] **Step 3: Add streaming/theme tests** (append to `kernel.rs` tests; note the polling loop — the decode thread is asynchronous, so tests retry with sleeps, bounded):

```rust
    #[test]
    fn theme_streams_loops_and_crossfades() {
        use crate::theme::ThemeManager;
        let dir = temp_dir_with_wav("theme", 2000); // short file => loops quickly
        let (k, mut m) = kernel_with(
            "theme MAINMENU { repeat; file \"sounds/tone.wav\"; } \
             theme CREDITS { repeat; file \"sounds/tone.wav\"; }",
            &dir,
        );
        let mut tm = ThemeManager::new();
        assert!(tm.play(&k, "MAINMENU"));
        assert!(!tm.play(&k, "NOPE"), "unknown theme refuses");

        // poll until audible (the stream thread needs a moment to fill chunks)
        let mut out = vec![0.0f32; 512];
        let mut audible = false;
        for _ in 0..200 {
            m.render(&mut out);
            if out.iter().any(|s| s.abs() > 0.05) {
                audible = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(audible, "theme became audible");
        assert!(tm.current().unwrap().is_playing());

        // render far past the 2000-frame file: `repeat` keeps it streaming
        let mut still = false;
        for _ in 0..40 {
            m.render(&mut out);
            std::thread::sleep(std::time::Duration::from_millis(2));
            if out.iter().any(|s| s.abs() > 0.05) {
                still = true;
            }
        }
        assert!(still, "looped theme keeps producing sound");

        assert!(tm.play(&k, "CREDITS"), "switching themes crossfades");
        tm.stop();
        for _ in 0..100 {
            m.render(&mut out);
            if out.iter().all(|s| *s == 0.0) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(out.iter().all(|s| *s == 0.0), "stopped theme goes silent");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn non_looped_stream_ends_by_itself() {
        let dir = temp_dir_with_wav("stream-end", 500);
        let (k, mut m) = kernel_with("theme ONCE { file \"sounds/tone.wav\"; }", &dir);
        let mut tm = crate::theme::ThemeManager::new();
        assert!(tm.play(&k, "ONCE"));
        let mut out = vec![0.0f32; 512];
        let mut ended = false;
        for _ in 0..300 {
            m.render(&mut out);
            if !tm.current().unwrap().is_playing() {
                ended = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(ended, "non-looped theme voice retired after EOF");
        let _ = std::fs::remove_dir_all(&dir);
    }
```

- [ ] **Step 4: Run**

Run: `cargo test -p muffle kernel::`
Expected: PASS (10 tests; the two new ones tolerate thread timing via bounded polling).

- [ ] **Step 5: Commit**

```bash
git add crates/muffle/src
git commit -m "feat(muffle): streaming decode thread (0x3000-frame chunks) + ThemeManager/ThemeSession"
```

### Task 18: The `Sound` façade (`api.rs`) — the ISound contract

**Files:**
- Create: `crates/muffle/src/api.rs`
- Modify: `crates/muffle/src/lib.rs` (add `pub mod api;` + re-exports)

- [ ] **Step 1: Create `crates/muffle/src/api.rs`**

```rust
//! The public contract (≙ the 12 exports of Muffle::ISound + the unexported
//! virtuals kdgame calls through the vtable: master volume, listener update).
//! Process singleton like the original (`dword_10060874` + atexit) — ours is a
//! `Mutex<Option<Sound>>` with explicit shutdown, accessed via `Sound::with`.

use crate::backend::{Backend, BackendError};
use crate::emitter::Emitter;
use crate::kernel::{FileSource, Kernel};
use crate::math::Listener;
use crate::mixer::{Command, Mixer};
use crate::script::ParseError;
use crate::theme::ThemeManager;
use std::sync::atomic::Ordering;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};

static INSTANCE: Mutex<Option<Sound>> = Mutex::new(None);

pub struct Sound {
    kernel: Kernel,
    themes: ThemeManager,
    backend: Box<dyn Backend>,
}

impl Sound {
    /// ≙ ISound::initInstance(SndServices*). Errors if already initialized
    /// or the backend can't start.
    pub fn init(
        mut backend: Box<dyn Backend>,
        files: Arc<dyn FileSource>,
    ) -> Result<(), BackendError> {
        let mut g = INSTANCE.lock().unwrap();
        if g.is_some() {
            return Err(BackendError("muffle already initialized".into()));
        }
        let device = backend.format();
        let (tx, rx) = channel::<Command>();
        let mut mixer = Mixer::new(rx);
        backend.start(Box::new(move |out| mixer.render(out)))?;
        let kernel = Kernel::new(tx, files, device);
        *g = Some(Sound { kernel, themes: ThemeManager::new(), backend });
        Ok(())
    }

    /// ≙ ISound::isInitialized().
    pub fn is_initialized() -> bool {
        INSTANCE.lock().unwrap().is_some()
    }

    /// ≙ ISound::shutInstance().
    pub fn shutdown() {
        if let Some(mut s) = INSTANCE.lock().unwrap().take() {
            s.themes.stop();
            s.backend.stop();
        }
    }

    /// ≙ ISound::instance() — run `f` against the singleton if initialized.
    /// (A `&'static` accessor can't be borrowed out of a Mutex — idiomatic
    /// replacement, noted in portmap.json.)
    pub fn with<R>(f: impl FnOnce(&mut Sound) -> R) -> Option<R> {
        INSTANCE.lock().unwrap().as_mut().map(f)
    }

    // ---- instance methods (the ISound methods + unexported virtuals) ----

    /// Load a `.seng` source into the script DB (the original lazy-loads on
    /// first miss; we load explicitly at init — see KNOWN_DIVERGENCES).
    pub fn load_script(&mut self, src: &str) -> Result<usize, ParseError> {
        self.kernel.load_script(src)
    }

    /// ≙ emitSound(name, vol).
    pub fn emit_sound(&mut self, name: &str, vol: f32) {
        self.kernel.emit_sound(name, "", vol);
    }

    /// ≙ emitSound(name, variant, vol); empty variant falls back to the default.
    pub fn emit_sound_variant(&mut self, name: &str, variant: &str, vol: f32) {
        self.kernel.emit_sound(name, variant, vol);
    }

    /// ≙ createEmitter(name).
    pub fn create_emitter(&mut self, name: &str) -> Option<Emitter> {
        self.kernel.create_emitter(name, "")
    }

    /// ≙ createEmitter(name, variant).
    pub fn create_emitter_variant(&mut self, name: &str, variant: &str) -> Option<Emitter> {
        self.kernel.create_emitter(name, variant)
    }

    /// Theme (music) entry — ThemeManager semantics (one active, crossfade).
    pub fn play_theme(&mut self, name: &str) -> bool {
        self.themes.play(&self.kernel, name)
    }

    pub fn stop_theme(&mut self) {
        self.themes.stop();
    }

    pub fn theme_playing(&self) -> bool {
        self.themes.current().map(|s| s.is_playing()).unwrap_or(false)
    }

    /// Unexported ISound virtuals kdgame uses (master volume get/set, update).
    pub fn set_master_volume(&mut self, g: f32) {
        let _ = self.kernel.tx().send(Command::SetMaster(g));
    }

    pub fn set_listener(&mut self, l: Listener) {
        let _ = self.kernel.tx().send(Command::SetListener(l));
    }
}
```

- [ ] **Step 2: Final `lib.rs`**

```rust
#![forbid(unsafe_code)]
//! `muffle` — the engine's audio engine (port of `muffle.dll`).
//! Public contract = the original `Muffle::ISound` façade; internals are a thin
//! layer over `symphonia` (decode) + `cpal` (output) + our mixer.
//! See `recon/RECON.md` and `docs/superpowers/specs/2026-07-23-muffle-audio-port-design.md`.

pub mod api;
pub mod backend;
pub mod backends;
pub mod decode;
pub mod emitter;
pub mod kernel;
pub mod math;
pub mod mixer;
pub mod pcm;
pub mod script;
pub mod theme;
pub mod voice;
#[doc(hidden)]
pub mod testutil;

pub use api::Sound;
pub use backend::{Backend, BackendError};
pub use backends::{CaptureBackend, CaptureHandle, CpalBackend, NullBackend};
pub use emitter::Emitter;
pub use kernel::{DirSource, FileSource, MllFsSource};
pub use math::{Listener, Vec3};
pub use script::{parse_str, Category, SoundDef};
```

- [ ] **Step 3: Write `crates/muffle/tests/sound_api.rs`** — end-to-end singleton test. ALL singleton assertions live in ONE `#[test]` (the singleton is process-global; parallel test fns would race):

```rust
//! End-to-end: Sound::init(CaptureBackend, DirSource) -> load_script ->
//! emit_sound / emitter / theme -> rendered output -> shutdown.

use muffle::pcm::AudioFormat;
use muffle::testutil::wav_i16;
use muffle::{CaptureBackend, DirSource, Listener, NullBackend, Sound, Vec3};
use std::sync::Arc;

const RATE: u32 = 8000;

#[test]
fn singleton_lifecycle_and_end_to_end_audio() {
    // -- setup a fake game dir --
    let dir = std::env::temp_dir().join(format!("muffle-api-test-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("sounds")).unwrap();
    std::fs::write(
        dir.join("sounds/tone.wav"),
        wav_i16(RATE, 1, &vec![16384i16; 4096]),
    )
    .unwrap();

    // -- lifecycle --
    assert!(!Sound::is_initialized());
    assert!(Sound::with(|_| ()).is_none());
    let fmt = AudioFormat { rate: RATE, channels: 2 };
    let (backend, handle) = CaptureBackend::new(fmt);
    Sound::init(Box::new(backend), Arc::new(DirSource::new(&dir))).unwrap();
    assert!(Sound::is_initialized());
    // double init must fail:
    let (b2, _h2) = CaptureBackend::new(fmt);
    assert!(Sound::init(Box::new(b2), Arc::new(DirSource::new(&dir))).is_err());

    // -- script + one-shot with the gain law --
    Sound::with(|s| {
        s.load_script("effect tone { no3D; file \"sounds/tone.wav\"; volume 0.5; }")
            .unwrap()
    })
    .unwrap();
    Sound::with(|s| s.emit_sound("tone", 0.8)).unwrap();
    let out = handle.render_block(256);
    // 0.5 sample * (0.5 script * 0.8 api) = 0.2 after the declick ramp
    assert!((out[200 * 2] - 0.2).abs() < 1e-3, "got {}", out[200 * 2]);

    // -- master volume + listener are accepted --
    Sound::with(|s| {
        s.set_master_volume(0.5);
        s.set_listener(Listener { position: Vec3::ZERO, front: Vec3::new(0.0, 0.0, 1.0) });
    })
    .unwrap();
    let out = handle.render_block(256);
    assert!((out[200 * 2] - 0.1).abs() < 1e-3, "master halves it: {}", out[200 * 2]);

    // -- emitter round trip --
    let mut e = Sound::with(|s| s.create_emitter("tone")).unwrap().unwrap();
    e.play();
    handle.render_block(64);
    assert!(e.is_playing());
    e.stop();
    handle.render_block(256);
    handle.render_block(256);
    assert!(!e.is_playing());

    // -- shutdown + re-init --
    Sound::shutdown();
    assert!(!Sound::is_initialized());
    let (b3, _h3) = CaptureBackend::new(fmt);
    Sound::init(Box::new(b3), Arc::new(DirSource::new(&dir))).unwrap();
    Sound::shutdown();

    // NullBackend variant initializes too (headless environments)
    Sound::init(
        Box::new(NullBackend::new(fmt)),
        Arc::new(DirSource::new(&dir)),
    )
    .unwrap();
    Sound::shutdown();

    let _ = std::fs::remove_dir_all(&dir);
}
```

- [ ] **Step 4: Run everything**

Run: `cargo test -p muffle`
Expected: ALL green (unit + 4 integration files).

- [ ] **Step 5: Commit**

```bash
git add crates/muffle/src crates/muffle/tests
git commit -m "feat(muffle): Sound facade — the ISound contract (init/with/shutdown, emit, emitters, themes)"
```

---

# Phase 6 — finish: ledger, oracle docs, example, hygiene (spec §8.6)

### Task 19: Port ledger + `check_exports.py` Muffle namespace → PASS

**Files:**
- Create: `crates/muffle/oracle/portmap.json`
- Create: `crates/muffle/oracle/map/Muffle.json`
- Modify: `tools/check_exports.py`

- [ ] **Step 1: Generalize the Storage branch in `tools/check_exports.py`** to a loop over separate top-level namespaces. Replace this block (currently ~line 114):

```python
    sidx = mangled.find("@Storage@@")
    if sidx >= 0 and (mangled.find("@mll@@") == -1 or mangled.find("@mll@@") > sidx):
        toks = [t for t in mangled[:sidx].split("@") if t]
        if toks:
            cls = toks[-1]
            if cls.startswith("??"):
                cls = _strip_opcode(cls)
            if cls:
                return ("mll", cls)
```

with:

```python
    for extra_ns in ("Storage", "Muffle"):
        sidx = mangled.find(f"@{extra_ns}@@")
        if sidx >= 0 and (mangled.find("@mll@@") == -1 or mangled.find("@mll@@") > sidx):
            toks = [t for t in mangled[:sidx].split("@") if t]
            if toks:
                cls = toks[-1]
                if cls.startswith("??"):
                    cls = _strip_opcode(cls)
                if cls:
                    return ("mll", cls)
```

Also update the module docstring sentence that says a second namespace `Storage` is recognized — change it to name both `Storage` and `Muffle` (same rule: the marker must be the FIRST such occurrence, before any signature-embedded `@mll@@`/`_STL@@`; for `muffle.dll` this matters because `createEmitter` embeds `IEmitter@Muffle@@` inside its `auto_ptr` signature AFTER the owner marker, and `emitSound` embeds `basic_string...@_STL@@`).

- [ ] **Step 2: Create `crates/muffle/oracle/portmap.json`**

```json
{
  "module": "muffle",
  "source_of_truth": "the mangled original export is the stable key kdgame.exe imports by; this maps original class/export -> our Rust symbol -> oracle -> status. muffle.dll has 12 exports, ALL under the separate top-level namespace `@Muffle@@` and ALL on one class: ISound (the thin facade; the whole engine behind it is Muffle2::* internals, documented in recon/RECON.md, deliberately NOT exported by the original and NOT rows here). IEmitter/SndServices/IThemeSession are unexported virtual seams -> our emitter::Emitter / backend::Backend / theme::ThemeSession.",
  "image_base": "0x10000000",
  "status": "fully ported: the ISound contract as api::Sound (init/with/is_initialized/shutdown, emitSound x2, createEmitter x2) over cpal+symphonia+our mixer; oracle = golden .seng parse (52 blocks) + WAV sample-exact + OGG tolerant vs ffmpeg + behavioral mixer suite",
  "aliases": {},
  "classes": [
    {
      "class": "ISound",
      "ours": "muffle::api::Sound",
      "exports": "ctor(), copy-ctor, operator=, vtable, initInstance(SndServices*), instance(), isInitialized(), shutInstance(), emitSound(name,vol), emitSound(name,variant,vol), createEmitter(name), createEmitter(name,variant)",
      "notes": "initInstance(SndServices*) -> Sound::init(Box<dyn Backend>, Arc<dyn FileSource>) (the injected-backend seam split into output + file access; production = CpalBackend + MllFsSource). instance() -> Sound::with(closure) (idiomatic: a &'static can't be borrowed from the Mutex singleton; the original kept the impl pointer in a global + atexit). emitSound 1/2-string -> emit_sound/emit_sound_variant (gain law PROVEN from the decompile: script volume x the float arg, then fade x distance attenuation). createEmitter 1/2-string -> create_emitter/create_emitter_variant returning emitter::Emitter (the 9-method IEmitter set: play/stop/setPosition/setVelocity/setOrientation/setVolume/isPlaying; auto_ptr ownership -> Rust ownership, Drop stops). ctor/copy-ctor/operator=/vtable are C++ interface plumbing subsumed by the Rust type (no observable behavior). Unexported virtuals kdgame calls through the vtable (master volume, listener/update, themes) are exposed as set_master_volume/set_listener/play_theme and pinned when kdgame is ported.",
      "oracle": ".seng golden corpus (tests/seng_parse.rs: 52 blocks deep/spot + sabotage + freshness) + WAV sample-exact vs independent RIFF reference (tests/wav_decode.rs) + OGG tolerant vs ffmpeg (tests/ogg_decode.rs) + behavioral mixer/voice/kernel suites + end-to-end tests/sound_api.rs",
      "status": "ported"
    }
  ]
}
```

- [ ] **Step 3: Create `crates/muffle/oracle/map/Muffle.json`** (informational ABI map — the 12 exports with RVAs from `objdump -p muffle.dll`):

```json
{
  "module": "muffle.dll",
  "image_base": "0x10000000",
  "note": "informational: the contract we preserve is semantic, not ABI. RVAs from objdump.",
  "exports": [
    { "ordinal": 1, "rva": "0x12c0", "mangled": "??0ISound@Muffle@@QAE@ABV01@@Z", "meaning": "ISound copy-ctor" },
    { "ordinal": 2, "rva": "0x12d0", "mangled": "??0ISound@Muffle@@QAE@XZ", "meaning": "ISound ctor" },
    { "ordinal": 3, "rva": "0x12f0", "mangled": "??4ISound@Muffle@@QAEAAV01@ABV01@@Z", "meaning": "ISound operator=" },
    { "ordinal": 4, "rva": "0x3e794", "mangled": "??_7ISound@Muffle@@6B@", "meaning": "ISound vtable" },
    { "ordinal": 5, "rva": "0x1330", "mangled": "?createEmitter@ISound@Muffle@@QAE?AV?$auto_ptr@VIEmitter@Muffle@@@_STL@@ABV?$basic_string@DV?$char_traits@D@_STL@@V?$allocator@D@2@@4@0@Z", "meaning": "createEmitter(name, variant) -> auto_ptr<IEmitter>" },
    { "ordinal": 6, "rva": "0x13c0", "mangled": "?createEmitter@ISound@Muffle@@QAE?AV?$auto_ptr@VIEmitter@Muffle@@@_STL@@ABV?$basic_string@DV?$char_traits@D@_STL@@V?$allocator@D@2@@4@@Z", "meaning": "createEmitter(name) -> auto_ptr<IEmitter>" },
    { "ordinal": 7, "rva": "0x1450", "mangled": "?emitSound@ISound@Muffle@@QAEXABV?$basic_string@DV?$char_traits@D@_STL@@V?$allocator@D@2@@_STL@@0M@Z", "meaning": "emitSound(name, variant, vol)" },
    { "ordinal": 8, "rva": "0x1480", "mangled": "?emitSound@ISound@Muffle@@QAEXABV?$basic_string@DV?$char_traits@D@_STL@@V?$allocator@D@2@@_STL@@M@Z", "meaning": "emitSound(name, vol)" },
    { "ordinal": 9, "rva": "0x160a0", "mangled": "?initInstance@ISound@Muffle@@SAXPAVSndServices@2@@Z", "meaning": "static initInstance(SndServices*)" },
    { "ordinal": 10, "rva": "0x16110", "mangled": "?instance@ISound@Muffle@@SAPAV12@XZ", "meaning": "static instance()" },
    { "ordinal": 11, "rva": "0x16120", "mangled": "?isInitialized@ISound@Muffle@@SA_NXZ", "meaning": "static isInitialized()" },
    { "ordinal": 12, "rva": "0x16140", "mangled": "?shutInstance@ISound@Muffle@@SAXXZ", "meaning": "static shutInstance()" }
  ]
}
```

- [ ] **Step 4: Run the checker — new module AND no regression on the done ones**

```bash
python3 tools/check_exports.py /Volumes/T7/Games/ParadiseCrackedRemaster/muffle.dll crates/muffle/oracle/portmap.json
python3 tools/check_exports.py /Volumes/T7/Games/ParadiseCrackedRemaster/Storage.dll crates/storage/oracle/portmap.json
python3 tools/check_exports.py /Volumes/T7/Games/ParadiseCrackedRemaster/mll_fs.dll crates/mll_fs/oracle/portmap.json
python3 tools/check_exports.py /Volumes/T7/Games/ParadiseCrackedRemaster/mll_core.dll crates/mll_core/oracle/portmap.json
```

Expected: **PASS** on all four (muffle: 12/12 exports grouped under `ISound`, `ours` symbol `muffle::api::Sound` found in `src/api.rs`).

- [ ] **Step 5: Commit**

```bash
git add tools/check_exports.py crates/muffle/oracle
git commit -m "feat(muffle): port ledger (12/12 exports) + check_exports Muffle namespace, PASS x4"
```

### Task 20: `KNOWN_DIVERGENCES.md` + README + live example

**Files:**
- Create: `crates/muffle/oracle/KNOWN_DIVERGENCES.md`
- Create: `crates/muffle/README.md`
- Create: `crates/muffle/examples/play.rs`

- [ ] **Step 1: Create `crates/muffle/oracle/KNOWN_DIVERGENCES.md`**

```markdown
# muffle — known divergences vs the original (documented, intentional)

Functional-reimpl policy: behavior is preserved where observable in game data;
platform/backend internals are NOT byte-matched. Each entry says what differs,
why, and how it was verified.

1. **DS3D rolloff curve.** Original: DirectSound3D inverse-distance rolloff
   between `distance min max`. Ours: linear interpolation (1.0 at min, 0.0 at
   max); degenerate ranges (`distance 15.0 9.0` in gamelevel.seng) become a
   step at min. Behavioral choice per the spec; revisit with a direct-call
   capture only if a gameplay need appears.
2. **Pan law.** Original: DS3D per-buffer 3D panning. Ours: linear balance from
   the azimuth projection on `cross(UP, front)` (center = unity both channels).
   The left/right SIGN convention is pinned by our tests but not yet verified
   against the original's world handedness — re-pin at the kdgame port.
3. **Fade windows.** Original `Fader` ramp lengths are not observable in data.
   Ours: 5 ms declick on start/stop, 0.5 s theme crossfade (constants in
   voice.rs / theme.rs).
4. **`repeat 0`.** Parsed as `Some(0)` and treated as PLAY-ONCE (not loop) —
   evidence: the shipped blocks named `amb_onetime` / `lodinamic2d` use it.
   Bare `repeat` = infinite loop.
5. **Variant string (2-string emitSound/createEmitter).** Decompile proves:
   2nd string, empty => default. Grounded interpretation: a non-empty variant
   IS the VFS file path (the corpus ships file-less speech/gamelevel templates
   that must receive a file at call time). Re-verify against kdgame's call
   sites when kdgame is decompiled/ported.
6. **OGG decode.** symphonia vs the original's libVorbis 20030909: per-sample
   epsilon 2e-4 tolerance vs an ffmpeg reference (measured typically <1e-5).
   Vorbis is spec-deterministic; ULP-level differences are expected.
7. **Sample conversion scale.** i16 -> f32 as s/32768.0 (symphonia's
   convention), verified sample-exact vs an independent RIFF parser on real
   game WAVs.
8. **Threading.** Original: ONE `Worker` thread services all streaming +
   waitable timers. Ours: the cpal callback thread + one std::thread per
   streaming (theme) voice with a bounded chunk channel. Observable behavior
   (gapless streamed music, decoupled from render) is identical.
9. **Script loading.** Original lazy-loads scripts on first resolve miss
   (Kernel::findSound -> sub_10012910). Ours: explicit `load_script` at init
   (kdgame will feed all 8 .seng up front). Same resolved set.
10. **Singleton.** Original: global impl pointer + atexit teardown. Ours:
    `Mutex<Option<Sound>>` + explicit `shutdown()`; `instance()` becomes
    `Sound::with(closure)`.
11. **Resampling.** Original played buffers at the device format via DirectSound
    frequency conversion. Ours: offline linear resample to the device rate at
    load/stream time (identity when rates match — regression-tested exact).
12. **Themes force non-spatial** regardless of the def's `use3D` default
    (`theme MAINMENU` has no `no3D` yet is plainly music) — matches
    ThemeManager behavior; positional themes don't exist in the data.
```

- [ ] **Step 2: Create `crates/muffle/README.md`**

```markdown
# muffle — the audio engine (Rust port of `muffle.dll`)

Port of the KDR/ВЗ:ПИ 1.64 engine's audio module: the thin `Muffle::ISound`
façade over a full audio engine (decoders, DirectSound buffers, 3D emitters,
music themes, the ANTLR `.seng` sound-script). Here: `cpal` output +
`symphonia` decode + our mixer + a hand-written `.seng` parser. Pure safe Rust
(`#![forbid(unsafe_code)]`), no C dependencies (iPad-clean).

- Design spec: `docs/superpowers/specs/2026-07-23-muffle-audio-port-design.md`
- Recon (proofs for the gain law, IEmitter vtable, grammar): `recon/RECON.md`
- Ledger: `oracle/portmap.json` (12/12 exports); divergences:
  `oracle/KNOWN_DIVERGENCES.md`

## Layout
`script/` .seng parser -> `SoundDef` · `decode.rs` symphonia pull pump ·
`pcm.rs` sources + offline resampler · `mixer.rs`/`voice.rs` the sum loop +
gain law (`script.volume × api_vol × fade × distance_atten`) · `kernel.rs`
resolve/cache/streaming · `emitter.rs`/`theme.rs` the IEmitter/IThemeSession
seams · `api.rs` the `Sound` singleton · `backends/` cpal (prod) + capture
(tests).

## Tests & oracle
`cargo test -p muffle` — hermetic by default; with `/Volumes/T7` mounted the
env-gated oracles also run (golden `.seng` freshness, WAV sample-exact on real
assets, OGG vs ffmpeg). Live smoke:
`cargo run -p muffle --example play` (real speakers) and
`cargo test -p muffle backends::cpal -- --ignored` (device open/close).

Checker: `python3 tools/check_exports.py <muffle.dll> crates/muffle/oracle/portmap.json`
```

- [ ] **Step 3: Create `crates/muffle/examples/play.rs`**

```rust
//! Live smoke: real cpal output + real game data.
//! Usage: cargo run -p muffle --example play [-- <data_root> <seng> <name>]
//! Defaults: the mounted KDR Data_unpacked, interface.seng, effect CONSOLE.

use muffle::{CpalBackend, DirSource, Sound};
use std::sync::Arc;

fn main() {
    let mut args = std::env::args().skip(1);
    let root = args.next().unwrap_or_else(|| {
        "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_sounds".into()
    });
    let seng = args.next().unwrap_or_else(|| {
        "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_scripts/Scripts/Sound/interface.seng".into()
    });
    let name = args.next().unwrap_or_else(|| "CONSOLE".into());

    let src = std::fs::read(&seng).expect("read .seng");
    let src = String::from_utf8_lossy(&src).into_owned();

    let backend = CpalBackend::default_output().expect("open default output");
    println!("device: {:?}", muffle::Backend::format(&backend));
    Sound::init(Box::new(backend), Arc::new(DirSource::new(&root))).expect("init");
    Sound::with(|s| {
        let n = s.load_script(&src).expect("parse .seng");
        println!("loaded {n} blocks from {seng}");
        s.emit_sound(&name, 1.0);
        println!("playing `{name}` for 3s…");
    });
    std::thread::sleep(std::time::Duration::from_secs(3));
    Sound::shutdown();
}
```

- [ ] **Step 4: Run the example live** (real speakers, /Volumes/T7 mounted)

Run: `cargo run -p muffle --example play`
Expected: prints the device format + `loaded 23 blocks`, the KDR console click is audible. (If the default `sounds/...` path casing doesn't match the mounted volume, pass an explicit root as arg 1 — macOS APFS is case-insensitive by default so the defaults work.)

- [ ] **Step 5: Commit**

```bash
git add crates/muffle/README.md crates/muffle/oracle crates/muffle/examples
git commit -m "docs(muffle): README, KNOWN_DIVERGENCES, live play example"
```

### Task 21: Hygiene + handoff docs + final verification

**Files:**
- Modify: `HANDOFF.md`, `docs/current.md`
- (fixes anywhere `fmt`/`clippy` demands)

- [ ] **Step 1: Format + lint the whole workspace**

```bash
cargo fmt
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

Expected: both clean (fix any findings — typical: `needless_range_loop`, `manual_clamp`; keep the fixes minimal and re-run tests after).

- [ ] **Step 2: Full workspace test run (the 4-point done-check, spec §9)**

```bash
cargo test -p muffle
python3 tools/check_exports.py /Volumes/T7/Games/ParadiseCrackedRemaster/muffle.dll crates/muffle/oracle/portmap.json
```

Expected: all tests green (env-gated ones exercised while /Volumes/T7 is mounted); checker PASS 12/12.

- [ ] **Step 3: Update `docs/current.md`** — in the component table set `muffle` to
`✅ **DONE** (cpal+symphonia+our mixer; .seng golden + WAV/OGG decode oracle + behavioral mixer)`;
move the "Active" pointer to `vis` (tier 2); update the "Current position" bullet list
(4 of 7 modules ported) and the "▶ Active" section accordingly.

- [ ] **Step 4: Update `HANDOFF.md`** — replace the "▶ ACTIVE module: muffle" section with a
"✅ muffle DONE" summary (crate path, oracle results incl. the counts: 52-block golden parse,
N WAV files sample-exact, OGG max-diff measured, 12/12 ledger PASS, fmt/clippy clean) and set
NEXT SESSION to `vis` per `docs/current.md`.

- [ ] **Step 5: Final commit**

```bash
git add -A
git commit -m "feat(muffle): finish — hygiene clean, ledger PASS, handoff updated (module DONE)"
```

Then follow `superpowers:finishing-a-development-branch` (merge `feat/muffle` choice belongs to the user).

---

## Self-review notes (spec §8/§9 coverage)

- Spec §8 phases → tasks: §8.1→T1–5, §8.2→T6–9, §8.3→T10–12, §8.4→T13–14+16+18, §8.5→T15+17, §8.6→T19–21. Spec §9 done-check = T21 steps 1–2 + T19 step 4.
- Spec §2 layout deltas (intentional): no separate `backends/capture.rs` split changes; `math.rs` includes Listener; `pcm.rs` absorbs the spec's `NormalizedSource` idea as the offline `Resampler` (design decision 6 — keeps the callback allocation-free); `mixer_behavior.rs` tests live as unit tests in `mixer.rs`/`voice.rs` + the e2e `sound_api.rs` (same coverage, closer to the code).
- Types cross-checked: `AudioFormat{rate,channels}` (T6) used by T7/13/14/15/18; `Command` variants (T12) match senders in T16/17/18; `Voice::new(id, emitter, source, base_gain, looped, spatial, live, rate)` consistent in T11/12/16/17; `SoundDef` fields (T2) match parser writes (T4) and kernel reads (T15).
- Corpus numbers verified against the real files read during planning: 52 blocks, per-file counts in T5, `interface.seng` = 2 themes + 21 effects, gain-law example values arithmetic-checked (0.5×0.8×0.5-sample = 0.2; ×0.5 master = 0.1).
