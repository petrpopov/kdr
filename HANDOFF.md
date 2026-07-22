# KDR Reverse-Engineering — Session Handoff

_Updated: 2026-07-21_

## TL;DR — where we are
Reverse-engineering the fan remaster **Код Доступа: Рай (Paradise Cracked)**. Primary goal =
**cross-platform PORT** of the stock ВЗ:ПИ **1.64** engine (functional reimplementation à la
DevilutionX/OpenRCT2). KDR is proven to be a **pure data/resource mod** — engine 100% stock 1.64.

**Two-track model** (per module: Options, engine DLLs, kdgame):
- **Track A — Faithful**: cleaned reconstruction, **Windows-only** (mingw), behavior identical to
  the original, verified by **differential oracle** vs the original binary. = reference + spec.
- **Track B — Portable**: derived from A, cross-platform native, no library constraints, **language
  TBD (C++ or Rust)**. Where you develop + debug natively (CLion+LLDB). Not started.

**Repo**: `github.com/petrpopov/kdr` (private). Working dir `/Users/petrpopov/Developer/projects/main/kdr`,
branch `main`, clean, pushed. It IS a git repo now.

## ✅ DONE — Options faithful restructure (merged to main)
`Options/faithful/` is a finished, industry-standard C++ project (11-task plan executed
subagent-driven, final review = READY TO MERGE, merged):
- `src/core/` — **platform-free** logic (config, mod_scan [std::filesystem+CP1251], video_modes);
  builds+debugs **natively on Mac**. `src/win32/` — Win32 UI/OS layer (main_dialog, pages,
  video_enum, win_util, debug_log, app_context). Thin WinMain. Globals → `AppContext`.
- Build: single `CMakeLists.txt` + `CMakePresets.json` (`win-mingw-debug/release`,
  `mac-native-tests`) + auto-discovering mingw toolchain + `build.sh` + `.clang-format`. Opens in
  CLion via presets.
- **4 native tests pass** (`core_smoke`, `config_roundtrip`, `config_reference`[auto-skip],
  `mod_scan`); mingw build → PE32 GUI; wine selftest walks all tabs, no crash. Config logic proven
  byte-identical to pre-refactor.
- `Options/portable/` = placeholder. READMEs written.

## ✅ DONE — Differential-Oracle Framework (all 6 tasks, on `feat/oracle-framework`)
General mechanism to auto-verify Track-A modules vs the original binary: **call the original
function, diff outputs**. First consumer = **Options config**. Built subagent-driven (Tasks 1–3
= spec+quality reviewed; Tasks 4–6 driven interactively). All 6 native tests green.
- **Spec**: `docs/superpowers/specs/2026-07-21-differential-oracle-framework-design.md`
- **Plan**: `docs/superpowers/plans/2026-07-21-differential-oracle-framework.md`
- **Framework docs**: `oracle/README.md`; spike result `oracle/SPIKE-RESULT.md`.

**🚦 Frida spike = GO (the pivotal unknown is answered YES).** Frida CAN instrument the
emulated x86 `Options.exe` under Windows-11-ARM. **Working capture env** (reproducible, in
`oracle/README.md` + `SPIKE-RESULT.md`): x86 `frida-server-17.16.3-windows-x86.exe` runs in the
Parallels **"Windows 11"** guest (`0.0.0.0:27042`); Mac `oracle/.venv-frida` (frida 17.16.3)
connects as a **remote device** (`10.211.55.7:27042`) and spawns/instruments the target there.
Gotchas that mattered: `Options.exe` needs **`stlport.dll`** next to it in `C:\spike` (missing
dep = "terminated during injection", NOT emulation); `MSVCR110.dll` is in guest SysWOW64;
`save(char flag)` writes to **`%APPDATA%\KDRemaster\system.cfg`** (hardcoded, not CWD); the agent
reads the cfg **in-guest** and returns it over RPC; Frida 17 export lookup is `module.findExportByName(sym)`.

**Validated end-to-end:** captured original default cfg is **byte-identical to our reconstruction**
(proves the map ABI). `oracle_replay_options` green on **33 goldens** (1 defaults + 32 set_save).
- **`load_save` DEFERRED** — the map's `load` (sub_404B40) is a file-slurp thiscall, NOT the
  config-map parser (real config-load entry point unidentified). Recorded, not silently dropped.
- **Known divergence** (`tests/golden/Options/KNOWN_DIVERGENCES.md`): 3 float cases where the
  stored float32 is identical but MSVCR110 `%f` rounds half-away vs macOS libc half-to-even on
  6th-decimal boundary values. The replay's `cfgEqual` tolerates ONLY same-float32 lines
  (sabotage-verified it still fails on genuine value diffs).
- **One capture, two live oracles:** the captured default cfg also replaced the placeholder at
  `tests/data/reference_system.cfg`, activating the previously-skipped `config_reference` test.

### START HERE next session
- **`finishing-a-development-branch`** for `feat/oracle-framework` (merge to main / PR) — a final
  holistic review was run; address any findings, then integrate.
- **Next module = `mll_fs` pilot** (own spec+plan): same IDA→reconstruct→mingw flow + a
  **direct-call transport** for the DLL oracle (`LoadLibrary` the original DLL instead of Frida),
  cross-checked against byte-exact `Data_unpacked/`. Cleanest place to prove the DLL transport.
- Optional follow-up: identify the real config-load entry point (cf. `sub_404C30`) to un-defer `load_save`.
- Capture env was **torn down after merge** (guest `frida-server` stopped, `C:\spike` and the Mac
  staging dir removed). Re-establish per `oracle/README.md` (§ Capture environment) when re-capturing.

## Toolchain quick reference (all verified)
- **IDA idalib (headless)**: venv `.venv-ida` (py3.10, `idapro`). Pattern: `import idapro` first →
  `idapro.open_database(path, True)` → `ida_auto.auto_wait()` → `ida_hexrays.decompile(ea)`. Tools in
  `tools/`: `ida_dump.py` (decompile by name/addr/xref — **extend for map JSON in Task 1**),
  `pe_recon.py`, `ida_headless_test.py`. Always work on a **/tmp copy** of the binary.
- **mingw-w64** (brew): `i686-w64-mingw32-g++` etc. Faithful builds 32-bit.
- **wine**: `/Applications/Wine Stable.app/Contents/Resources/wine/bin/wine` — runs Options.exe
  interactively; used for the selftest.
- **Parallels "Windows 11"** via `prlctl`: `capture` (screenshot), `send-key-event` (decimal
  scancodes), GUI in session-1 via `schtasks /it`; `prlctl exec` = session-0 headless. Guest sees
  Mac at `\\Mac\Home` / `Z:`. See `docs/02-run-and-debug.md`.
- **Frida** — installed + PROVEN. Mac `oracle/.venv-frida` (frida 17.16.3, gitignored). Capture
  env = x86 `frida-server` in the Parallels guest, driven remotely from Mac. See `oracle/README.md`.
  x86-under-ARM-emulation instrumentation **works** (the earlier "unproven" is resolved: GO).

## Known map seeds (Options.exe, image base 0x400000, from recon)
`DefaultConfig`=`sub_407C20`@0x407C20 · int-setter=`sub_406D90` · float-setter=`sub_406F50` ·
string-setter=`sub_406BC0` · `save`=`sub_406380` · `load`=`sub_404B40`(+`sub_404C30`).
⚠️ Exact calling convention (cdecl/thiscall) + whether Config is passed-ptr vs global = **Task 1's job** (IDA).
Config = three typed STL maps (int/float/string). Defaults incl. width=1024,height=768,bpp=16,freq=85,sensitivity=1.7.

## Commands cheat sheet
```bash
# native core + oracle tests (this is where oracle replay lives):
cd Options/faithful && cmake --preset mac-native-tests && cmake --build --preset mac-native-tests \
  && ctest --preset mac-native-tests --output-on-failure
# faithful Windows build:
cmake --preset win-mingw-debug && cmake --build --preset win-mingw-debug   # -> build/win-mingw-debug/Options.exe
# wine selftest:
WINE="/Applications/Wine Stable.app/Contents/Resources/wine/bin/wine"
cd Options/faithful/build/win-mingw-debug && OPT_SELFTEST=1 "$WINE" Options.exe 2>/dev/null; sleep 3; cat options_debug.log
# IDA dump (existing):
TARGET=/tmp/orig_options.exe OUTDIR=recon/x DUMP_EAS='0x407c20' .venv-ida/bin/python tools/ida_dump.py
```

## Quick reference (paths & facts)
- Original Options.exe (drive capture against this): `/Volumes/T7/Games/ParadiseCrackedRemaster/Options.exe`
- Stock original ВЗ:ПИ 1.64 (oracle/diff): `/Volumes/T7/Games/PowerOfLawMissions/`
- Pak password: `[removed]*******************` — unpack: `unzip -P '<pw>' file.pak -d out/`; all paks → `Data_unpacked/`
- Crash logs (Windows): `report.html`/`*.log` in game dir / Documents / %TEMP%
- **No genuine `system.cfg` exists anywhere on /Volumes/T7** (verified) → the reference oracle is inert until captured.

## Watch-outs (don't repeat)
- ❗ It's a **CRASH** problem, not performance. No DirectX/perf fixes.
- ❗ **Behavior-preserving** for faithful; verify by diffing OUTPUTS, not bytes (functional reimpl, not byte-match).
- ❗ Aim bug **deprioritized** (may not exist on this build).
- ❗ **Never fabricate oracle goldens** — a fabricated reference tests our own guess. Capture from the original or leave it skipped.
- LSP/clang diagnostics on the Win32/cross sources are **false positives** (native parse w/o mingw include paths); mingw build + ctest + wine are the truth.
- IDA/Frida map must be ABI-correct or goldens are silently garbage — validate (defaults vs recon; mll_fs vs Data_unpacked/ later).

## Next modules after Options oracle (own spec+plan each)
- **`mll_fs`** pilot — same flow (IDA→reconstruct→mingw) + **functional oracle via direct-call**
  (LoadLibrary the original DLL) cross-checked against byte-exact `Data_unpacked/`. Cleanest place to
  prove the framework's DLL transport.
- Then launcher (`StartUp.exe`), `kdgame.exe`, engine DLLs (`vis_mesh` etc.), and eventually Track B.

## Memory
engram project `kdr` (search: `kdr-options-faithful-restructure-milestone`, `kdr-differential-oracle-testing`,
`kdr-two-track-architecture`) + memory files in
`~/.claude/projects/-Users-petrpopov-Developer-projects-main-kdr/memory/`. Read `CLAUDE.md` first.
