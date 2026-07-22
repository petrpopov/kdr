# KDR Reverse-Engineering — Session Handoff

_Updated: 2026-07-22_

## TL;DR — where we are
Reverse-engineering the fan remaster **Код Доступа: Рай (Paradise Cracked)**. Goal =
**cross-platform PORT** of the stock ВЗ:ПИ **1.64** engine (functional reimpl à la DevilutionX).
KDR is a **pure data/resource mod** — engine 100% stock 1.64.

**Two tracks per module:** **A (Faithful)** = cleaned reconstruction, Windows-only (mingw),
behavior-identical, verified by the **differential oracle**; **B (Portable)** = derived, cross-platform.

**DONE so far:** `Options/` faithful reconstruction (exe) + the **differential-oracle framework**
(map→capture→replay), both merged to `main` and pushed. Details at the bottom.

**Repo:** `github.com/petrpopov/kdr` (private). Dir `/Users/petrpopov/Developer/projects/main/kdr`,
branch `main`, clean, pushed.

**📖 READ FIRST:** `docs/00-canonical-module-flow.md` — the reusable playbook for any module.
This handoff is that playbook instantiated for `mll_fs`.

---

# ▶ NEXT SESSION — `mll_fs` end-to-end (IDA → project → tests), one pass

**Goal:** reconstruct `mll_fs.dll` fully per the canonical flow: recon → Track-A reconstruction
(`mll_fs/faithful/`, `src/core/` + tests) → mingw build → **differential oracle (DLL → direct-call,
likely NO Frida)** → finish. It's the **pilot for the DLL transport** and has byte-exact ground truth.

Do it on a feature branch (`git checkout -b feat/mll_fs` from `main`). Consider writing a short
plan first (`superpowers:writing-plans`) then executing subagent-driven, like the oracle framework.

## What `mll_fs` is (recon seeds — already gathered, no IDA needed yet)
`mll_fs.dll` (119 KB) = the engine's **virtual filesystem / .pak reader**. Self-contained.
- **Imports (deps the harness needs beside it):** `stlport.dll`, `boost_regex.dll`, `zlib.dll`,
  `MSVCR110.dll`, KERNEL32, USER32. (No `mll_core` — clean, isolated. Grab the 3 non-system DLLs
  from the game root; msvcr110 is redistributable.)
- **132 exports, C++ (MSVC-mangled), namespace `mll::fs::`.** IDA demangles them to clean C++
  signatures for free. Key classes seen in the export table:
  - `mll::fs::system` — top-level VFS (mounts sub-filesystems).
  - `mll::fs::hdd_sub_fs` (+`_iter`) — plain disk FS.
  - **`mll::fs::zip_sub_fs` (+`_iter`)** — a mounted `.pak`. Ctor takes **two `_STL::basic_string`**
    → almost certainly **(zip path, password)**.
  - **`ml_encrypted_zip::zip_file`** — the ZipCrypto layer (the pak password lives here at runtime).
  - `mll::fs::mask_regex` — file-mask globbing (uses `boost_regex`).
  - `mll::fs::fs_path` — path type; **has a `const char*` ctor** (`??0fs_path@fs@mll@@QAE@PBD@Z`) —
    useful to avoid constructing STL strings for paths.
  - `file_id`, `entry`, `cache`, `fs_guider`, iterators. Files are surfaced as STLport
    `basic_istream` (read via `istream::read`).
- **Pak password:** `[removed]*******************`. Paks are standard ZipCrypto
  (`unzip -P '<pw>' file.pak`). All paks already unpacked → **`Data_unpacked/`** (byte-exact).

## The oracle for `mll_fs` — TWO ground-truth sources
1. **`Data_unpacked/` (byte-exact)** — the primary oracle for the read/decrypt/decompress path.
   Our reimpl reads pak entry X → **compare bytes to `Data_unpacked/X`**. No original-DLL call
   needed for this path. Cheapest, strongest.
2. **Original DLL via direct-call** (the framework's DLL transport) — for behavioral edges with no
   static ground truth: `fs_path` normalization, `mask_regex` glob results, iteration **order**,
   error/not-found behavior. Harness `LoadLibrary("mll_fs.dll")` + `GetProcAddress` the mangled
   exports, calls them on fuzzed inputs, dumps outputs; **runs under wine on Mac — no VM, no Frida.**

## ⚠️ The main ABI challenge (resolve in Phase 0)
Unlike Options (cdecl, C strings), `mll_fs` is **C++ / thiscall / STLport objects**. The direct-call
harness must: use **thiscall** (ecx=this), and **construct STLport `basic_string` args** for the
`zip_sub_fs(path, password)` ctor. Options to nail in recon:
- Use the `const char*` ctors where they exist (`fs_path(const char*)`).
- Construct `_STL::basic_string` by calling stlport.dll's exported ctor, or by replicating its
  struct layout (decompile one string-taking method to see the layout).
- Decompile the **mount + file-open + read** path (`zip_sub_fs` ctor → get an entry → istream →
  read) to get the exact call sequence + ABI. This is Phase 0's core deliverable.

If direct-call C++/thiscall proves heavy, **lean on source #1 (`Data_unpacked/`)** for the bulk of
the oracle and use direct-call only for the behavioral edges — still fully validates the reimpl.

## Concrete plan (per `docs/00-canonical-module-flow.md`)
- [ ] **Phase 0 — recon** (idalib, Mac, no Frida). Copy `mll_fs.dll` to /tmp. Demangle+enumerate
      exports; decompile `system`, `zip_sub_fs` ctor, the file-open/read path, `mask_regex`,
      `fs_path`. Write a recon note (classes, key methods, ABI, STL string layout). Also map ABI →
      `mll_fs/faithful/oracle/map/mll_fs.json` (thiscall + arg types + export names).
- [ ] **Phase 1 — reconstruct** `mll_fs/faithful/src/core/` (platform-free: pak/zipcrypto/inflate
      via zlib, path handling, mask glob). Readable C++17.
- [ ] **Phase 2 — build**: `mll_fs/faithful/` CMake presets (`win-mingw-*`, `mac-native-tests`) +
      `build.sh`. Link zlib. Native tests compile on Mac.
- [ ] **Phase 3 — oracle**: (a) native replay vs `Data_unpacked/` (read N entries, byte-compare);
      (b) direct-call harness vs the original DLL for path/mask/iteration edges (under wine).
      Fuzzer over pak entry names + masks + edge paths.
- [ ] **Phase 4 — verify + `finishing-a-development-branch`** + update this HANDOFF.

## First commands
```bash
cp "/Volumes/T7/Games/ParadiseCrackedRemaster/mll_fs.dll" /tmp/mll_fs.dll
# recon: enumerate + decompile key exports (idalib demangles MSVC names)
TARGET=/tmp/mll_fs.dll OUTDIR=mll_fs/recon \
  DUMP_STRINGS='zip,password,.pak,mount' .venv-ida/bin/python tools/ida_dump.py
# deps for the direct-call harness (grab beside mll_fs.dll):
#   stlport.dll, boost_regex.dll, zlib.dll  (game root) + msvcr110 (redistributable)
ls /Volumes/T7/Games/ParadiseCrackedRemaster/{stlport,boost_regex,zlib}.dll
ls Data_unpacked/ | head    # byte-exact ground truth
```

---

# ✅ DONE (context / reference)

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
