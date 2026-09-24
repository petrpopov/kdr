# kdgame.exe — Port Milestone 1: "boot → intro films → main menu + launch flags"

_Design spec. 2026-07-24. Branch `feat/kdgame`. Recon: `crates/kdgame/recon/RECON.md`._

> This is the **first milestone of the `kdgame.exe` port** — the final and largest component of the
> KDR/ВЗ:ПИ 1.64 engine port. `kdgame.exe` is the whole game (10 041 functions, 975 RTTI classes),
> so it is ported as a **sequence of milestones**, each with its own spec → plan → oracle → merge,
> under a single branch family. This spec covers **Milestone 1 only**. It supersedes nothing; later
> milestones get their own specs.

## 1. Context & goal

The whole engine data stack is already ported (`mll_fs`, `mll_core`, `Storage`, `muffle`, `vis`,
`vis_mesh`; `mutual` absorbed) and the launcher (`StartUp.exe` → `skin_ui` + `startup`). `kdgame.exe`
is what remains. Recon (`RECON.md`) establishes two load-bearing facts:

1. **The engine is a generic data-driven interpreter.** Game content (KDR or stock ВЗ:ПИ) lives
   entirely in external resources (`.mllev` maps, `.act` quest/trigger scripts, `interface/*.txt`
   screens, config trees). We port the engine; the shipped data makes it the game (DevilutionX model).
2. **kdgame contains its own software rasterizer** (blits to a DirectDraw surface). Cross-platform we
   present frames via the existing **wgpu** path in `skin_ui`.

**Overall port strategy (decided with the user): "walking skeleton, then grow."** Not a long
bottom-up climb before anything runs; instead build the thinnest foundation that yields a **runnable,
visible prototype early**, then add feature-tranches, each of which keeps the app runnable and is
verified against the original's behaviour. This directly mitigates the risk of "many sessions of code
that never runs, then turns out wrong."

**Milestone 1 goal:** a runnable cross-platform `kdgame` executable that reproduces the original's
**boot experience** — single-instance guard, config load, window/present init, intro-film sequence
(`pub_logo → mist_logo → intro`), and the **main menu** (background + buttons + animated video
decorations + tip-of-the-day) — driven by the real shipped data, with the native launch flags plus
custom ones. It does **not** load a level or start gameplay (the `game` button reaches "would load
`h_house`" and stops).

## 2. Locked decisions

- **Graphics core:** `winit` + `wgpu` (already proven in `skin_ui`; cross-platform incl. iPad/web).
  The original software rasterizer is presented as a texture through wgpu. The
  CPU-rasterizer-vs-GPU-reimplementation fork is deferred to the renderer milestone.
- **Video:** offline-transcode `.bik` → **H.264/MP4** (ffmpeg CLI as a **dev-time asset tool**, never
  a runtime/shipped dependency), decoded at runtime behind a `VideoSource` trait:
  - web target → native HTML `<video>` (browser decodes; zero decoder code),
  - desktop/iPad → `openh264` (small) for H.264 + `symphonia` for MP4 demux/AAC audio.
- **Reuse:** extend `skin_ui` with generic capabilities; keep it launcher/game-agnostic. `startup`'s
  patterns (tokenizer discipline, tips, install/gate, single-instance lock) are the template.

## 3. Scope

### In scope (Milestone 1)
- `kdgame` binary that boots and shows the main menu, on macOS/Linux/Windows (winit+wgpu).
- **Boot state machine** faithful to `sub_46B020`/`sub_46BCE0` ordering.
- **CLI parser**: native `-nointro`, `-nofilms`, `-fs`, `-level <name>`, `-load <save>`; custom
  `-config <profile>`, `-windowed`, `-console`. (Semantics for `-level`/`-load` are parsed and routed
  to the boot-into-game branch, which in Milestone 1 is a logged stub.)
- **Config**: read `<base>/system.cfg` (dotted keys `system.video.*`) with defaults; window 800×600,
  fullscreen/windowed from config + `-fs`/`-windowed`.
- **Single-instance guard** (cross-platform lock file).
- **Intro-film sequence**: `pub_logo → mist_logo → intro`, skippable (mouse/keys), honouring
  `-nointro`/`-nofilms`. Plays transcoded `.mp4`s via `VideoSource`.
- **Main menu** from `interface/MainMenu.txt`: background tga, 5 buttons (3-state art + hover/click
  sounds + tips), 5 looping video decorations (`binks-kdr/*`), tip-of-the-day.
- **Credits** screen (simple TSV) and **Exit**. Menu navigation stack (menu → submenu → back).
- Generic additions to `skin_ui`: `VideoWidget` (via `VideoSource`), TSV widget-table loader.
- `crates/video/` with the `VideoSource` trait + `openh264`/`<video>` backends.
- `tools/transcode_videos.sh` (offline ffmpeg → mp4).

### Out of scope (later milestones — the `game` button stops at "would load h_house")
Level loading & gameplay, the `.act` script VM, scene renderer (mesh/sprite/tile rasterization),
simulation (entities/turn/hex/path/AI/combat/inventory), full Options apply, Cinematics-viewer
content, real save/load, episode cutscenes (large videos — format revisited then), the
SKN2/.SKEL skin loader, and the in-game screens (inventory/journal/etc.).

## 4. Crate structure

```
crates/
  kdgame/                 # the game binary + Milestone-1 logic
    src/
      core/               # platform-free, oracle-tested on Mac
        cli.rs            #   argv parser (native + custom flags) → LaunchOptions
        config.rs         #   system.cfg dotted-key registry reader (+ defaults)
        boot.rs           #   boot state machine (pure: states + transitions)
        menu_model.rs     #   TSV screen/widget model (Screen, Widget, WidgetKind)
        menu_parse.rs     #   TSV tokenizer + table parser
      shell/              # OS/present layer (on skin_ui)
        app.rs            #   BootApp: drives the state machine, owns SkinnedWindow
        screens.rs        #   Screen → skin_ui widgets; ScreenManager stack
        instance.rs       #   single-instance lock (fs2)
      main.rs             # entry: parse CLI → config → run BootApp
    recon/                # RECON.md + raw/
    oracle/               # portmap.json (recon fns → Rust symbols), KNOWN_DIVERGENCES.md
    tests/                # golden TSV/config, CLI/boot unit, build_smoke, visual_gate (deferred)
    README.md
  video/                  # VideoSource trait + backends (openh264+symphonia; web <video>)
  skin_ui/                # + VideoWidget (VideoSource seam), + TSV table loader (generic)
tools/transcode_videos.sh # offline ffmpeg .bik → .mp4 (dev tool; assets not committed)
```

`core` is `#![forbid(unsafe_code)]` and builds/tests natively on Mac with no windows/GPU deps —
the oracle targets it. `shell` and `video` carry the platform/GPU/codec surface.

## 5. Boot state machine + CLI + config

### 5.1 CLI → `LaunchOptions`
`core::cli` parses `std::env::args()` into:
```
struct LaunchOptions {
  no_intro: bool,      // -nointro  (skip film sequence)
  no_films: bool,      // -nofilms  (also suppresses films)
  fullscreen: Option<bool>, // -fs => Some(true), -windowed => Some(false), else None (use cfg)
  level: Option<String>,    // -level <name>
  load: Option<String>,     // -load <save>
  config: Option<String>,   // -config <profile>  (custom)
  console: bool,            // -console           (custom; opens the in-game console later)
}
```
Faithful to `sub_43D2D0(flag)` "is-present" semantics; `-level`/`-load` take the next token.

### 5.2 Config (`core::config`)
Read `<base>/system.cfg` into a dotted-key map; expose typed getters with defaults for the keys the
boot path needs: `system.video.{driver,device,bpp,freq,windowed,triple}`. Missing file → defaults
(windowed 800×600, 32bpp). Format is the one our C++ `Options` reconstruction writes; the parser is a
straight port of that key/value scheme. (Applying non-boot settings is later; Milestone 1 only reads
what boot needs.)

### 5.3 Boot state machine (`core::boot`)
Pure states + transitions (no I/O), so it is unit-testable and oracle-checked against the decompiled
branching:
```
Init → (single-instance ok) → LoadConfig → InitSubsystems
     → if !no_intro && !no_films: PlayFilms([pub_logo, mist_logo, intro])
     → Route: if level.is_some() || load.is_some() → BootIntoGame(stub)   // logs, then MainMenu
              else                                  → MainMenu
MainMenu → {NewGame→BootIntoGame(stub), Options→OptionsScreen,
            Cinematic→CinematicsScreen(stub), Credits→CreditsScreen, Exit→Quit}
```
`shell::app` executes the states: `instance` guard, `config` load, subsystem init (resource mounts via
`mll_fs`, window+present via `skin_ui`, audio via `muffle`), film playback, menu.

## 6. Menu system (TSV → skin_ui)

### 6.1 Model (`core::menu_model` + `core::menu_parse`)
A screen file is a tab-separated table: first row = column names, each later row = one widget keyed by
`name`. Parser yields:
```
struct Screen { region: Rect, background: Option<AssetPath>, widgets: Vec<Widget> }
struct Widget { name: String, kind: WidgetKind, region: Rect, tip: Option<String>, ... }
enum WidgetKind {
  Button { images:[AssetPath;3], sounds:[SoundName;3] },
  Image  { image: AssetPath },
  Video  { clip: AssetPath, looping: bool },        // widget row whose `image` is a .bik/.mp4
  Static { states: u32, images: Vec<AssetPath>, sound: Option<SoundName> }, // checkbox
  Slider { track: AssetPath, step: Option<f32> },
  Link   { image: AssetPath, target: String },       // OptionsMenu `link` column
}
```
Unknown columns are ignored forward-compatibly; empty cells → `None`. This is a superset covering
`MainMenu`, `Options*`, `System`, `Video`, `Audio`, `Credits*`, `SaveLoad`, `VideoMenu`.

### 6.2 Rendering & interaction (`shell::screens`)
Map each `Widget` to a `skin_ui` element: `Button` → `Hotspot<MenuAction>` (normal/selected/pushed
tga + hover/click sound + tip text), `Video` → the new `VideoWidget` (looping), `Image` → static blit,
`Static`/`Slider`/`Link` → their `skin_ui` analogs. A `ScreenManager` holds a stack; `MenuAction`
(`NewGame`/`Options`/`Cinematic`/`Credits`/`Exit`/`Back`) drives transitions. `.bik` paths in the TSV
are resolved to the transcoded `.mp4` (name-mapped).

`VideoWidget` and the TSV loader are added to **`skin_ui`** (generic, no game knowledge) so the future
in-game journal window and other screens reuse them.

## 7. Video pipeline

### 7.1 Offline (dev tool)
`tools/transcode_videos.sh` runs `ffmpeg -i <in>.bik -c:v libx264 -c:a aac <out>.mp4` for each film
and menu loop, writing `.mp4`s beside the `.bik`s in the game dir (or a sibling assets dir). ffmpeg is
**not** a project dependency and is **not** shipped; the `.mp4`s (like all game assets) are **not
committed** — read from `/Volumes/T7/...` at runtime. Documented in `crates/kdgame/README.md`.

### 7.2 Runtime (`crates/video`)
```
trait VideoSource {
  fn open(path) -> Result<Self>;
  fn next_frame(&mut self, now) -> Option<Frame>;   // Frame { rgba, w, h, pts }
  fn audio(&mut self) -> Option<AudioChunk>;         // routed through muffle/cpal
  fn finished(&self) -> bool;
}
```
Backends: `Openh264Source` (desktop/iPad: `symphonia` MP4 demux → `openh264` video → RGBA;
AAC → `symphonia` → cpal) and `HtmlVideoSource` (`wasm32`: an HTML `<video>` element composited into
the wgpu surface). Selected by `cfg(target_arch)`.

## 8. Cross-platform / iPad / web

- winit+wgpu already runs on macOS in `skin_ui`. iPad (Metal) and web (WASM + WebGPU/WebGL2) are
  reachable from the same code, provided the shell uses **async init** and a **non-blocking event
  loop** (design `shell::app` that way from day one) and asset I/O goes through the `mll_fs`
  `SubFs`/`FileSource` seams (swap the backend per platform later).
- Video is the only codec surface; the `VideoSource` seam keeps web on `<video>` and leaves a
  pure-Rust decoder as a future option without touching call sites.
- Milestone 1 ships/tests **desktop** targets; iPad/web are kept unblocked by construction, not built
  now.

## 9. Oracle & verification (Definition of Done)

Faithfulness is verified where it is meaningful; visual fidelity is deferred (same convention as
`startup`/`vis_mesh`).

1. **Golden TSV parse** — parse the SHIPPED `MainMenu.txt` (+ `OptionsMenu`/`System`/`Video`/`Credits`)
   to their exact `Screen`/`Widget` models (`tests/menu_golden.rs`), sabotage-checked.
2. **Golden config parse** — a real/representative `system.cfg` → exact dotted-key values
   (`tests/config_golden.rs`), sabotage-checked.
3. **CLI + boot state machine** — unit tests asserting the decompiled branching: `-nointro`/`-nofilms`
   skip the film queue; film order is `pub_logo, mist_logo, intro`; `-level`/`-load` route to
   BootIntoGame; menu actions transition correctly (`tests/boot_fsm.rs`).
4. **Video (behavioural/tolerant)** — decode a transcoded `.mp4` and check frame dimensions/count/pts
   monotonicity vs an ffmpeg reference (cross-decoder ⇒ tolerant, like the OGG oracle), env-gated on
   the asset being present.
5. **build_smoke** — headless wiring against the real `Scripts/interface` dir: load all Milestone-1
   screens + resolve their assets without a window (`tests/build_smoke.rs`).
6. **Visual gate — DEFERRED** — `tests/visual_gate.rs` present + green, skips with no reference,
   activates when a Screen-Recording-permitted wine capture of the original menu is dropped in
   (recipe `crates/kdgame/oracle/CAPTURE.md`).
7. `cargo test --workspace` green (no regression in the 6 engine crates + startup/skin_ui);
   `cargo fmt --check` + `cargo clippy --all-targets -- -D warnings` clean; `core` is
   `#![forbid(unsafe_code)]`.
8. **Manual smoke** (user, on Mac): `cargo run -p kdgame` opens the window, plays the (transcoded)
   intro films, shows the main menu with working hover/click/tips; `-nointro` skips to menu.

Ledger `crates/kdgame/oracle/portmap.json` maps recon target functions (`sub_46B020`, `sub_46BCE0`,
`sub_67A800`, `sub_4ADFB0`, `sub_48F550` config getter, `sub_43D2D0` flag test, `sub_4797D0`
menu/game branch) → our Rust symbols → how verified (an exe has no exports; not export-gated, like
`startup`). Divergences in `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.

## 10. Risks & open questions (resolve during planning/execution)
- **Exact film skip/keys & pause-audio timing** — infer from `sub_46BCE0`; pin during execution.
- **`system.cfg` exact grammar** — cross-check against the C++ `Options` reconstruction; a real file
  may need to be generated by running Options once (or hand-authored from known keys).
- **Menu button→action names** beyond the five in `MainMenu.txt` (submenus) — read each screen's TSV
  as its milestone-part is built.
- **openh264 packaging** (prebuilt vs source) and AAC-in-MP4 via `symphonia` feature flags — validate
  early in the video task; fallback = separate OGG audio track (symphonia-native) if AAC is fiddly.
- **Audio routing** of film sound through `muffle`/cpal vs a direct cpal stream — pick the simpler
  that reuses `muffle`.

## 11. Definition of "done" for Milestone 1
All of §9.1–§9.8 green + `portmap.json`/`KNOWN_DIVERGENCES.md`/`README.md` written +
`HANDOFF.md`/`docs/current.md` updated + branch finished via `superpowers:finishing-a-development-branch`.
The app runs and shows the real main menu from real data; the boot flow matches the original;
gameplay is explicitly deferred to Milestone 2.
