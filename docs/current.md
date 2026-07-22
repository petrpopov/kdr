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
| `mll_core` | 114K | 110 | core utils + `mll::io` streams + `mll::debug` (crash/report/log/profiler) | PORT | ⬜ todo |
| `mutual` | 22K | 23 | RTTI/`class_info` + `MlResourceMgr` (reflection & resource registry) | PORT | ⬜ todo |
| `Storage` | 121K | 58 | serialization container (`Storage` + `mll::io`) | PORT | ⬜ todo |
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

## Dependency graph (engine DLLs) → bottom-up port order

```
mll_fs   (no engine deps)                 ✅ done
mll_core (no engine deps)                 ── leaf, portable now
mutual   (no engine deps)                 ── leaf, portable now
Storage  → mutual
muffle   → mll_core
vis      → Storage, mutual
vis_mesh → mll_fs, Storage, mutual, vis
kdgame   → everything
```

**Tiers (simple → complex, dependency-correct):**
0. `mll_fs` ✅ · **`mutual`** · **`mll_core`**   ← leaves, buildable immediately
1. `Storage` (needs mutual) · `muffle` (needs mll_core)
2. `vis` (needs Storage, mutual)
3. `vis_mesh` (needs vis + …)
4. `StartUp.exe`, then `kdgame.exe` (wires everything; +ffmpeg/jpeg)

## Current position

- **Done:** `mll_fs` (full port + full direct-call oracle), the differential-oracle framework,
  `Options.exe` (C++), the RE toolchain (idalib recon, wine direct-call harness, `tools/check_exports.py`).
- **Progress:** 1 of 7 engine modules ported. Next tier: the two leaves `mutual` / `mll_core`.

## Definition of "done" for a module (the self-check, run on every lib)

1. `cargo test -p <module>` green (unit + oracle; env-gated real-data tests skip cleanly).
2. Differential oracle confirms behavior vs the original binary (goldens replayed in pure Rust).
3. `tools/check_exports.py <orig.dll> crates/<module>/oracle/portmap.json` → **PASS** (every export
   accounted for **and** every ledger `ours` symbol exists in the source — both sides).
4. `cargo fmt --check` + `cargo clippy --all-targets -- -D warnings` clean.
Details & exact commands: spec §13.

## ▶ Next up (recommended)

**`mutual`** — the smallest module (23 exports, no engine deps) and a prerequisite for `Storage`/`vis`.
Much of it (the RTTI/`class_info` reflection service) is likely **subsumed** by Rust's own type
system; the real work is `MlResourceMgr`'s observable behavior. A fast, high-leverage next step.

Alternative leaf: **`mll_core`** (110 exports) if we'd rather build the foundational `utils`/`io`/
`debug` layer first (unblocks `muffle`). Both are portable right now; do `mutual` first for a quick
win, then `mll_core`.

Recipe: `git checkout -b feat/<module>`, recon with idalib (`tools/ida_dump.py`), `superpowers:writing-plans`,
follow `00-canonical-module-flow.md`, reuse `crates/mll_fs/` (layout, tests, oracle, portmap, the
STLport-capable direct-call harness) as the template.
