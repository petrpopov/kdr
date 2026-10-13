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

Films play straight from the game's `.bik` files (pure-Rust Bink decoder, `crates/bink`,
`docs/bink-video.md`); no conversion step is needed. The old `tools/transcode_videos.sh`
(`.h264`/`.ogg`/`.fps` beside the `.bik`) is legacy: those files are used only when the `.bik`
itself is missing. ffmpeg is neither a runtime dependency nor shipped with the port; developers
use it only as the reference in `cargo test -p bink --test reference`.

## Run

```bash
export PATH="$HOME/.cargo/bin:$PATH"
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster cargo run -p kdr-game
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster cargo run -p kdr-game -- -nointro

# Straight into a level (use --release; a map is 10k-33k triangles)
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster \
  cargo run -p kdr-game --release -- -nointro -nofilms -windowed -level h_house
```

`-level <name>` enters the static level renderer directly. `-load <save>` is still a diagnostic;
save restoration belongs to M8.

**Camera (developer free-fly, not the original tactical camera):** click in the window to capture
the mouse, `W`/`A`/`S`/`D` to move, `E`/`Q` up/down, mouse to look, wheel to change speed, `R` to
reset the pose. `Escape` releases the mouse; press it again to return to the main menu.

**Floors (M2.4):** `F` cycles per-floor visibility between every floor (default) and the ground
floor only, hiding the upper floor's geometry -- this is the port's equivalent of the original's
`roof` HUD toggle, minus its zoom-gated reveal (deliberately not reproduced; the port shows or hides
the upper floor at any zoom). `general/basis` faces are tagged `1` (ground) or `2` (upper floor) at
byte `+12`; placed objects carry no such tag and always render regardless of this toggle.

**Lightmaps** are on by default. `system.video.lightmaps 0` in `$KDR_GAME_DIR/system.cfg` turns them
off, which falls back to the M2 base-texture-only pipeline — the quickest way to see the difference
side by side. Note that no `system.cfg` ships with the game, so absent the file the defaults apply.

To render levels offscreen to PNGs instead of driving the window:

```bash
KDR_CAPTURE_DIR=/tmp/kdr_capture \
  cargo test -p kdgame --test level_capture --release -- --nocapture
# add KDR_CAPTURE_FLOORS=ground to capture with the upper floor hidden (M2.4)
```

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
