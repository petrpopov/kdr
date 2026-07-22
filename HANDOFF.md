# KDR Reverse-Engineering — Session Handoff

_Updated: 2026-07-22 (architecture pivot to Rust; **mll_fs fully ported — all classes**)_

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
- **`mll_fs` — FULLY ported** (`crates/mll_fs/`, **all classes**): pak read (ZipCrypto+deflate+CRC),
  `fs_path`, `mask`, `SubFs` trait, `hdd_sub_fs` (disk), `zip_sub_fs` (read-only `SubFs`), `file_id`,
  `system`, `cache`, `fs_guider`, iterators. **14 test suites green** incl. byte-exact oracle
  **203/203** + **direct-call oracle** (our `FsPath` vs the ORIGINAL `mll_fs.dll` under wine, 14
  goldens). **Merged to `main` + pushed** (`94d7bd1`). The C++ first pass was removed.

**Repo:** `github.com/petrpopov/kdr` (private). Dir `/Users/petrpopov/Developer/projects/main/kdr`.
`main` clean/pushed with everything (Options C++ + mll_fs Rust + workspace).

---

# ▶ NEXT SESSION (chosen by the user)

**⭐ A) Full direct-call oracle for `mll_fs` — the plan is written and self-contained:**
`docs/superpowers/plans/2026-07-23-mll_fs-direct-call-oracle-full.md`. Extend the working harness to
**construct STLport `basic_string` args** (ctor exported by `stlport.dll` @ RVA `0x6F40`, takes
`const char* + const allocator&`; allocator is empty → pass a dummy ptr; read results via `c_str`
@ `0x8DD0`) so it can drive the ORIGINAL DLL's **object methods** and capture **exact goldens** for
`mask_regex::is_valid` (match), `zip_sub_fs`/`hdd_sub_fs` `file_exists/size/is_dir/date`, and
(optionally) iteration order. This **resolves the `date()` question exactly** and confirms the whole
observable surface value-for-value vs the original — the principled completion of the oracle. All
method RVAs + mangled names are in the plan (no re-recon needed). Do it on `feat/mll_fs-oracle-full`.

**B) Or next module (bottom-up):** `mll_core` or `storage`, same flow. `crates/mll_fs/` is the
**proven Rust module template** (layout, tests, oracle, portmap, direct-call harness). Start
`git checkout -b feat/<m>`, recon (idalib), `superpowers:writing-plans`.

## How `mll_fs` was done (reuse this recipe)
Recon in `crates/mll_fs/recon/RECON.md`. Insights: the `.pak` read path is **standard ZIP
(ZipCrypto + method 0/8 deflate)** and `Data_unpacked/` is **byte-exact ground truth** → primary
oracle needs no VM/original-DLL. `.pak` is **read-only** (`zip_sub_fs` writes throw). The
**direct-call oracle works**: a mingw harness `LoadLibrary`s the original `mll_fs.dll` under wine and
calls `fs_path(const char*)` (thiscall), reading the normalized STLport string back at object
offset 0 (`[begin][end]`) — used to confirm `fs_path` vs the original (14 goldens, pure-Rust replay).

---

# ✅ DONE (context / reference)

## mll_fs — FULLY ported (merged to `main`)
`crates/mll_fs/` — cargo crate, pure safe Rust (`#![forbid(unsafe_code)]`). **All classes:**
`crc32`, `zipcrypto` (PKWARE), `inflate` (`miniz_oxide`), `zip_archive`, `pak` (read; +read-only
`SubFs` w/ CI lookup + central-dir iteration), `fs_path`, `mask`, `SubFs` trait, `hdd_sub_fs` (disk
+ iterator), `file_id`, `system` (mounts/resolve/iterate), `cache`, `fs_guider`. **`cargo test`
green (14 suites)**: byte-exact `data_unpacked_oracle` **203/203** (sabotage-checked) · `hdd`
(real temp-dir) · `system`/`cache`/`file_id` (behavioral) · **`direct_call_replay`** (our `FsPath`
vs the ORIGINAL `mll_fs.dll`, 14 goldens). `fmt`/`clippy -D warnings` clean. Ledger
`oracle/portmap.json` (per-class status + caveats). Direct-call harness: `oracle/harness/direct_call/`.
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
