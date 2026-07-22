# KDR Reverse-Engineering — Session Handoff

_Updated: 2026-07-23 (Rust port; **mll_fs + mll_core + Storage ported**; `mutual` absorbed into `Storage`; Storage has a byte-exact `.mllev` ground-truth oracle; next = `muffle` or `vis`)_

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

**`mll_fs` and `mll_core` are COMPLETE** — both ported with a direct-call oracle vs the ORIGINAL DLL.
(`mll_fs` merged to `main`; `mll_core` on branch `feat/mll_core`.)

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

**▶ Next module: `muffle`** (audio; 12 exports; needs `mll_core` ✅ — thin API over `cpal`/`symphonia`)
**or `vis`** (2D/scene graphics; 395 exports; needs `Storage` ✅; big, and it's where the `[Vis.*]`
object field-schemas live that will fill `storage`'s opaque bodies). `muffle` = smaller self-contained
step; `vis` = the dependency-critical path toward `vis_mesh` (aim-bug locus).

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
