# kdgame Milestones 1–2 — known divergences and data findings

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
- **`-level` / New Game:** enter the M2 static renderer; `-load` remains a diagnostic because
  gameplay save restoration belongs to M8.
- **Options/Cinematics/Credits depth:** the MainMenu transition stack exists, but complete content,
  settings application, cinematics browser, and scrolling credits belong to later milestones.
- **Tip text:** TSV tip keys and `Tips.txt` are not yet rendered by `MenuScene`.
- **Visual oracle:** automated image comparison is deferred until a permitted capture of the
  original menu is available. Animated video regions will need masking/tolerant comparison.

## M2 static-level renderer boundaries

- **No `$lightmap` selection or base×lightmap multiplication.** Static geometry is deliberately
  base-texture-only. **Destination: M2.1.**
- **Unlit/full-bright material output.** There is no original light contribution, light probe, or
  lightmap darkness in the M2 shader. **Destination: M2.1.**
- **Opaque, two-sided depth-tested draw state.** Alpha/blend modes, material culling, z-bias,
  `trans`, and `nonsolid` are not faithful yet. **Destination: M2.2.**
- **No reflection, clampmap, or multipass stage execution.** `tcGen reflection` is excluded when
  choosing the one M2 base texture. **Destination: M2.3.**
- **No environment/sky shader rendering.** An environment shader can parse structurally but does
  not become a sky draw. **Destination: M2.3.**
- **No animated UVs, waves, `rgbGen`, `alphaGen`, or glow/emissive evaluation.** The only active
  texture-coordinate operation is static `tcMod scale`. **Destination: M2.4.**
- **No mipmap/filtering, batching/culling optimization, or pixel-fidelity gate.** The current
  texture upload and draw preparation prioritise observable geometry over original raster fidelity.
  **Destination: M2.5.**
- **Objects/entities, skeletons, and animation are inactive.** Their archive sections are retained
  structurally and their logical load stage remains in the trace. **Destination: M3.**
- **ACT scripts, quests, triggers, entry/exit transitions, and `.grid` gameplay are inactive.**
  **Destination: M4.**
- **Free developer camera replaces the original tactical camera.** WASD/QE/mouse/wheel/R are M2
  inspection controls, not a faithful camera. **Destination: M5.**
- **No shooting, weapons, damage, equipment, or inventory.** **Destination: M6.**
- **Runtime effects, dynamic lights, AI/spawners, and mission phases are inactive.** Effects and
  lights still complete immediately in the M2 stage trace. **Destination: M7.**
- **No save/load gameplay, HUD/pause, world audio, or remaining game screens/cinematics.** Sound
  archive sections are structurally retained but not played. **Destination: M8.**
- **Checkerboard fallback inventory:** 7 draw packets in `gigamarket`, 4 in `hall_temp`, 85 in
  `lift_temp`, and 247 in `suburbia_night` use the diagnostic checkerboard because their selected
  material has no usable active base stage. This is visible rather than silently dropped.
  **Destination: M2.3/M2.4/M2.5** (complete stage semantics and fidelity policy).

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
