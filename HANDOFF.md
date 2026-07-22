# KDR Reverse-Engineering — Session Handoff

_Updated: 2026-07-22 (architecture pivot to Rust; mll_fs read path ported)_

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
- **`mll_fs` — Rust read path** (`crates/mll_fs/`): pak read (ZipCrypto+deflate+CRC), `fs_path`,
  `mask`. Byte-exact oracle **203/203** of `kdr_scripts.pak`. On branch `feat/mll_fs`, **not merged**.
  The C++ first pass was removed (replaced by Rust).

**Repo:** `github.com/petrpopov/kdr` (private). Dir `/Users/petrpopov/Developer/projects/main/kdr`.
`main` clean/pushed; **`feat/mll_fs` holds the Rust mll_fs — not yet merged/pushed.**

---

# ▶ NEXT SESSION

**A) Finish `feat/mll_fs`** (read-path milestone): green + reviewed but not merged. If happy →
`superpowers:finishing-a-development-branch` (merge `main` + push).

**B) Continue `mll_fs` to full coverage** — the plan already sequences it (roadmap in
`docs/superpowers/plans/2026-07-22-mll_fs-rust-workspace-and-read-path.md`):
- **Plan 2** — `hdd_sub_fs` (disk FS; oracle = a real temp dir) + `file_id` (metadata) + `system`
  (mounts / `SubFs` trait) + iterators (`new_iterator`).
- **Plan 3** — `.pak` **write** (`w_open_file`: deflate+encrypt, oracle = round-trip) + `cache` +
  `fs_guider` (each preceded by an idalib recon task — behavior not yet decompiled).
- **Plan 4** — **direct-call oracle harness** (wine drives the ORIGINAL `mll_fs.dll`, thiscall +
  STLport args) → goldens → Rust replay, to pin iteration order / `fs_path`/`mask` edges (open
  questions at the end of `crates/mll_fs/recon/RECON.md`). Then the ledger is 131/131 `done`.

**C) Next module (bottom-up):** `mll_core` or `storage`, same flow. `crates/mll_fs/` is the
**proven Rust module template** (layout, tests, oracle, portmap). Start `git checkout -b feat/<m>`,
recon (idalib), `superpowers:writing-plans`.

## How `mll_fs` read path was done (reuse this recipe)
Recon in `crates/mll_fs/recon/RECON.md`. The winning insight: the `.pak` read path is **standard
ZIP (ZipCrypto + method 0/8 deflate)**, and `Data_unpacked/` is **byte-exact ground truth**, so the
primary oracle needs no VM/Frida/original-DLL — read an entry and byte-compare. Inflate via
`miniz_oxide` (deterministic decode = byte-identical to zlib).

---

# ✅ DONE (context / reference)

## mll_fs — Rust read path (branch `feat/mll_fs`, not merged)
`crates/mll_fs/` — cargo crate, pure safe Rust. Modules: `crc32`, `zipcrypto` (PKWARE), `inflate`
(`miniz_oxide`), `zip_archive` (central-dir parse), `pak` (open/read/exists/size), `fs_path`
(normalization + components), `mask` (DOS mask→regex). **`cargo test` green (9 tests)** incl. the
byte-exact `data_unpacked_oracle` = **203/203** of `kdr_scripts.pak`, sabotage-checked;
`fmt`/`clippy -D warnings` clean. Ledger `oracle/portmap.json` (read-path exports `done`, rest under
`todo_classes` for Plans 2–4). Recon: `recon/RECON.md`. ABI map: `oracle/map/mll_fs.json`.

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
