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
| 1 | Large black areas on building walls | **Misdiagnosis, see #2.** Not caused by missing roofs (the port always drew them); routed to the actual `groundfon`/no-backdrop cause | **M2.5** |
| 2 | Roofs are never drawn | **Misdiagnosis, FIXED.** Roofs were never missing — recon + a visual capture confirmed `general/basis` already carries and renders both floors. The `+12` face field is the floor index (`{1, 2}`), and what was actually missing was the ability to *hide* the upper floor, the original `roof` HUD toggle's function. Added a `FloorVisibility` runtime toggle instead | done, M2.4 |
| 3 | Magenta patches on billboards/floors | **Fixed diagnosis:** the files exist as `.dds`; the port has no DDS decoder | **M2.3** |
| 4 | Billboard mirrored and upside down | **FIXED** — file V origin is top-left, the port was flipping it | done, `16163a7` |
| 5 | "Китайский квартал" sign upside down; should also rotate | Upside-down part **FIXED** with #4; the animation is animated-UV work | **M2.6** |
| 6 | No background/backdrop around the map | Sky/environment shader is not executed | **M2.5** |
| 7 | `level_capture` "did not start anything" | Not a defect — it is an offscreen test that writes PNGs, not a window | docs |
| 8 | Resizing the window aborted the process | **FIXED** — surface exceeded the downlevel 2048 texture limit | done, `450723e` |
| 9 | Mouse could not be released | **FIXED** — Escape now frees the pointer before leaving the level | done, `9f9a76d` |

### #2 roofs — corrected diagnosis (superseded the entry below; see M2.4 section)

The play-test's premise was wrong. `general/basis`'s `+12` face field is not "a small enum,
observed range `0..=2`" — it is the **floor index**, real range `{1, 2}` (never `0`) across all 32
shipped maps, and the port was already rendering both floors before this milestone (confirmed by an
offscreen capture of `h_house` showing its pitched roof). There is no missing geometry and no
missing loader. What was actually missing is the *ability to hide* the upper floor — the original's
`roof` HUD toggle. See "M2.4 per-floor visibility" below for what shipped and what recon still
could not pin down (the original's own draw-time consumer of the floor flag and its `roof` widget's
click handler — both unresolved, but non-blocking since the port implements its own toggle rather
than reproducing the original's exact mechanism).

**Product decision (user, 2026-07-28), unchanged by the correction:** the original could only show
roofs when the camera zoomed out far enough, and that restriction is deliberately NOT reproduced —
the port zooms freely and shows every floor by default.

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
- **`blendfunc add` shorthand is an unverified analogy, not a recon fact — and it is far more
  consequential than first measured.** Only `blendfunc blend` was confirmed against a hardcoded
  fixed-function call site (`sub_48D910`/`sub_4F4880`, §2); `add` ⇒ `(one, one)` is assumed by
  Quake3-family convention. A 2026-07-28 shell-script census claimed this affects exactly **1**
  shipped material (`tuchi`). **That was wrong: a parser-based re-measurement found 47** — 1 in
  `prison.shader` (`PFxWireShad`) and **46 in `Shaders.sys/effects.shader`**, covering essentially
  the entire tracer/muzzle-flash/hit-spark/glow vocabulary (`fire_fly`, `smoke_flash`, `halo`,
  `halo1`, `selection`/`selection_1`, `flash_flame`/`flash_gasjet`/`flash_wave`/`flash_cross1`/
  `flash_cross2`, 22 `tracer_*` definitions, 9 `hit_*` definitions). **`tuchi` is not among them at
  all.** This turns an assumption that was framed as "affects one material" into one that will
  govern the visual look of every tracer and muzzle flash once M2.6 renders effects — the risk was
  understated by 47×, not merely miscounted. `filter`/`modulate2x` have zero shipped occurrences.
  All three (`filter`/`modulate2x`/any other unmodeled `blendfunc` spelling) still fall through to
  opaque, but as of the fix-up below this is now recorded on `MaterialState.unmodeled.blend` rather
  than being indistinguishable from a genuine `one zero`.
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
- **`zbias` is a recon-confirmed engine keyword (`D3DRENDERSTATE_ZBIAS=47`, recon §8) — and, contrary
  to what was previously written here, it does appear in shipped data.** The original text claimed
  it "never appears in any of the 45 shipped `.shader` files"; a parser-based re-measurement found
  **38 occurrences**, all `zbias -1`, all in `Shaders.sys/effects.shader` (the same tracer/muzzle-
  flash/hit-spark family the `add`-shorthand correction above lists, e.g. `blood_spot`). Still out
  of scope for M2.2 (no `MaterialState` field consumes it), but M2.5/M2.6 will need a real decision
  about it, not the false assumption that it is hypothetical.
- **`nonsolid`** (31 of 3603 materials) is recorded on `MaterialState` and read by nothing yet — a
  trace/collision flag, not a render flag (recon §6 could not establish its original consumer
  either). Left unwired rather than guessed at; revisit if `trace.rs` gains material identity at
  the point it tests a face.
- **Unrecognized directives are now a counted diagnostic, not a silent default (2026-07-29 review
  fix).** An unrecognized `blendfunc` factor pair/shorthand/argument count, `cull <unknown>`,
  `alphaFunc` other than `gt0`/`ge128`, or `depthfunc` other than `equal` used to collapse into
  exactly the same `MaterialState` value as the field's genuine default — indistinguishable in both
  the struct and the corpus histogram. `MaterialState` now carries `unmodeled: UnmodeledDirectives`
  (`{ blend, cull, alpha_test, depth_compare }`), set at extraction time, so a reader can tell
  "genuinely opaque/two-sided/untested" from "we did not understand this shipped directive". Over
  the real corpus: `blend`/`cull`/`alpha_test` are all `0` (nothing shipped exercises them yet);
  `depth_compare` is `1` — `Shaders.sys/tip.shader`'s `TipLayer` has `depthfunc always` on its one
  and only (therefore selected) stage, which previously silently got the `depth_equal=false`
  default with no way to tell it apart from a material that simply omits `depthfunc`. The corpus
  census test (`tests/shader_corpus.rs`) now pins every histogram bucket and summary count with
  `assert_eq!` instead of only printing them, so a regression (e.g. every blend collapsing to
  `Opaque`) fails the test rather than only changing console output.

## M2.4 per-floor visibility — completed, with these findings

Corrects play-test row #2 above (was a misdiagnosis, not a missing-geometry bug). Recon:
`crates/kdgame/recon/ROOFS-AND-FLOORS.md`.

- **The `+12` face field is the floor index, not an unrelated small enum.** Real range `{1, 2}`
  across all 32 shipped maps (never `0`); `2` sits a story above `1` on every map, matching each
  map's `root/general/floors` container having exactly two named children, `floor1`/`floor2`. The
  original's `sub_41DB40` (`ld_loadlevelend`) reads it directly: `if (face[+12] > 1) flags |= 4`.
- **Draws are now bucketed by `(material, floor)` instead of material alone**
  (`project_basis_geometry`, `scene.rs`). Across the 32-map corpus this raises the draw count from
  what a material-only split would produce by 152 draws (7359 vs. 7207, +2.1%): 152 `(map,
  material)` pairs use the same material on both floors, so a material being used on the roof is
  not enough on its own to make it a "roof-only" material -- some ordinary materials are reused
  across stories. 6 of 32 maps (`command`, `final`, `prison`, `reactor`, `service`, `sewer`) have
  zero spanning materials (every material is floor-exclusive there); `factory` has the most at 19.
  Placed static objects and shared-mesh instances carry no `general/basis` floor tag at all; they
  get an explicit `Floor::Unassigned` rather than a silent default floor, and always render.
- **Runtime toggle, not the original's mechanism.** A `FloorVisibility` (`All` / `GroundOnly`) on
  `GpuLevel::render`, cycled by `KeyF` in the level scene, defaulting to `All`. This does not
  reproduce the original's `roof` HUD widget or its zoom-gated reveal (product decision, unchanged)
  — recon could not pin down either the original's draw-time consumer of the `+12`-derived flag bit
  or the `GameScreen`/`GameScreenController` click handler for the `roof` widget after two rounds
  (`ROOFS-AND-FLOORS.md` "Open items for follow-up" 1 and 4); both remain open recon questions but
  do not block the port, which implements the visible behavior (hide/show the upper floor) directly.
- **Still unresolved, not needed for this milestone:** the per-floor `transient/floors/floorN/basis`
  `MASCEV04` mesh repositories (one per floor, purpose untraced) and whether the original has any
  dynamic camera/player-floor-driven floor selection versus a static binary switch.

## M2.5 Chunk 1 (gamma-space target + multipass core) — completed, with these findings

Recon: `crates/kdgame/recon/MULTIPASS-AND-SKY.md`, `SHADER-CORPUS-CENSUS.md`,
`SHADER-RENDER-STATE.md`. Plan: `docs/superpowers/plans/2026-07-29-kdgame-m2.5-multipass.md`.

- **The level render path moved off sRGB entirely.** Textures and the level's atlas now upload as
  `Rgba8Unorm` (not `Rgba8UnormSrgb`); the main per-material/per-stage pass renders into a fixed
  non-sRGB intermediate target (`gpu.rs`'s `LEVEL_COLOR_FORMAT`) so the hardware blender operates
  directly on gamma-encoded bytes, matching the original's 8-bit D3D7 fixed-function device. A
  final full-screen blit (`present_blit.wgsl`) resolves into the caller's real surface, applying
  `gamma_to_linear` first when that surface is sRGB so its automatic encode-on-store reproduces the
  same bytes (`encode(decode(x)) == x`). `lightmap.wgsl`'s gamma↔linear round trip (needed under the
  old sRGB target to keep the fold's arithmetic in gamma space within one shader) is gone -- both
  its inputs and its output are raw gamma bytes now, so the round trip was pure overhead once the
  target itself stopped being sRGB.
- **`StageList`/`RenderStage` extraction is corpus-pinned, not just unit-tested.**
  `ShaderDef::stage_list()` re-measures the census's stage-count histogram (`0`:118, `1`:548,
  `2`:2063, `3`:826, `4`:48 — 3603 total) and its dominant sequence patterns directly against the
  real 45-file shipped corpus (`tests/shader_corpus.rs`), so a regression there fails a test instead
  of only a document. The §3 cross-check (`surfaceparam nolightmap` must never carry a `$lightmap`
  stage) was run for real: **0 violations across all 421 `nolightmap` definitions.**
- **The folded fast path is real and measured, not assumed.** `StageList::folds_to_lightmap_pair`
  (after dropping any `tcGen reflection` stage, since Chunk 1 does not draw that layer -- see
  below) matches **2353 of 3603** shipped definitions; **558** need the general N-pass path; the
  remaining **692** resolve to 0-or-1 stages and use the untouched M2/M2.2 selected-stage path
  unchanged. Across the full 32-map corpus's 7359 prepared draws: **4979 folded, 1316 general
  multipass, 1064 single-or-none.** The folded materials keep rendering through the exact,
  unmodified `lightmap.wgsl` single-draw pipeline M2.1 shipped (only the gamma-space change above
  touches it); only the general-path materials gained real per-stage draws.
- **`tcGen reflection` is skipped, not rendered, this chunk.** Recon confirmed it needs a per-vertex
  normal `GpuVertex` does not carry yet (Chunk 2 grows the vertex layout for this). Every stage
  carrying it is dropped from the sequence before folding/general-path decisions
  (`StageList::without_reflection_stages`), which has two consequences: (1) the 382-definition
  reflection-then-lightmap pattern (census pattern #2) degenerates to exactly the folded base+
  lightmap pair once the reflection stage is gone, so those materials silently take the fast path
  too; (2) a handful of materials whose FIRST remaining stage is a real alpha blend (e.g.
  `bar.shader::BSGlassShad`, stage 0 is the dropped reflection stage, stage 1 is `SRC_ALPHA
  INV_SRC_ALPHA` glass) lose the `depthwrite` their now-removed stage 0 specified, so that glass
  pane no longer seeds the depth buffer opaquely -- it blends translucently against whatever is
  behind it instead. Visually plausible for glass, but not what the shader author wrote. Revisit
  once Chunk 2 renders the reflection layer for real.
- **Depth compare is `LessEqual`, not `Less` — a documented assumption, not a recon-confirmed
  fact.** Design doc §2 requires this: every stage after the first has `ZWRITEENABLE` forced off but
  still depth-TESTS against the SAME triangle's identical interpolated depth stage 0 just wrote, so
  a strict `Less` would make it impossible for any later stage of one draw to ever pass. The D3D7
  device default (`D3DRENDERSTATE_ZFUNC = D3DCMP_LESSEQUAL`) is consistent with this but was not
  independently confirmed from the binary in this pass (`SHADER-RENDER-STATE.md` §5's own
  UNRESOLVED item) -- flagged here per the plan's explicit instruction, and on the recon backlog.
- **Two-sampler clamp/wrap selection, not a pipeline permutation.** Each decoded texture now builds
  two GPU bind-group variants sharing one underlying texture (`gpu.rs`'s `GpuTexture::{wrap,
  clamp}_bind_group`); a `clampmap` stage picks the clamp variant at draw time. The folded fast path
  itself still has no clamp support (unchanged from M2.1) -- `folds_to_lightmap_pair` deliberately
  excludes a `clampmap` base stage so it falls through to the general path instead, which does
  support it.
- **Reconfirmed: no material named `groundfon` exists anywhere in the shipped corpus**
  (`SHADER-CORPUS-CENSUS.md` §11, zero definitions), so it was never the cause of the play-test's
  "black mass" observation. What the black geometry in the captures actually is remains
  unidentified -- not investigated this chunk. It is not a Chunk 1 regression: pixel-diffing the
  `h_house`/`cityhall`/`china_town` before/after captures (plan task 5) found it visually
  unchanged, present in both, at the same extent -- only 0.3-1.0% of pixels differ between the two
  renders (the new reflection-less multiply/modulate layers, all far smaller and localized), and
  the mass itself is not among them.
- **`blendfunc add`/`filter`/`modulate2x` numeric expansion remains unverified** (recon Q5, three
  independent attempts, all negative) -- unchanged from M2.2, still an analogy-based assumption.

## M2 static-level renderer boundaries
- **`tcGen reflection` is parsed and structurally recognized, but not drawn.** M2.5 Chunk 1 skips
  any stage carrying it (see above); Chunk 2 grows the vertex layout with a normal and renders the
  view-space reflection UV for real. **Destination: M2.5 Chunk 2.**
- **No environment/sky shader rendering.** An environment shader can parse structurally but does
  not become a sky draw. Recon (`MULTIPASS-AND-SKY.md` Q4) confirmed this is a scene-assembly gap,
  not a missing renderer feature: skies are ordinary skybox geometry with ordinary materials
  (`env/front|left|back|right|up|down`), never loaded/placed by the port. **Destination: M2.5
  Chunk 2.**
- **No animated UVs, waves, `rgbGen`, `alphaGen`, or glow/emissive evaluation.** The only active
  texture-coordinate operation is static `tcMod scale`. **Destination: M2.6.**
- **No mipmap/filtering, batching/culling optimization, or pixel-fidelity gate.** The current
  texture upload and draw preparation prioritise observable geometry over original raster fidelity.
  **Destination: M2.7.**
- **Objects/entities, skeletons, and animation are inactive.** Their archive sections are retained
  structurally and their logical load stage remains in the trace. **Destination: M3.**
- **ACT scripts, quests, triggers, entry/exit transitions, and `.grid` gameplay are inactive.**
  **Destination: M4.**
- **Free developer camera replaces the original tactical camera.** WASD/QE/mouse/wheel/R/F are M2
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
