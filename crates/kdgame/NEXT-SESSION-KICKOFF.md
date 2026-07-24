# kdgame Milestone 1 — NEXT-SESSION KICKOFF

**Purpose:** start implementing immediately next session. Recon, spec and plan are **done and
approved** — do NOT re-research, re-recon, or re-plan. Just execute the plan task-by-task.

## Paste this as the first message next session

> Continue the kdgame port on branch `feat/kdgame`. Recon + spec + plan are already approved (do NOT
> re-plan or re-recon). Execute `docs/superpowers/plans/2026-07-24-kdgame-boot-menu-milestone.md`
> **subagent-driven** (superpowers:subagent-driven-development), starting at Task 0.1, one task at a
> time with a review between tasks. Game dir = `/Volumes/T7/Games/ParadiseCrackedRemaster` (export
> `KDR_GAME_DIR`). Answer in Russian.

## The three approved artifacts (read these, nothing else needed to start)
- **Plan (execute this):** `docs/superpowers/plans/2026-07-24-kdgame-boot-menu-milestone.md`
- **Spec (design rationale):** `docs/superpowers/specs/2026-07-24-kdgame-boot-menu-milestone-design.md`
- **Recon (boot subsystem facts):** `crates/kdgame/recon/RECON.md` (+ `recon/raw/` decompiles)

## Preconditions (verify once, up front)
```bash
cd /Users/petrpopov/Developer/projects/main/kdr
git checkout feat/kdgame          # branch already has recon+spec+plan committed
git log --oneline -3              # expect: plan (1633634), spec (76c4c16) on top
source ~/.cargo/env               # cargo toolchain
cargo build --workspace           # baseline: current tree builds green
```
- **Game data present:** `/Volumes/T7/Games/ParadiseCrackedRemaster` mounted (maps/scripts/videos).
  All tests are env-gated on it and skip cleanly if absent, but the manual smoke needs it.
- **ffmpeg for the offline transcode** (Task 6.1, one-time): `brew install ffmpeg`, then
  `GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster tools/transcode_videos.sh` — writes
  `.h264`/`.ogg` beside the `.bik`s. ffmpeg is a **dev tool only**; never a game dependency. Assets
  (incl. transcodes) are **never committed**.

## Execution mode
**Subagent-driven (recommended).** Per task: dispatch a fresh subagent with the task's steps, then a
two-stage review (spec-compliance + quality) before the next task, per
`superpowers:subagent-driven-development`. Inline batch execution (`superpowers:executing-plans`) is
the alternative if preferred.

## Task order (from the plan — do not reorder)
- **Phase 0** 0.1–0.2: scaffold `crates/kdgame` (lib) + `crates/video` + `skin_ui::scene` (Scene/FrameSource).
- **Phase 1–4** (platform-free core, full code in plan, pure TDD): `cli` → `config` → `menu` (TSV) → `boot` (FSM).
- **Phase 5** 5.1–5.2: `skin_ui` — extract `create_gfx()`, add `run_scenes()` (generic Scene driver).
- **Phase 6** 6.1–6.2: `video` crate — transcode script; `Openh264Source` (Annex-B → RGBA). **Highest
  risk** — do the openh264 spike (6.2 Step 1) FIRST; fallback documented in the plan + divergences.
- **Phase 7** 7.1–7.6: `VideoWidget` (skin_ui) → `instance` → `Assets` → `FilmScene` → `MenuScene` →
  `shell::app::run` wired into the `kdr` binary (`crates/game`).
- **Phase 8** 8.1–8.3: golden TSV/config + build_smoke + deferred visual gate + portmap/divergences/
  README + `HANDOFF.md`/`docs/current.md` + finish branch.

## Load-bearing facts (so nothing gets re-derived)
- **kdgame = library crate**; the existing `crates/game` (`kdr` binary, launched by `startup`) becomes
  a thin `kdgame::run()`. Keep the binary name `kdr`.
- **Strategy:** walking skeleton — this milestone ends with a **runnable `kdr`** that boots → films →
  main menu on real data. Gameplay is Milestone 2 (the `game` button logs "would load h_house").
- **Graphics:** winit + wgpu via `skin_ui`; every Scene renders an 800×600 `Canvas`, presented through
  the existing transparent-window path. Window is 800×600 (hardcoded in the original).
- **Video:** offline `.bik`→H.264 Annex-B (`.h264`) + Vorbis (`.ogg`); runtime = `openh264` (video) +
  `symphonia` (audio) behind `skin_ui::scene::FrameSource`. No MP4/AAC container work on desktop.
- **Boot flow (recon-pinned):** single-instance lock → load `system.cfg` (dotted keys
  `system.video.*`) → films `pub_logo→mist_logo→intro` (skip on `-nointro`/`-nofilms`/any input) →
  if `-level`/`-load` → into-game (stub) else main menu. Native flags `-nointro/-nofilms/-fs/-level/
  -load` + custom `-windowed/-config/-console`.
- **Menu is data:** `interface/*.txt` are tab-separated tables (header + widget rows); `core::menu`
  parses them; `MenuScene` maps them to `skin_ui` Hotspots + VideoWidgets. Main menu buttons:
  game/options/cinematic/credits/exit.
- **`core` is `#![forbid(unsafe_code)]`** and tests on macOS with no GPU/window/codec deps.
- **Run it:** `KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster cargo run -p kdr-game`
  (`... -- -nointro` to skip straight to the menu).

## Definition of done (spec §9 / plan Phase 8)
`cargo test --workspace` green (no engine regression) · `fmt`/`clippy -D warnings` clean · golden
TSV/config + build_smoke pass on real data · manual smoke shows films + interactive menu · deferred
visual gate present (skips w/o reference) · portmap/KNOWN_DIVERGENCES/README written ·
`HANDOFF.md`/`docs/current.md` updated · branch finished.
