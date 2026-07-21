# KDR Reverse-Engineering — Session Handoff

_Updated: 2026-07-21_

## TL;DR
Reverse-engineering the fan remaster **Код Доступа: Рай (Paradise Cracked)**. **Primary goal = the most complete cross-platform PORT possible** (native build on Mac/Linux/Windows from a reconstructed, human-readable source; functional reimplementation à la DevilutionX/OpenRCT2). Fixing the **crashes** and the **point-blank aim bug** is **incidental** — it falls out of the port itself, not a standalone objective. Full detail is in the memory files (listed at the bottom). This doc = current state + next steps.

## Where things stand (done ✅)
- **First module fully reconstructed → WORKING Windows port: `Options.exe`** (`Options/`).
  Reconstructed C++ (`src/`: config/main/video_enum/modscan + Options.rc + manifest),
  cross-compiled from Mac (`bash Options/src/build.sh`, 32-bit mingw), runs on Win11 —
  UI/logo/Cyrillic/config-load-save all confirmed by the user. Config schema is exact;
  DirectDraw dropped (it grabbed the display and hung — replace-target anyway). See
  `Options/README.md`. Known minor: checkbox labels truncate under comctl32 v6.
- **Windows testing channels are UP:** (a) **wine** (`/Applications/Wine Stable.app/.../bin/wine`)
  — good for interactive; (b) **Parallels "Windows 11" via `prlctl`** — I can screenshot
  (`prlctl capture`), send keys (`send-key-event`, decimal scancodes), and launch GUIs in the
  interactive session 1 via a scheduled task (`schtasks .../it`, no password while user logged in).
  `prlctl exec` alone is session 0 (non-interactive). Guest sees Mac at `\\Mac\Home` / `Z:`.
- **PROVED KDR is a pure data/resource mod — engine 100% stock 1.64.** Binary-diffed the
  stock original `/Volumes/T7/Games/PowerOfLawMissions` (ВЗ:ПИ 1.64) vs KDR by SHA-256 +
  per-PE-section content hash: **all 13 engine DLLs byte-identical** (incl. `vis_mesh.dll`);
  **no added/proxy/injected DLLs**; the 3 exes share the original PE timestamp and their
  `.text` is untouched except **64 bytes @ `0x4f1a00` in kdgame.exe** (the pak-password
  constant — orig `[removed]*******************` → KDR `[removed]*******************`) plus
  identity strings + icons/resources. ⇒ aim bug & crashes are NOT modder engine-code
  regressions; port target = the stock 1.64 engine. Next cheap test: reproduce the aim bug
  in the stock original to isolate native-1.64-bug vs KDR-data.
- **Cracked & unpacked all paks.** Password `[removed]*******************` (= Russian "парадайз тим райская команда топ" typed in EN keyboard layout). All paks → `/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/<name>/`.
- **Mapped the engine.** kdgame.exe (x86-32, VS2012, **binary-patched 2015 build — NOT recompiled**), engine DLLs (mll_core/mll_fs/vis/vis_mesh/muffle/antlr/Storage/mutual), libs (STLport 5.x / Boost.Regex / ANTLR 2.7 / zlib 1.2.1 / Bink 2002 / Intel JPEG), stack = DirectDraw7 / DirectInput / muffle(DSound+ogg) / Bink, data-driven `.act` scripts (ANTLR).
- **Localized the aim bug** → vis_mesh.dll ray-vs-OBB (`Vis::MeshState::traceRay`, `getObb/calcObb`, bone `base_matrix3`) + kdgame.exe shooting side (`no line of fire`, `trace+as_box`, `*_hit_prb`).
- **Found the crash-log facility** (mll_core.dll → `report.html` + `.log`). Logs DO exist on Windows.
- **Agreed methodology + toolchain** (see memory `kdr-re-plan-and-tools`).

## Watch-outs (don't repeat mistakes)
- ❗ It's a **CRASH** problem, **not performance**. Do NOT propose DirectX/perf fixes — user has zero lag even on old 2016 hardware (I chased perf once and was corrected).
- ❗ User wants **full reimplementation + compile FIRST, then modify** — not incremental hooks. Respect this ordering (still, hooks are the standard incremental method à la OpenRCT2/DevilutionX if they change their mind).
- ❗ **1.62 sources are NOT in hand yet** (Paradise Team has them privately). Getting them would speed RE massively.

## Next actions (pick up here)
1. **Tooling setup** — user is getting **IDA Pro 9.x** (must include the **x86-32** decompiler; `idalib` headless needs 9.0+) or **Ghidra** (free). Then connect via **`re-mcp`** for agentic (Claude-Code-driven) decompilation. Hybrid: bulk-export pseudocode to files → annotate → push renames back.
2. **Harness channel** — resume Parallels VM **"Windows 11"** (currently suspended), verify `prlctl exec "Windows 11" whoami` from Mac Bash. For non-graphical harness, optionally `brew install --cask wine-stable` or Colima + Wine-in-Docker.
3. **Pilot module = `mll_fs`** — reimplement the pak/FS reader, verify **byte-for-byte** against the already-unpacked golden files. Calibrates effort ("cost per KB") for the whole reimplementation.
4. Once decompiler is up — **annotate the shooting subsystem** (`Vis::MeshState::traceRay` / `getObb`) to nail the aim bug's root cause.

## Open decisions for the user
- Reimplementation language: **C++ (SDL2/3 + bgfx)** vs **Rust (winit/SDL + wgpu)**.
- First target: pilot `mll_fs` (calibration, bottom-up port order) vs jump straight to `vis_mesh` (would also surface the aim-bug root cause early).

## Quick reference
- KDR (mod) root: `/Volumes/T7/Games/ParadiseCrackedRemaster/`
- Stock original ВЗ:ПИ 1.64 (for diff/oracle): `/Volumes/T7/Games/PowerOfLawMissions/`
- Working dir: `/Users/petrpopov/Developer/projects/main/kdr/`
- Pak password: `[removed]*******************` — unpack: `unzip -P '<pw>' file.pak -d out/`
- Crash logs (Windows): `report.html` / `*.log` / `spawnerr.log` / `itemsets.log` in game dir / Documents / %TEMP% after a crash.
- Scratch files in working dir (crack.py, zc_brute.c, testvec.bin, kdr_scripts_unpacked/, etc.) can be cleaned.

## Memory files (full detail)
- **`CLAUDE.md`** (working dir) — concise project brief, auto-loaded into context every session. Read it first.
- engram project `kdr` + memory files in `~/.claude/projects/-Users-petrpopov-Developer-projects-main-kdr/memory/`:
  `kdr-project-overview` · `kdr-engine-tech-stack` · `kdr-aim-bug-location` · `kdr-re-plan-and-tools` · `vlast-zakona-pak-password`
