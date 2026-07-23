# KDR Reverse-Engineering — Session Handoff

_Updated: 2026-07-23 (Rust port; **mll_fs + mll_core + Storage ported & merged to `main`**; `mutual` absorbed into `Storage`; **`muffle` PORTED & merged to `main`** — cpal+symphonia+thin mixer, ISound façade, oracle green, ledger PASS 12/12; NEXT = `vis`)_

## TL;DR — where we are
Reverse-engineering the fan remaster **Код Доступа: Рай (Paradise Cracked)**. Goal =
**complete cross-platform PORT** of the stock ВЗ:ПИ **1.64** engine (functional reimpl à la
DevilutionX). KDR is a **pure data/resource mod** — engine 100% stock 1.64.

### ⭐ ARCHITECTURE (decided 2026-07-22 — this is the current plan)
**Full port is written in Rust.** Model = **rebuild everything + verify by oracle**, NOT an
ABI-compatible drop-in (we rewrite `kdgame.exe` too, so our modules talk through new clean Rust
interfaces; the oracle is a dev-time output-compare, never a runtime bridge → no STLport, no MSVC,
no ABI constraint). **📖 Authoritative spec:**
`docs/superpowers/specs/2026-07-22-full-port-rust-architecture-and-mll_fs.md`.
- **Cargo workspace, one crate per engine module (`crates/<module>/`), one final `game` binary**
  (static-linked; no runtime DLL boundaries between our modules).
- **7 engine modules to reimplement:** `mll_fs` (started) → `mll_core`/`storage`/`mutual` →
  `muffle`(audio)/`vis`/`vis_mesh`(3D) → then the exe (`kdgame`).
- **6 third-party libs are REPLACED, not ported:** stlport→`std`, boost_regex→`regex`,
  zlib→`miniz_oxide`, antlr→a Rust parser, ijl10→`jpeg-decoder`/drop (no JPEG assets exist),
  BINKW32→`ffmpeg` runtime decode (all `.bik` are Bink1 `BIKi`). `ijl10`/`BINKW32` are
  `kdgame.exe`-level only (no engine DLL uses them).
- **Port ledger** per crate (`oracle/portmap.json`): maps each original **mangled export** → our
  Rust symbol → oracle → status. It is the cross-session **Rosetta Stone** for porting `kdgame`
  later AND the **completeness checklist** (all N exports).
- Pure **safe** Rust for logic (`#![forbid(unsafe_code)]`), pure-Rust deps, `cargo test` on macOS
  (no VM/Frida/C toolchain for the everyday loop).

> **Note:** `CLAUDE.md` still describes the earlier C++/mingw "Track-A Windows-only" approach — for
> the **engine port going forward, the Rust spec above supersedes it.** (Options + the oracle
> framework below were done in C++ and are kept as completed history.)

**DONE so far:**
- `Options/` faithful reconstruction (exe, **C++**) + the **differential-oracle framework** — both
  merged to `main` (historical; the exe track).
- **`mll_fs` — FULLY ported + FULL direct-call oracle** (`crates/mll_fs/`, **all classes**): pak read
  (ZipCrypto+deflate+CRC), `fs_path`, `mask`, `SubFs` trait, `hdd_sub_fs` (disk), `zip_sub_fs`
  (read-only `SubFs`), `file_id`, `system`, `cache`, `fs_guider`, iterators. All suites green incl.
  byte-exact oracle **203/203** + **direct-call oracle vs the ORIGINAL `mll_fs.dll`** under wine:
  `fs_path` (14), **`mask_regex` (50)**, **`zip_sub_fs` (19)**, **`hdd_sub_fs` (9)** goldens. `date()`
  resolved (zip = host-local time → our UTC; hdd = exact mtime; `oracle/KNOWN_DIVERGENCES.md`). The
  first-pass mll_fs merged at `94d7bd1`; the full oracle is `feat/mll_fs-oracle-full`.

**Repo:** `github.com/petrpopov/kdr` (private). Dir `/Users/petrpopov/Developer/projects/main/kdr`.
`main` clean/pushed with everything (Options C++ + mll_fs Rust + workspace).

---

# ▶ NEXT SESSION

**📋 Master plan & current position: `docs/current.md`** — the full component inventory (13 DLLs +
3 exe), the port/replace decisions, the dependency graph, and the bottom-up tier order. Start there.

**`mll_fs`, `mll_core`, and `Storage` are COMPLETE and merged to `main`** (each with an oracle vs the
original: mll_fs/mll_core direct-call under wine; Storage byte-exact vs real `.mllev`). **`muffle` is
COMPLETE and merged to `main`** (merge commit `4c3bd18`; summary below).

### ▶ NEXT SESSION = execute the `vis` plan (branch `feat/vis`) — recon + plan DONE, implementation NOT started
> **⭐ START HERE:** `docs/superpowers/plans/2026-07-23-vis-NEXT-SESSION-KICKOFF.md` — self-contained
> kickoff (preflight, the subagent-driven recipe, all resolved facts, per-phase dispatch, done-check).
> Read it + the plan, then go straight to dispatching. Nothing else to re-study.
On branch **`feat/vis`** (2 commits): **Phase-0 recon DONE** (`crates/vis/recon/RECON.md`, commit `ad7eaeb`)
and a **full 15-task implementation plan DONE** (`docs/superpowers/plans/2026-07-23-vis-port.md`, 2679
lines, 5 phases, commit `aefaaec`). **Next session: execute that plan subagent-driven** (like muffle —
`superpowers:subagent-driven-development`, implementer per phase + spec/quality review + fix-loops).
- **What `vis` is (recon, ⚠️ reframe):** NOT a graphics renderer — it's the **serializable `[Vis.*]`
  scene/geometry object model on `Storage`** ("Storage part 2"): the 13 `PersistentBase` subclasses
  (`Node`, `Shape`, `Particles`, `Material`, `PolyGroup`, `AnimTrack`, 7× `Channel<T>`, + abstract
  `Piece`/`ChannelBase`, embedded `OptionSet`) whose bodies fill Storage's opaque `RawPersistent` blobs
  in real `.mllev`. Imports ONLY `Storage`+`mutual`+stlport+CRT — **no DDRAW/D3D/mll_core/mll_fs**.
  (`docs/current.md`'s "backend → wgpu" for vis is WRONG; the plan's P5 corrects it. Rendering is
  `vis_mesh`/kdgame — the next module after vis.)
- **Scope (user-confirmed):** ALL 13 classes fully typed. 7 map-present (`Node`, `Shape`, `Material`,
  `Channel<Position3/Normal3/TexCoord2/Index16>`) → **byte-exact `.mllev` oracle** (extends Storage's
  ground truth). The other 6 have **no golden data anywhere** in shipped data (confirmed) → **synthetic
  round-trip** + `KNOWN_DIVERGENCES` caveat.
- **Foundational facts already resolved (baked into the plan):** (1) a **reference (PtrJunction) in an
  object body = little-endian `u32`, null `0xFFFFFFFF`** (solved from 3098 real `[Vis.*]` bodies + Storage
  slot decompile; our Storage port had left bodies opaque so this was undetermined — the plan adds
  `storage::slot::Ref` + `read_ref`/`write_ref`, oracle-validated). (2) **`OptionSet` = order-preserving
  `Vec<(name, value)>`** (byte-exact by construction, no STLport hash repro); every shipped OptionSet and
  `Material.body` is **empty**. (3) **`AnimTrack` version = `{0,1}`** (globals `0x10025050/54`). (4)
  type-table order = **alphabetical** (`register_all` in alpha order reproduces every map). Crate
  `crates/vis/` depends on `storage`+`mll_core`, `#![forbid(unsafe_code)]`; oracle
  `crates/vis/tests/mllev_vis_oracle.rs`.

**✅ `mll_core` DONE (branch `feat/mll_core`).** Ported scope: `utils::time`/`timer` (→ `Instant`/
`Duration`, elapsed-seconds; raw ticks not reproduced), `utils::named_vars` (exact text `{ "k" "v" }`
+ binary `u32`+cstr), `io::printf`/`vprintf` (C-printf → String), `io` quoted/token manipulators
(`text.rs`). `debug` log/report/crash = **idiomatic** (Rust panic hook + logging; no faithful
report.html). **Deferred:** `debug::renderer` (needs geometry; kdgame doesn't import it),
`debug::profiler`/`query`. **25 tests** incl. a **direct-call printf oracle** — 61 goldens captured
value-for-value from the original `mll_core.dll` under wine (only divergence = MSVCR110's
min-3-digit exponent `e+004`, documented; `%f`/`%g` matched exactly). `check_exports.py` PASS
(110/110; the tool is now **namespace-generic** + backward-compatible with `mll_fs`). Crate:
`crates/mll_core/`; plan `docs/superpowers/plans/2026-07-22-mll_core-port-utils-io-debug.md`.

**✅ `Storage` DONE (branch `feat/storage`).** 58 exports — the engine's serialization framework,
ported to `crates/storage/` (pure safe Rust, depends on `mll_core`). Reproduces the `Repository`
stream format **byte-exact**: `[tag][version{0,2}][type table = class names in ordinal order][RLE
class-index][per-object [u32 len][blob]]`. Encoding: u32 LE, NUL-terminated strings. **Absorbed
`mutual`'s RTTI role** → `Registry`/`ClassInfo` (name↔class, parent/level/`is_a`); the data-dependent
question is answered **YES** — serialized blobs DO encode `class_info::name()` strings (`[Ns.Class<T>]`).
Object bodies stay **opaque** (`RawPersistent`) until `vis`/`vis_mesh` register the `[Vis.*]` classes —
same as the original, whose base `store` is empty. **Keystone oracle** = byte-exact round-trip of the
real `.mllev` maps: **32/32** maps' first mesh repo byte-identical (362 objects); `bar.mllev` **all
216/216** embedded repositories byte-exact (`tests/mllev_ground_truth.rs`, sabotage-checked). 14 tests;
`check_exports.py` PASS (58/58, tool extended for the `Storage` namespace); `fmt`/`clippy` clean.
Plan: `docs/superpowers/plans/2026-07-22-storage-port-rust.md`. Deferred: direct-call oracle (follow-up).

**✅ `muffle` DONE (merged to `main`, merge commit `4c3bd18`).** 12 exports — the whole engine (DirectSound8 + winmm +
OGG/WAV + ANTLR sound-script) behind the thin `Muffle::ISound` façade, ported to `crates/muffle/`
(pure safe Rust, `#![forbid(unsafe_code)]`, no C deps → iPad-clean). Kept the exported `ISound`
contract (`initInstance`/`instance`/`isInitialized`/`shutInstance`, `emitSound`×2, `createEmitter`×2)
as `api::Sound`; replaced the platform internals with modern crates and reimplemented only muffle's own
DSP:
- **Replaced wholesale:** DirectSound buffers/COM → **`cpal`** (WASAPI/CoreAudio incl. **iOS**/ALSA/
  AAudio, behind a `Backend` trait); `OggDecoder`/`WaveDecoder` → **`symphonia`** (WAV + OGG/Vorbis,
  pure Rust); `FileMgmt` → our **`mll_fs`** (behind a `FileSource` trait); the `Worker` thread →
  `std` threads + the cpal callback.
- **Reimplemented (ours):** the mixer (sum N voices → cpal), per-voice gain/pan/3D-distance-atten/fade,
  loop, one-shot vs emitter lifecycle, the theme/music layer, and a hand-written **`.seng` parser** +
  name→sound resolution. The gain law is proven from the decompile: `script.volume × api_vol × fade ×
  distance_atten`. The unexported `IEmitter`/`SndServices`/`IThemeSession` seams became
  `emitter::Emitter` / the `Backend` trait / `theme::ThemeSession`.

**Oracle** (audio isn't cross-backend byte-comparable, so: decode = ground truth, parse = golden,
mixer = behavioral): golden `.seng` parse — **52 blocks** across the real corpus, sabotage + freshness
checked (`tests/seng_parse.rs`); WAV **sample-exact** vs an independent RIFF parser on **40** real game
WAVs (`tests/wav_decode.rs`); OGG **tolerant** vs an ffmpeg reference — max per-sample diff **~3.6e-7**
on 6 real OGGs, EPS 2e-4 (`tests/ogg_decode.rs`; symphonia clamps to [-1,1] so the ffmpeg reference is
clamped before comparing — see KNOWN_DIVERGENCES #6); behavioral mixer/voice/kernel suites +
end-to-end `tests/sound_api.rs`. **Done-check green:** `cargo test -p muffle` = **59 passed + 1
ignored** (the cpal live-device test); `tools/check_exports.py …/muffle.dll
crates/muffle/oracle/portmap.json` = **PASS 12/12** (namespace `Muffle` now handled by the shared
checker); `cargo fmt --check` + whole-workspace `cargo clippy --all-targets -- -D warnings` clean; the
live `cargo run -p muffle --example play` smoke opens the default cpal device (44100/2) and plays a
real KDR sound.

Ledger `crates/muffle/oracle/portmap.json`; ABI map `oracle/map/Muffle.json`; divergences
`oracle/KNOWN_DIVERGENCES.md`; README `crates/muffle/README.md`; recon `crates/muffle/recon/RECON.md`;
design spec `docs/superpowers/specs/2026-07-23-muffle-audio-port-design.md`; plan
`docs/superpowers/plans/2026-07-23-muffle-audio-port.md`. The Phase-1 open questions were resolved in
the port: `IEmitter`'s 9-method vtable recovered; the 2-string `emitSound`/`createEmitter` selector =
the VFS file path (empty ⇒ default), re-verify at kdgame; theme streaming = one active session,
0.5 s crossfade; the full `.seng` keyword set is covered by the parser. **Deferred (documented):** DS3D
inverse-rolloff exact curve (ours is linear), a user EQ (faithful default = none), and direct-call/
kdgame-driven verification of the variant-string convention + the unexported virtuals (master volume /
listener / themes).

---

**▶ NEXT module: `vis`** (2D/scene graphics; 395 exports; needs `Storage` ✅; backend → `wgpu`). Big;
it's where the `[Vis.*]` object field-schemas live that fill `storage`'s opaque serialized bodies, and
the dependency-critical path toward `vis_mesh` (the point-blank aim-bug locus). Recipe = the same
per-module flow (`git checkout -b feat/vis`, idalib recon via `tools/ida_dump.py`,
`superpowers:writing-plans`, `docs/00-canonical-module-flow.md`); done = the 4-point check
(`cargo test` · oracle · `check_exports.py` PASS · `fmt`/`clippy`).

**⏸️ `mutual` DEFERRED (2026-07-23).** Reconned in full (`crates/mutual/recon/RECON.md`) then skipped:
it's a hand-rolled **cross-DLL RTTI** + resource registry that exists only because old C++ can't do
`dynamic_cast`/`typeid` across DLL boundaries — a problem that **vanishes** in our single
static-linked Rust binary. `class_info`→Rust type system, `get_rtti_service`→a Rust registry,
`MlResourceMgr`→a resource collection (`slice()`/cast-matrix/`<=`/`>` are imported by no consumer =
dead). Its services get built **where consumers need them, co-designed with `Storage`** (the only
data-dependent risk = `Storage` serializing via `class_info::name()` — resolve when porting Storage).
Excluded from the cargo workspace. See `docs/current.md` → "Why `mutual` is deferred".

**Recipe (reuse `crates/mll_fs/` as the template):** `git checkout -b feat/<m>`, recon with idalib
(`tools/ida_dump.py`), `superpowers:writing-plans`, follow `docs/00-canonical-module-flow.md`. The
STLport-arg **direct-call harness** (`crates/mll_fs/oracle/harness/direct_call/`) now builds STLport
strings and drives original object methods — copy it. A module is **done** when the 4-point check
passes (spec §13): `cargo test` · oracle · **`tools/check_exports.py <dll> <portmap.json>` PASS** ·
`fmt`/`clippy`.

**Only deferred in `mll_fs`:** driving `new_iterator`/`sub_fs_iter` from the original to confirm
iteration order value-for-value (auto_ptr RVO + undiscovered iterator vtable slots + `file_id` ABI =
a fresh recon pass; crash/hang risk under wine). Already covered by the decompiled `new_iterator`
(central-directory order) + the central-directory ground truth. See `oracle/portmap.json` `deferred`.

## How `mll_fs` was done (reuse this recipe)
Recon in `crates/mll_fs/recon/RECON.md`. Insights: the `.pak` read path is **standard ZIP
(ZipCrypto + method 0/8 deflate)** and `Data_unpacked/` is **byte-exact ground truth** → primary
oracle needs no VM/original-DLL. `.pak` is **read-only** (`zip_sub_fs` writes throw). The
**direct-call oracle works, in full**: a mingw harness `LoadLibrary`s the original `mll_fs.dll` under
wine, **constructs STLport `basic_string` args** (ctor @ `stlport.dll` RVA `0x6F40`, dummy
allocator; `c_str` @ `0x8DD0`), and drives the original's object methods — `fs_path`, `mask_regex`,
`zip_sub_fs`, `hdd_sub_fs` — dumping JSON goldens replayed in pure Rust. Findings this pass:
`is_valid(name)`=match (not "compiles"); `file_exists` true for dirs (exact case-insensitive lookup,
dirs stored `foo/`); zip `date()`=DOS-as-**local**-time (host-TZ) vs our UTC; hdd `date()`=exact
mtime; missing paths give clean/garbage per fs. All in `oracle/KNOWN_DIVERGENCES.md`.

---

# ✅ DONE (context / reference)

## mll_fs — FULLY ported + full direct-call oracle
`crates/mll_fs/` — cargo crate, pure safe Rust (`#![forbid(unsafe_code)]`). **All classes:**
`crc32`, `zipcrypto` (PKWARE), `inflate` (`miniz_oxide`), `zip_archive`, `pak` (read; +read-only
`SubFs` w/ CI exact lookup + central-dir iteration), `fs_path`, `mask`, `SubFs` trait, `hdd_sub_fs`
(disk + iterator), `file_id`, `system` (mounts/resolve/iterate), `cache`, `fs_guider`. **`cargo test`
green**: byte-exact `data_unpacked_oracle` **203/203** (sabotage-checked) · `hdd` (real temp-dir) ·
`system`/`cache`/`file_id` (behavioral) · **`direct_call_replay` (4 tests)** vs the ORIGINAL
`mll_fs.dll`: `fs_path` (14) · `mask` (50) · `zip` (19, env-gated) · `hdd` (9, hermetic). `fmt`/`clippy
-D warnings` clean. Ledger `oracle/portmap.json`; divergences `oracle/KNOWN_DIVERGENCES.md`;
STLport-arg harness + capture scripts `oracle/harness/direct_call/`.
Recon: `recon/RECON.md`. ABI map: `oracle/map/mll_fs.json`.

## Options faithful reconstruction (C++, merged to main)
`Options/faithful/` — finished C++ project (config, mod_scan CP1251, video_modes; Win32 UI; CMake
presets; Frida oracle). The exe track / worked example of the Frida flow. Historical.

## Differential-oracle framework (C++, merged to main)
`call the original, diff outputs`. Module-local (`<module>/faithful/oracle/`). 3 stages: **map**
(`tools/ida_dump.py` MAP_EMIT) · **capture** (Frida for exe / direct-call for DLL) · **replay**.
Conventions (still apply, language-agnostic): never fabricate goldens; functional compare; tolerate
documented platform artifacts via `KNOWN_DIVERGENCES.md`, sabotage-checked; defer honestly. Frida
capture env details: `Options/faithful/oracle/README.md`, memory `kdr-frida-capture-env`.

## Toolchain quick reference (all verified)
- **Rust / cargo** (NEW — the port toolchain): install via `rustup` (`~/.cargo/bin`, `source
  ~/.cargo/env`). `cargo build|test|run`, `cargo fmt`, `cargo clippy -- -D warnings`. Native on Mac,
  no VM. Workspace at repo root (`Cargo.toml` `members=["crates/*"]`). `/target` gitignored.
- **idalib** (headless recon, still used per module): venv `.venv-ida` (py3.10, `idapro`). `import
  idapro` first → `open_database(path, True)` → `ida_auto.auto_wait()` → `ida_hexrays.decompile`.
  Work on a **/tmp copy**. Tools: `tools/ida_dump.py` (decompile by name/addr/xref + MAP_EMIT).
  **IDA demangles MSVC C++ names** → clean signatures. DLL image base `0x10000000` (add to RVAs).
- **objdump** (`objdump -p`) reads PE exports/imports on Mac (who-imports-what, deps).
- **mingw-w64** (brew, `i686-w64-mingw32-*`) — only for the C++ Options/oracle history and the
  future direct-call wine harness; NOT for the Rust port.
- **wine** (`/Applications/Wine Stable.app/...`) — runs Windows exes/DLLs on Mac (Plan 4 harness).

## Facts & watch-outs
- Original binaries: `/Volumes/T7/Games/ParadiseCrackedRemaster/` (KDR) and
  `/Volumes/T7/Games/PowerOfLawMissions/` (stock 1.64 — identical DLLs).
- Pak password `[removed]*******************`; extracted → `.../Data_unpacked/<pak>/<entry>`
  (byte-exact ground truth). `.pak` = standard ZIP (ZipCrypto + method 0/8).
- ❗ Functional reimpl, verify by diffing **OUTPUTS not bytes**. ❗ Never fabricate goldens.
- The port is **NOT ABI drop-in** — do not chase STLport/MSVC layout for our code (only the throwaway
  wine harness touches the original's ABI). Rust interops via C ABI, but our modules link at the
  Rust level (no boundary), so this doesn't arise.

## Memory
engram project `kdr` + memory files in
`~/.claude/projects/-Users-petrpopov-Developer-projects-main-kdr/memory/`. Read `CLAUDE.md`
(note the Rust supersession above) + the Rust spec first.
