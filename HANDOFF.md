# KDR Reverse-Engineering — Session Handoff

_Updated: 2026-07-28. **M2.1 lightmaps is COMPLETE and MERGED to `main`** (merge `2bd2bc1`), followed by a manual play-test that found three defects in completed work — all fixed (`16163a7`, `450723e`, `9f9a76d`) — and six items routed to later milestones. Full verification green with T7 mounted (fmt / clippy `-D warnings` / whole-workspace `cargo test`, 66 suites, incl. the 32-map corpus and byte-exact engine oracles). **Next code task = M2.2 (draw state), then M2.3 (DDS), then M2.4 (roofs, recon-first).** Start from "Next session — start here" below; the plan is written, no re-planning needed._

## Next session — start here

Everything below is decided. Do the recon where a section says "recon-first"; otherwise go
straight to implementation. The canonical per-module playbook is
`docs/00-canonical-module-flow.md`; plans live in `docs/superpowers/plans/`.

**Before anything:** mount the T7 drive, and note that `KDR_GAME_DIR/system.cfg` does not ship —
if a previous session left one behind it may still be disabling lightmaps
(`system.video.lightmaps 0`). Delete it to get default behaviour.

```bash
# full gate (what "green" means here)
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                      # 66 suites

# run a level
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster \
  cargo run -p kdr-game --release -- -nointro -nofilms -windowed -level h_house

# offscreen capture (writes PNGs; no window)
KDR_CAPTURE_DIR=/tmp/kdr_capture \
  cargo test -p kdgame --test level_capture --release -- --nocapture
# aim the camera at something specific:
KDR_CAPTURE_POSE="12.07,36.14,3.14,90,0" KDR_CAPTURE_DIR=/tmp/kdr_capture cargo test ...
```

### M2.2 — draw state (next task, no recon blocker)

Alpha/blend modes, backface culling, z-bias, `trans`, `nonsolid`. The shader parser already
produces per-stage blend data (`crates/kdgame/src/level/shader.rs`); the renderer currently forces
one opaque, two-sided, depth-`Less` pipeline (`crates/kdgame/src/level/gpu.rs`).

Known payoff, observed in the play-test: billboards are currently legible **from behind** because
nothing is culled. Expect alpha-tested foliage/fences and window glass to change too.

Watch out: `PreparedDraw` has no per-draw state today — adding blend/cull means either a pipeline
per state combination (cache them, keyed like the existing format cache) or sorting draws into
opaque and transparent passes. Transparent geometry needs back-to-front ordering, which the current
material-grouped draw list does not provide.

### M2.3 — DDS decoder + texture-resolution fallback

20 texture references across the 32-map corpus resolve to nothing and render as magenta
checkerboard. **They are not missing data.** The shader asks for `textures/art/graffity_1.tga`
while the disk holds `textures/Art/Graffity_1.dds`; a few others differ only by suffix or
subdirectory (`Graffity_1s.tga`, `Signes/signs/Sign_Japan1.tga`).

Scope is small and bounded: 2495 `.tga` against 19 `.dds` in the shipped corpus. Needs a DDS reader
(check which FourCC/DXT variants actually ship before writing one) plus an extension/path fallback
in `crates/kdgame/src/level/assets.rs`. `Assets::drain_missing_texture_diagnostics` already reports
the exact failing paths — use it as the work list and as the completion gate (it should reach zero).

### M2.4 — roofs / per-floor visibility — **RECON-FIRST**

The port draws no roofs at all, so looking at a building shows its unlit interior as black
(play-test items #1 and #2). **The cause is NOT diagnosed — do not assume.**

What is known:
* The original exposed a roof on/off toggle; with roofs off it showed only the ground floor with
  the interior visible from above. So a per-face or per-floor classification must exist.
* `general/basis` faces carry a small enum at byte `+12` whose observed range is `0..=2` across the
  whole corpus — the most likely candidate, but unverified.
* The port already draws **every** basis face unconditionally. If roof geometry were in that
  stream it would already be visible. It is not, which points at a section the port does not read
  (`root/general/floors/*`, the per-floor `transient/floors/*`, or the `unknown_41F5B0` /
  `unknown_41F8A2` indirect consumers listed in `crates/kdgame/recon/LEVEL-FORMAT.md`).

Recon entry points: the level-load order table in `LEVEL-FORMAT.md`, and the roof-toggle UI/config
key in `kdgame.exe` (search the strings and `sub_4908A0`-style config getters the way
`system.video.lightmaps` was found).

**Product decision (user, 2026-07-28):** the original could only show roofs when the camera zoomed
out far enough. That restriction is deliberately NOT reproduced — the port should zoom freely and
display roofs.

### Later M2 (unchanged scope, renumbered)

* **M2.5** — multipass, reflection, `clampmap`, stage ordering, sky/environment backdrop.
* **M2.6** — animated UV, waves, `rgbGen`, `alphaGen`, emissive. (The rotating "Китайский квартал"
  sign belongs here.)
* **M2.7** — mipmaps/filtering/batching/culling, and the pixel-fidelity visual gate that would
  finally verify absolute brightness against the original.

### Traps this codebase has already sprung — do not re-learn them

1. **Two compensating bugs can look correct.** M2 rendered the world mirrored on Y/Z *and* flipped
   texture V; on screen it looked right. Fixing one exposed the other. When a visual looks fine,
   that is not evidence that either half is right — measure against the data.
2. **Prefer a corpus measurement to an eyeball.** Both the quaternion order and the UV origin were
   settled by counting over all 32 maps, not by looking at a render. Throwaway probes under
   `crates/kdgame/examples/` are the cheap way to do this (delete them afterwards).
3. **The MASCEV04 floor repositories are NOT the rendered geometry** — `general/basis` is. They
   hold the same geometry and still decode, but only to feed tracing and the corpus gate.
4. **Shipped data is not always well-formed.** `gigamarket`'s lightmap `size` field is corrupt;
   26 of 32 maps carry non-finite lightmap UVs. Deriving values from structure and recording the
   anomaly beats trusting a header field — and beats rejecting a map the original loads.
5. **`suburbia_night` / `hall_temp` / `lift_temp` render untextured** because their per-level
   `.shader` is absent or has empty material bodies. Data property, not a port defect; do not
   "fix" it.

## TL;DR — where we are
Reverse-engineering the fan remaster **Код Доступа: Рай (Paradise Cracked)**. Goal =
**complete cross-platform PORT** of the stock ВЗ:ПИ **1.64** engine (functional reimpl à la
DevilutionX). KDR is a **pure data/resource mod** — engine 100% stock 1.64.

## M2.1 lightmaps (2026-07-28) — COMPLETE

Branch `feat/kdgame-m2.1-lightmaps`, 6 commits `875d2f6..90a0ddb`. Plan:
`docs/superpowers/plans/2026-07-28-kdgame-m2.1-lightmaps.md`.

**The load-bearing discovery.** The plan's Chunk 1 decision gate asked where the port gets a second
UV set. A per-`[Vis.Shape]` census over the whole corpus answered it decisively: **7324 shapes, every
one owning exactly one `TexCoord2`**. The lightmap UV is not in the geometry M2 rendered at all. It
lives only in `root/general/basis/dat` — the 44-byte 2-UV stream the ORIGINAL renders from (load
step 7, `sub_418890`). With the user's approval the milestone widened to include that reader.

**What shipped:**
1. `crates/kdgame/src/level/basis.rs` — the `general/basis` reader. Decompiled the three header
   helpers to pin the layout: name table, **20-byte** on-disk face records (`sub_4182C0` reads 5
   dwords and sets the 6th in-memory dword to `-1`, so the stride is 20, not the 24 `sub_419C30`
   reserves), then 44-byte vertices carrying both UV sets. Verified on all 32 maps.
2. `crates/kdgame/src/level/lightmap.rs` — the 1024×1024×24bpp atlas, RGB→RGBA.
3. `crates/kdgame/src/level/lightmap.wgsl` + a second pipeline — `base × light × 2` in **gamma
   space**, config-gated, falling back to the untouched M2 base-only pipeline.
4. `crates/kdgame/tests/level_capture.rs` — offscreen real-level render capture (`KDR_CAPTURE_DIR`
   dumps PNGs) used for the visual gate.

**Two engine-level bugs found:**
- **Quaternion component order** (`crates/vis/src/algebra.rs`). The stream stores `(w,x,y,z)`; the
  port read `(x,y,z,w)`. All 3162 shipped nodes carry `1,0,0,0`, which that misreading turns into a
  180° rotation about X on every mesh — so M2 had been rendering the world mirrored on Y and Z. It
  hid because floors and objects mirrored together. Proof: the floor repositories' RAW vertices
  match `general/basis` exactly, so their rest rotation must be the identity. The byte-exact
  `.mllev` oracle still passes (read/write reordered symmetrically).
- **`gigamarket`'s lightmap `size` field** is `0x17300000` where `0x00300000` is correct, with a
  correct payload. `sub_41E040` sizes its buffer from width/height/bpp but reads `size` bytes into
  it → the STOCK engine reads toward 389 MB into a 3 MB allocation. A concrete candidate for the
  project's unexplained crashes. Written up in `crates/kdgame/recon/LEVEL-FORMAT.md`.

**Gamma vs linear.** The multiply must run on gamma-encoded values, matching the original's
fixed-function 8-bit DirectDraw blend. Under the 2× overbright a lightmap texel of 128 is NEUTRAL,
which only holds in gamma space; a first pass multiplying linearized samples rendered every level
near-black. Pinned by test.

**Not verified:** absolute brightness against the original (no pixel oracle yet — M2.7).

### Post-merge manual play-test (2026-07-28)

The user drove `h_house` and `china_town` natively and reported nine observations. Three were
defects in already-completed work and were fixed on `main`; the rest are routed to later
milestones. Full triage table: `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.

**Fixed:**
- `16163a7` — **file UV V origin is TOP-left; the port was flipping V.** Every sign and billboard
  rendered upside down. This is the second half of the compensating-error pair: M2 looked right
  only because it *also* rendered the world mirrored on Z. Settled by counting, over all
  near-vertical faces in three maps, whether the vertex higher in the world carries the higher or
  lower file V — 5135 vs 80 on `h_house`, and every container (basis UV0, basis UV1, MASCEV04
  floors, shared props) agrees. Confirmed visually afterwards: the "МЕДИКА КОРТ" billboard and the
  level-exit signs now read correctly.
- `450723e` — resizing the window aborted the process. The device used
  `Limits::downlevel_defaults()`, whose 2048 texture ceiling is smaller than a HiDPI window, and
  `Surface::configure` fails validation inside a non-unwinding callback.
- `9f9a76d` — Escape now releases the mouse before leaving the level; previously the only key that
  freed the pointer also discarded the level.

## M2 current status (2026-07-28) — COMPLETE, base texture

**Status: base-texture static-level M2 complete + verified + merged into `main`** (18 commits
`93978f9..d870d18`). An independent code review + full real-data re-run (T7 mounted) confirmed the work
is faithful to the plan and regression-free: the storage/vis/vis_mesh "fallible decode" refactor touches
only the READ path (write/serialization byte-identical; byte-exact `.mllev` oracles still pass on all 32
maps). Two robustness gaps (missing/short TexCoord2 channel, unrecognised object leaf) were hardened to
skip-with-fallback in `d870d18`. fmt / clippy `-D warnings` / whole-workspace `cargo test` all green.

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

### Remaining base-M2 closure gates

1. Run fresh `cargo test --workspace`, workspace `cargo fmt --check`, and workspace clippy.
2. Manually verify interactive camera, resize, and Escape (automated/headless coverage exists only).
3. Finish Task 12 documentation/review/branch integration, including the stale follow-ups:
   `crates/kdgame/README.md`, `NEXT-SESSION-KICKOFF.md`, the master-roadmap spec, and
   `KNOWN_DIVERGENCES`/reference metrics after the corrected placements.
4. Keep the original trace blocked rather than substituting synthetic evidence; retry it only after the
   original reaches the loader.

### Follow-on M2 fidelity order (after base closure)

> Superseded by "Next session — start here" at the top of this file; kept for context.
> Renumbered 2026-07-28 when the play-test added DDS and roofs.

1. **M2.1:** lightmaps / base×light — **COMPLETE**, merged `2bd2bc1`.
2. **M2.2:** alpha/blend/depth/cull/z-bias/`trans`/`nonsolid`.
3. **M2.3:** DDS decoder + texture-resolution fallback. *(new)*
4. **M2.4:** roofs / per-floor visibility — recon-first. *(new)*
5. **M2.5:** multipass, reflection, `clampmap`, stage ordering, and sky.
6. **M2.6:** animated UV, waves, `rgbGen`, `alphaGen`, and emissive.
7. **M2.7:** mipmaps/filtering/batching/culling and a pixel visual gate.

**M3+ (not M2):** long-tail runtime objects/entities, SKN2/animation, ACT/grid/combat, and the other
runtime gameplay systems.

Run a native static level without setting `KDR_GAME_DIR` (game-root auto-discovery):

```bash
cargo run -p kdr-game --bin kdr -- -nointro -nofilms -windowed -level h_house
```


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
`main` clean/pushed with everything (Options C++ + the full Rust engine stack: mll_fs, mll_core,
Storage, muffle, `vis`, `vis_mesh` + the `StartUp.exe` launcher: `skin_ui`+`startup` + `kdgame`
Milestone 1). Current `main` = merge `8948742` (`kdgame` M1), pushed to origin. Branches
`feat/startup`, `fix/skin_ui-wgpu-transparent-window`, and `feat/kdgame` are merged & pushed
(kept on origin).

---

# ▶ NEXT SESSION

**📋 Master plan & current position: `docs/current.md`** — the full component inventory (13 DLLs +
3 exe), the port/replace decisions, the dependency graph, and the bottom-up tier order. Start there.

**`mll_fs`, `mll_core`, and `Storage` are COMPLETE and merged to `main`** (each with an oracle vs the
original: mll_fs/mll_core direct-call under wine; Storage byte-exact vs real `.mllev`). **`muffle` is
COMPLETE and merged to `main`** (merge commit `4c3bd18`; summary below). **All 6 engine DLLs are done;
`StartUp.exe` (first executable) is DONE + MERGED to `main` + PUSHED too** (merge `c3cc7e7` — below).
**`kdgame.exe` M1 boot→films→MainMenu is DONE + MERGED + PUSHED** (merge `8948742`).
**M2 base static-level implementation is complete / closure pending** on `codex/kdgame-m2-level-renderer`;
see the authoritative M2 block above for exact remaining work and follow-on fidelity order.

### Run the current native build

```bash
cd /Users/petrpopov/Developer/projects/main/kdr
export PATH="$HOME/.cargo/bin:$PATH"
cargo run -p kdr-game --bin kdr -- -nointro -nofilms -windowed -level h_house
```

The plain native command uses game-root auto-discovery; it needs no `KDR_GAME_DIR`. For the
offline-transcoded intro queue, create the `.h264`/`.ogg`/`.fps` sidecars with
`tools/transcode_videos.sh /Volumes/T7/Games/ParadiseCrackedRemaster`.

### ✅ `StartUp.exe` (launcher) DONE — merged to `main` (`4107a08` + polish `c3cc7e7`, pushed)
The KDR launcher, ported cross-platform as **two pure-safe-Rust crates**. The original is a
**data-driven** MiST Land "Universal Launcher" (VS2003 project `LauncherA`) configured for KDR entirely
by `Launcher/profile.lsf` + assets; it links **ZERO engine DLLs** (pure Win32/GDI + ADVAPI32 + WINMM +
SHELL32) — so it does NOT depend on `muffle`/`vis`/etc.
- **`crates/skin_ui/`** — a **reusable cross-platform skinned shaped-window toolkit** (winit + **wgpu**),
  deliberately generic (knows nothing about launchers/`profile.lsf`): `raster` (ARGB Canvas+blits),
  `shape` (polygon `Mask`+hit-test), `tga`, `text` (fontdue + bundled DejaVu Sans), `audio`
  (`SoundPlayer` seam + `CpalSoundPlayer`), `widget` (`Hotspot<A>` state machine + `SlideShow` +
  `TextPanel`), `app` (`SkinnedWindow<A>` deterministic `render()`), `window` (live loop + a generic
  `icon_png` seam). **★ Presents through wgpu (composite `alpha_mode`) for a TRUE transparent
  shaped window** on macOS/Windows/Linux — **softbuffer was dropped** (its macOS backend hardcodes
  `NoneSkipFirst` → ignores per-pixel alpha → an opaque black box around the skin). Safe Rust except
  **one** small `#[cfg(macos)]` `objc2` block that sets the Dock icon (the only `unsafe` in the crate).
  **★ Earmarked as the foundation for a future `poweroflawenc`-style in-game journal window** in the
  `kdgame` port (its intended second consumer) — and as the project's **first GPU-rendering component**,
  a seed for `kdgame`'s renderer. 20 tests.
- **`crates/startup/`** — the `startup` launcher binary (`#![forbid(unsafe_code)]`): `lsf`
  tokenizer+recursive-descent parser+model of the brace-DSL `profile.lsf` (NOT ANTLR), `strres`/`tips`
  (CP1251), `gate` (install probe + `fs2` single-instance lock), `launch` (URL/exe/alias/close),
  `reg_export` (`.reg`), `app` (Profile→`SkinnedWindow`; **random tip-of-the-day + random starting
  picture per launch**, recon-faithful tip font size = profile `90` = 9pt ≈ 12px) + `main`
  (+`--export-reg`). Bundles the **launcher icon** (extracted from the exe `.rsrc`) applied
  cross-platform (macOS Dock + Windows/Linux window). 21 tests.
- **★ Recon finding:** the original **never writes the registry** (the `RegSetValueExA` write wrapper
  `sub_41AA70` is dead — zero callers); it only READS `HKLM\SOFTWARE\MiST land\PowerOfLawMissions`
  (existence ⇒ installed). So the port writes nothing by default; the install-check is a read-side
  `InstallProbe`, and an importable `install.reg` is emitted only on the opt-in `--export-reg` flag.
- **Oracle & done-check:** golden parse of the SHIPPED `profile.lsf` to its exact model
  (`tests/lsf_golden.rs`) + a `build_smoke` headless wiring gate against the real Launcher dir +
  `skin_ui` unit suites; `cargo test --workspace` green (no engine regression), `fmt`/`clippy -D
  warnings` clean. The **visual-fidelity gate is DEFERRED** (`tests/visual_gate.rs` ready + green —
  skips with no reference, activates when one lands; the reference screenshot needs a manual
  Screen-Recording-permitted wine capture, recipe `crates/startup/oracle/CAPTURE.md`) — mirrors the
  `vis_mesh` deferred-oracle convention. Ledger `crates/startup/oracle/portmap.json` (NOT export-gated —
  an exe has no exports; maps recon target-functions → Rust symbols → verification); divergences
  `crates/startup/oracle/KNOWN_DIVERGENCES.md`; recon `crates/startup/recon/RECON.md`; READMEs
  `crates/startup/README.md` + `crates/skin_ui/README.md`.

### ✅ `vis_mesh` DONE (merged to `main`, merge `e36c04a`, pushed)
Ported to `crates/vis_mesh/` (pure safe Rust, `#![forbid(unsafe_code)]`, built on `crates/vis/` +
`crates/storage/` + `crates/mll_core/`). The **runtime mesh + ray/OBB tracing layer** that consumes the
serialized `[Vis.*]` geometry objects and turns them into a **posable, ray-traceable** model —
**NOT a renderer** (imports no DDRAW/D3D/GDI): pure math + data.
- **The classes:** `Mesh` (a MASCEV04 skin) · `MeshPiece` (per-shape triangles + local OBB +
  material-gated trace) · `MeshState` (a per-bone world-matrix tree + world OBB;
  `traceRay`/`traceRayWithGroup`/TraceType; whole-mesh reject → bone-local invert → piece OBB reject →
  ray-vs-triangle nearest hit) · `MeshStateAnim` (keyframe playback; **faithful stale world OBB** — no
  `calc_obb` after an anim tick) · `MeshMgr`/`AnimMgr` (owned caches behind a `MeshSource` file seam).
  geometry primitives (`Ray3`/`Obb3` + ray-vs-OBB slab + ray-vs-triangle + 4×4 mul/inverse/transform)
  reuse `vis::algebra`; matrix element order + `getTransformationPure` compose order are **recon-pinned**
  (RECON §6/§6b, row-vector convention — `pre_rotate·R·pre_translate·T·post_transform`).
- **★ Foundational finding (the seam):** `vis_mesh.dll` loads meshes/animations as **MASCEV04
  `Storage::Repository`s** of `[Vis.*]` objects (RECON §3) — the SAME Storage format
  `crates/storage`+`crates/vis` already read/write byte-exact — so the mesh/anim loaders are **pure
  reuse** (`Repository::restore` via `vis::register_all` + a typed-object walk:
  `Mesh::from_masce`/`MeshAnim::from_masce`), NOT a bespoke byte parser. The shipped
  `.SKIN`(`SKN2`)/`.SKEL` are **kdgame's** raw formats (`Data_unpacked/` = 0 `.masce`, 614 `.SKIN`;
  `vis_mesh.dll` has no `SKN2` string), so their parsers **and the `SKN2→MASCEV04` conversion belong to
  the future `kdgame` port**. The SKN2 note is preserved (git, header-annotated as kdgame's) in
  `crates/vis_mesh/recon/SKN2-FORMAT.md`.
- **Oracle & done-check:** **40 tests, fully hermetic** (geometry/mesh/piece/state/anim/mgr unit tests +
  synthetic-but-real-format MASCEV04 load/pose/trace round-trips built in-memory with the `vis` crate;
  no `.masce` ships to gate on). `check_exports.py` **PASS (114 exports → 8 classes)**, no regression on
  vis/Storage/muffle/mll_fs/mll_core; `cargo test -p vis_mesh`/`-p vis`/`-p storage` green; `fmt`/`clippy`
  clean. The **differential-vs-original oracle is DEFERRED to the `kdgame` port**
  (`crates/vis_mesh/oracle/DEFERRED-ORACLE.md`): tracing the original DLL needs a MASCEV04 mesh, which
  only exists once kdgame's `SKN2→MASCEV04` converter is built — an optional **non-verifying wine
  load-spike** (`oracle/harness/direct_call/`) has already proved the original `vis_mesh.dll` + its 5
  deps `LoadLibrary` under wine-11.0 (`MeshMgr::instance` resolved+called, no crash), de-risking that
  transport. Ledger `crates/vis_mesh/oracle/portmap.json`; ABI map `oracle/map/VisMesh.json`;
  divergences `oracle/KNOWN_DIVERGENCES.md`; README `crates/vis_mesh/README.md`; recon
  `crates/vis_mesh/recon/RECON.md`; plan `docs/superpowers/plans/2026-07-23-vis_mesh-port.md`.
- **Seam recap:** `vis` = geometry **DATA** (serialized object model); `vis_mesh` = the runtime mesh +
  tracing built from it; `kdgame` owns the `SKN2→MASCEV04` conversion. **The whole engine data stack
  (`mll_fs`→`mll_core`→`Storage`→`vis`→`vis_mesh`, + `muffle`) is now ported** — the remaining work is
  the executables (`StartUp.exe`, then `kdgame.exe`).

### ✅ `vis` DONE (merged to `main`, merge `0029a8b`, pushed)
Ported to `crates/vis/` (pure safe Rust, `#![forbid(unsafe_code)]`, on `crates/storage/`). **NOT a
graphics renderer** — it is the **serializable `[Vis.*]` scene/geometry object model on `Storage`**
("Storage part 2"): the 13 concrete `PersistentBase` subclasses (`Node`, `Shape`, `Particles`,
`Material`, `PolyGroup`, `AnimTrack`, 7× `Channel<T>`, embedded `OptionSet`) + 2 abstract bases
(`Piece`, `ChannelBase`) whose bodies fill Storage's opaque `RawPersistent` blobs in real `.mllev`.
`vis.dll` imports ONLY `Storage`+`mutual`+stlport+CRT — no DDRAW/D3D/mll_core/mll_fs (the old
"backend → wgpu" framing was wrong; rasterization + ray/OBB tracing are `vis_mesh`/kdgame).
- **The seam:** `vis` = geometry **DATA** (the serialized object model); `vis_mesh` = the runtime mesh
  + `traceRay`/OBB tracing (the aim-bug locus) built from these `vis` objects. `vis_mesh` is next.
- **Foundational finding (baked in):** a reference (`PtrJunction`) in an object body is a single
  little-endian **`u32` junction id, null `0xFFFFFFFF`** (solved from 3098 real `[Vis.*]` bodies +
  Storage slot decompile — Storage had left bodies opaque; exposed as `storage::slot::Ref`,
  oracle-validated). `OptionSet` = order-preserving `Vec<(name, value)>`, byte-exact by construction —
  **empirically confirmed on all 5750 non-empty `[Vis.Shape]` OptionSets** in the shipped maps (it
  reproduces the original STLport hash wire-order); Node/Material OptionSets + every `Material.body`
  are empty. `AnimTrack` version = `{0,1}` (globals `0x10025050/54`). Type-table order = alphabetical
  (`register_all` in alpha order reproduces every shipped repo's type table).
- **Oracle & done-check:** byte-exact typed `.mllev` round-trip on **32/32** real maps (~362 `[Vis.*]`
  objects per map's first repo + all 216 repos of `bar.mllev`) via the typed factories + all-13
  synthetic round-trip (`crates/vis/tests/mllev_vis_oracle.rs` + `synthetic_roundtrip.rs`);
  `check_exports.py` **PASS (395 exports → 13 classes)**; `cargo test -p vis`/`-p storage` green;
  `fmt`/`clippy` clean. Ledger `crates/vis/oracle/portmap.json`; ABI map `oracle/map/Vis.json`;
  divergences `oracle/KNOWN_DIVERGENCES.md`; README `crates/vis/README.md`; recon
  `crates/vis/recon/RECON.md`; plan `docs/superpowers/plans/2026-07-23-vis-port.md`.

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

**▶ CURRENT: M2 base-texture static level is COMPLETE, verified, and merged into `main`.**
Next code task = **M2.1 lightmaps**. M2 added static-level loading + base-texture rendering (32-map
corpus verified). The authoritative M2 block near the top lists the remaining M2.1–M2.5 fidelity order.
`StartUp.exe` is ✅ done; all engine modules + the launcher are ported.
(The full kdgame port still owns later gameplay/rendering work and `ijl10`/`BINKW32` replacement.)
**All 7 engine modules + the launcher are now ported**
(`mll_fs`, `mll_core`, `Storage`, `muffle`, `vis`, `vis_mesh`; `mutual` absorbed; `StartUp.exe` =
`skin_ui`+`startup`). The remaining `kdgame` milestones still own the
`SKN2→MASCEV04` skin/skel conversion (`crates/vis_mesh/recon/SKN2-FORMAT.md`) that will finally UNBLOCK
`vis_mesh`'s **deferred** differential oracle (`crates/vis_mesh/oracle/DEFERRED-ORACLE.md`: feed the
converter's MASCEV04 bytes to BOTH the original `vis_mesh.dll` under wine — the load-spike proved the
transport — and our `Mesh::from_masce`, then diff `traceRay`/`traceRayWithGroup`). Recipe = the same
per-module flow (create a new M2 feature branch, idalib recon via `tools/ida_dump.py`,
`superpowers:writing-plans`, `docs/00-canonical-module-flow.md`; exe ⇒ **Frida** transport).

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
