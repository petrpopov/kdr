# muffle (audio engine) — Rust Port Design

_Spec. 2026-07-23, branch `feat/muffle`. Authoritative design for porting the engine's `muffle.dll`
(audio) to a cross-platform Rust crate. Grounded in the Phase 0 + Phase 0.5 recon
(`crates/muffle/recon/RECON.md`). Supersedes ad-hoc notes; the implementation plan derives from this._

## 0. Context & goal

`muffle.dll` (394 KB, 12 exports, namespace `Muffle`) is the KDR engine's **audio engine** behind a thin
`ISound` façade. Per the master plan (`docs/current.md`), we **functionally reimplement** it as a
cross-platform **Rust** crate `crates/muffle/`, verified against the original by a **differential oracle**
(not a byte/ABI drop-in). It is the 4th engine module (after `mll_fs`, `mll_core`, `Storage`).

**User-directed architecture (locked):** keep the exported `ISound` contract; make everything else a
**thin layer** that delegates to modern crates. **`cpal`** (cross-platform output incl. iOS/iPad) +
**`symphonia`** (WAV+OGG/Vorbis decode) + **our own mixer** (gain/pan/3D-distance-attenuation/fade/loop/
themes) + a **Rust `.seng` parser**. Pure Rust ⇒ iPad-clean; muffle's DSP is trivial (distance gain), so a
heavy engine (`kira`) is overkill — we keep the mixer.

**Non-negotiable facts from recon** (see RECON.md for proofs):
- Public contract = `Muffle::ISound` (12 exports). Backend (`SndServices`) is **injected at init** — the
  clean seam. `IEmitter`/`SndServices`/`IThemeSession` are internal (not exported).
- **Gain law:** voice gain = script block `volume` (default `1.0`) **× the `float` arg** to
  `emitSound`/`createEmitter`, with distance attenuation on top for 3D voices.
- **2-string forms:** the 2nd string is a **variant/sub-name**; **empty → fall back to a default**.
- **`.seng` grammar** (full token set from the lexer literals table): 6 block categories, 7 properties,
  4 lifecycle flags (see §4).
- Decoders are **pull** (WAV=RIFF/PCM, OGG=libVorbis), streamed on a background `Worker` thread in
  0x3000-frame blocks into per-voice buffers.
- Backend = `DirectSoundCreate8` + primary buffer + per-voice secondary buffers + 3-D; an optional DSFX
  effects path exists but **no shipped `.seng` enables spectral DSP** ⇒ geometric 3-D only (EQ deferred).

## 1. Scope

**In scope (this spec → one crate, phased plan):**
1. `.seng` sound-script **parser + model** (full grammar; 8 golden files).
2. **Decode** via `symphonia` (WAV + OGG/Vorbis) → PCM, reading files through `mll_fs`.
3. **Mixer + voices**: sum N voices → output; per-voice gain/pan/3D-distance-attenuation/fade/loop;
   one-shot vs emitter lifecycle.
4. **Public API** = `Sound` (≙ `ISound`), `Emitter` (≙ `IEmitter`), `ThemeSession` (≙ `IThemeSession`),
   `Backend` trait (≙ `SndServices`) with a `cpal` default impl and a test capture impl.
5. **Theme/music** layer (`ThemeManager`/`ThemeSession`).
6. **Kernel**: name→`SoundDef` resolution (+ lazy script load), streaming thread, engine wiring.
7. **Oracle + tests** (§7) and the **port ledger** (`oracle/portmap.json`, 12 exports).

**Out of scope / deferred (non-goals):**
- Byte-exact DirectSound output (cross-backend byte-compare is meaningless).
- **Spectral EQ / DSFX** (occlusion/reverb) — no data uses it; optional future bonus (biquad + config).
- Exact ANTLR AST reproduction, raw performance-counter ticks, MSVC/STLport ABI, exact DS3D rolloff curve.
- A separate `scriptparse` crate — YAGNI until a 2nd consumer needs ANTLR-replaced parsing (the `.seng`
  parser is written **self-contained** in `script/` so it can be extracted later without a rewrite).
- Extracting/decoding to disk; live end-to-end run inside `kdgame` (kdgame isn't ported yet).

## 2. Crate layout

`crates/muffle/` — pure **safe** Rust for all logic (`#![forbid(unsafe_code)]` at crate root); the only
`unsafe` is inside the `cpal` backend module, which sets `#![allow(unsafe_code)]` locally and hides it
behind the `Backend` trait so no logic module sees it.

```
crates/muffle/
  Cargo.toml            deps: symphonia (features: wav, ogg, vorbis), cpal, mll_fs, mll_core
  README.md             module overview + how to run tests/oracle
  recon/                RECON.md (done), muffle_recon.py  [dump/ gitignored]
  src/
    lib.rs              crate root, re-exports, #![forbid(unsafe_code)]
    api.rs              `Sound` façade (init/instance/is_initialized/shutdown/emit_sound/create_emitter)
    backend.rs          `trait Backend` (open output stream, report device format, master params)
    backends/
      cpal.rs           `CpalBackend` (the only unsafe-touching module)
      capture.rs        `CaptureBackend` / `NullBackend` for tests (records/render-to-buffer)
    script/
      mod.rs            public parse entry: parse_str(&str) -> Result<Vec<SoundDef>, ParseError>
      lexer.rs          tokens (full literal set), comments (// + banners), CRLF, numbers, quoted strings
      parser.rs         hand-written recursive-descent: <category> <name> { <property>; ... } (no external parser dep — the DSL is tiny)
      model.rs          SoundDef, Category, Property, Spatial, Distance, Cone, Lifecycle
    decode.rs           symphonia wrapper: open(vfs_path via mll_fs) -> PcmSource (pull frames)
    pcm.rs              PcmSource trait + in-memory + streaming impls; frame/format types
    mixer.rs            Mixer::render(&mut [f32], frames) — sum active voices; no alloc/lock in callback
    voice.rs            Voice: source, gain law, pan, distance attenuation, fade envelope, loop, lifecycle
    emitter.rs          Emitter (controllable 3D voice handle) + the IEmitter method set
    theme.rs            ThemeManager + ThemeSession (music layer, looped no3D OGG streaming)
    kernel.rs           Kernel: script DB, resolve(name[,variant]), lazy load, streaming thread, wiring
    math.rs             Vec3, azimuth→pan, distance→gain helpers
  oracle/
    portmap.json        12 ISound exports -> our symbols -> oracle -> status
    map/Muffle.json     ABI map (informational; the contract is semantic, not ABI)
    KNOWN_DIVERGENCES.md
  tests/
    seng_parse.rs       golden parse of the 8 real .seng (+ sabotage)
    wav_decode.rs       WAV byte-exact vs raw PCM (env-gated on real assets)
    ogg_decode.rs       OGG tolerant vs ffmpeg reference (env-gated)
    mixer_behavior.rs    gain law, distance attenuation, fade, mix determinism
  examples/
    play.rs             optional live cpal smoke: play an effect resolved from a .seng
```

Workspace: add `symphonia`, `cpal` to `[workspace.dependencies]` (single version source); `muffle`
is a normal `crates/*` member (nothing to exclude). The `.seng` parser is hand-written (no parser dep).

## 3. Public API — the `ISound` contract, idiomatic Rust

Preserve **semantics**, not the C++ ABI. The 12 exports map to:

```rust
pub struct Sound { /* owns Kernel */ }

impl Sound {
    pub fn init(backend: Box<dyn Backend>);          // ISound::initInstance(SndServices*)
    pub fn instance() -> Option<&'static Sound>;     // ISound::instance()
    pub fn is_initialized() -> bool;                 // ISound::isInitialized()
    pub fn shutdown();                               // ISound::shutInstance()

    // one-shot fire-and-forget. gain = resolved.volume * vol (* distance * fade).
    pub fn emit_sound(&self, name: &str, vol: f32);
    pub fn emit_sound_variant(&self, name: &str, variant: &str, vol: f32); // "" => default

    // persistent controllable source (looping / 3D).
    pub fn create_emitter(&self, name: &str) -> Emitter;
    pub fn create_emitter_variant(&self, name: &str, variant: &str) -> Emitter; // "" => default
}
```

`Emitter` (from the 9-method `IEmitter` vtable, `EmitterProxy`→`Emitter`):
```rust
impl Emitter {
    pub fn play(&self);                 pub fn stop(&self);
    pub fn set_position(&self, p: Vec3);   pub fn set_velocity(&self, v: Vec3);
    pub fn set_orientation(&self, o: Vec3); // cone direction
    pub fn set_volume(&self, g: f32);
    pub fn is_playing(&self) -> bool;
}
```
`ThemeSession` (from the 6-slot `IThemeSession`): `play/stop/set_volume/fade`. `Sound` exposes a theme
entry (`play_theme(name)`), owned by an internal `ThemeManager`.

**Singleton:** the original stores the impl pointer in a global (`dword_10060874`) and `atexit`-teardowns.
Our `Sound` is a process singleton behind `OnceLock`/`Mutex` (init/instance/shutdown); no `atexit`.

## 4. `.seng` parser + model

Grammar (declarative), from the full lexer literal table:
```
script   := (comment | block)*
block    := category NAME '{' property* '}'
category := effect | theme | ambient | speech | debug | menu          // 6
property := 'file' STRING ';'
          | 'repeat' NUMBER? ';'          // bare or `repeat 0`
          | 'use3D' ';' | 'no3D' ';'
          | 'distance' NUMBER NUMBER ';'  // min max (3D rolloff)
          | 'cone' NUMBER... ';'          // DS 3D cone angles
          | 'volume' NUMBER ';'
          | 'permanent' ';' | 'discard' ';' | 'precache' ';' | 'except' ... ';'
comment  := '//' ... EOL                  // incl. `//****` banners
```
Model:
```rust
pub enum Category { Effect, Theme, Ambient, Speech, Debug, Menu }
pub struct SoundDef {
    pub category: Category,
    pub name: String,
    pub file: Option<String>,            // None => provided at call time (2nd string / variant)
    pub repeat: Option<i64>,             // Some(_) => loop; `repeat 0` distinct from bare `repeat`
    pub spatial: bool,                   // use3D default true; no3D => false
    pub distance: Option<(f32, f32)>,    // (min, max)
    pub cone: Option<Cone>,
    pub volume: f32,                     // default 1.0
    pub lifecycle: Lifecycle,            // Permanent | Discard | Precache | Default
}
```
Notes:
- The parser **accepts the full keyword set** even though the 8 shipped files use only a subset;
  unknown-in-corpus keywords parse into fields (mostly no-op for our runtime, but preserved).
- Files reference VFS paths (`sounds/…/x.wav`, `sounds/mp3/x.wav`, `sounds/themes/x.ogg`); resolution
  goes through `mll_fs`. Some blocks have **no `file`** → the file/variant is supplied at call time.
- Case/encoding: ASCII/CP1251, CRLF, whitespace-insensitive; keyword match is exact (as the lexer).

## 5. Decode (`symphonia`)

`decode::open(path, vfs) -> PcmSource`:
- Read the file bytes via `mll_fs` (in-memory for SFX; streamed reader for music).
- Feed to `symphonia` (probe format: WAV or OGG/Vorbis). Expose a **pull** `PcmSource`:
  `fn read(&mut self, out: &mut [f32], frames: usize) -> usize` + `format() -> AudioFormat { rate, channels }`.
- WAV: PCM (i8/i16 → f32). OGG: Vorbis → f32. Resampling to the device rate happens in the mixer/voice
  (nearest/linear; behavioral, documented) — the original ran at the device format too.
- Short one-shots: fully decode into memory once (cache by path). Music/themes: stream (background thread
  refills a ring buffer), mirroring the original's 0x3000-block Worker streaming.

## 6. Mixer, voices, threading

**Pull model:** `cpal` asks the output callback for `N` frames → `Mixer::render(&mut buf, N)` sums all
active voices. The callback does **no allocation and no locking**; it reads from lock-free/pre-allocated
voice state (an SPSC command queue + a voice pool; details in the plan).

**Per-voice signal chain:**
```
sample = source.next()                       // decoded PCM (resampled to device rate)
gain   = script.volume * api_vol * fade_env * distance_atten(listener, pos)   // 3D voices
out   += pan(gain, azimuth(listener, pos))   // stereo pan from position; no3D => centered
```
- **Gain law** (proven): `script.volume * api_vol`, then `* fade_env * distance_atten`.
- **Distance attenuation:** `1.0` at `d ≤ min`, `0.0` at `d ≥ max`, interpolated between (linear by
  default; curve documented as behavioral — we do not byte-match DS3D's inverse rolloff).
- **Fade:** `Fader` = linear volume ramp (fade in on start, fade out on stop) over a short window.
- **Loop:** `repeat` ⇒ source wraps; one-shots free the voice at end; emitters persist until `stop`.
- **Lifecycle:** one-shot (`emit_sound`) auto-frees; emitter (`create_emitter`) is caller-owned;
  `permanent`/`discard`/`precache` map to keep-alive / free-on-stop / preload hints.

**Threads:** (a) the `cpal` audio callback thread (mix only); (b) one **streaming thread** (`std::thread`)
that decodes/refills streaming voices and services the command queue. Independent of the `vis`/`wgpu`
render thread — matches the original's decoupled `Worker`. `Backend` owns the device; `Kernel` owns the
mixer state + streaming thread + script DB.

**`Backend` trait (≙ `SndServices`):**
```rust
pub trait Backend: Send {
    fn start(&mut self, render: RenderCallback) -> AudioFormat; // opens the stream, returns device format
    fn stop(&mut self);
    // file access goes through mll_fs directly (the original's VFS callback role)
}
```
`CpalBackend` = the production impl. `CaptureBackend` (tests) drives `render` synchronously into a Vec so
mixer behavior is deterministically testable with no device.

## 7. Oracle & tests

Audio is harder to diff than pure data, so the oracle is layered by verifiability:

1. **`.seng` parse — golden corpus (byte-grounded).** Parse all **8** real `.seng`
   (`Data_unpacked/kdr_scripts/Scripts/Sound/*.seng`) → structured `Vec<SoundDef>`; assert against
   expected models; include a **sabotage** check (mutation must fail). No VM.
2. **WAV decode — sample-exact.** WAV files ARE raw PCM: decode real `.wav` and compare **byte/sample-exact**
   to the PCM payload parsed directly from the RIFF `data` chunk. Env-gated on real assets.
3. **OGG decode — tolerant vs a reference (user-chosen).** Decode real `.ogg` with `symphonia`; compare
   **per-sample within a small epsilon** to a reference decoder (ffmpeg/libvorbis). Vorbis decode is
   deterministic by spec but implementations may differ by ULPs; tolerance is expected and documented in
   `KNOWN_DIVERGENCES.md`. Env-gated (skips cleanly if ffmpeg/assets absent).
4. **Mixer — behavioral.** Unit-test the gain law (`volume * vol`), distance attenuation curve endpoints,
   fade ramps, loop wrap, one-shot free, and **mix determinism** (same inputs → same output buffer).
   The `CaptureBackend` renders to a Vec for assertions.
5. **Port ledger.** `oracle/portmap.json` maps the **12** `ISound` exports → our Rust symbols → oracle →
   status. `tools/check_exports.py <muffle.dll> oracle/portmap.json` must **PASS** (extend it with the
   `Muffle` namespace). Internal `Muffle2::*` classes are documented in RECON, not in the ledger.

**Conventions (unchanged, language-agnostic):** never fabricate goldens; functional compare; tolerate
documented platform artifacts via `KNOWN_DIVERGENCES.md`, sabotage-checked; defer honestly.

## 8. Implementation phases (for `writing-plans`)

Dependency-ordered; each phase ends green (`cargo test -p muffle`) and is independently reviewable.

1. **Crate skeleton + `.seng` parser + model + golden-parse oracle.** (lexer, parser, model; 8 golden
   files; sabotage). No audio yet.
2. **Decode (`symphonia`) + PcmSource + WAV/OGG oracle.** (mll_fs-backed reader; WAV sample-exact; OGG
   tolerant vs ffmpeg).
3. **Mixer + Voice + behavioral tests.** (gain law, distance, pan, fade, loop, lifecycle; CaptureBackend;
   determinism).
4. **Public API + Backend trait + CpalBackend + Emitter + ThemeSession.** (the `Sound` façade; the 12-export
   mapping; cpal output; emitter/theme handles).
5. **Kernel: resolve + lazy script load + streaming thread + wiring.** (name→SoundDef DB; command queue;
   streaming music; connect API→mixer→backend).
6. **Finish:** `oracle/portmap.json` (12 exports) + `check_exports.py` PASS; `examples/play.rs` smoke;
   README; `cargo fmt --check` + `cargo clippy --all-targets -- -D warnings` clean; update `HANDOFF.md`
   + `docs/current.md`.

## 9. Definition of done (the per-module self-check)

1. `cargo test -p muffle` green (unit + oracle; env-gated real-data tests skip cleanly).
2. Differential oracle confirms behavior vs the original: `.seng` golden parse + WAV sample-exact + OGG
   tolerant; mixer behavioral.
3. `tools/check_exports.py <muffle.dll> crates/muffle/oracle/portmap.json` → **PASS** (all 12 exports
   accounted for, every ledger `ours` symbol exists).
4. `cargo fmt --check` + `cargo clippy --all-targets -- -D warnings` clean.

## 10. Risks & open items (tracked, not blocking)

- **OGG bit-exactness:** `symphonia` vs original libVorbis 20030909 may differ by ULPs → tolerance oracle
  (chosen). If a real `.ogg` diverges beyond epsilon, document it, don't chase bit-parity.
- **Distance/pan curve:** DS3D's exact rolloff/pan isn't reproduced (behavioral). If a later gameplay need
  requires the exact curve, revisit with a direct-call capture.
- **`cone`/lifecycle semantics:** parsed and stored; runtime effect is minimal in the shipped data. Model
  faithfully in the parser; wire runtime behavior only where the corpus exercises it (YAGNI).
- **`stop`/exact IEmitter slot order:** the method *set* is proven (RECON §IEmitter); exact slot for
  `stop` vs the "no-arg" render op is low-risk (we're not ABI-bound) — pin during Phase 4.
- **EQ:** deferred by default (faithful = attenuation only); optional biquad + config toggle later.
```
