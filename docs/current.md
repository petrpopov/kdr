# KDR Port — Master Plan & Current Position

_Last updated: 2026-07-23. Living document: the single place that answers "what are we porting, in
what order, and where are we now?" Authoritative design: `superpowers/specs/2026-07-22-full-port-rust-architecture-and-mll_fs.md`;
canonical per-module flow: `00-canonical-module-flow.md`._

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
| `muffle` | 394K | 12 | audio (DirectSound + winmm + `.ogg`) | PORT (thin API; backend → `cpal`/`symphonia`) | ⬜ todo |
| `vis` | 158K | 395 | 2D/scene graphics layer | PORT (backend → `wgpu`) | ⬜ todo |
| `vis_mesh` | 152K | 114 | 3D mesh / ray-vs-OBB (**aim-bug locus**) | PORT | ⬜ todo |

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
| `StartUp.exe` | launcher | PORT | ⬜ todo |
| `kdgame.exe` | the engine host itself | PORT (last; wires all modules; owns `ijl10`/`BINKW32`) | ⬜ todo (final step) |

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
Storage  → (mutual role folded in here)
muffle   → mll_core
vis      → Storage, (mutual role)
vis_mesh → mll_fs, Storage, (mutual role), vis
kdgame   → everything
```

**Tiers (simple → complex, dependency-correct):**
0. `mll_fs` ✅ · `mll_core` ✅   ← leaves, done. `mutual` ✅ absorbed into `storage`.
1. `Storage` ✅ (absorbed the `mutual`/RTTI role) · `muffle` (needs mll_core ✅ — now unblocked) ← **next**
2. `vis` (needs Storage ✅)
3. `vis_mesh` (needs vis + …)
4. `StartUp.exe`, then `kdgame.exe` (wires everything; +ffmpeg/jpeg)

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
- **Progress:** 3 of 7 engine modules ported (`mll_fs`, `mll_core`, `Storage`); `mutual` absorbed.

## Definition of "done" for a module (the self-check, run on every lib)

1. `cargo test -p <module>` green (unit + oracle; env-gated real-data tests skip cleanly).
2. Differential oracle confirms behavior vs the original binary (goldens replayed in pure Rust).
3. `tools/check_exports.py <orig.dll> crates/<module>/oracle/portmap.json` → **PASS** (every export
   accounted for **and** every ledger `ours` symbol exists in the source — both sides).
4. `cargo fmt --check` + `cargo clippy --all-targets -- -D warnings` clean.
Details & exact commands: spec §13.

## ▶ Next up (recommended)

**`muffle`** (394K, 12 exports) — audio (DirectSound + winmm + `.ogg`). Tier 1, needs only
`mll_core` ✅ (now unblocked). A thin API over a modern backend (`cpal`/`symphonia`); small export
surface. OR **`vis`** (158K, 395 exports) — the 2D/scene graphics layer, now unblocked (needs
`Storage` ✅); much larger, and it's where the `[Vis.*]` object field-schemas live (which will fill
in `storage`'s opaque object bodies). `muffle` is the smaller, self-contained next step; `vis` is
the bigger dependency-critical path toward `vis_mesh` (the aim-bug locus).

Recipe: `git checkout -b feat/<module>`, recon with idalib (`tools/ida_dump.py`), `superpowers:writing-plans`,
follow `00-canonical-module-flow.md`, reuse `crates/storage/` or `crates/mll_fs/` (layout, tests, oracle,
portmap) as the template. `check_exports.py` now supports the `mll` and `Storage` namespaces.
