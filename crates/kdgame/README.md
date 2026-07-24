# `kdgame` — KDR engine host

Cross-platform Rust reimplementation of `kdgame.exe`, built as a sequence of runnable milestones.
The existing `crates/game` package supplies the final `kdr` executable and delegates to
`kdgame::run()`.

## Milestone 1: boot → films → MainMenu

Implemented on `feat/kdgame`:

- command-line parsing (`-nointro`, `-nofilms`, `-fs`, `-windowed`, `-level`, `-load`,
  `-config`, `-console`);
- cross-platform single-instance lock;
- `system.cfg` dotted-key parsing with boot defaults;
- boot plan matching `pub_logo → mist_logo → intro`, then menu/game routing;
- H.264 Annex-B playback through OpenH264;
- real `Scripts/interface/MainMenu.txt` rendering: background, five 3-state buttons and five
  looping video decorations;
- menu transition stack and a logged Milestone-2 gameplay stub;
- real-data golden/build-smoke tests and an oracle ledger.

Level loading, `.act` VM, scene rendering, simulation, combat and all gameplay are Milestone 2+.
The exact known fidelity boundaries (audio, full config application, deep submenu content and the
deferred visual oracle) are in `oracle/KNOWN_DIVERGENCES.md`.

## Data and offline video conversion

Game data is not committed. Point the executable at the installed game:

```bash
export KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster
```

Before first run, convert the Bink files with the developer-only script:

```bash
export PATH="/opt/ffmpeg:$PATH" # this machine's working static ffmpeg
tools/transcode_videos.sh "$KDR_GAME_DIR"
```

The script writes `.h264`, `.ogg`, and `.fps` files beside the `.bik` sources. ffmpeg is neither a
runtime dependency nor shipped with the port.

## Run

```bash
export PATH="$HOME/.cargo/bin:$PATH"
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster cargo run -p kdr-game
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster cargo run -p kdr-game -- -nointro
```

`-level h_house` and `-load <save>` currently log the requested game route and return to the menu.

## Architecture

- `src/core/` — platform-free CLI/config/menu/boot models; safe Rust and unit/golden tested.
- `src/shell/` — instance lock, data-overlay resolution, `FilmScene`, `MenuScene`, and winit/wgpu
  orchestration on `skin_ui`.
- `crates/video` — incremental Annex-B H.264 decoder implementing `skin_ui::scene::FrameSource`.
- `skin_ui::scene` — generic scene driver and `VideoWidget`; contains no kdgame-specific knowledge.

Unpacked game paths retain the original Windows VFS semantics: resources are searched across the
KDR overlay packs and stock `datavz` with case-insensitive component matching.

## Verification

```bash
cargo test -p kdgame -p video -p skin_ui
KDR_GAME_DIR="$KDR_GAME_DIR" cargo test -p kdgame \
  --test menu_golden --test config_golden --test build_smoke --test visual_gate
```

`oracle/portmap.json` maps the boot/menu recon targets to Rust symbols and gates.
`tests/visual_gate.rs` is intentionally deferred until an original 800×600 reference capture is
available; see `oracle/CAPTURE.md`.
