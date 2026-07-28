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

## M2.1 lightmaps — completed, with these findings

- **Rendered geometry moved to `general/basis`.** M2 rendered the `MASCEV04`
  `transient/floors/*/basis/mesh` repositories; the original renders the 44-byte 2-UV
  `general/basis` stream (load step 7, `sub_418890`), which is the only place a lightmap UV set
  exists. The two containers hold the same geometry (identical triangle counts and raw vertices),
  so this is a source change, not a content change. The repositories still decode and still feed
  tracing and the corpus gate.
- **Rest-rotation quaternion order was wrong.** The stream stores `(w,x,y,z)`; the port read
  `(x,y,z,w)`. Every shipped node carries the byte pattern `1,0,0,0`, so M2 had been rendering the
  entire world mirrored on Y and Z. Fixed in `vis`; the byte-exact `.mllev` oracle still passes
  because read and write were reordered symmetrically.
- **The multiply runs in gamma space, deliberately.** The original is a fixed-function 8-bit
  DirectDraw blend, so `DST_COLOR SRC_COLOR` (= `2 * base * light`) operates on encoded values.
  Multiplying linearized samples instead makes a neutral lightmap texel (128) darken the surface
  and renders levels near-black.
- **Absolute brightness is not oracle-verified.** The blend math, the neutral point, and the UV
  alignment are pinned by tests and by rendering shipped levels both ways, but no pixel comparison
  against the original exists yet. **Destination: M2.5 pixel-fidelity gate.**
- **`gigamarket` ships a corrupt lightmap `size` field** (`0x17300000` for `0x00300000`) with a
  correct payload. The original reads `size` bytes into a buffer sized from the dimensions, i.e. it
  reads toward 389 MB into a 3 MB allocation — an unbounded heap overflow in the stock engine and a
  candidate for the project's unexplained crashes. The port derives the length from the dimensions.
- **Non-finite lightmap UVs are zeroed, not rejected.** 26 of the 32 shipped maps carry a handful
  (3–354 components). The original never validates them.
- **`suburbia_night`, `hall_temp`, and `lift_temp` render fully untextured.** Their per-level
  `.shader` is absent or defines every material with an empty body, so every material falls back to
  the checkerboard. This predates M2.1 and is a data property, not a port defect.

## M2 static-level renderer boundaries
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
