# Options (faithful) — Windows reconstruction of Options.exe

Faithful reconstruction of the original `Options.exe` — the small GUI config tool
shipped with «Код Доступа: Рай» / Paradise Cracked Remaster (Video/Game/Input/Mod tabs,
reads/writes `system.cfg`). Behavior-identical to the original: same control layout,
same config key schema, same on-disk format. This is **Track A** — see the note at the
bottom.

## Directory layout

```
src/core/    platform-free logic — config, mod_scan, video_modes.
             No windows.h. Builds natively (macOS/Linux) as well as under mingw.
src/win32/   Win32 UI/OS layer — dialog procs, video enumeration (WinAPI), UTF
             conversions, combo-box helpers, debug logging, WinMain glue.
src/main.cpp thin WinMain: wires AppContext together and runs the dialog.
resources/   Options.rc, resource.h, Options.manifest, LOGO.bmp.
tests/       native differential-oracle tests for src/core/ (see below).
cmake/       toolchain-mingw-i686.cmake (mingw-w64 cross-compile toolchain).
```

The `core`/`win32` split is deliberate: everything that can be platform-free lives in
`core` so it can be exercised (and tested) natively on macOS/Linux, without touching
Windows or wine at all.

## Requirements

- **Windows build**: `brew install mingw-w64` (gives `i686-w64-mingw32-*`).
- **Native core + tests**: any C++17 host compiler (AppleClang / clang / gcc) — no
  extra dependencies.

## Build — 3 ways

**(a) CLion** — open this directory (`Options/faithful/`). CLion picks up
`CMakePresets.json` automatically; select the `win-mingw-debug` profile to build the
Windows exe (or `mac-native-tests` for the native core + tests).

**(b) CLI**:
```bash
cmake --preset win-mingw-debug && cmake --build --preset win-mingw-debug
# -> build/win-mingw-debug/Options.exe
```

**(c) `./build.sh`** — thin wrapper over the same presets:
```bash
./build.sh                    # win-mingw-debug (default)
./build.sh win-mingw-release
```

## Native core tests

The platform-free `src/core/` logic builds and runs directly on macOS — no Windows,
no wine, needed for this part:
```bash
cmake --preset mac-native-tests && cmake --build --preset mac-native-tests
ctest --preset mac-native-tests --output-on-failure
```

## Running / debugging the exe

See [`../../docs/02-run-and-debug.md`](../../docs/02-run-and-debug.md) for running under
wine or in a Parallels Windows VM (screenshots, self-test harness, etc).

## Testing philosophy: differential-oracle testing

The original binary is the oracle: for the same input, the original and our
reimplementation must produce the same output. Where a genuine capture from the
original isn't available yet, tests are scaffolded to fail loud (not silently pass)
until real reference data is dropped in.

Current tests (`ctest --preset mac-native-tests`):
- `core_smoke` — sanity build check.
- `config_roundtrip` — save(load(defaults)) round-trips every declared key across all
  three types (int/float/string). Live.
- `config_reference` — loads a genuine `system.cfg` captured from the original and
  diffs our re-save against it, key by key (a **divergence registry** in the test
  itself is where intentional bugfixes/behavior changes get documented and asserted).
  Currently **scaffolded**: no `system.cfg` has been found anywhere in the original
  install tree, so the test detects the placeholder data file and auto-skips
  ("reference unavailable — skipped") rather than asserting against fabricated data.
- `mod_scan` — scans a fixture `Mods/DemoMod/info.txt` (CP1251) and checks the decoded
  UTF-8 fields match. Live.

## Track A vs Track B

This is the **faithful, Windows-only** reconstruction (Track A) — it targets
behavioral identity with the original `Options.exe`, built with mingw and (for now)
Win32 APIs for the UI layer. The **cross-platform** port (Track B) lives in
[`../portable/`](../portable/README.md) and is not built yet.

See the design spec for the full two-track rationale:
[`../../docs/superpowers/specs/2026-07-21-options-faithful-restructure-and-oracle-testing-design.md`](../../docs/superpowers/specs/2026-07-21-options-faithful-restructure-and-oracle-testing-design.md).
