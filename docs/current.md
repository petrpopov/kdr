# KDR Port — Master Plan & Current Position

_Last updated: 2026-07-25. Living document: the single place that answers "what are we porting, in
what order, and where are we now?" Authoritative design: `superpowers/specs/2026-07-22-full-port-rust-architecture-and-mll_fs.md`;
canonical per-module flow: `00-canonical-module-flow.md`._

> **Status (2026-07-28): base-texture static-level M2 is COMPLETE and VERIFIED; branch
> `codex/kdgame-m2-level-renderer` merged into `main`** (18 M2 commits `93978f9..d870d18`). Full
> workspace verification is green with the T7 drive mounted (fmt / clippy `-D warnings` / whole-workspace
> `cargo test`, incl. the 32-map corpus, shader corpus, byte-exact engine oracles, and offscreen GPU
> render). The only genuinely-outstanding M2 item is the **original Frida stage-trace** (externally
> blocked — the original crashes before the loader) and a human interactive visual pass. Next code task
> = **M2.1 lightmaps** — COMPLETE and merged (`2bd2bc1`); next = **M2.2 draw state**.

## M2 current status (2026-07-28) — COMPLETE, base texture

**Status: base-texture static-level M2 complete + verified + merged.** The branch
`codex/kdgame-m2-level-renderer` (18 commits `93978f9..d870d18`) is merged into `main`.

**Review (2026-07-28):** an independent code review + full real-data re-run confirmed the work is
faithful to the plan and regression-free — the storage/vis/vis_mesh "fallible decode" refactor touches
only the READ path (write/serialization byte-identical; byte-exact `.mllev` oracles still pass on all
32 maps). Two robustness gaps the review flagged (a missing/short TexCoord2 channel and an unrecognised
object leaf each hard-failing a whole level) were hardened to skip-with-fallback in `d870d18`; the
corpus is unaffected. fmt / clippy `-D warnings` / whole-workspace `cargo test` all green.

**Implemented base-texture static-level M2:** an exact full `.mllev` reader; renderer-neutral geometry;
the shader subset with overlays/TGA; one shared GPU host; bounds camera; depth-tested unlit base TGA
with static `tcMod scale`; New Game and `-level` routing; the all-map/shader corpus oracle; transient
floor basis; safe static-object placements whose post-property record is exactly 112 bytes; and game-root
auto-discovery. Longer runtime tails are deferred; dynamic/animated objects and entities remain M3.

**Evidence and visual interpretation:** the latest native `h_house` run reports `static_repos=2`,
`placed_objects=95`, `pieces=244`, `triangles=17681`, `textures=74`, `fallback=2`. After the placement
correction, the full real T7 corpus is **32 maps PASS in 117.58s** with `missing_textures=20`
and deterministic diagnostics/checkerboard fallback; focused parser coverage is 18/18, the transform
test passes, and `fmt` plus kdgame clippy pass. The dominant black `h_house` shell is
intentional: fully opaque `groundfon` boundary material (13 draws / 896 triangles), not missing walls or
alpha leakage. Its remaining flat look is the expected base-texture-only gap: lightmaps and multistage
rendering are not yet implemented. These are targeted results, **not final workspace verification**.

**Original-trace constraint:** the Frida level-stage agent/map/test are ready and Parallels+Frida
instrumentation is verified, but the original currently crashes before the loader with `Power Of Law:
Missions Exception` and emits zero callbacks. The authentic original trace is externally blocked; do
not fabricate one. Retry only when the original reaches the loader.

### Base-M2 closure gates — status

1. ✅ Fresh `cargo test --workspace` + `cargo fmt --check` + workspace clippy `-D warnings` — all green
   with the T7 drive mounted (32-map corpus, shader corpus, byte-exact engine oracles, offscreen GPU).
2. ⏳ Manually verify interactive camera, resize, and Escape (automated/headless coverage exists; a
   human at the native window is still worthwhile).
3. ⏳ Task 12 doc follow-ups: `crates/kdgame/README.md`, `NEXT-SESSION-KICKOFF.md`, and the
   master-roadmap spec still describe pre-merge state.
4. 🚫 Original Frida trace stays blocked (the original crashes before the loader); do not substitute
   synthetic evidence — retry only when it reaches the loader.

### Follow-on M2 fidelity order (after base closure)

1. **M2.1:** lightmaps / base×light — **COMPLETE** (branch `feat/kdgame-m2.1-lightmaps`,
   `875d2f6..90a0ddb`). Also moved rendered geometry onto `general/basis` (the stream the original
   renders, and the only one carrying a lightmap UV) and fixed a `vis` quaternion component-order
   bug that had M2 rendering the world mirrored on Y and Z. See `HANDOFF.md`.
2. **M2.2:** alpha/blend/depth/cull/z-bias/`trans`/`nonsolid`. Backface culling also fixes
   billboards being legible from behind.
3. **M2.3:** DDS decoder + texture-resolution fallback. Small and self-contained; removes the
   magenta checkerboard patches. *(New — added 2026-07-28 from the manual play-test.)*
4. **M2.4:** roofs / per-floor visibility. **Recon-first:** the original exposed a roof on/off
   toggle and the port draws no roofs at all; the cause is not yet diagnosed.
   *(New — added 2026-07-28 from the manual play-test.)*
5. **M2.5:** multipass, reflection, `clampmap`, stage ordering, and sky/environment backdrop.
6. **M2.6:** animated UV, waves, `rgbGen`, `alphaGen`, and emissive.
7. **M2.7:** mipmaps/filtering/batching/culling and a pixel visual gate.

> **Renumbered 2026-07-28.** M2.3 (DDS) and M2.4 (roofs) are new, so the former M2.3/M2.4/M2.5
> became M2.5/M2.6/M2.7. Ordering follows visible payoff, not the original write-up order.

**M3+ (not M2):** long-tail runtime objects/entities, SKN2/animation, ACT/grid/combat, and the other
runtime gameplay systems.

Run a native static level without setting `KDR_GAME_DIR` (game-root auto-discovery):

```bash
cargo run -p kdr-game --bin kdr -- -nointro -nofilms -windowed -level h_house
```

## Goal

A **complete, modern, cross-platform port of the stock ВЗ:ПИ 1.64 engine** (which is exactly what
«Код Доступа: Рай» runs — proven a pure data mod) **written entirely in Rust**, built and tested
natively on macOS/Linux/Windows via `cargo`. It is a **functional reimplementation** (à la
DevilutionX/OpenRCT2), verified against the original binaries by a **differential oracle** — not a
byte- or ABI-compatible drop-in. Crashes and the point-blank aim bug get fixed for free by
reimplementation (aim bug deprioritized).

## Architecture (recap)

- **Cargo workspace, one crate per engine module** (`crates/<module>/`), one final `game` binary that
  static-links them — no runtime DLL boundaries between our modules.
- **Rebuild everything, verify by oracle** (development-time output compare, never a runtime bridge)
  → no STLport, no MSVC ABI, no drop-in constraint.
- Pure **safe** Rust for logic (`#![forbid(unsafe_code)]`), pure-Rust deps.
- Every module carries a **port ledger** (`oracle/portmap.json`) — a machine-checked correspondence
  map (original mangled export ⇄ our Rust symbol ⇄ oracle ⇄ status).

## Component inventory (13 DLLs + 3 exe)

Sizes/export counts are from the shipped KDR binaries. **Decision** is one of: **PORT** (reimplement
in Rust), **REPLACE** (swap for a modern analog — do NOT reverse-engineer), **DONE**.

### Engine DLLs → PORT (7)
| Module | size | exports | role | decision | status |
|---|--:|--:|---|---|---|
| `mll_fs` | 119K | 131 | virtual FS / `.pak` reader | PORT | ✅ **DONE** (full oracle) |
| `mll_core` | 114K | 110 | core utils + `mll::io` streams + `mll::debug` (crash/report/log/profiler) | PORT | ✅ **DONE** (ported scope; renderer/profiler deferred) |
| `mutual` | 22K | 23 | RTTI/`class_info` + `MlResourceMgr` (reflection & resource registry) | ~~PORT~~ **ABSORBED** | ✅ **folded into `storage`** (RTTI role → `Registry`/`ClassInfo`) |
| `Storage` | 121K | 58 | serialization container (`Storage` + `mll::io`) | PORT | ✅ **DONE** (framework + byte-exact `.mllev` oracle) |
| `muffle` | 394K | 12 | audio engine (DirectSound8 + winmm + OGG/WAV + ANTLR sound-script) behind a thin `ISound` façade | PORT (keep `ISound` API; backend → `cpal`; decode → `symphonia`; sound-script → Rust parser) | ✅ **DONE** (cpal+symphonia+our mixer; .seng golden + WAV/OGG decode oracle + behavioral mixer) |
| `vis` | 158K | 395 | **serializable `[Vis.*]` scene/geometry OBJECT MODEL** (fills Storage's opaque bodies; NOT a renderer — rasterization is `vis_mesh`/kdgame) | PORT (on `storage`; no graphics backend) | ✅ **DONE** (13 classes typed; byte-exact `.mllev` oracle) |
| `vis_mesh` | 152K | 114 | runtime mesh + ray-vs-OBB tracing (built on `vis`; aim-bug locus) | PORT | ✅ **DONE** (hermetic + synthetic-MASCEV04; diff-oracle deferred to kdgame) |

### Third-party DLLs → REPLACE, do not port (6)
| Original | size | role | Rust replacement |
|---|--:|---|---|
| `stlport` | 524K | STL | `std` |
| `boost_regex` | 222K | regex (used by `mask_regex`) | `regex` crate |
| `zlib` | 57K | DEFLATE | `miniz_oxide` (decode is bit-exact) |
| `antlr` | 147K | ANTLR 2.7 runtime for `.act`/`.seng` scripts | Rust parser (`pest`/`nom`); placed in whichever module parses scripts |
| `ijl10` | 134K | Intel JPEG | `jpeg-decoder` or drop (ZERO JPEG assets exist) — `kdgame.exe`-level only |
| `BINKW32` | 339K | Bink video (`.bik`, all Bink1) | `ffmpeg`/`libavcodec` runtime decode — `kdgame.exe`-level only |

### Executables (3)
| Exe | role | decision | status |
|---|---|---|---|
| `Options.exe` | settings dialog | reconstructed in **C++** | ✅ **DONE** (merged; may be re-ported to Rust later) |
| `StartUp.exe` | launcher | PORT | ✅ **DONE + MERGED** (`4107a08` + polish `c3cc7e7`; 2 crates: `skin_ui` **on wgpu** + `startup`; cross-platform; true transparent shaped window; launcher icon; no registry→`.reg`; no `muffle` dep; oracle = golden parser + build_smoke + deferred visual gate) |
| `kdgame.exe` | the engine host itself | PORT by runnable milestones | M1 ✅ merged/pushed (`8948742`); M2 base-texture static level ✅ **DONE + MERGED** (`93978f9..d870d18`; verified on the 32-map corpus); next = M2.1 lightmaps |

_Only code change across the whole game vs stock 1.64: 64 bytes at `0x4f1a00` in `kdgame.exe` = the
pak password. Everything else is resource/data modding._

### ⏸️ Why `mutual` is deferred (decided 2026-07-23)
Full recon is done (`crates/mutual/recon/RECON.md`): `mutual` is a **hand-rolled cross-DLL RTTI**
(`class_info`/`rtti_service`/`caster`) + a **type-keyed resource registry** (`MlResourceMgr`). It
exists only because old C++ can't do reliable `dynamic_cast`/`typeid` **across DLL boundaries** — a
problem that **vanishes** in our single static-linked Rust binary. Its responsibilities dissolve:
- `class_info` (identity / ordering / `type_info` / casting) → **Rust's type system** (`TypeId`, `Any`,
  traits). Nothing to port.
- `get_rtti_service` (a global class registry) → an ordinary Rust registry.
- `MlResourceMgr` (created by `kdgame`, filled by `vis_mesh`) → a resource collection owned by the
  resource subsystem. (`slice()`, the cast-matrix, `<=`/`>` are **imported by no consumer** = dead.)

**Consumers (who imports what):** `Storage` (class ctor, `==`/`!=`/`<`/`>=`, **`name()`**, `parent()`),
`vis` (`get_rtti_service`), `vis_mesh` (class ctor, `==`, `get_rtti_service`, `insert`/`removeResource`,
`m_instance`, `std_type_info`), `kdgame` (`MlResourceMgr` ctor/dtor).

**The one data-dependent risk:** `Storage` uses `class_info::name()` for serialization → **iff** any
on-disk/pak'd serialized data is tagged by class-name strings, our `Storage` port must reproduce the
exact name scheme to read real game data. That is a **`Storage` question** (names are consumed there),
resolved when we port `Storage` — not in a vacuum now. ⇒ `mutual`'s services get built **where the
consumer needs them**, co-designed with `Storage`; excluded from the cargo workspace until then.

## Dependency graph (engine DLLs) → bottom-up port order

```
mll_fs   (no engine deps)                 ✅ done
mll_core (no engine deps)                 ✅ done (ported scope; renderer/profiler deferred)
mutual   (no engine deps)                 ── ⏸️ DEFERRED (subsumed by Rust; co-design w/ Storage)
Storage  → (mutual role folded in here)      ✅ done
muffle   → mll_core                          ✅ done
vis      → Storage, (mutual role)                ✅ done
vis_mesh → mll_fs, Storage, (mutual role), vis   ✅ done
kdgame   → everything
```

**Tiers (simple → complex, dependency-correct):**
0. `mll_fs` ✅ · `mll_core` ✅   ← leaves, done. `mutual` ✅ absorbed into `storage`.
1. `Storage` ✅ (absorbed the `mutual`/RTTI role) · `muffle` ✅ (needs mll_core ✅)
2. `vis` ✅ (needs Storage ✅) — the `[Vis.*]` object model on `storage`, NOT a graphics backend
3. `vis_mesh` ✅ (needs vis ✅) — the runtime mesh + ray/OBB tracing built on `vis`
4. `StartUp.exe` ✅ (launcher; 2 crates `skin_ui`+`startup`) · `kdgame.exe` M1 ✅
   (boot→offline-transcoded films→real MainMenu) · M2 base static-level implementation ✅ **closure pending**

## Current position

- **Done:** `mll_fs` (full port + full direct-call oracle), the differential-oracle framework,
  `Options.exe` (C++), the RE toolchain (idalib recon, wine direct-call harness, `tools/check_exports.py`).
- **Done:** `mll_core` (leaf; 110 exports; consumers = `muffle`, `kdgame`) — ported scope
  (`utils::time`/`timer`, `utils::named_vars` text+binary, `io::printf`, `io` manipulators;
  `debug` log/report/crash idiomatic). 25 tests incl. a **direct-call printf oracle** (61 goldens
  value-for-value vs the original DLL under wine); `check_exports.py` PASS (110/110). Deferred:
  `debug::renderer` (needs geometry), `debug::profiler`/`query`. Now also owns `mll::io::obinstream`/
  `ibinstream` (binary streams, added for `storage`).
- **Done:** `Storage` (58 exports; serialization framework) — `crates/storage/`, pure safe Rust,
  depends on `mll_core`. Reproduces the `Repository` stream format byte-exact: `[tag][version{0,2}]
  [type table (class names, ordinal order)][RLE class-index][per-object [len][blob]]`. Absorbs
  `mutual`'s RTTI role → `Registry`/`ClassInfo` (name↔class, parent/level/`is_a`). **Byte-exact
  ground-truth oracle**: 32/32 `.mllev` maps' first mesh repo round-trip byte-identical (362 objects);
  `bar.mllev` all 216/216 embedded repositories byte-exact. 14 tests; `check_exports.py` PASS (58/58);
  object bodies opaque (`[Vis.*]` classes come with `vis`). Deferred: direct-call oracle (follow-up).
- **Absorbed:** `mutual` — its cross-DLL RTTI + registry role folded into `storage`'s `Registry`/
  `ClassInfo` (Rust type system + an owned registry). Recon kept at `crates/mutual/recon/RECON.md`;
  the data-dependent question ("do blobs encode `class_info::name()`?") is answered YES — resolved in `storage`.
- **Done:** `muffle` (audio; 12 exports; **merged to `main`**) — the thin `ISound` façade over
  `cpal` output + `symphonia` decode + our mixer + a hand-written `.seng` parser (pure safe Rust,
  `#![forbid(unsafe_code)]`, no C deps). Oracle: golden `.seng` parse (52 blocks, sabotage +
  freshness), WAV sample-exact vs an independent RIFF parser on **40** real game WAVs, OGG tolerant
  vs ffmpeg (max per-sample diff **~3.6e-7** on 6 real OGGs), behavioral mixer/voice/kernel suites,
  end-to-end `sound_api`. 59 tests + 1 ignored (cpal live device); `check_exports.py` PASS (12/12);
  `fmt`/`clippy` clean; live `examples/play.rs` smoke plays a real KDR sound through cpal. Divergences
  `crates/muffle/oracle/KNOWN_DIVERGENCES.md`; plan `docs/superpowers/plans/2026-07-23-muffle-audio-port.md`.
- **Done:** `vis` (395 exports; needs `Storage` ✅) — `crates/vis/`, the serializable **`[Vis.*]`
  scene/geometry OBJECT MODEL** (NOT a `wgpu`/graphics backend; rasterization + ray/OBB tracing live
  in `vis_mesh`/`kdgame`). 13 concrete `[Vis.*]` classes + 2 abstract bases (ChannelBase, Piece)
  typed on Storage's `ReadSlot`/`WriteSlot`. Foundational finding: a `Storage::PtrJunction` reference
  in a body is a single little-endian **`u32` junction id** (null `0xFFFFFFFF`), not resolved to a
  pointer (unnecessary for a byte-exact round-trip). **Byte-exact `.mllev` oracle**: 32/32 maps, ~362
  `[Vis.*]` objects in each map's first repo + all repos of `bar.mllev` round-trip byte-identical
  through the **typed** factories; all-13 classes also pass a synthetic round-trip. `check_exports.py`
  PASS (395 exports → 13 classes). OptionSet order-preserving (its wire order is byte-exact by
  construction — empirically confirmed on all 5750 non-empty `[Vis.Shape]` OptionSets in the shipped
  maps); AnimTrack version `{0,1}`; the 6 map-absent classes + Material.body verified synthetically.
  `fmt`/`clippy` clean, `#![forbid(unsafe_code)]`. Ledger `crates/vis/oracle/portmap.json`;
  divergences `crates/vis/oracle/KNOWN_DIVERGENCES.md`; recon `crates/vis/recon/RECON.md`; plan
  `docs/superpowers/plans/2026-07-23-vis-port.md`.
- **Done:** `vis_mesh` (114 exports; needs `vis` ✅) — `crates/vis_mesh/`, the **runtime mesh +
  ray/OBB tracing layer** that consumes the `[Vis.*]` objects and turns them into a posable,
  ray-traceable model (NOT a renderer; imports no DDRAW/D3D/GDI). geometry primitives (Ray3/Obb3 +
  ray-vs-OBB slab + ray-vs-triangle + 4×4 mul/inverse/transform, reusing `vis::algebra`, recon-pinned
  row-vector convention) + the **MASCEV04 mesh/anim loaders** (pure reuse of `storage`+`vis`:
  `Repository::restore` a MASCEV04 repo of `[Vis.*]` objects via `vis::register_all`, then
  buildTree/initGroups/initPieces) + `MeshPiece` tracing + `MeshState` pose (`set_world` →
  `init_matrices` → `calc_obb`) + `traceRay`/`traceRayWithGroup`/TraceType + `MeshStateAnim` playback
  (faithful stale-OBB) + `MeshMgr`/`AnimMgr`. Key finding: `vis_mesh.dll` loads meshes as **MASCEV04
  Storage repositories**, not a bespoke format — the shipped `.SKIN`(`SKN2`)/`.SKEL` are **kdgame's**
  raw formats (0 `.masce` ship), so their parsers + the `SKN2→MASCEV04` conversion are deferred to the
  kdgame port (`recon/SKN2-FORMAT.md`). 40 tests (fully hermetic + synthetic-MASCEV04 load/pose/trace);
  `check_exports.py` PASS (114 exports → 8 classes, no vis regression); `fmt`/`clippy` clean;
  `#![forbid(unsafe_code)]`. The **differential-vs-original oracle is DEFERRED to the kdgame port**
  (no MASCEV04 mesh ships to feed the original DLL — `oracle/DEFERRED-ORACLE.md`; a non-verifying wine
  load-spike already proved the original DLL + deps `LoadLibrary`). Ledger
  `crates/vis_mesh/oracle/portmap.json`; divergences `crates/vis_mesh/oracle/KNOWN_DIVERGENCES.md`;
  recon `crates/vis_mesh/recon/RECON.md`; plan `docs/superpowers/plans/2026-07-23-vis_mesh-port.md`.
- **Progress:** all engine-library work is ported (`mll_fs`, `mll_core`, `Storage`, `muffle`, `vis`,
  `vis_mesh`; `mutual` absorbed) and merged/pushed. `StartUp.exe` is merged/pushed. `kdgame.exe`
  Milestone 1 is merged/pushed at `8948742`; M2 base-texture static level is complete, verified, and
  merged (`93978f9..d870d18`; see the M2 status block above). Next code task = M2.1 lightmaps.

## Run the current native game

```bash
cd /Users/petrpopov/Developer/projects/main/kdr
export PATH="$HOME/.cargo/bin:$PATH"
cargo run -p kdr-game --bin kdr -- -nointro -nofilms -windowed -level h_house
```

The plain native command uses game-root auto-discovery; no `KDR_GAME_DIR` is needed. To run the
complete `pub_logo → mist_logo → intro → MainMenu` path, generate the offline `.h264`, `.ogg`, and
`.fps` sidecars once with:

```bash
tools/transcode_videos.sh /Volumes/T7/Games/ParadiseCrackedRemaster
```

## Definition of "done" for a module (the self-check, run on every lib)

1. `cargo test -p <module>` green (unit + oracle; env-gated real-data tests skip cleanly).
2. Differential oracle confirms behavior vs the original binary (goldens replayed in pure Rust).
3. `tools/check_exports.py <orig.dll> crates/<module>/oracle/portmap.json` → **PASS** (every export
   accounted for **and** every ledger `ours` symbol exists in the source — both sides).
4. `cargo fmt --check` + `cargo clippy --all-targets -- -D warnings` clean.
Details & exact commands: spec §13.

## ✅ `muffle` (audio) — DONE (merged to `main`)

Ported to `crates/muffle/` — the thin exported `Muffle::ISound` façade (`initInstance`/`instance`/
`isInitialized`/`shutInstance`/`emitSound`×2/`createEmitter`×2) over **`cpal`** output + **`symphonia`**
decode (WAV + OGG/Vorbis) + our **thin mixer** (gain/pan/3D-distance-attenuation/fade/loop/themes) + a
hand-written **`.seng` parser**. Pure safe Rust (`#![forbid(unsafe_code)]`), no C deps (iPad-clean). The
gain law is proven from the decompile (`script.volume × api_vol × fade × distance_atten`); the
`SndServices` seam split into a `Backend` trait (prod = cpal) + `FileSource` (prod = `mll_fs`).
**Oracle:** golden `.seng` parse (52 blocks, sabotage + freshness; the 8 fixtures are stored **byte-exact**
via `tests/fixtures/seng/.gitattributes` `* -text` — the repo has `core.autocrlf=input` which would
otherwise normalize their CRLF→LF and break the byte-exact freshness check), WAV sample-exact vs an
independent RIFF parser on 40 real game WAVs, OGG tolerant vs ffmpeg (max diff ~3.6e-7 on 6 real OGGs), behavioral
mixer/voice/kernel suites, end-to-end `sound_api`. 59 tests + 1 ignored (cpal live device);
`check_exports.py` PASS (12/12); `fmt`/`clippy` clean. Ledger `crates/muffle/oracle/portmap.json`;
divergences `crates/muffle/oracle/KNOWN_DIVERGENCES.md`; recon `crates/muffle/recon/RECON.md`; plan
`docs/superpowers/plans/2026-07-23-muffle-audio-port.md`. Deferred (documented): DS3D inverse-rolloff
exact curve, EQ, direct-call/kdgame-driven verification of the variant-string + unexported virtuals.

## ✅ `vis` (the `[Vis.*]` object model) — DONE

Ported to `crates/vis/` (pure safe Rust, `#![forbid(unsafe_code)]`, built on `crates/storage/`). **NOT
a `wgpu`/graphics backend** — that recon-phase assumption was wrong: `vis.dll` imports only stlport +
Storage + `mutual` (`get_rtti_service`) + KERNEL32/MSVCR110, no DirectDraw/D3D/GDI/OpenGL, and every
string is a `[Vis.*]` class tag / channel-type name / option diagnostic. It is literally "Storage,
part 2": the ~13 concrete `Storage::PersistentBase` subclasses whose `store`/`from_slot` fill the
opaque object bodies `storage` keeps as blobs. Rasterization + ray/OBB tracing live in `vis_mesh`.

13 concrete classes (Channel×7 instantiations, Node, Shape, Particles, Material, PolyGroup, AnimTrack,
OptionSet) + 2 abstract bases (ChannelBase, Piece), all typed on Storage's `ReadSlot`/`WriteSlot`. The
one foundational finding: a `PtrJunction` reference in a body is a single little-endian **`u32`
junction id** (null `0xFFFFFFFF`), preserved verbatim (`storage::slot::Ref`), never resolved.
**Oracle:** byte-exact typed `.mllev` round-trip on 32/32 real maps (~362 `[Vis.*]` objects per map's
first repo + all 216 repos of `bar.mllev`) + all-13 synthetic round-trip; `check_exports.py` PASS
(395 exports → 13 classes). Non-empty `[Vis.Shape]` OptionSets (all 5750 of them) round-trip
byte-exact, proving the order-preserving `Vec` model reproduces the original STLport hash wire-order.
Ledger `crates/vis/oracle/portmap.json`; divergences `crates/vis/oracle/KNOWN_DIVERGENCES.md`; recon
`crates/vis/recon/RECON.md`; plan `docs/superpowers/plans/2026-07-23-vis-port.md`. `check_exports.py`
now supports the `mll`, `Storage`, `Muffle`, and `Vis` namespaces.

## ✅ `vis_mesh` (runtime mesh + ray/OBB tracing) — DONE

114 exports; needs `vis` ✅. Ported to `crates/vis_mesh/` (pure safe Rust, `#![forbid(unsafe_code)]`,
built on `crates/vis/` + `crates/storage/` + `crates/mll_core/`). The runtime mesh layer that
**consumes** the serialized `[Vis.*]` geometry objects and turns them into a **posable, ray-traceable**
model: `Mesh` (a MASCEV04 skin) / `MeshPiece` (per-shape traceable triangles + local OBB) / `MeshState`
(a per-bone world-matrix tree + `traceRay`/`traceRayWithGroup`/TraceType) / `MeshStateAnim` (keyframe
playback) + the `MeshMgr`/`AnimMgr` caches. **NOT a renderer** (imports no DDRAW/D3D/GDI): pure math +
data.

**Foundational finding:** `vis_mesh.dll` loads meshes/animations as **MASCEV04 `Storage::Repository`s**
of `[Vis.*]` objects (RECON §3) — the SAME Storage format `crates/storage`+`crates/vis` already
read/write byte-exact — so the loaders are **pure reuse** (`Repository::restore` via `vis::register_all`
+ a typed-object walk), NOT a byte parser. The shipped `.SKIN`(`SKN2`)/`.SKEL` are **kdgame's** raw
formats (0 `.masce` ship); their parsers + the `SKN2→MASCEV04` conversion are deferred to the kdgame
port (note preserved in `recon/SKN2-FORMAT.md`). Trace pipeline: whole-mesh OBB reject → per-bone
invert-to-local → per-piece OBB reject → ray-vs-triangle nearest hit; matrix element order +
`getTransformationPure` compose order recon-pinned (RECON §6/§6b, row-vector).

**Verification:** 40 tests, **fully hermetic** (geometry/mesh/piece/state/anim/mgr unit tests +
synthetic-but-real-format MASCEV04 load/pose/trace round-trips built in-memory with the `vis` crate;
no `.masce` ships to gate on). `check_exports.py` PASS (114 exports → 8 classes; no vis regression).
`fmt`/`clippy` clean. The **differential-vs-original oracle is DEFERRED to the kdgame port**
(`oracle/DEFERRED-ORACLE.md`): tracing the original DLL needs a MASCEV04 mesh, which only exists once
kdgame's `SKN2→MASCEV04` converter is built — an optional non-verifying wine load-spike
(`oracle/harness/direct_call/`) has already proved the original `vis_mesh.dll` + its 5 deps
`LoadLibrary` under wine, de-risking that transport. Ledger `crates/vis_mesh/oracle/portmap.json`;
divergences `crates/vis_mesh/oracle/KNOWN_DIVERGENCES.md`; recon `crates/vis_mesh/recon/RECON.md`; plan
`docs/superpowers/plans/2026-07-23-vis_mesh-port.md`.

Seam: `vis` = geometry **DATA** (serialized object model); `vis_mesh` = the runtime mesh + tracing
built from it; `kdgame` owns the `SKN2→MASCEV04` conversion. **The whole engine data stack
(`mll_fs`→`mll_core`→`Storage`→`vis`→`vis_mesh`, + `muffle`) is now ported** — the remaining work is
the executables (`StartUp.exe` ✅, then `kdgame.exe`).

## ✅ `StartUp.exe` (the launcher) — DONE + MERGED to `main` (`4107a08` + polish `c3cc7e7`, pushed)

First executable ported — the little skinned launcher window (splash art + play/website/options
hotspots + slideshow + tip-of-the-day). The original is a **data-driven** MiST Land "Universal
Launcher" (VS2003 project `LauncherA`) configured for KDR entirely by `Launcher/profile.lsf` + assets;
it links **ZERO engine DLLs** — pure Win32/GDI + ADVAPI32 + WINMM + SHELL32 (so `muffle`/`vis`/etc. are
NOT dependencies). Ported cross-platform (macOS/Linux/Windows) as **two Rust crates**, pure safe Rust:

- **`crates/skin_ui/`** — a **reusable cross-platform skinned shaped-window toolkit** (NOT
  launcher-specific): `raster` (ARGB Canvas + blits), `shape` (polygon `Mask` + hit-test), `tga`
  (uncompressed 24/32bpp), `text` (fontdue + bundled DejaVu Sans + word-wrap), `audio` (`SoundPlayer`
  seam + `CpalSoundPlayer` on cpal+symphonia), `widget` (`Rect`/`Hotspot<A>` state machine/`SlideShow`/
  `TextPanel`), `app` (`SkinnedWindow<A>` deterministic `render()`), `window` (winit + **wgpu** live
  loop + a generic `icon_png` seam). **★ Presents through wgpu with a composite `alpha_mode`** for a
  TRUE transparent shaped window (macOS/Windows/Linux); **softbuffer was dropped** — its macOS backend
  hardcodes `CGImageAlphaInfo::NoneSkipFirst`, ignoring per-pixel alpha, so it painted an opaque black
  box around the skin. Safe Rust except **one** small `#[cfg(target_os="macos")]` `objc2` block that
  sets the Dock icon (the crate's only `unsafe`). This is the project's **first GPU-rendering component**
  (a wgpu seed for `kdgame`'s renderer), and is **earmarked as the shared foundation for a future
  `poweroflawenc`-style in-game journal window** in the `kdgame` port (a second consumer).
- **`crates/startup/`** — the launcher binary (`startup`): `lsf` tokenizer+recursive-descent
  parser+model of the brace-DSL `profile.lsf` (NOT ANTLR), `strres`(CP1251)+`tips` loaders, `gate`
  (install probe + `fs2` single-instance lock), `launch` (URL/exe/alias/close resolution), `reg_export`
  (`.reg` builder), `app` (Profile→`SkinnedWindow` wiring; **random tip-of-the-day + random starting
  picture per launch** + 60s slideshow auto-advance; recon-faithful tip font size — profile
  `font="Arial",90` = 9.0pt ≈ 12px at 96 DPI, from `sub_411CB0`'s `lfHeight = -round(size*0.1*DPI/72)`)
  + `main` (+`--export-reg` flag). Bundles the **launcher icon** (extracted from the exe `.rsrc`, applied
  cross-platform). `#![forbid(unsafe_code)]`.

**★ Recon finding (Phase 0):** the original **never writes the registry** — the `RegSetValueExA`
write wrapper (`sub_41AA70`) is compiled in but **dead (zero callers)**; the launcher only READS
`HKLM\SOFTWARE\MiST land\PowerOfLawMissions` (existence ⇒ installed). So the port has nothing faithful
to write: the install-check is a read-side `InstallProbe` (assume-installed / optional marker) and the
registry stays **clean by default**; an importable `install.reg` is emitted only on the opt-in
`--export-reg` flag.

**Oracle & done-check:** **41 startup + skin_ui tests** (golden parse of the SHIPPED `profile.lsf` to
its exact model; the `build_smoke` headless wiring gate against the real Launcher dir; `skin_ui`
raster/mask/tga/text/widget/compositor units). `cargo test --workspace` green (all crates, no engine
regression); `fmt`/`clippy -D warnings` clean. The **visual-fidelity gate is DEFERRED** (the harness
`tests/visual_gate.rs` is ready + green — it skips with no reference and activates when one is dropped
in; the reference screenshot needs a manual Screen-Recording-permitted wine capture, recipe in
`crates/startup/oracle/CAPTURE.md`) — mirrors the `vis_mesh` deferred-oracle convention. Ledger
`crates/startup/oracle/portmap.json` (NOT export-gated — an exe has no exports; maps recon
target-functions → our Rust symbols → how verified); divergences
`crates/startup/oracle/KNOWN_DIVERGENCES.md`; recon `crates/startup/recon/RECON.md`; READMEs
`crates/startup/README.md` + `crates/skin_ui/README.md`. `kdgame.exe` M1 is merged and pushed;
M2 base-texture static level is complete, verified, and merged (authoritative status above).
