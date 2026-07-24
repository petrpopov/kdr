# kdgame Milestone 1 — known divergences and data findings

## Deliberate platform substitutions

- **Video codec:** the original decodes Bink at runtime. The port reads offline-transcoded
  H.264 Annex-B (`.h264`) streams. `tools/transcode_videos.sh` uses H.264 baseline profile because
  OpenH264 otherwise drops B-frames, pads odd dimensions to even values, and writes Vorbis `.ogg`
  plus an `.fps` sidecar. ffmpeg is a developer tool and is not linked or shipped.
- **Timing:** shipped clips are not uniformly 15 fps (observed range: 10–30 fps). `Openh264Source`
  uses each transcode's `.fps` sidecar and falls back to 15 fps only if it is absent.
- **Single instance:** the original uses named Win32 mutex `CheckExistInstanceForPowerOfLaw`; the
  port uses an exclusive cross-platform lock file in the OS temporary directory.
- **Presentation:** the original software surface is presented through `winit` + `wgpu`.

## Milestone boundaries / incomplete fidelity

- **Film/menu audio:** `.ogg` tracks are generated but not yet routed through `muffle`/cpal.
  Button sound names (`mainmenu_button_*`) are also not resolved to files, so Milestone 1 is silent.
- **Launch mode:** `system.cfg`, `-fs`, `-windowed`, and `-config` are parsed, but the current scene
  presenter still opens one fixed 800×600 window. Fullscreen/profile application remains follow-up.
- **`-level` / `-load` / New Game:** correctly route to `IntoGame`, log the request, and show the
  menu because level loading and gameplay are Milestone 2.
- **Options/Cinematics/Credits depth:** the MainMenu transition stack exists, but complete content,
  settings application, cinematics browser, and scrolling credits belong to later milestones.
- **Tip text:** TSV tip keys and `Tips.txt` are not yet rendered by `MenuScene`.
- **Visual oracle:** automated image comparison is deferred until a permitted capture of the
  original menu is available. Animated video regions will need masking/tolerant comparison.

## Shipped-data findings

- MainMenu art is split across overlay packs: its background is in `kdr_scripts`, while button art
  is in `kdr_pictures`/`datavz`. Paths use Windows-style case-insensitive semantics.
- KDR MainMenu buttons are uncompressed 16-bit RGB555 TGAs. They declare one attribute bit but keep
  it zero in every pixel; treating that bit as alpha makes all labels invisible. `skin_ui::tga`
  detects this case and treats the image as opaque.
- Several `OptionsMenu.txt` references do not exist in the unpacked data
  (`MainMenu/video_touch.tga`, `audio.tga`, `gameplay.tga`, `system.tga`, etc.). Therefore the strict
  asset-resolution smoke gate covers the complete boot-critical MainMenu graph, while all milestone
  TSV files are still parse-gated.
- No real `system.cfg` exists in the mounted install as of 2026-07-24; `config_golden.rs` uses an
  always-on representative fixture and automatically validates a real file when generated.
