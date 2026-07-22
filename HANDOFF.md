# KDR Reverse-Engineering — Session Handoff

_Updated: 2026-07-22 (mll_fs reconstructed)_

## TL;DR — where we are
Reverse-engineering the fan remaster **Код Доступа: Рай (Paradise Cracked)**. Goal =
**cross-platform PORT** of the stock ВЗ:ПИ **1.64** engine (functional reimpl à la DevilutionX).
KDR is a **pure data/resource mod** — engine 100% stock 1.64.

**Two tracks per module:** **A (Faithful)** = cleaned reconstruction, Windows-only (mingw),
behavior-identical, verified by the **differential oracle**; **B (Portable)** = derived, cross-platform.

**DONE so far:** `Options/` faithful reconstruction (exe) + the **differential-oracle framework**
(both merged to `main`), and now **`mll_fs/` faithful reconstruction** (DLL — the .pak reader,
on branch `feat/mll_fs`, byte-exact oracle green). Details at the bottom.

**Repo:** `github.com/petrpopov/kdr` (private). Dir `/Users/petrpopov/Developer/projects/main/kdr`.
`main` is clean/pushed; **`feat/mll_fs` holds the mll_fs work — not yet merged/pushed.**

**📖 READ FIRST:** `docs/00-canonical-module-flow.md` — the reusable playbook for any module.

---

# ▶ NEXT SESSION — options (pick one)

**A) Finish `feat/mll_fs`:** the reconstruction is green and reviewed but the branch is **not
merged**. If happy: `superpowers:finishing-a-development-branch` (merge to `main` + push). Optional
follow-ups before/after merge, all documented in `mll_fs/faithful/README.md` "Not yet faithful":
  - **Oracle #2 (direct-call harness)** — the deferred piece. Build `mll_fs/faithful/oracle/harness/
    direct_call/` (mingw exe that `LoadLibrary`s the ORIGINAL `mll_fs.dll` under wine, thiscall,
    STLport `basic_string` args) to runtime-confirm the `fs_path`/`mask`/iteration edges listed at
    the end of `mll_fs/recon/RECON.md`. The read path is already byte-exact verified, so this is
    additive, not blocking. **Main ABI challenge:** thiscall + constructing STLport strings — prefer
    the `fs_path(const char*)` entry (RVA `0x49C0`); map is in `oracle/map/mll_fs.json`.
  - **ABI-exact export table** (so stock `kdgame.exe` could load our DLL) — large, later.
  - **Pak writing** (`w_open_file`, deflate+encrypt); `cache`/`fs_guider`/`hdd_sub_fs` iteration.

**B) Next module (bottom-up):** per `docs/00-canonical-module-flow.md`, the next bottom-tier DLLs
are **`mll_core`** and **`Storage`**. Run the same canonical flow. `mll_fs/faithful/` is now the
**proven template for a DLL module** (copy its layout, CMake presets, oracle structure). Start:
`git checkout -b feat/<module> main`, then `superpowers:writing-plans` grounded in an idalib recon.

## `mll_fs` — how it was done (reuse this recipe)
Full read-path recon in `mll_fs/recon/RECON.md`; plan in
`docs/superpowers/plans/2026-07-22-mll_fs-faithful-reconstruction.md`. The winning insight: the
`.pak` read path is **standard ZIP (ZipCrypto + method 0/8 deflate)**, and `Data_unpacked/` is
**byte-exact ground truth**, so the primary oracle needs no VM/Frida/original-DLL at all — just
read an entry and byte-compare. Inflate via **vendored miniz** (byte-identical decode to zlib), so
the Windows DLL is self-contained (no stlport/boost/zlib runtime dep).

---

# ✅ DONE (context / reference)

## mll_fs faithful reconstruction (branch `feat/mll_fs`, not yet merged)
`mll_fs/faithful/` = the engine's `.pak` reader, reconstructed to a cross-platform C++17 module
(mirrors `Options/faithful/`). `src/core/` (platform-free, native+mingw): `zipcrypto` (PKWARE
cipher), `inflate` (miniz raw-DEFLATE), `zip_archive` (central-dir parse), `pak_reader` (decrypt+
inflate+CRC), `fs_path` (normalization), `mask` (DOS-mask→regex). `src/win32/` = clean C++ VFS
facade → self-contained PE32 `mll_fs.dll`. CMake presets `mac-native-tests` + `win-mingw-*`.
**Verified: 8/8 native ctest green, incl. the byte-exact oracle = 203/203 entries of
`kdr_scripts.pak` identical to `Data_unpacked/` (sabotage-checked).** Code-reviewed (high); oracle
skip-masking + edge fixes applied. Oracle map (stage 1) done; direct-call harness (oracle #2)
deferred (see NEXT SESSION A).

## Options faithful reconstruction (merged)
`Options/faithful/` = finished industry-standard C++ project. `src/core/` platform-free
(config, mod_scan CP1251, video_modes) builds/tests natively on Mac; `src/win32/` Win32 UI layer;
CMake presets (`win-mingw-*`, `mac-native-tests`), `build.sh`. Worked example of the exe/Frida flow.

## Differential-oracle framework (merged)
`call the original, diff outputs`. **Module-local** layout: `Options/faithful/oracle/`
(`map/Options.json`, `harness/`, `README`) + goldens/replay in `Options/faithful/tests/`;
shared at repo root = `tools/ida_dump.py`. 3 stages: **map** (`tools/ida_dump.py` MAP_EMIT →
`<module>/faithful/oracle/map/*.json`) · **capture** (Frida for exe / direct-call for DLL →
committed goldens) · **replay** (native CTest, every build, no VM/Frida). First consumer = Options.
- **Frida spike = GO:** x86 `frida-server` in the Parallels "Windows 11" ARM64 guest, driven
  remotely from Mac `Options/faithful/oracle/.venv-frida` (frida 17.16.3). **Wine on Mac also
  works but is flaky.** Full detail: `Options/faithful/oracle/README.md` + `SPIKE-RESULT.md`,
  memory `kdr-frida-capture-env`.
- Captured original default cfg is **byte-identical to our reimpl** (validates map ABI).
  `oracle_replay_options` green on **33 goldens**; `config_reference` activated with the capture.
- Conventions (see `docs/00-canonical-module-flow.md`): never fabricate goldens; functional
  (schema/type-aware) compare, not byte; tolerate documented platform artifacts via
  `KNOWN_DIVERGENCES.md`, sabotage-checked; defer honestly; CRLF goldens via `.gitattributes`.
- Capture env torn down after merge (re-establish per `Options/faithful/oracle/README.md`).

## Toolchain quick reference (all verified)
- **idalib** (headless): venv `.venv-ida` (py3.10, `idapro`). `import idapro` first →
  `open_database(path, True)` → `ida_auto.auto_wait()` → `ida_hexrays.decompile(ea)`. Always a
  **/tmp copy**. Tools: `tools/ida_dump.py` (decompile by name/addr/xref + MAP_EMIT), `pe_recon.py`.
  **IDA demangles MSVC C++ names** → clean signatures (huge for `mll_fs`).
- **mingw-w64** (brew): `i686-w64-mingw32-g++` (32-bit). `objdump -p` reads PE exports/imports on Mac.
- **wine**: `/Applications/Wine Stable.app/Contents/Resources/wine/bin/wine` — runs Windows exes/DLLs
  on Mac (the direct-call harness runs here — no VM).
- **Parallels "Windows 11"** via `prlctl` (only for Frida capture of exes; not needed for `mll_fs`).
- **Frida**: module-local `<module>/faithful/oracle/.venv-frida` (17.16.3, gitignored) + x86
  `frida-server`. Exe capture only (not needed for `mll_fs` — that uses direct-call).

## Facts & watch-outs
- Original binaries: `/Volumes/T7/Games/ParadiseCrackedRemaster/` (KDR) and
  `/Volumes/T7/Games/PowerOfLawMissions/` (stock 1.64 — identical DLLs).
- Pak password `[removed]*******************`; unpacked → `Data_unpacked/`.
- ❗ Functional reimpl, verify by diffing **OUTPUTS not bytes**. ❗ Never fabricate goldens.
- LSP/clang diagnostics on cross/Win sources are **false positives** (no mingw include paths) —
  the mingw build + ctest + wine are the truth.
- ABI (thiscall/args/STL layout) must be right or goldens are silently garbage — validate against
  `Data_unpacked/` early.

## Memory
engram project `kdr` + memory files in
`~/.claude/projects/-Users-petrpopov-Developer-projects-main-kdr/memory/`
(`kdr-frida-capture-env` is the reusable capture setup). Read `CLAUDE.md` +
`docs/00-canonical-module-flow.md` first.
