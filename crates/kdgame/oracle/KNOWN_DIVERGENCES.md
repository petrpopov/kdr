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
  against the original exists yet. **Destination: M2.7 pixel-fidelity gate.**
- **`gigamarket` ships a corrupt lightmap `size` field** (`0x17300000` for `0x00300000`) with a
  correct payload. The original reads `size` bytes into a buffer sized from the dimensions, i.e. it
  reads toward 389 MB into a 3 MB allocation — an unbounded heap overflow in the stock engine and a
  candidate for the project's unexplained crashes. The port derives the length from the dimensions.
- **Non-finite lightmap UVs are zeroed, not rejected.** 26 of the 32 shipped maps carry a handful
  (3–354 components). The original never validates them.
- **`suburbia_night`, `hall_temp`, and `lift_temp` render fully untextured.** Their per-level
  `.shader` is absent or defines every material with an empty body, so every material falls back to
  the checkerboard. This predates M2.1 and is a data property, not a port defect.

## Findings from the 2026-07-28 manual play-test (h_house, china_town)

Nine observations, triaged. "Fixed now" means it belonged to already-completed work.

| # | Observation | Verdict | Where |
|---|---|---|---|
| 1 | Large black areas on building walls | Interior seen through missing roofs — same cause as #2 | see #2 |
| 2 | Roofs are never drawn | **Open, needs recon.** The original could toggle roof display per floor | **M2.4** |
| 3 | Magenta patches on billboards/floors | **Fixed diagnosis:** the files exist as `.dds`; the port has no DDS decoder | **M2.3** |
| 4 | Billboard mirrored and upside down | **FIXED** — file V origin is top-left, the port was flipping it | done, `16163a7` |
| 5 | "Китайский квартал" sign upside down; should also rotate | Upside-down part **FIXED** with #4; the animation is animated-UV work | **M2.6** |
| 6 | No background/backdrop around the map | Sky/environment shader is not executed | **M2.5** |
| 7 | `level_capture` "did not start anything" | Not a defect — it is an offscreen test that writes PNGs, not a window | docs |
| 8 | Resizing the window aborted the process | **FIXED** — surface exceeded the downlevel 2048 texture limit | done, `450723e` |
| 9 | Mouse could not be released | **FIXED** — Escape now frees the pointer before leaving the level | done, `9f9a76d` |

### #2 roofs — what is actually known

Not yet diagnosed; do not assume. `general/basis` faces carry a small enum at
byte `+12` whose observed range is `0..=2` across the entire corpus, which is
the most likely per-face classification (the original exposed a roof on/off
toggle, so some such flag must exist). The port currently draws every face
regardless, so if roof geometry were present it would already be visible — that
it is not suggests roofs live in a section the port does not yet read, or are
gated by state the port ignores. Resolve with recon before writing code.

**Product decision (user, 2026-07-28):** the original could only show roofs when
the camera could zoom out far enough, and that restriction is NOT to be
reproduced. The port should zoom freely and be able to display roofs.

### #3 DDS textures

20 texture references across the 32-map corpus resolve to nothing. They are not
missing data: the files ship as `.dds` (e.g. the shader asks for
`textures/art/graffity_1.tga` while the disk holds `textures/Art/Graffity_1.dds`),
and a few differ only by a suffix or subdirectory (`Graffity_1s.tga`,
`Signes/signs/Sign_Japan1.tga`). The corpus is overwhelmingly TGA — 2495 `.tga`
against 19 `.dds` — so this is a small bounded tail, not a format migration.
Needs a DDS decoder plus a resolution fallback.

## M2.2 per-material draw state — completed, with these findings

The original is a **real Direct3D7 fixed-function device**, not a software rasterizer (recon
`SHADER-RENDER-STATE.md`; this also corrects `recon/RECON.md` §1, fixed alongside this milestone).
`MaterialState` (blend/cull/alpha-test/depth/surfaceparam flags) is now extracted per material and
consumed by a pipeline cache keyed on `(blend, cull, depth_write, depth_compare, lightmapped)`
(`gpu.rs`); opaque draws render first in material-grouped order, then the transparent bucket sorted
back-to-front by camera distance. Measured live on the three captured maps: 4 permutations
(h_house), 6 (cityhall), 8 (china_town) — well under the dozen the corpus histogram predicted.

- **Winding convention settled by corpus measurement, not lore.** `wgpu::FrontFace::Cw` is the
  front-facing winding for this renderer (98.46% of 331150 basis triangles across all 32 maps wind
  clockwise viewed from their own stored outward normal; confirmed by an empirical NDC projection
  check through the port's actual camera, 99.998% of 253253 evaluated triangles). See
  `SHADER-RENDER-STATE.md`'s "Winding convention" section for the full measurement.
- **Unspecified `depthWrite` default is an assumption, not a recovered fact.** The engine's true
  default for a material that omits `depthWrite` entirely was not found in recon (§5,
  `sub_4B36B0`'s stage-0 field `this+74` is never observed being initialized). The port assumes
  **on** for an opaque (`one zero` / absent / modulate-fallback) selected stage and **off** for any
  other blend, with an explicit `depthwrite` directive always forcing it on. 387 of 3603 shipped
  materials (10.7%) have `depth_write=false` under this assumption.
- **`blendfunc add` shorthand is an unverified analogy, not a recon fact.** Only `blendfunc blend`
  was confirmed against a hardcoded fixed-function call site (`sub_48D910`/`sub_4F4880`, §2); `add`
  ⇒ `(one, one)` is assumed by Quake3-family convention and affects exactly **1** shipped material
  (`tuchi`, `spaceport.shader`/`spaceport_temp.shader`). `filter`/`modulate2x` have zero shipped
  occurrences and are not modeled at all (fall through to opaque like any unrecognized spelling).
- **Transparent back-to-front sort order is the port's own choice, not a recovered fact.** No
  translucent-surface sort/comparator was found anywhere in the exe (§7) — draw-order code was
  searched for and not located, so the original may not sort at all, may rely on a fixed material
  order, or may do something else entirely. Back-to-front by camera-to-centroid distance is simply
  the only ordering that is correct for the alpha-blend modes present, so the port does that and
  documents it as a port decision rather than a faithfulness claim.
- **Modulate-family (`dst_color …`) blend is a deliberate opaque-rendering fallback, not faithful
  multipass.** 2 of 3603 shipped materials select a `dst_color` source stage because they have no
  `one zero` stage to draw instead (a multipass material whose earlier stages this milestone does
  not draw); blending that stage against the bare background would be strictly wrong, so it renders
  **opaque** instead and is counted (`BlendMode::ModulateOpaqueFallback`) rather than hidden. True
  multipass drawing is deferred to M2.5.
- **`zbias` is a recon-confirmed engine keyword (`D3DRENDERSTATE_ZBIAS=47`, recon §8) that never
  appears in any of the 45 shipped `.shader` files.** Recorded for completeness; out of scope for
  the port until shipped data actually uses it.
- **`nonsolid`** (31 of 3603 materials) is recorded on `MaterialState` and read by nothing yet — a
  trace/collision flag, not a render flag (recon §6 could not establish its original consumer
  either). Left unwired rather than guessed at; revisit if `trace.rs` gains material identity at
  the point it tests a face.

## M2 static-level renderer boundaries
- **No reflection, clampmap, or multipass stage execution.** `tcGen reflection` is excluded when
  choosing the one M2 base texture. **Destination: M2.5.**
- **No environment/sky shader rendering.** An environment shader can parse structurally but does
  not become a sky draw. **Destination: M2.5.**
- **No animated UVs, waves, `rgbGen`, `alphaGen`, or glow/emissive evaluation.** The only active
  texture-coordinate operation is static `tcMod scale`. **Destination: M2.6.**
- **No mipmap/filtering, batching/culling optimization, or pixel-fidelity gate.** The current
  texture upload and draw preparation prioritise observable geometry over original raster fidelity.
  **Destination: M2.7.**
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
  **Destination: M2.5/M2.6/M2.7** (complete stage semantics and fidelity policy).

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
