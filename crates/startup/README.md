# startup — cross-platform reimplementation of `StartUp.exe` (the KDR launcher)

Functional Rust port of the KDR / ВЗ:ПИ 1.64 **launcher** — the little skinned window with the game's
splash art, the "play", website and options hotspots, the animated slideshow and the tip-of-the-day
panel. The original is a data-driven MiST Land "Universal Launcher" (VS2003 project `LauncherA`)
configured for KDR entirely by `Launcher/profile.lsf` + its assets; it links **zero** engine DLLs
(pure Win32/GDI + ADVAPI32 + WINMM + SHELL32 — RECON §2). This port reproduces its **behavior**
cross-platform (macOS/Linux/Windows), built on the reusable `skin_ui` toolkit
(`crates/skin_ui/`). Pure safe Rust (`#![forbid(unsafe_code)]`).

## What it does

Parse the shipped `profile.lsf` → a typed `Profile` → assemble a `skin_ui::SkinnedWindow` from the
on-disk TGA/WAV assets → run the shaped window: hover/click the hotspots, play the intro + UI sounds,
launch the game / open websites, single-instance guarded, close on the `close`/`close|execute` flag.

## Layout

| Module | Role |
|---|---|
| `lsf` (`token` / `model` / `parse`) | tokenizer + recursive-descent parser of the launcher's brace-DSL `profile.lsf` (NOT ANTLR — it is the launcher's own format) → the typed `Profile` model |
| `strres` | CP1251 decode + `locale/strres.txt` (tab-separated `sysname`/`value`) resolution for titles/messages |
| `tips` | `locale/tips.txt` (CP1251) tip loader |
| `gate` | `InstallProbe` (read-side install check; `AssumeInstalled`) + `SingleInstance` (cross-platform `fs2` lock file) |
| `launch` | `resolve` / `perform` a hotspot action: URL (`open` crate) or exe (`std::process::Command`), + alias map + `should_close` |
| `reg_export` | build/write an importable Windows `.reg` (the original never writes the registry — this is opt-in) |
| `app` | wire a parsed `Profile` + assets → `skin_ui::SkinnedWindow`; the `on_action` launch/close callback |
| `main` | entry point: read/parse `profile.lsf`, single-instance guard, build + run; `--export-reg` flag |

## How to run

```bash
# Run the launcher against a Launcher directory (contains profile.lsf + images/ + sounds/ + locale/):
cargo run -p startup -- "/Volumes/T7/Games/ParadiseCrackedRemaster/Launcher"

# Emit an importable install.reg (HKLM install key) instead of running — registry stays clean by
# default; this is the ONLY way the port ever touches the registry, and only on request:
cargo run -p startup -- --export-reg "/path/to/game/dir"
```

(With no argument it looks for a `Launcher/` directory under the current working directory.)

## Oracle & verification

- **Golden parser** (`tests/lsf_golden.rs`) — the SHIPPED `Launcher/profile.lsf` parses to its exact
  typed model: 6 hotspots with their precise rects/actions, the animation slideshow, the tips panel,
  and the HKLM registry key. The fixture is committed, so this runs offline too.
- **Headless wiring gate** (`tests/build_smoke.rs`) — builds a `skin_ui::SkinnedWindow` from the real
  shipped profile + real on-disk TGA assets (6 hotspots wired, 556×487 background) without running the
  GUI loop. Env-gated on the game drive; skips cleanly when unmounted.
- **Visual-fidelity gate** (`tests/visual_gate.rs`) — **DEFERRED**: renders the shipped profile
  offscreen and diffs it (in-mask only, documented tolerance) against a reference screenshot of the
  original under wine. The harness is written and green (it **skips** with no reference and
  **activates automatically** when one is dropped in); the reference PNG itself needs a manual,
  Screen-Recording-permitted capture — recipe in `oracle/CAPTURE.md`. Mirrors the `vis_mesh`
  deferred-oracle convention (honest deferral, never a fabricated golden).

Ledger: `oracle/portmap.json` (recon target-functions → our Rust symbols → how verified; NOT
export-gated — an exe has no meaningful exports). Recon: `recon/RECON.md` (Phase 0 idalib decompile —
the registry hive is pinned HKLM, the write-path is dead, the launcher only reads). Intentional,
documented differences from the original: **`oracle/KNOWN_DIVERGENCES.md`** (no registry writes →
`.reg` export, bundled font vs Arial, polygon mask vs `SetWindowRgn`, `fs2` lock vs EnumWindows,
`open`/`Command` vs `ShellExecuteA`, first-tip MVP, deferred visual reference).
