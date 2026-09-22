# АРХИВ: KNOWN_DIVERGENCES.md до ревизии 2026-09-22

> Этот файл — полная летопись реестра расхождений в том виде, в каком она была
> на момент ревизии 2026-09-22 (7877 строк, 221 секция ##/###, вехи M2→R→KDR).
> Ревизия перенесла АКТУАЛЬНЫЕ расхождения в `KNOWN_DIVERGENCES.md`; здесь текст
> не редактировался — ничего не потеряно. Записи «ЗАКРЫТО/СНЯТО/ОПРОВЕРГНУТО»
> внутри — часть летописи, не ревизии.

---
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
- **Only `general/basis` geometry receives the atlas — no placed object ever does** (fixed
  2026-07-31; recon annotation on `0x4B3900`). The original has three stage-draw drivers and they
  are not equivalent: level geometry reaches `sub_4B4020`, which draws every stage including type 3
  (`$lightmap`), while meshes reach `sub_4B3900`/`sub_4B40D0`, which skip a type-3 stage outright
  **and** set the material's `+1836` to `-1`, the flag `sub_4B36B0` reads to also refuse the folded
  base+lightmap pair. The port has no driver split to mirror and does not need one: `general/basis`
  is the only container with a second UV set, so an empty `RenderPiece::lightmap_uv` is exactly the
  geometry the original would have drawn through a mesh driver. Until this was fixed, **5478 draws /
  122053 triangles across the 32 maps** were multiplied by whatever single texel sits at the atlas's
  `(0,0)` corner — on `h_house` `[21,24,40]`, a factor of `(0.16,0.19,0.31)` under the 2× overbright:
  every prop, sign and billboard three to six times too dark and blue-shifted. The play-test
  complaint "the billboard on the right is darker than the original" was this; the visible case is
  `h_house`'s `PosterPic_2Shad` ("NPD POLICE", 4 stages ending in `$lightmap`) next to
  `PosterPic_1Shad` ("МЕДИКА КОРТ", the same shape without the stage), which always looked right.
  Gated by `level_corpus.rs::no_lightmapped_draw_is_built_from_geometry_without_a_second_uv_set`,
  sabotage-checked. Note this SUPERSEDES the earlier partial fix, which switched the gate from
  `surfaceparam nolightmap` to "has a `$lightmap` stage" and so only covered objects whose material
  lacks the stage.
- **`suburbia_night`, `hall_temp`, and `lift_temp` render fully untextured.** Their per-level
  `.shader` is absent or defines every material with an empty body, so every material falls back to
  the checkerboard. This predates M2.1 and is a data property, not a port defect.

## Findings from the 2026-07-28 manual play-test (h_house, china_town)

Nine observations, triaged. "Fixed now" means it belonged to already-completed work.

| # | Observation | Verdict | Where |
|---|---|---|---|
| 1 | Large black areas on building walls | **Misdiagnosis, RESOLVED, see M2.5 Chunk 2.** Not caused by missing roofs (the port always drew them), and not a `groundfon` material (no such name exists). It is real, shipped, deliberately opaque/unlit `*blackshad` geometry (`groundfon.tga`, a genuine 4x4 all-black texture) — faithful data, not a port defect; visible because the free-fly camera reaches angles the original's own camera apparently never did | done, M2.5 Chunk 2 |
| 2 | Roofs are never drawn | **Misdiagnosis, FIXED.** Roofs were never missing — recon + a visual capture confirmed `general/basis` already carries and renders both floors. The `+12` face field is the floor index (`{1, 2}`), and what was actually missing was the ability to *hide* the upper floor, the original `roof` HUD toggle's function. Added a `FloorVisibility` runtime toggle instead | done, M2.4 |
| 3 | Magenta patches on billboards/floors | **Fixed diagnosis:** the files exist as `.dds`; the port has no DDS decoder | **M2.3** |
| 4 | Billboard mirrored and upside down | **FIXED** — file V origin is top-left, the port was flipping it | done, `16163a7` |
| 5 | "Китайский квартал" sign upside down; should also rotate | Upside-down part **FIXED** with #4; the animation is animated-UV work | **M2.6** |
| 6 | No background/backdrop around the map | **FIXED** — skybox loading/placement closed the scene-assembly gap; 31 of 32 shipped maps now get one | done, M2.5 Chunk 2 |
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
  unchanged. **The following per-draw count supersedes this Chunk 1 snapshot:** a fresh current
  32-map corpus run after Chunk 2, M2.6, and `0b89a57` prepares **7545 draws: 3836 folded, 2617
  general multipass, and 1092 legacy single-or-none**. (The old 7359/4979/1316/1064 count was only
  valid before those routing changes.) The folded materials keep rendering through the exact,
  unmodified `lightmap.wgsl` single-draw pipeline M2.1 shipped (only the gamma-space change above
  touches it); only the general-path materials gained real per-stage draws.
- **`tcGen reflection` was skipped, not rendered, this chunk -- SUPERSEDED, see the M2.5 Chunk 2
  section below.** Recon confirmed it needs a per-vertex normal `GpuVertex` did not carry yet.
  Every stage carrying it was dropped from the sequence before folding/general-path decisions
  (`StageList::without_reflection_stages`, retired in Chunk 2), which had two consequences: (1) the
  382-definition reflection-then-lightmap pattern (census pattern #2) degenerated to exactly the
  folded base+lightmap pair once the reflection stage was gone, so those materials silently took
  the fast path too; (2) a handful of materials whose FIRST remaining stage was a real alpha blend
  (e.g. `bar.shader::BSGlassShad`, stage 0 was the dropped reflection stage, stage 1 is `SRC_ALPHA
  INV_SRC_ALPHA` glass) lost the `depthwrite` their now-removed stage 0 specified, so that glass
  pane no longer seeded the depth buffer opaquely -- it blended translucently against whatever was
  behind it instead. Chunk 2 renders the reflection layer for real and stopped dropping it, which
  fixes both consequences (see below for the re-measured fold/general/single counts).
- **Depth compare is `LessEqual`, not `Less` — RECON-CONFIRMED (superseded the "documented
  assumption" this bullet originally recorded).** Design doc §2 requires this: every stage after the
  first has `ZWRITEENABLE` forced off but still depth-TESTS against the SAME triangle's identical
  interpolated depth stage 0 just wrote, so a strict `Less` would make it impossible for any later
  stage of one draw to ever pass. `recon/ANIMATION-AND-COLOR.md` Q5 later confirmed this directly
  from the shader compiler's own back end (`sub_4B2E00` @ `0x4b2e00`): the per-stage
  `D3DRENDERSTATE_ZFUNC` field takes `ZFUNC = 4 = D3DCMP_LESSEQUAL` on the `v22 == 0` branch --
  depthFunc unspecified, the overwhelmingly common case in the corpus -- so `LessEqual` is the
  engine's own default-when-unspecified value, not merely a D3D7-device-default analogy.
- **Two-sampler clamp/wrap selection, not a pipeline permutation.** Each decoded texture now builds
  two GPU bind-group variants sharing one underlying texture (`gpu.rs`'s `GpuTexture::{wrap,
  clamp}_bind_group`); a `clampmap` stage picks the clamp variant at draw time. `folds_to_lightmap_pair`
  deliberately excludes a `clampmap` base stage from the folded TWO-stage pipeline (which has no
  per-stage sampler selection) so it falls through to the general path instead, which supports it.
  **CORRECTED (post-M2.7 review): this bullet originally overstated that as the whole story for
  `clampmap` -- it does not cover the single-stage case at all.** A single-stage `clampmap`
  material (every shipped skybox face, `level/skybox.rs`'s `env/*` materials -- 48 of them across
  31 maps) never reaches `folds_to_lightmap_pair` in the first place (that predicate only ever
  matches a two-stage sequence); it takes the LEGACY single-stage path
  (`ShaderDef::base_material`/`material_state`, `gpu.rs`'s `prepare_draw`) instead, and
  `MaterialState` had no `clamp` field at all there -- `prepare_draw` hard-coded `clamp: false`,
  silently repeat-addressing every skybox face. Fixed by adding `MaterialState::clamp` (populated
  from the selected stage, same source `RenderStage::clamp` reads) and threading it into
  `prepare_draw`'s `PreparedStage` instead of the hard-coded `false`; see
  `tests/shader_parser.rs`'s `material_state_marks_clamp_true_for_a_single_stage_clampmap_material`
  and `scene.rs`'s `a_single_stage_clampmap_material_gets_clamp_addressing_through_the_legacy_path`.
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

## M2.5 Chunk 2 (`tcGen reflection` + skybox) -- completed, with these findings

Recon: `MULTIPASS-AND-SKY.md` Q2/Q4. Plan:
`docs/superpowers/plans/2026-07-29-kdgame-m2.5-multipass.md` tasks 6-7.

- **`tcGen reflection` now renders.** `GpuVertex` grew a `normal: [f32; 3]` field (measured against
  the whole 32-map corpus: both `general/basis` and every shipped `MASCEV04` mesh piece carry one
  for 100% of their vertices -- 5750/5750 shared-mesh pieces, 1574/1574 static-mesh pieces, zero
  length mismatches -- so the `[0, 0, 1]` fallback is defensive, not something shipped data
  exercises). A new `reflection.wgsl` pipeline (`gpu.rs`'s `ShaderKind::Reflection`) reflects the
  view-space incident vector (the view-space vertex position itself, since the eye sits at the
  view-space origin) about the view-space normal and samples with the result's `xy` as the UV,
  unscaled -- the direct WGSL transcription of recon's `D3DTSS_TCI_CAMERASPACEREFLECTIONVECTOR` +
  `D3DTTFF_COUNT3` finding. `CameraUniform` grew a `view: [f32; 16]` field alongside
  `view_projection` so the shader has view space to work in.
  - **Documented assumption, not a recon fact:** the normal transform uses the plain 3x3
    rotation/scale part of `view * model`, not its inverse-transpose. Exact for every rigid
    placement (rotation + translation + uniform scale); a non-uniform-scale placement would
    distort the reflected direction. Fixed-function T&L performs this transform in hardware, and no
    recon evidence pins its exact convention.
  - **Documented assumption, not a recon fact:** which two of the three D3D-generated components a
    2D texture stage samples (assumed `u = R.x`, `v = R.y`) and their sign convention.
  - **Visual check performed:** captured `h_house` from outside its `HHB2Window_1Shad` facade
    (`textures/f_x/reflection_1.tga` reflection stage blended `DST_COLOR SRC_COLOR` over an opaque
    `textures/windows/glassbp.tga` base) at two camera yaws (-90° and -70°, `KDR_CAPTURE_POSE`).
    Both captures show a diagonal specular highlight band sweeping across the brick facade that
    shifts position and shape between the two angles -- exactly the view-dependent signature a
    static decal or lightmap bake cannot produce, and consistent with a genuine per-fragment
    reflection. Not a pixel-exact oracle comparison (none exists), but a positive, specifically
    view-angle-dependent result.
- **`folds_to_lightmap_pair` no longer drops `tcGen reflection` stages first.** Chunk 1's version
  dropped any reflection stage before checking the fold, which let the census's 382-definition
  reflection-then-lightmap pattern (and several smaller siblings) collapse to the folded shape and
  silently skip drawing the reflection layer entirely. Chunk 2 renders that layer for real, so a
  genuine 3-stage base+reflection+lightmap material must NOT fold -- it now operates on the raw,
  unfiltered stage list. Re-measured against the mounted corpus: **folded drops from 2353 to 1879**
  (almost exactly census pattern #1 alone), **general_multipass grows from 558 to 1058** (the
  382-definition reflection pattern plus its siblings, now drawing all their stages), and
  **single_or_none shrinks from 692 to 666** (the ~10 materials whose only non-reflection stage
  used to look like the whole definition once the reflection stage was dropped). `StageList`'s
  `without_reflection_stages` method is retired; nothing needs it anymore.
- **Skybox loading and placement closes the M2 scene-assembly gap.** New `level/skybox.rs`:
  `Scripts/levels.txt`'s `Longshot` column names each level's skybox `.shader` file; a new
  `GameScene::load_from_bytes_with_trace` step resolves it, parses the six `env/front|left|back|
  right|up|down` materials, builds a six-quad cube centered on the level's own bounds (half-extent
  `far_plane * 0.6`, sized off the SAME framing the level's camera uses), and merges it into the
  level through the exact same `assemble_static_level` path as ordinary geometry (`Floor::
  Unassigned`, so it never hides behind the per-floor toggle) -- no new renderer mechanism needed.
  - **31 of the 32 shipped maps get a real, fully-textured skybox.** Measured directly:
    `suburbia_night` is the only one with no row in `levels.txt` at all (tolerated -- no skybox, no
    error). Every other row's `Longshot` reference resolves to a real `.shader` file defining all
    six materials, and all 48 texture references (8 distinct environment files × 6 faces) resolve
    to real shipped `.tga` files -- zero missing. The loader tolerates every failure mode
    individually (unreadable `levels.txt`, no row, a blank/`none` cell, an unparsable `.shader`
    file, or an `assemble_static_level` failure): each logs a diagnostic and the level still loads
    without a skybox, never a hard failure.
  - **Deliberate correction, not a recon fact: every skybox material is force-marked
    `surfaceParam nolightmap` before assembly**, unless it already says so. Every shipped skybox
    material has exactly one stage (an opaque `clampmap`, no `$lightmap` stage), so the original
    never applies any ambient-lightmap multiply to it. But `MaterialState::lightmapped` (M2.1/M2.2)
    defaults to "on" for any single-stage material lacking an explicit `nolightmap`, on the
    assumption (true of every ordinary shipped level material measured) that authors always pair
    the two. Skybox `.shader` files are the first data this port loads that violates that pairing;
    without the correction, every skybox face on a lightmapped level would sample the level's
    lightmap atlas at UV (0,0) (the sky piece's lightmap-UV fallback, since it carries none) and
    multiply that arbitrary atlas texel into the sky texture.
  - **Captures confirm the fix visually.** `h_house`/`cityhall`/`china_town` (all three resolve to
    `shaders.sys/environment_new/down_city`, a "looking down at a lit city at night" skybox: dark
    `up` face, a warm lit cityscape on `front`/`left`/`back`/`right`/`down`) now show that
    background filling the frame instead of the flat navy clear color. Coverage in the offscreen
    capture jumped accordingly (e.g. `china_town` 0.155 -> 0.986) since the sky now fills nearly the
    entire view instead of the small window the level geometry itself occupied.
  - **"The skybox does not follow the camera" and "which world axis is front/left/etc." --
    SUPERSEDED, see the M2.5 Chunk 2 follow-up section below.** The static, bounds-centered cube
    this chunk shipped is what the manual play-test's screenshots (`h_house.png`/`china_town.png`)
    caught as a near-field "room" with scrambled/mirrored faces and a gap between them; both are
    fixed there.
- **The "large black mass" from the 2026-07-28 play-test is real, shipped, deliberately opaque and
  unlit geometry -- not a `groundfon` material (reconfirmed: no such name exists) and not a port
  defect.** Identified directly: `h_house` alone has 9 materials named `*blackshad`
  (`hhb1blackshad`, `hhb2blackshad`, `hhmblackshad`, `msblackshad`, `ms_black_2shad`,
  `hhmblack_2shad`, `hhb2black_2shad`, `boardblackshad`, `hhblblackshad`; 13 `(material, floor)`
  draws total), `china_town` has 7 (`cb1blackshad`, `cb2blackshad`, `cb3blackshad`,
  `baseblackshad`, `metroblackshad`, `machtblackshad`, `gateblackshad`; 10 draws), all with a
  single stage -- `map textures/surface/groundfon.tga`, `blendFunc ONE ZERO` (opaque),
  `surfaceParam nolightmap` -- and `groundfon.tga` decodes to a genuine, deliberately-authored
  4x4-pixel, all-zero-byte 24-bit TGA (66 bytes on disk, verified byte-for-byte), not a decode
  failure or missing-texture fallback (h_house/china_town both load with `fallback=0`). Some of
  these spans are large: `china_town`'s `baseblackshad` alone covers `x=[0, 80] y=[0, 80] z=[-1.5,
  5]`, essentially the level's entire footprint at its lowest elevation. This is faithful,
  intentionally-authored level geometry (an opaque black backdrop/base slab, exactly what its own
  shader says to draw), not something the port invented or mis-rendered. It becomes visible to the
  player because this port's free-fly inspection camera (already a documented divergence, see
  below) can view it from angles/distances the original's own restricted camera apparently never
  reached -- not because the renderer draws something the original wouldn't. `oracle/
  KNOWN_DIVERGENCES.md`'s prior "opaque `groundfon` boundary material" description is corrected by
  this entry: real material names, real single-stage/no-lightmap state, real (if small on a 4x4
  texture) shipped texture data.

## M2.5 Chunk 2 follow-up (M2.7): skybox camera-centering + orientation fix

The manual play-test's screenshots (`/tmp/kdr_m25c2/h_house.png`, `china_town.png`) showed the
Chunk 2 skybox reading as a near-field "room": strong per-face perspective, some faces
rotated/mirrored relative to their neighbours, and a horizontal band of the raw clear color where
the cube failed to close. Fixed; findings below.

- **Bounded recon settled the "level-file section vs. engine-generated" question the original Q4
  left open: the six faces are engine-generated, not level-file data.** `kdgame.exe`'s
  `PoLGameLevel` constructor (both overloads, `sub_41BE60`/`sub_41C090`) unconditionally embeds one
  `LongShot` member (`sub_4133C0`, RTTI class name confirmed via `??_R0?AVLongShot@@@8` and its
  vtable `??_7LongShot@@6B@`), whose own constructor literally builds six `SimpleTexturedObject`
  instances named `env/down`, `env/up`, `env/right`, `env/left`, `env/front`, `env/back` --
  string-constructed in the decompiled constructor, not read from any `.mllev` section (`sub_4133C0`
  ends by checking a `game.environment` config key, which enables/disables the whole set of 6
  rather than reading them from data). So the port's earlier flat background was correctly diagnosed
  as a scene-assembly gap (the level constructor's own equivalent of `LongShot` never existed), but
  the six faces were never something a level file *could* have supplied in the first place.
  **What bounded recon could NOT establish, and is therefore still a reconstruction, not a recovered
  fact:** `LongShot`'s own vtable has exactly one virtual (the destructor) -- there is no per-frame
  "update"/"render" method of its own to decompile. Its shared `SimpleTexturedObject`/`TexObject`
  vtable is referenced from 24+ unrelated call sites across the binary (a generic textured-object
  primitive used for far more than skies), so isolating whichever generic per-frame game code
  repositions these six objects relative to the camera was outside this pass's ~12-decompile budget.
  The camera-centering, exact extent, and depth-write behavior below are this port's own
  self-consistent reconstruction of the "classic distant skybox" convention (recentered every frame,
  never occludes anything by depth), not a recovered original render path.
- **The cube is now re-centered on the camera every frame (`gpu.rs`'s new `Floor::Sky`), fixing the
  "room, not distant environment" symptom.** `level/skybox.rs`'s six quads are built once around the
  world origin; a `Floor::Sky` draw's `PreparedDraw::model` (otherwise baked once at level-prepare
  time, like every other draw) is instead rewritten to `translate(camera.position())` by
  `GpuLevel::render` every single frame, before the main pass. This makes the cube's apparent
  size/distance invariant to camera translation (only rotation changes what's on screen) -- verified
  directly: `china_town` renders byte-identical sky content at `(40,40,25,0,0)` and `(40,40,80,0,0)`
  (translating the camera 55 units straight up changes nothing about the sky face filling the
  screen), the correct signature of a parallax-free "at infinity" background.
- **Far-plane clipping, worked through explicitly (this bug's root cause for the blue band):** a
  camera sitting at the exact center of a cube sees its farthest visible point -- a CORNER, not a
  face center -- at distance `half_extent * sqrt(3)`, not `half_extent`. The half-extent this fix
  first tried (`far_plane * 0.9`) satisfied the face-center distance but let every corner/edge region
  of the cube exceed `far_plane()` and clip, punching the exact gap the play-test's screenshot showed
  (confirmed by sampling: the visible band's pixels were exactly `(46, 59, 77)`, this crate's own
  `CLEAR_COLOR`, byte-for-byte). Fixed by sizing off the corner distance instead:
  `half_extent = far_plane() * 0.9 / sqrt(3)` (`scene.rs`'s `load_skybox`). Verified empirically
  post-fix: an offscreen capture's `coverage` statistic (fraction of pixels not near `CLEAR_COLOR`)
  reads `1.000` at every one of four cardinal yaws (0/90/180/270) and at pitch ±89° -- no clear-color
  leak from any viewing direction.
- **Depth: `Floor::Sky` never writes depth (`gpu.rs`'s `pipeline_key_for_stage`), regardless of what
  its `.shader` resolved.** A camera-centered cube's own clip-space depth is meaningless for
  occluding anything else, and the opaque bucket does not sort its draws (`GpuLevel::draw_order`),
  so leaving depth-write on would make correct occlusion depend on accidental draw order. With it
  off, real level geometry always shows through the sky correctly regardless of order -- verified
  directly: pointed straight down (pitch -89°) from above `china_town`'s rooftops, the capture shows
  the level's own floor geometry, not the sky's `down` face, exactly as expected since the level
  geometry is much closer to the camera than `half_extent`.
- **Face orientation was scrambled because every face used the SAME `(u_axis, v_axis)` pick keyed
  only by its main axis, independent of sign** -- mirroring every negative-sign face against its
  positive-sign counterpart and giving the `up`/`down` faces an arbitrary, inconsistent basis.
  Replaced with a derived per-face `(right, up)` basis (`skybox.rs`'s `Face`): for the four side
  faces, `right = view × WORLD_UP`, `up = right × view` -- exactly `camera.rs`'s own
  `Camera::right()`/"camera up" formulas applied to a virtual camera looking along that face's
  outward normal. For `up`/`down`, where that formula degenerates (`view` parallel to `WORLD_UP`),
  the basis is the LIMIT of the same formula approaching either pole along the `yaw = 0` meridian
  from inside the valid pitch range (both poles converge to `right = +X`, matching `camera.rs`'s own
  `right()` in the same limit). This guarantees all four side faces share one `up` (`+Z`, world up),
  so the horizon is level and continuous with no face rotated relative to its neighbours, and
  verified algebraically (and by unit test) that adjacent faces meet at their shared cube edge at
  the exact same physical point for the same edge parameter, with no mirroring across the seam.
  **Still a reconstruction, not a recon fact:** nothing pins which world axis the original authoring
  tool meant by "front" vs. "left" etc., or which way each face's source image was meant to be
  oriented -- this is the best internally self-consistent convention available, not a recovered one.
- **Visual verification (offscreen captures, `KDR_CAPTURE_POSE`).** The default (bounds-framing)
  camera pose for `h_house`/`china_town`/`cityhall` now shows a continuous dark-ground-to-lit-city
  backdrop with no blue gap and figures/signage the right way up (previously upside-down/mirrored).
  Four cardinal-yaw captures at a fixed position (`40,40,80,{0,90,180,270},0`) each show a level
  horizon and a coherent, differently-themed face per direction, with `coverage=1.000` (no
  clear-color leak) in every one. Pitch ±89° captures show a plain distant sky gradient looking up
  and the level's own occluding rooftop geometry looking straight down. Not a pixel-exact oracle
  comparison (none exists for this level-file-independent, engine-synthesized object) -- a positive,
  self-consistency result, per this section's own "reconstruction, not recovered" labeling above.

## M2.7 items 1-2 (per-asset front face + mipmaps/filtering) — completed, with these findings

- **Per-asset front face (item 1).** `SHADER-RENDER-STATE.md`'s "Object-mesh winding — second
  measurement round" found the earlier 80.4%/19.4% aggregate object-triangle split is bimodal per
  shared-mesh asset, not per-triangle noise. `level/winding.rs`'s `vote_front_face_polarity` now
  majority-votes a `FrontFacePolarity` (`MatchesBasis`/`Reversed`/`Ambiguous`) once per
  [`RenderPiece`], at prepare time, using the SAME method the recon measurement used (`cross(v1-v0,
  v2-v0)` dotted against the unnormalized mean of the triangle's stored normals). The **90%
  majority threshold is not a round number chosen for this task** — it is the exact per-component
  cutoff `SHADER-RENDER-STATE.md`'s Test 2b already used to produce the cited 79.84%/14.06%/6.10%
  split; a different cutoff would silently repartition the corpus and no longer match those
  figures. `gpu.rs`'s `effective_cull`/`effective_front_face` now honor a majority-polarity
  `Floor::Unassigned` draw's material `cull` (pairing `MatchesBasis` with `Cw`, `Reversed` with
  `Ccw`); an `Ambiguous` draw still forces `CullMode::None`, unchanged from M2.2/M2.6.
  `general/basis` (`Floor::Numbered`) keeps its own settled convention untouched.
  - **Not resolved, and not needed to be:** whether the ~14% "Reversed" minority's own *winding* or
    its *normals* is the authoring mistake. A per-asset polarity flag only needs the
    winding-vs-screen relationship (Fact 2's Cw/Ccw mapping), not which explanation is "true."
  - **Known mirrored-placement divergence:** the per-asset vote is made in local space and
    `effective_front_face` does not incorporate `sign(det(model))`. A mirrored placement therefore
    reverses its on-screen winding, so a `MatchesBasis` asset can be culled from the wrong side.
    `SHADER-RENDER-STATE.md` measured only 16 mirrored triangles out of 126236 placed-object
    triangles, and its unresolved item 2 still asks whether the original flips cull for such
    transforms. M2.7 now culls these draws, so this is a real but negligible-fidelity risk; no
    speculative fix is applied until recon resolves the original behavior.
  - **Measured on the real corpus (per placed-object draw/piece, not per unique shared-mesh
    asset — see below for why the two numbers differ):** 5786 `Floor::Unassigned` draws across all
    32 maps (4148 `MatchesBasis`, 583 `Reversed`, 1055 `Ambiguous`); 126236 placed-object triangles
    (85661/4841/35734, i.e. 71.69% now honor `cull back`, 28.31% stay two-sided). This differs
    substantially from the recon doc's per-unique-asset ~94%/~6% split: this measurement is
    triangle-*instance*-weighted (a frequently-placed ambiguous asset, e.g. glass/foliage/decal
    cards, counts once per placement, not once per distinct mesh), and the recon's per-unique-asset
    figure and this placement-weighted figure are both correct measurements of different things.
    Not independently re-verified WHY ambiguous assets are placed disproportionately often; a
    plausible but unconfirmed hypothesis (common double-sided decor like glass/foliage repeats a
    lot per level) is not stated as fact here.
  - **Visual verification:** the fix removes a large solid-color band that filled roughly the
    middle third of the frame in all three `KDR_CAPTURE_DIR` reference maps (`h_house`, `cityhall`,
    `china_town`) before this change — a large `Floor::Unassigned` asset whose wrong (back) side was
    being drawn toward the camera under the old blanket `CullMode::None`. Real geometry (previously
    hidden behind it) is visible in the fixed captures instead.
  - **Real GPU pixel-readback regression test:** `gpu_smoke.rs`'s
    `per_asset_front_face_culls_majority_polarity_object_geometry_and_leaves_ambiguous_geometry_two_sided`
    proves both halves — a majority-polarity `Floor::Unassigned` draw now renders from its own front
    (outward-normal) side and is culled from behind (previously visible from both sides); a
    genuinely mixed-winding draw (two translated, oppositely-wound copies of the same triangle,
    built to guarantee an even 1-vs-1 polarity split regardless of which absolute winding this
    camera pose treats as clockwise) still renders both halves two-sided.
  - **Pipeline-permutation growth (measured, not predicted):** `front_face` joined `PipelineKey`
    (previously fixed `Cw` for the whole render pass). Real per-map `live_pipelines` on the 32-map
    corpus: 2–32 (`hall_temp`/`suburbia_night` lowest, `police_dept` highest), sum 577 across 31 of
    32 maps (`stone_park` failed to build under the census script's own conservative 2048px device
    texture-dimension limit — a measurement-harness limitation, not a product bug; the real
    application requests higher limits). The three `KDR_CAPTURE_DIR` reference maps:
    `h_house`=17, `cityhall`=24, `china_town`=28.

- **Mipmaps and filtering (item 2).** `nomipmap` (a bare per-stage keyword, 40 shipped occurrences)
  uploads a single mip level, via a new `no_mipmap` field threaded through
  `BaseMaterial`/`RenderStage`/`MaterialState`/`PreparedStage`/`StageInput` from the same selected
  stage `base_material`/`material_state`/`stage_list` already read blend/alpha/depth from.
  `nopicmip` (39 occurrences) is parsed onto the same types (`no_picmip`) but deliberately never
  consulted anywhere — this port has no texture-detail-reduction knob to honor it with.
  - **Gamma-space downsampling, not linear (documented choice, not a recon fact).** `level/mipmap.rs`'s
    hand-written box-filter downsampler averages already gamma-encoded RGBA8 bytes directly,
    without linearizing first — consistent with M2.5's blending-space decision that this port's
    whole level-texture path stays non-sRGB/gamma-encoded end to end (the original is a
    fixed-function D3D7 device with no linear-light stage anywhere).
  - **The generator itself is now the original's, read off the disassembly (2026-07-31).** Three
    divergences were found and fixed in `level/mipmap.rs`; all three are recon facts, checked in
    the disassembler rather than in Hex-Rays output, and the module's own doc comment carries the
    addresses:
    1. **Truncation, not rounding.** `sub_4F59E0` @ `0x4F59E0` divides its four-sample accumulator
       with a bare `shr acc, 2` (`0x004f5be4` and the three matching sites) — no `+2` bias. The
       port previously computed `(sum + count/2) / count`. Consequence: every generated level is
       biased ~0.5/255 darker per level than before, which is what the original produced.
    2. **A hard 2x2 window with a duplicated edge, not a covering rectangle.** The inner counter is
       a literal `2`; at an odd dimension the trailing column/row runs the same code with its step
       zeroed (`0x004f5c58`, `0x004f5ca4`), so the edge texel averages with itself. Destination
       size is `(w+1)>>1` / `(h+1)>>1` (`sub_4F5870` @ `0x4F5870`) — halving **rounds up**. The
       port previously halved down and used a proportional partition over the full covered
       rectangle.
    3. **The chain stops at 2, never 1x1.** `sub_4BF530` @ `0x4BF530` writes
       `dwMipMapCount = ceil(log2(min(w, h)))`, which counts the base level; `min(w, h) <= 1` gets
       no mips at all (neither `DDSD_MIPMAPCOUNT` nor `DDSCAPS_MIPMAP` set). 512x512 → 9 levels,
       256x256 → 8, 64x64 → 6, 256x64 → 6. The port previously ran down to 1x1.
    Measured effect on the `h_house` reference frame (`shoot` example, pose `44,22,8,8,-20`,
    800x600): mean luma 27.240 → 26.911, std 20.035 → 19.847, 27.8% of pixels changed, max change
    11.6/255 — a small uniform darkening, no structural change. The residual "our image is softer
    than the original by about a LOD" question is **not** explained by any of this and stays open.
  - **Non-power-of-two textures get a shorter generated chain than the original (port
    limitation).** The original halves by rounding up; wgpu (like every modern API) defines mip
    level N as `max(1, base >> N)` and rejects a `write_texture` that disagrees. The two rules
    agree for every power-of-two texture — which is all the original's D3D7 hardware could sample
    — and diverge from the first odd dimension onward, so `gpu.rs`'s `mip_upload_levels` stops the
    generated chain at that first divergence rather than resampling levels the original never
    produced. A non-power-of-two texture therefore uploads fewer levels here than the original
    created. Covered by `a_generated_chain_stops_where_it_would_stop_agreeing_with_wgpus_mip_sizes`.
  - **Shipped DDS mips preferred over generated ones.** `dds.rs`'s `decode_mip_chain` reads a DDS
    file's own embedded chain (level 0 first); `Assets::texture_rgba` attaches levels beyond 0 to
    `DecodedTexture::shipped_mips`; `gpu.rs`'s texture upload (`mip_upload_levels`) uses those
    instead of generating a chain by hand whenever they exist, `nomipmap` permitting. Verified
    against the real shipped 10-level file the plan itself cites
    (`textures/Power_of_Law/tile/pd_met_constr_alpha.dds`, BC3/DXT3, 512x512): all 10 levels decode
    byte-exact-sized (512→256→…→1, matching the file's own declared per-level block-compressed
    sizes with zero slack). **Measured on the real 32-map corpus, none of the shipped multi-level
    DDS files happen to be referenced by any of the 32 shipped levels' materials** — of 1040
    distinct textures across the corpus, 1030 take a generated chain and 10 are `nomipmap`
    (single level); 0 took a shipped chain. The two files in the whole T7 corpus known to carry a
    real multi-level chain (`pd_met_constr_alpha.dds`, `whw_body.DDS`, both 10 levels) exist and
    decode correctly (proven by the `dds.rs`/`level_assets.rs` unit tests), they are simply not
    used by any of these 32 levels' shaders — an honest corpus fact, not a code gap.
  - **Trilinear filtering** (`mag_filter`/`min_filter`/`mipmap_filter` all `Linear`) replaces the
    pre-M2.7 point-sampled default for both base-texture samplers (repeat and clamp); the lightmap
    atlas sampler is unaffected (still Linear mag/min, Nearest mipmap — it is always a single
    level). This is a deliberate simplification of the original's actual per-material filtering
    mode, which was not recovered from the binary.

### Triage: apparent "texture detail loss" at `commit 35362eb` vs `79cca6b` — not a bug, aliasing removed

A follow-up review compared `h_house.png` at `35362eb` (this milestone) against its parent
`79cca6b`, at the capture harness's default (bounds-framed, whole-building overview) camera pose,
and found the pitched-roof rib detail and a wall's corrugated-panel pattern had gone from "sharp" to
"nearly flat, washed-out". The four candidate causes from the task brief were each checked directly,
not assumed:

1. **Mip data vs. declared level count — ruled out by code shape, not just inspection.**
   `gpu.rs`'s `create_texture` derives `mip_level_count` as `1 + mip_upload_levels(..).len()` and
   then uploads exactly that many `write_texture` calls in the same loop that produced the count —
   there is no separate "declared" field that could drift from what is actually written. Structurally
   impossible to under-populate a declared level count here.
2. **The downsampler itself — verified with the exact synthetic cases the task asked for.** Added
   two unit tests to `mipmap.rs`: a fine checkerboard downsamples to flat mid-grey
   (`a_fine_checkerboard_downsamples_to_flat_mid_grey`, exact value 128 at the time, given the box
   filter's round-to-nearest — since the 2026-07-31 recon fix that value is 127, the original's
   truncating `shr acc, 2`), and a hard half-black/half-white vertical split stays a sharp split,
   not a blur, at every generated level (`a_half_black_half_white_split_stays_a_split_not_a_blur`).
   Both pass. No bug found *for this triage question*; the recon pass later did find three real
   divergences in the generator (see the section above), none of which change sharpness.
3. **Sampler configuration.** No `lod_min_clamp`/`lod_max_clamp` override (both samplers use the
   `wgpu` default `0.0..32.0`, i.e. "every level is eligible") and no LOD bias anywhere in the code.
   Anisotropic filtering was NOT enabled (`anisotropy_clamp` defaults to `1`); tried setting it to
   `16` on the repeat/clamp samplers as an experiment — it made **no measurable difference** to the
   washed-out wall/roof in the reference capture, because those surfaces are viewed close to
   head-on at the default pose (anisotropic filtering only helps grazingly-angled surfaces, where
   the two UV-derivative axes differ sharply in magnitude). Reverted; not included in this change,
   since the brief is explicit that a sampler change must be justified by a measurement, and this
   one measured as a no-op for the observed regression.
4. **UV derivatives from `tcMod scale` — the actual, evidenced cause.** Instrumented a debug build
   to dump every `h_house` draw's resolved `uv_scale`. Many `general/basis` materials tile
   aggressively: `groundfon.tga`/`floorblock_27.tga` at `[50, 50]`/`[30, 30]`, and the specific wall
   behind the washed-out region (`hhmdepwall_1shad`, `textures/brick/beton12.tga`, a 512x512 tile) at
   `[20, 20]`. This is normal, intentional Quake3-shader-style tiling (repeat a small tileable
   texture many times over a large architectural surface) — not new to this milestone (`tcMod scale`
   parsing predates M2.7; M2.7 only added the mip chain and trilinear sampling that make its effect
   on minification visible for the first time). Forcing `uv_scale` to `[1.0, 1.0]` at the GPU-upload
   uniform (a throwaway experiment, reverted, not part of this commit) restored full detail to the
   SAME draws at the SAME default camera pose — directly isolating `tcMod scale`-driven derivative
   magnitude as the cause, distinct from camera distance alone.

   **Why this is correct trilinear behavior, not a bug — with the numbers.** The capture harness's
   default camera (`Camera::from_bounds`) is a synthetic "fit the whole level's bounding sphere in a
   60° vertical FOV" overview shot, not a normal gameplay viewpoint — for `h_house` it sits roughly
   77 world units from `hhmdepwall_1shad`'s wall. At that distance and FOV, one world unit covers
   about 5.4 screen pixels; with the wall's `beton12.tga` tiled 20x across it, a plausible wall width
   puts a single 512px tile at well under one screen pixel wide — many texels-per-pixel oversampling
   that genuinely requires the sampler to select a small mip level to avoid moiré/aliasing. A real
   GPU (or the original's own D3D7 fixed-function minification) does the same thing at this distance;
   the pre-M2.7 renderer could not, because it uploaded exactly one mip level and point-sampled it, so
   what the earlier capture showed as "sharp detail" at this same distance was **texture aliasing**
   (undersampling below the Nyquist rate for that tiling density), not a faithfully reproduced look.
   - **Evidence the detail is not lost, only correctly minified at distance:** re-captured `h_house`
     at closer `KDR_CAPTURE_POSE`s (`crates/kdgame/tests/level_capture.rs`'s existing
     `KDR_CAPTURE_POSE` env var, no code change needed) walking toward this same building/wall.
     Brick/panel texture, window interiors, and the roof's rib structure are all clearly legible at
     gameplay-realistic distances; only the synthetic whole-building overview shot washes them out.
   - **Conclusion:** no fix applied. The M2.7 mipmap/trilinear change is working as intended; the
     apparent regression is the capture harness's own unrealistic camera distance revealing correct
     minification where the pre-mipmap renderer could only ever show (aliased) full resolution. Filed
     here per the task's evidence requirement rather than tuning a sampler or LOD bias to make the
     synthetic overview shot look sharper.

## M2.6 (animated UVs, wave colour, vertex colour, z-bias) — completed, with these findings

Recon: `crates/kdgame/recon/ANIMATION-AND-COLOR.md`. Every formula below is transcribed verbatim
from the decompile (`sub_4B4340`/`sub_4B41E0`/`sub_4B3C80`), not adapted toward a Quake3-family
convention -- see `level/wave.rs`'s own doc comment for the specific "do not fix this" callouts
(`triangle`'s `+1.5..-0.5` range, `raw = freq*time + phase` with `P = 1/freq`).

- **The `+24` `general/basis` vertex field is NOT wired to a colour -- measured, not assumed.**
  Recon flagged it a "strong structural match" for the `D3DCOLOR` diffuse `rgbGen vertex`/
  `alphaGen vertex` read, but explicitly did not trace it end-to-end. Measured across the whole
  32-map corpus (452757 `general/basis` vertices): **zero** are `0xFFFFFFFF` (opaque white, the
  expected default for untouched geometry if this were a real per-vertex diffuse); the byte at the
  disk position a `D3DCOLOR`'s alpha channel would occupy is **never `0xFF`** and only ever `0x00`,
  `0x01`, `0x02`, or `0x03` (four tiny values, not a translucency spectrum); only **58 distinct
  values** exist across all 452757 vertices; and **99.8% of the 331150 basis faces have all three
  corners byte-identical** (a genuine per-vertex Gouraud colour would essentially never be this
  uniform across a face). This is a **negative result**: the field's distribution looks like a
  flat per-face/per-surface-patch scalar (plausibly a lightmap-patch index or similar authoring
  metadata), not a per-vertex diffuse colour. Per the plan's explicit instruction, `rgbGen vertex`/
  `alphaGen vertex` therefore render identically to no `rgbGen`/`alphaGen` at all (the texture's own
  colour/alpha, unmultiplied) -- **UNRESOLVED, not wired to a guess.** Object-mesh geometry
  (`vis_mesh::RawPiece`/`RenderPiece`, the shipped `MASCEV04` repositories) carries **no equivalent
  channel at all** -- confirmed by code inspection, not just by omission: neither type has any
  colour/diffuse field anywhere in their definitions, only `positions`/`normals`/`tex_coords`/
  `lightmap_uv`/`indices`.
- **`rgbGen`/`alphaGen wave` → a per-draw CPU-evaluated colour multiplier**, matching recon's
  finding that the original writes a fresh `D3DRENDERSTATE_AMBIENT` value every draw call rather
  than touching a vertex buffer. `level/wave.rs::evaluate` reproduces `sub_4B4340` exactly (five
  hand-computed unit tests per shape, derived from the formulas in its own doc comment, not from
  running the code); `gpu.rs::evaluate_stage_animation` then applies recon's own byte quantization
  (`clamp_round(value * 255, 0, 255)`) before packing it into `DrawUniform::color_multiplier`,
  which every level fragment shader (`base_texture.wgsl`/`stage_lightmap.wgsl`/`reflection.wgsl`;
  NOT the M2.1 folded `lightmap.wgsl` fast path, see below) multiplies onto the sampled texel
  before the existing `alpha_ref` discard test -- reproducing the fixed-function pipeline's own
  `ALPHAOP`-then-`ALPHATESTENABLE` order.
- **`tcMod rotate`/`scroll` → a real per-frame texture-transform matrix**, composed on the CPU once
  per draw per frame (`gpu.rs::tex_transform_matrix`) and applied AFTER the existing static
  `uv_scale` multiply, exactly as recon describes ("the dynamic scroll/rotate matrix applied on top
  of those already-scaled UVs"). **Composition order verified against the real corpus, not assumed:**
  a parser-based re-measurement found 29 of 3603 shipped stages combine `rotate` and `scroll` on one
  stage, and the shipped source order is NOT always rotate-then-scroll (22 are rotate-then-scroll,
  7 are scroll-then-rotate, e.g. `Shaders/club_out.shader`'s `COClub_CrystalShad`) -- so
  `tex_transform_matrix` composes strictly in each stage's own source order via left-multiply
  (`acc = step * acc`), reproducing the engine's own per-entry "compose onto the accumulator" chain
  (`sub_4B3C80`) rather than hard-coding a rotate-priority assumption.
- **`zbias` joins the pipeline cache key as a depth-bias state -- a documented port decision, not a
  recovered fact.** Recon confirms the compiler copies the shader's literal `int` verbatim with no
  remap (every one of the 38 shipped occurrences, all in `Shaders.sys/effects.shader`, is exactly
  `-1`), and that D3D7 documents `ZBIAS` as `0..16` -- a literal `-1` is out of spec, and its real
  behavior was whatever the specific 2003-era driver did with it, which recon explicitly could not
  recover from the exe's own code. `gpu.rs::depth_bias_for` reads `zbias`'s presence as "pull this
  stage's depth slightly toward the viewer" (the only reading that makes visual sense for the
  tracer/muzzle-flash/hit-spark decals that use it) and scales the constant bias proportionally to
  the literal value. **This is the explicit choice the plan required recording**: the original
  delegated this value's actual on-screen meaning to a graphics driver this port has no access to.
  **Measured on the real 32-map static-level corpus: zero prepared draws ever carry a `zbias`** --
  all 38 shipped occurrences live in `Shaders.sys/effects.shader`, which (per
  `MULTIPASS-AND-SKY.md` Q4's `units.shader` finding) is not reachable through
  `Assets::level_shader_bytes` at all; it is presumably consumed by runtime weapon/effect spawning
  code, which is out of this milestone's (and this whole static-level renderer's) scope. The
  mechanism is unit-tested (`shader_parser.rs`'s `zbias_literal_is_copied_verbatim`) but has no live
  pixel verification on shipped data for this reason -- an honest corpus fact, not a code gap.
- **A single-stage material carrying ANY M2.6 dynamic state now routes through the general
  multipass path instead of the M2.1 legacy fast path -- a necessary, deliberate consequence, not
  an oversight.** `MaterialState` (the legacy path's per-draw state) has no field for `rgbGen`/
  `alphaGen`/dynamic `tcMod`/`zbias` at all; `scene.rs`'s material-plan split (mirroring the same
  reasoning M2.5 Chunk 2 already applied to `tcGen reflection`) now routes any stage with
  [`RenderStage::has_dynamic_state`] through the general path even when it is the material's ONLY
  stage. **Concrete example, verified against the real corpus:** `china_town.shader`'s
  `NS_Dragon_signShad` (`textures/f_x/logo_tradedragon.tga`, one stage, `tcMod rotate 50`,
  `blendFunc DST_COLOR ONE`) previously rendered through the legacy path's `ModulateOpaqueFallback`
  approximation (opaque, since it has no earlier stage to blend against) and did not rotate at all;
  it now renders through the general path as a genuine `dst_color one` blend against whatever
  opaque geometry (e.g. the wall it is mounted on) already drew earlier in the same pass, AND
  rotates. This is a strictly more faithful result for this shape of material (a decal glowing atop
  already-drawn opaque geometry, drawn in the back-to-front transparent bucket) -- but it is a
  real, deliberate behavior change from M2.2/M2.5's approximation, recorded here as such.
- **Determinism: a new explicit level clock, not a global default.** `GpuLevel::render` takes a
  `clock_seconds: f32` parameter; `GameScene` owns and advances its own copy in `tick` (mirroring
  the original's own `dword_70D960 += elapsed seconds` accumulator) and exposes
  `set_clock_seconds`/`clock_seconds` so a capture/test can pin it to an exact, reproducible value.
  `level_capture.rs`'s `animated_materials_actually_change_between_two_pinned_clock_values` renders
  `china_town` at `clock=0.0` and `clock=5.0` and asserts a nonzero pixel diff (measured: 573 of
  307200 pixels changed, bounding box `(182,183)-(427,332)`) -- every other existing capture/corpus
  test continues to pin `0.0` explicitly, so none of them became non-deterministic by this change.

## `system.video.gamma` -- implemented, with these findings (2026-07-30)

Triggered by a user comparing a real remaster reference screenshot
(`http://paradisecracked.ru/media/#img-44`, an `h_house` interior/street shot with clearly lit
rooms and street-lamp glow pools) against the port's render, which looked far darker everywhere.
Recon: `recon/LIGHTING-AND-GAMMA.md`.

- **Hard negative, worth recording on its own: the original engine has no dynamic/point lights at
  all.** Two independent whole-binary techniques (a vtable-byte-offset scan across all of `.text`,
  and an exhaustive read of the closed set of 20 functions that ever touch the cached
  `IDirect3DDevice7*`) both confirm zero genuine `SetLight`/`LightEnable` calls anywhere in
  `kdgame.exe`. The `general/floors/*/effect` "light" records are real, loaded data, but they feed
  `sub_451990`/`sub_451BB0` -- a dominant light-direction/intensity estimator that orients and
  fades a character's projected drop-shadow blob (`Shadows::*`), not scene illumination.
  `SetMaterial` is called exactly once (device reset), with `dcvAmbient = (1,1,1,0)` (opaque white)
  and never touched again. **A synthetic point-light renderer would not be a fix for anything the
  original engine actually does** -- it was correctly not built.
- **The real cause is a missing whole-screen hardware gamma ramp.** The original applies a real
  `IDirectDrawGammaControl::SetGammaRamp` tone curve, driven by `system.video.gamma` (default
  `0.8`, clamped `[0.5, 6.0]`), once per apply. The port had no equivalent post-process at all
  before this change.
- **The exact ramp formula was recovered from raw disassembly, not from Hex-Rays' decompile**,
  per the task's own explicit warning that the decompile of this function's SSE2 loop is
  unreliable (recon's own caveat). Instruction-level reading of `sub_4ACDA0` @ `0x4acda0`
  (clamp) falling through into its ramp-builder chunk @ `0x4acdf0`:
  `ramp[i] = clamp(pow(i/255, 1/gamma_clamped) * 65535 - 1, 0, 65535)` for `i` in `0..256`,
  truncated (not rounded) to a `u16`, written **identically into all three (red/green/blue)**
  256-entry channel arrays of the `DDGAMMARAMP` at `unk_70E0E0` -- confirmed by address
  arithmetic on `word_70E4DE`/`word_70E2DE`/`(dword_70E0DC+2)`, all three landing on
  exactly non-overlapping ranges of the one struct. This refines recon's own "at least two"
  hedge to "all three" -- a fully achromatic curve, no per-channel color grading.
  **The exponent is `1/gamma`, not `gamma`** -- verified from the raw operand wiring
  (`divss xmm4, dword_6F3640` computing `1.0/gamma_clamped` before it is ever passed to `powf`
  as the exponent register). This is the one fact the task explicitly required verifying rather
  than assuming: with the default `gamma=0.8`, the exponent is `1/0.8=1.25>1`, and
  `x^1.25 < x` for `x` in `(0,1)` -- **the default curve DARKENS midtones relative to identity**,
  the opposite of a naive `x^gamma`-with-`gamma<1`-brightens reading of the recon summary's own
  hedge. Raising `system.video.gamma` above `1.0` is what brightens; lowering it below `1.0`
  (down to the `0.5` floor) darkens further.
- **Implementation**: `core/config.rs`'s `VideoConfig::gamma` (new field, default `0.8`, clamped
  `[GAMMA_MIN=0.5, GAMMA_MAX=6.0]` at read time, mirroring `sub_4ACDA0`'s own clamp), threaded
  through `GameScene`/`GpuLevel::render` into the existing M2.5 present/blit pass
  (`level/present_blit.wgsl`) as a new uniform field. The curve is evaluated **analytically**
  (`pow(x, 1/gamma)`) in the shader rather than uploading the original's 256-entry 16-bit LUT --
  justified because `gamma` is a single scalar, WGSL's `pow` is exact, and the level's
  intermediate target already holds continuous float values rather than a fixed 16-bit table, so
  an analytic curve introduces no banding an 8-bit LUT would not already have. **Documented,
  deliberate divergence**: the recovered `-1/65535` additive bias is dropped (its effect is far
  below one 8-bit quantization step, and dropping it is what makes `gamma == 1.0` an exact
  identity in this port, which the original's own ramp -- because of that bias -- is not quite).
  Applied to the level target's raw gamma-encoded bytes (the same domain the original's hardware
  ramp operated on) *before* the pre-existing `gamma_to_linear` sRGB-destination compensation, so
  ordering matches "operates directly on 8-bit framebuffer values, post-render, whole-screen."
- **Unit-tested against hand-derived values** (`gpu.rs`'s `gamma_ramp` tests): exact identity at
  `gamma=1.0`; the default `0.8` verified to darken (`0.5^1.25 ≈ 0.4205 < 0.5`); both clamp bounds
  (`0.5` -> exponent `2.0` -> `x²`; `6.0` -> exponent `1/6`); endpoint invariance (`0` and `1` fixed
  for every gamma). `core/config.rs`'s own tests cover the config-level clamp (`0.1` -> `0.5`,
  `12.0` -> `6.0`, in-range passthrough).
- **Visual verification (`level_capture.rs`'s `gamma_sweep_on_h_house_moves_mean_luminance_the_
  recovered_direction`, gated on `KDR_CAPTURE_DIR`, NOT a pixel oracle -- see
  `oracle/DEFERRED-PIXEL-GATE.md`, this is eyeball-only)**: rendered `h_house` at
  `gamma in {0.5, 0.8, 1.0, 2.0}`, measured mean whole-frame luminance `1.47 / 8.05 / 15.06 /
  55.64` respectively -- strictly increasing, and `0.8` measurably darker than identity `1.0`,
  confirming the formula's direction end to end through the real GPU shader, not just the bare
  CPU formula. A one-off extra sample at the clamp ceiling `gamma=6.0` (not part of the committed
  sweep, task asked for a "small" one) measured `138.07` and visibly brightened the ground/roof
  considerably.
- **Honest assessment: gamma explains a real and substantial part of the darkness, but not all of
  it.** Even at the maximum allowed `gamma=6.0`, several building-wall faces in the `h_house`
  capture remain flat, pure black -- a gamma curve cannot brighten a `0` input (`0^x = 0` for any
  `x>0`), so any geometry whose baked color is genuinely black stays black under this fix. This is
  very likely the SAME already-documented `*blackshad`/`groundfon.tga` faithful all-black data
  from the 2026-07-28 play-test triage (`#1` in the table above) reappearing here, though this
  pass did not trace the specific faces back to that texture to confirm it. Separately, the
  reference screenshot's interior view is a close-up first-person angle inside a lit room, while
  this capture is a wide exterior top-down view of the same building -- not a strictly
  apples-to-apples comparison of the same surfaces, which the gap estimate above should be read
  with in mind. **No further lighting work is recommended based on this pass**: Q1's negative
  result stands (the original has no scene lights to add), and whatever residual dimness remains
  is either faithful unlit data or a viewpoint difference, not a missing feature this port has
  access to add back.

## M2.7 items 3-4 (batching/culling measurement + the pixel-fidelity gate)

Plan: `docs/superpowers/plans/2026-07-29-kdgame-m2.7-quality.md`.

- **Item 3 (batching/culling): measured, found not to matter at this scale, and nothing was
  added.** A new GPU-device-independent `gpu.rs::frame_submission_stats` mirrors `GpuLevel::render`
  /`draw_order`'s exact bucketing, back-to-front sort, and per-stage `PipelineKey`/texture
  resolution over a `PreparedLevel` alone (no `wgpu::Device`), so it runs in the CPU-only
  `level_corpus.rs` gate across all 32 shipped maps at each map's own default camera. Measured:
  **12410 total `draw_indexed` calls across the whole 32-map corpus, 854 at the heaviest single map
  (`final`)** -- both draw-call counts and per-material state changes were already near their
  theoretical ceiling for this data (`pipeline_switches=628`/`texture_switches=729` out of 854 draw
  calls at `final`, i.e. the opaque bucket is already close to "every draw switches state" because
  it is grouped by material insertion order, not sorted by pipeline). A real GPU timing measurement
  (`level_capture.rs::heaviest_map_render_time_is_far_under_frame_budget`, 20 samples after 3
  warmup iterations, `final`'s 854 draw calls, each sample including full CPU encode + GPU execute
  via a blocking `device.poll(Wait)`, Apple Metal adapter) measured **mean 2.696ms, min 2.135ms, max
  3.540ms per frame** -- roughly a sixth of a 60fps (16.6ms) frame budget, on the corpus's own
  worst-case map, with per-frame blocking waits a real windowed loop would not even pay. Per the
  plan's own explicit instruction ("if the numbers show it does not matter at this scale, say so
  and stop"): **no frustum culling, no draw sorting/batching by pipeline or texture, and no other
  machinery was added.** The existing correctness properties (transparent bucket stays sorted
  back-to-front, the skybox stays camera-centered and unculled, per-floor visibility and per-asset
  front face) are all unchanged, since `draw_order`/`render` themselves were not touched -- only a
  read-only measurement function was added alongside them.
- **Item 4 (the pixel-fidelity gate): still blocked, one bounded attempt made, honestly deferred.**
  See `oracle/DEFERRED-PIXEL-GATE.md` for the full writeup (mirrors `crates/vis_mesh/oracle/
  DEFERRED-ORACLE.md`'s convention). Summary: both `kdgame.exe` (KDR) and the stock ВЗ:ПИ 1.64
  `polmis.exe` were tried under Parallels; **both crash identically** (same `0xc0000005` access
  violation, same fault offset `0x001231ea`, same `2015-06-28` PE time stamp) when launched
  non-interactively, which is new evidence that the crash is shared stock-engine behavior and not
  something KDR's password patch introduced -- but the identical crash also means **no reference
  frame was obtained, and the gate remains deferred, not fabricated.** An interactive (session-1)
  confirmation attempt was blocked by this session's own permission system (the standard
  scheduled-task technique for that was treated as an unauthorized persistence mechanism); this is
  recorded as the concrete next step rather than worked around.

## M2 static-level renderer boundaries
- **`tcGen reflection` renders (M2.5 Chunk 2).** See the Chunk 2 section above for the
  implementation, its two documented assumptions, and the visual check performed.
- **Skybox geometry loads and renders (M2.5 Chunk 2).** See the Chunk 2 section above; 31 of 32
  shipped maps get one, `suburbia_night` (no `levels.txt` row) does not.
- **Animated UVs, wave colour, and z-bias are done (M2.6, see the section above).** `rgbGen`/
  `alphaGen vertex` remain UNRESOLVED (rendered as identity) pending end-to-end confirmation of the
  `general/basis` `+24` field. **Destination for the unresolved vertex-colour question: whenever a
  `CreateVertexBuffer`/FVF call site is located, per `ANIMATION-AND-COLOR.md` Q2's concrete next
  step.**
- **Per-asset front face and mipmaps/filtering are done (M2.7 items 1-2, see the section above).
  Batching/culling was measured and deliberately left alone (M2.7 item 3 -- see the section above);
  the pixel-fidelity gate remains deferred (M2.7 item 4, `oracle/DEFERRED-PIXEL-GATE.md`).**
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
- **Checkerboard fallback inventory (re-measured, M2.5 Chunk 2):** 8 draw packets in `gigamarket`,
  36 in `hall_temp`, 130 in `lift_temp`, and 284 in `suburbia_night` use the diagnostic
  checkerboard because their selected material has no usable active base stage. These counts drift
  release to release as the piece/draw grouping changes (M2.4's per-floor split, M2.5's
  multipass/skybox routing all move it) -- re-measure rather than trust a prior number. The
  skybox's own six per-map faces (M2.5 Chunk 2) never contribute to this count on the shipped
  corpus (all 48 texture references it needs resolve), so this is still purely the pre-existing
  stub/empty-`.shader` gap those three maps have, not a new one. This is visible rather than
  silently dropped. **Destination: M2.6/M2.7** (complete stage semantics and fidelity policy).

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

## Lighting fidelity pass, measured against the original under wine (2026-07-30)

The original was driven under wine and screenshotted from angles matched by eye against the port,
then compared numerically rather than by impression. Four defects were found and fixed; two gaps
remain open and are recorded here.

### Fixed

- **The baked lightmap atlas was read top-down RGB; it is bottom-up BGR.** The engine's native
  image layout is TGA's, and the ordinary texture path already corrects both — the raw
  `general/lightmap/dat` blob carries no header, so nothing corrected it. Row order settled by a
  corpus measurement (cross-edge continuity over coplanar shared edges: the identity mapping loses
  on 32 maps out of 32, a V flip cuts the relative discontinuity ~3x AND raises mean sampled
  luminance). Channel order settled against the original's own render (its highlights measure
  red-over-blue 1.41 in `h_house`'s top luminance percentile; reading channel 0 as red gives 0.62,
  as blue 1.60). Pinned by `level_corpus.rs`'s `the_baked_atlas_is_read_bottom_up`, sabotage-checked.
- **Placed objects were modulated by the atlas.** The port gated on `surfaceparam nolightmap`,
  which is a hint to the offline baker; the render-time condition is whether the material has a
  `$lightmap` STAGE. Object meshes carry no second UV set at all, so their zeroed `lm_uv` sampled
  one arbitrary atlas texel and darkened every prop, sign and crate. The original cannot do this:
  its `$lightmap` stage reads `TEXCOORDINDEX = 1`.
- **464 of 3420 object placements (13.6%) were silently discarded** by an exact-112-byte-remainder
  rule — `reactor` 58%, `dock` 45%, `stone_park` 33%. Widened to a minimum with the tail ignored;
  see `ObjectPlacement`'s doc comment for the evidence (all 3420 parse, every mesh index in range,
  all 3420 matrices exactly affine). Skipped placements are now counted and reported instead of
  dropped in silence.
- **The skybox faces were mapped onto the wrong world axes.** Face orientations were recovered from
  the original with a disassembler (`skybox.rs`'s `Face` doc comment). See the open item below for
  what did NOT come out of that.

### Open

- **Halo sprites are implemented; the rest of the 3D effects subsystem is not.** Of the corpus's
  1033 `general/floors/*/effect` placements, the 584 halos (`HaloEffect` and `SimpleHaloEffect`)
  now render — see `recon/HALO-EFFECTS.md` for the recovered formulas. The remaining 449 do not:
  `light(...)` records (blob shadows, a separate subsystem), and the particle systems `firefly`,
  `vapour_1`/`vapour_2`, `small_flame` and `heavy_smoke_1` — 11 placements across three maps, one
  of which is the barrel fire in `h_house`'s interior. Every unresolved system is counted and
  printed at level load rather than silently skipped.
  **A correction to what this file previously claimed:** halos were expected to explain `h_house`'s
  warmth gap (original red-over-blue 1.41 in the top percentile against the port's 1.27). They
  cannot. The `color` property that tints a halo defaults to `255,255,255` (`sub_4385F0`) and
  **not one of `h_house`'s 24 halo placements carries an explicit colour** — they are all white,
  and white additive light pulls a ratio toward 1.0. Only 150 placements corpus-wide are coloured,
  all on `spaceport`, `spaceport_temp`, `science`, `gigamarket`, `prison` and `stone_park`. The
  warmth on `h_house` has another source; the un-implemented `small_flame` in its interior is the
  obvious candidate.
- **What the halo occlusion ray is traced against is PARTLY recovered, partly reconstructed.**
  `sub_425B50` skips a collision triangle whenever `(triangle_flags & tracer_mask) != 0` — the mask
  is a list of categories the ray IGNORES — and the halo tracer's mask is 23 (`sub_4993C0`).
  `sub_41DB40` sets those flags: `1` from a material field, `2` from another, `8` from a third, and
  **`4` for every face whose `general/basis` floor index is `> 1`**. Since 4 is in mask 23, an
  upper floor or roof NEVER blocks a halo in the original — the port now reproduces exactly that.
  Measured on `h_house`: before, 18 of 24 halos read as occluded, most of them by a roof the frame
  does not even draw; after, 13 of 24 are reachable and the halo contribution to a roof-off frame
  tripled (3645 pixels brighter against 1045).
  **Still reconstructed:** which shader directives set the material-side flags at `+1841` and
  `+1848` was not resolved, so the port substitutes its own rule for those two bits — it drops
  transparent/additive draws and `surfaceparam nonsolid` ones, on the reasoning that the glowing
  lamp quad a halo is mounted on must not occlude it. The remaining occluders are ordinary opaque
  walls, which carry no exclusion flag in the shipped shaders either, so a halo mounted on a wall
  facing away from the camera is dark here as it is there.
- **`BlinkingHaloEffect` is not implemented.** It exists in the binary (`sub_4E88A0`, a sine/pow
  colour pulse whose exact argument Hex-Rays garbled) and in `3DEffects.txt` as `halo_blink` and
  `spc_camera2`, but **no shipped map places it**, so reconstructing the pulse would be untestable
  invention. A map that did place one is reported as an unresolved system, not drawn as a steady
  halo.
- **The skybox still frames differently from the original, and a yaw rotation does not explain it.**
  Two rotations have been applied (the disassembled face table, then a further 180 degrees settled
  against the original's render), and the panorama is much closer, but the original's city band sits
  HIGHER on screen than the port's at a matched view. That is a vertical discrepancy no rotation
  about the vertical axis can produce. Template-matching the original's background patch against the
  six shipped 1024x1024 faces was tried and is INCONCLUSIVE — best correlation 0.785 with three
  competitors inside 0.05, because the rendered background is heavily fogged. **The lead worth
  following is field of view, not face assignment:** the cube is centered on the camera, so the sky
  depends only on view direction and FOV, never on camera position — which means a view matched by
  eye against the LEVEL (i.e. by moving the camera) can look right while the sky is off, if the FOV
  differs. The original's vertical FOV has not been recovered; `Scripts/camera.txt` carries only
  `near-clip-plane-person 0.1`, `near-clip-plane-free 1.0` and `far-clip-plane 600.0`.
- **Where the six sky faces are drawn in the frame, and with what depth state, is not recovered.**
  The original treats them as ordinary world geometry with an ordinary depth test; the port forces
  depth-write off. Its cube is finite (half-extent `far_clip / sqrt(3) * 0.99`), so overlap with
  distant level geometry is possible in principle.
- **The original's hardware gamma ramp appears not to apply under wine.** Measured:
  `original ~= ours^1.2` while the shipped `system.cfg` in the mounted install says
  `system.video.gamma 1.2`, i.e. the original's image equals the port's *un-ramped* output. For an
  A/B against wine, set `system.video.gamma 1.0`. The port's own default of `0.8` reproduces the
  original's configured default, so on real hardware the original is darker than wine shows.

## M4.5 — first animated character on screen (`level/skin_pass.rs`)

Deliberate scope cuts, made explicit here rather than left implicit in the code:

- **Only a `.SKIN` piece's resolved BASE stage draws.** `Shaders.sys/units.shader`'s character
  materials follow the same base+`$lightmap` two-stage shape as level materials (e.g.
  `hacker_body_shad`), and `hacker_glass_shad` additionally carries a `tcGen reflection` stage for
  its glasses. Neither the `$lightmap` nor the `tcGen reflection` stage is drawn for a character:
  * A `.SKIN` never carries a second UV set at all (there is nowhere in
    `crate::model::skn2`/`crate::model::skin_mesh` a lightmap UV could even come from), so
    modulating a character against the LEVEL's baked atlas would sample whatever texel happens to
    sit under the character's placement point — an arbitrary, usually wrong, tint — not real
    lighting. This is the same reasoning that made placed level objects exempt from the atlas
    (`## M2.5 Chunk 1`'s "Placed objects were modulated by the atlas" entry above); a character is
    the same kind of geometry.
  * `tcGen reflection` was implemented for level materials (M2.5 Chunk 2) but reusing that exact
    machinery for `hacker_glass_shad`'s one glass piece was judged out of scope for "get one
    character on screen" — `hacker_glass_shad`'s base stage (`glass.tga`, opaque `blendFunc ONE
    ZERO`) already draws and looks like tinted glasses without it; the reflective sheen on top is a
    cosmetic layer, not a correctness gap the way the atlas mistint would have been. Revisit
    alongside a second character/material sweep, not before.
- **Every character pipeline uses `cull_mode: None`, regardless of a material's own `cull`
  directive** (`hacker_eye_shad`/`hacker_head_shad` both specify `cull back`). Level geometry has a
  measured, settled front-face convention (`winding.rs`, `## M2.7 items 1-2`'s corpus vote); no
  equivalent measurement exists yet for skinned character geometry (deformed per bone, per frame —
  a static per-asset vote like `vote_front_face_polarity` does not obviously carry over). Drawing
  both winding orders is the same call the D3D7 render-state recon already made for placed level
  objects (`docs/...`'s "cull ignored for placed objects" finding, `kdr-d3d7-render-state-and-winding`
  memory) — visually harmless on `hacker_base` (checked from the front, back, and top-down in the
  verification screenshots; no see-through gaps on any piece), but a smaller/thinner future
  character mesh could show a double-drawn silhouette this milestone would not catch.
- **The clip loops on its own duration instead of the original's per-cell random re-pick.** The
  original's upper animation layer calls `sub_44A000` when a clip finishes, which draws a new clip
  index via `rand() % count` from the SAME `(Stance, WeaponClass, Action)` cell rather than
  replaying the one that just ended. `SkinPass::update` instead re-samples the identical clip modulo
  its own duration — deterministic and simple, and correct for cells (like `f_st_lazy_02`'s, which
  is the only entry in its cell) where `count == 1` anyway, but visibly wrong for a multi-entry cell.
  Marked `TODO(M4.5)` at the call site; picking a real next clip is the next task.
- **The `player` character is hardcoded.** SUPERSEDED, see the M4.6 entry below —
  `crate::level::scene::load_population` now resolves the whole level's population from
  `Scripts/Spawn/<level>.txt` via `crate::logic::spawn_runtime::populate`, not one hardcoded
  `people.txt` row.
- **Placement is translation-only.** SUPERSEDED, see the M4.6 entry below — a body's world rotation
  (`PlacedCharacterInstance::facing_degrees`) is now applied, read from `PlacedCharacter::facing`.
- **`Assets`'s overlay list was missing `Data_unpacked/kdr_animations` entirely** (`shell/assets.rs`)
  before this milestone — every character `.SKIN`/`.SKEL` under it was consequently unreachable
  through the production asset path (the existing `model/{skn2,skel,species}.rs` corpus tests never
  noticed, since they read the shipped tree directly by path rather than through `Assets`). Added
  ahead of `datavz`, mirroring the existing `kdr_scripts`-before-`datavz` precedent.
  **Correction (M4.6, measured directly rather than assumed):** the two overlays' `Animations/**`
  subtrees DO collide — 80 identically-named paths, all under `animations/skins/items/**`
  (equipment, ammunition shells, and one `anims/items` clip), measured with a full case-insensitive
  byte comparison of both trees. 46 of the 80 are byte-identical (the ordering is inert for those);
  **34 differ in content** — every one of them an item/equipment/shell `.SKIN`
  (`equipment/advanced_medikit.skin`, `shells/standart_shell.skin`, `fiery_granade.skin`, and 31
  more, full list in the measurement this paragraph is based on). `kdr_animations` being listed
  BEFORE `datavz` (`overlay_roots`'s "earlier overlay wins" rule) means **the `kdr_animations`
  version of all 34 wins**, silently overriding `datavz`'s stock ones — this IS a real,
  order-deciding conflict, not a precaution against a hypothetical one. M4.6 itself does not
  resolve any of these 34 paths (it only reads `animations/skins/characters/**`, a disjoint
  subtree), so this milestone's own behavior is unaffected either way, but a future milestone that
  reads item/weapon skins needs to know this ordering is load-bearing, not decorative.

## M4 — spawn-table runtime (`logic::rng`, `logic::spawn_runtime`)

Turns a parsed `Scripts/Spawn/<level>.txt` into concrete placed characters against a `.grid`. Pure
logic, no rendering; see `logic/spawn_runtime.rs`'s own module doc for the full picture. The
divergences worth recording separately here:

- ~~**The original's zone-to-hex slot-choice algorithm is not recovered.**~~ **SUPERSEDED, see
  `## M7.10` below.** The task brief itself flags this as UNRESOLVED (a vtable call with no RTTI
  name in `sub_54C000`), and recon time was not spent chasing it further. This port instead takes
  `Grid::regions()`'s hex list for a zone IN GRID ORDER and hands out the first hex not yet used by
  any earlier body placed in the SAME `populate()` call — a plausible, deterministic stand-in, not
  a measured fact. A real level's spawn table can therefore observably disagree with this port on
  WHICH of several candidate bodies gets a single contested hex (see the next item), even though
  both would agree on HOW MANY bodies a zone can hold. **Correction (`## M7.10`, "Recovered and
  implemented"):** the algorithm IS recovered — the spawn seat search is a **draw with `n` retries
  then a linear scan** (`sub_515B80`), not a grid-order first-free-hex scan. `logic::spawn_runtime
  ::draw_free_hex` implements the recovered algorithm and is wired into the live `populate_into`
  path (confirmed, not just exercised by tests). The paragraph above is kept rather than deleted —
  it is the reasoning a future session should not redo — struck only where it claims the algorithm
  is unrecovered. Left as found by the 2026-08-08 audit (`docs/audit/m4-characters.md` F9); not
  touched by the 2026-08-08 M6 wave.
- ~~**The Lehmer/Park–Miller generator is a single stream, not the original's likely two independent
  ones.**~~ **ЗАКРЫТО 2026-08-21.** Разведка сняла оба потока и их посев целиком, и порт теперь
  повторяет их: `logic::rng::Lehmer` держит ДВА состояния (`dword_702B44` целочисленное,
  `dword_702B4C` вещественное), целочисленный жребий воспроизводит `sub_510C20` → `sub_50B750` →
  `sub_50B8E0` шаг в шаг (включая «`n <= 1` не тратит жребий»), вещественный — `sub_510BE0`.
  Посев: вещественный поток всегда стартует с `1`, целочисленный — `time64(NULL) % 0x7FFFFFFF`,
  обе функции стоят в таблице статической инициализации C++ (`0x681D78`/`0x681D7C`, `_initterm`
  из `MSVCR110.dll`). ⇒ расстановка у оригинала НЕ повторяется от запуска к запуску, и у порта
  теперь тоже. Подробности и адреса — модульный док `crate::logic::rng`.
  ⚠️ Осталось: у порта живут ОТДЕЛЬНЫЕ потоки под болтовню (`CHATTER_SEED`), звук
  (`sound::SOUND_SEED`) и экран загрузки; у движка это один общий объект. Каждый из них помечен
  на месте.
- ~~**The 7-column equipment mapping is inferred by meaning, not measured.**~~ **SUPERSEDED, see
  `logic/death.rs`'s module doc (`§ Which group is which pocket`).** The original's 7
  equipment columns (`implants, grenades, weapons, knee_left, knee_right, armour, ammunition`) and
  `SpawnEntry`'s 7 item fields (`hands, implants, backpack, body, head, knee_left, knee_right`)
  agree on 5 by obvious meaning (`implants↔implants`, `weapons↔hands`, `armour↔body`,
  `knee_left↔knee_left`, `knee_right↔knee_right`). The original's `grenades`/`ammunition` have
  **no counterpart in `SpawnEntry`** (never parsed into their own columns), and `SpawnEntry`'s
  `backpack`/`head` have **no counterpart among the original's 7** (a headwear slot the original's
  list has no room for; `backpack` likewise). `spawn_runtime::ITEM_SLOTS` resolves all 7 of THIS
  crate's fields regardless, in the shipped column order — there is nothing else to do with a
  `grenades`/`ammunition` distinction this reader never parsed a column for. **Correction
  (`logic/death.rs`, "Which group is which pocket — proved, and it corrects an earlier note"):**
  the "7 equipment columns" vocabulary above (`grenades`/`weapons`/`armour`/`ammunition`) is not in
  the binary at all. Disassembled `mov dword ptr [ebp-N], imm` stores at `0x54C916..0x54C978` give
  the real, complete 7-in-7 map: `head→1 slot, body→2, hands→3, knee_left→4..8, knee_right→8..12,
  implants→12..22, backpack→22..` (against the spawn table's real column names, read from the
  descriptor array at VA `0x704B88`: `hands backpack body implants head knee_left knee_right`).
  `logic::death::GROUPS` and `spawn_runtime::ITEM_SLOTS` already implement this correct map — only
  the paragraph above (describing an inferred-by-meaning 5-of-7 guess) is stale. Left as found by
  the 2026-08-08 audit (`docs/audit/m4-characters.md` F9); not touched by the 2026-08-08 M6 wave.
- **Per-body RNG draw ORDER (direction, then the 7 item slots in table-column order) is this
  port's own choice, not recovered from the original.** `sub_54C000`'s factory-order list in the
  task brief does not place the 7 equipment columns relative to `direction`; this port resolves
  direction first, then items, and documents the choice rather than presenting it as fact.
- **3 of the 31 shipped levels' spawn tables genuinely oversubscribe a single-hex zone at level
  load**, discovered while measuring `tests/logic_spawn_runtime.rs`'s corpus totals: `prison`'s
  `driver` zone (one hex) carries 3 empty-phase candidates — `jerom`/`tony`/`job` — of which only
  the first in file order gets the seat; `Cityhall`'s `chill` zone and `bar`'s `jack_run` zone each
  carry 2 candidates for 1 hex. None of the 4 losers has `dont.spawn.if.no_space` set, so the
  original's own `spawnerr.log` almost certainly reports these too — a real shipped-data fact (an
  alternate-NPC spawn point with more candidates than seats), not a port bug. Of the 118 bodies the
  94 empty-phase (load-time) entries across all 31 levels request, 114 place; the 4 that do not are
  exactly these losers.
- **FIXED (hex-occupancy task, 2026-08-01): the phase `-1` pass and the caller's own phase pass used
  to keep INDEPENDENT hex-occupancy bookkeeping** (`load_population` ran `populate` twice, each call
  starting from its own empty occupied-hex set), so a body the second pass placed COULD land on a
  hex the first pass already used. A prior review pass measured this at exactly 2 collisions across
  the whole corpus (`h_house` hex 1476, `patrol_drone_1`/`player`; `lift` hex 1143, `tom_1`/`tom`)
  and judged both currently invisible for reasons unrelated to the bug itself (tech never renders;
  `"tom"` is a `Traders` row with no skin/species data) — **that measurement undercounted the real
  problem by only ever checking phase 0.** Sweeping every phase a shipped table actually references
  (`0..=5`, `tests/logic_population.rs`'s `MAX_SHIPPED_PHASE`) finds a THIRD collision the prior pass
  missed, and this one IS visible: `h_house`'s own `specops` entry (level-load, zone `mercenaries`,
  quantity 4) and `mercenaries` entry (phase `2.3`, the SAME zone, quantity 4) claimed the identical
  4 hexes (175, 1983, 2572, 3282) whenever the campaign phase reached 2 or 3 — both real
  `Section::People` bodies that DO render. This is almost certainly the user-reported "two
  characters fused on one hex" symptom (screenshot-confirmed at `h_house`), not the tech/trader
  pair, which no viewing angle ever showed as two DISTINCT-looking bodies (see below).
  - **The fix**: `logic::spawn_runtime` gained `Occupancy` (a hex-claim set) and `populate_into`
    (the same body `populate` always had, now taking a caller-supplied `Occupancy` instead of a
    fresh one every call; `populate` itself is unchanged, a thin wrapper starting from a fresh
    `Occupancy`). `logic::squad::land` gained the same `&mut Occupancy` parameter, skipping any
    landing hex already claimed and falling back to `nearest_unclaimed_hexes` (its existing
    overflow logic, reused rather than duplicated) when the landing patch itself is partly or
    wholly occupied. `level::scene::load_population` now constructs ONE `Occupancy` per level load
    and threads it through BOTH `populate_into` calls AND the `squad::land` call, so no two of
    (level-load pass, campaign-phase pass, arriving squad) can ever claim the same hex.
  - **Why a SHARED occupancy, when the original's real per-body check (`sub_54C000`'s vtable slot 8,
    factory interface, `vtbl[8](factory, region+28, &place, 4) -> bool`) has no recovered body — this
    is a reasoned reconstruction, not a measured fact.** The original never visibly seats two bodies
    on one hex, on either axis this task closes (a re-spawn pass, or a squad landing on top of a
    level's own population) — the ONLY observable evidence is "it doesn't happen", never a
    disassembled slot-8 implementation. That absence of a recovered mechanism does not mean no
    mechanism exists: something in the original's own call chain must make the SAME hexes agree
    they are taken across whatever separate factory invocations place these bodies, or the shipped
    game would show exactly the collisions this fix removes. A single shared `Occupancy`, explicitly
    threaded by every caller that can place a body on a hex, is this port's least-invented
    reconstruction of that implied shared state — not a claim about the original's actual data
    structure or call convention, which remains unresolved.
  - **Consequence, measured, not softened:** a body that no longer fits its zone once occupancy is
    shared simply DOES NOT APPEAR (`SpawnProblem::NoSpace`, matching `sub_54C000`'s own per-body "no
    free hex: this body does not appear" and `dont.spawn.if.no_space`'s existing semantics) — it
    does not fall back to standing on top of somebody else. Measured before/after across all 31
    shipped levels at phase 0 (`tests/logic_population.rs::population_across_every_shipped_level`):
    **735 people / 194 vehicles unchanged** (h_house's own patrol_drone/player pair both still fit
    their zone's 2 real hexes once patrol_drone, going first, no longer collides with player — player
    simply lands on the zone's OTHER hex instead), **traders drops from 15 to 14** (`lift`'s `tom`
    entry, a `Traders` row with no render path anyway, loses its zone's one hex to `tom_1`, which
    goes first and does resolve). At `h_house` phase 2/3 specifically: population drops from a
    measured **29 to 25** rendered bodies (`tests/level_character.rs::h_house_at_phase_two_places_
    no_two_bodies_on_the_same_hex`) — `mercenaries`' 4 bodies lose their entire zone to `specops`
    (which runs first, in the level-load pass) and simply do not spawn, rather than standing exactly
    inside `specops`' 4 bodies as before.
  - **What the "before" state actually looked like on screen, checked directly, not assumed:** at
    `h_house`'s hex 2572 (one of the 4 specops/mercenaries collision points), every camera angle
    tried before the fix showed exactly ONE body (an armored `specops` figure), never two visibly
    crossing meshes — the `mercenaries` body was present in the population data (confirmed by the
    29-vs-25 count) but fully occluded by `specops`' bulkier silhouette from every angle checked.
    This does not contradict the user's report: this port's idle-animation system (`logic::idle`)
    gives each body its own independent clip timing and pose, so two exactly co-located bodies would
    only render identically-posed by coincidence — at almost any other moment their limbs would
    diverge and visibly cross, which a static single-frame check from a few fixed angles is not
    guaranteed to catch. The FIX is unconditional regardless: after it, only one body (`specops`)
    exists at that hex at all, so there is nothing left to potentially cross.
  - **Corpus-wide, both axes, now measured at zero rather than assumed:**
    `tests/logic_population.rs::the_two_spawn_passes_never_collide_on_a_hex_across_every_shipped_
    level_and_phase` (186 (level, phase) checks, phases 0..=5, zero collisions) and
    `tests/logic_squad.rs::a_landing_squad_never_shares_a_hex_with_the_destinations_own_ordinary_
    population` (87 shipped transitions × 4 squad sizes including the overflow-forcing ones, zero
    collisions) replace the old "pinned at exactly 2" gate, which is retired along with the bug it
    measured.

## M4.6 — the whole level population (`level/scene.rs::load_population`, `level/skin_pass.rs`, `level/gpu.rs`)

Turns M4.5's one hardcoded `player` body into the level's real population: every body
`crate::logic::spawn_runtime::populate` places, deduplicated by skin into `CharacterKind`s and
drawn by a rewritten multi-instance `SkinPass`. Measured numbers and deliberate scope cuts:

- ~~**Two spawn passes, one RNG stream, a port-invented seed.**~~ **ЗАКРЫТО.** Проход остался
  один (2026-08-18), а зерно из имени уровня убрано 2026-08-21: генератор один на весь запуск,
  приезжает на новую карту вместе с отрядом и камерой (`Incoming::rng`), а на первой карте
  заводится от часов, как у движка. Повторяемость, которая нужна снимкам и проверкам, даёт
  отладочный флаг ПОРТА `-rngseed N` (`logic::rng::pin_seed`).
- **Measured population, phase 0:** `h_house` places **26** `Section::People` bodies (5
  `Section::Vehicles`/tech, 0 traders). Across all 31 shipped levels with a `Scripts/Spawn/` table:
  **735** people bodies, **194** tech bodies, **15** traders (`tests/logic_population.rs`, printed
  with `--nocapture`). Every one of the 735 people bodies' skin/species/clip chain resolves on the
  real corpus — `rendered_population_matches_populate_across_every_shipped_level` found zero
  mismatches between `populate`'s count and what actually renders, across all 31 levels.
  **Correction (M4.7 review): "every body resolves" is true at the BODY level, not the PIECE
  level.** `resolve_character_kind`'s per-piece loop (`level/scene.rs`) falls back to a checkerboard
  texture whenever a `.SKIN` piece's material has no usable base stage in
  `Shaders.sys/units.shader` — measured directly over the 32-map corpus
  (`level_corpus.rs`'s captured diagnostics): **6 of the 32 maps** — `china_town` (`material__41`),
  `club_out`/`freezone` (`material__39`), `energy`/`science`/`suburbia` (`material__25`) — place at
  least one body wearing a skin with an unresolved piece material, so that PIECE of that body's mesh
  renders as the checkerboard fallback instead of its real texture. The body itself still renders
  (position, other pieces, animation all unaffected) and still counts toward the 735/rendered-count
  match above — only that one piece's appearance is wrong, which the body-level count cannot see.
- ~~**`Section::Vehicles` (tech) and `Section::Traders` never render, by design, not by a bug.**~~
  **HALF-CLOSED by the M4 remainder** (`level/scene.rs::resolve_vehicle_body`): the premise for
  vehicles was wrong. `tech.txt` needs no `animations` column because its `skin` cell IS the join —
  a key into `Scripts/species/vehicle.txt`'s `vehicle name` column, whose row supplies both the
  real `.SKIN` and the seven action cells (`logic::people`'s module doc). All **194** tech bodies
  now draw. `Section::Traders` still does not (no skin/species table backs a trader identity at
  all): **15** traders across the corpus remain the measured cost of that scope cut.
  - **A tech body never carries a prop, by decision.** `resolve_vehicle_body` writes
    `held_kind: None` outright. That is not forced by the data — every `PlacedCharacter` carries all
    seven equipment slots whatever section placed it — but `tech.txt` has no `hold_type`/`hold_model`
    columns for a prop to come from, and no shipped table arms a vehicle anyway (measured: 0 of 194
    tech bodies carry anything in any of their seven slots, at phase 0, across all 31 shipped
    tables). A modded table that armed one used to be ignored in complete silence; it now produces a
    diagnostic per slot (`scene::ignored_vehicle_item_slots`).
  - **The `skin` cell is a KEY, and the port is now tested on the mesh, not on the join.** Three
    shipped identities (`mini_bus`, `armored_vechicle`, `armored_vechicle_2`, 10 placed bodies)
    have a `skin` key that is ALSO a real shipped `.SKIN` basename naming a different, smaller
    model (73 vs 226 vertices; 109 vs 234). Until the M4 review the only guard re-derived the join
    itself, so a mutation that resolved the basename inside `resolve_vehicle_body` left all 821
    tests green;
    `tests/level_character.rs::a_placed_tech_body_draws_the_model_its_species_row_names` now
    compares the mesh a PLACED body received against both candidates and fails on it.
  - **The join reads one species file, because the original opens one.** `sub_444980` resolves the
    single path global `unk_70C3D0` (`"scripts/species/vehicle.txt"`, set by `sub_67A380`). This
    port also loaded `datavz/Scripts/species/small_rat.txt` and described the union as "56 rows,
    exactly the set of keys `tech.txt` indexes into" — wrong twice: the 59 rows use **41 distinct**
    keys of `vehicle.txt`'s own 55 (14 vehicle rows are referenced by nothing), and **no** row names
    `small_rat`. The extra file is gone from the join (`logic::people::VEHICLE_SPECIES_FILES`);
    nothing downstream changes and `PeopleTables::vehicles` holds 55 rows instead of 56. The file
    itself is still parsed by `model::species`'s 37-file corpus gate — it is shipped data, just not
    data this loader reads.
- **Clip cells are now tokenized the way the engine tokenizes them (M4 review), and one registry
  entry died of it.** Both of the original's clip-cell readers — `sub_446FC0` (`0x446FC0`, the
  bipedal `species/*.txt` matrix, called once per cell by `sub_444640`'s nested
  stance/class/action loops: `while (action < 17)` inside `while (class < 8)` inside a stance-block
  stride) and `sub_447200`
  (`0x447200`, the `vehicle.txt` action cells, called by `sub_444980`) — are the same routine up to
  the path prefix they build: cut the cell on any of `", .;\t"`, skip a piece whose first byte is
  `-`, load the rest, and stop once NINE have loaded (`while (next != -1 && v4 < 9)`, `v4` counting
  only non-null handles). This port split on `,` alone, dropped only a piece that was exactly `-`,
  and had no bound. Now: `model::species::parse_cell` does the splitting and the `-` rule,
  `level/scene.rs`'s `MAX_CLIPS_PER_CELL` does the bound. Two of the three corrections are inert on
  shipped data (0 tokens start with `-`; the widest cell is 8 clips bipedal / 6 vehicle) — the
  third is not: `docs/bugs/2026-07-31-shipped-data-rot.md` **§11 is retracted**, since
  `bardrinker.txt`'s `drinker_lazy_03.drinker_lazy_04` was never a shipped typo eating two clips.
  The `.` is a delimiter; the original reads five clip names there and now so does this port, all
  five shipped and resolving. Corpus totals move by exactly that much: 14 799 -> **14 803** clip
  references, 24 -> **23** unreferenceable clip names.
- ~~**Weapon class is always `WeaponClass::Freehands`.**~~ **CLOSED by M4 phase A**
  (`logic/hold.rs`): the `hands` slot now selects the species-matrix column. Measured over all 31
  levels at phase 0 (`examples/dump_hold.rs`), the population moved from `Freehands=735` to
  **`Freehands=301 Pistol=173 Rifle=225 Autocannon=30 Cannon=6`** (`Rocket`/`Special`/`Grenade`
  stay at 0 — no shipped `hands` cell yields one). Zero data rot on the way:
  `docs/bugs/2026-07-31-shipped-data-rot.md` §12. Two deliberate divergences remain inside it:
  - **Non-weapon items branch on the item TABLE, not the item VIEW FLAGS.** `sub_548020` reads
    view flags `4`/`256`/`512` (-> `Grenade`) and `1024` (-> `Freehands`) off the item; this port
    has not modelled view flags at all, so it takes `ItemKind::Grenade` -> `Grenade` directly and
    reads `hold_type` for every other table. On the shipped data the two rules cannot be told
    apart: all 9 `grenades.txt` rows spell `hold_type = grenade` anyway.
  - **A name that lives in two tables is resolved from the `item_sets.txt` CALL, not by lookup.**
    `fiery_grenade` is in both `ammunition.txt` and `grenades.txt`; `ItemTables::kind_of` reports
    the ammo row (no `hold_type`, no `hold_model`). `hold::resolve_hands` therefore keeps the kind
    the script's own keyword named (`hold::resolve_as`). What the ORIGINAL does when the name is
    looked up bare is still unmeasured — it was already an open question in the data-rot registry.
- ~~**Phase A stops before drawing the prop.**~~ **CLOSED by M4 phase B**
  (`level/skin_pass.rs`'s "Held item" section, `PlacedCharacterInstance::held_kind`): the resolved
  `hold::HeldItem::skin_logical` now becomes an ordinary `CharacterKind` (same `.SKIN` reader, same
  `Shaders.sys/units.shader` material path, same dedup by normalized path), and every frame the
  prop's vertices are placed by `model::attachment::held_item_world` off the SAME blended pose the
  body's own vertices were deformed with. Measured on `h_house` at phase 0: **17 of 31 bodies
  armed, sharing 6 distinct prop kinds**; over all 31 levels the population's 434 armed bodies draw
  from 49 distinct `hold_model` meshes.
  - **The prop's geometry is built unposed, not skinned per body.** All 49 shipped weapon `.SKIN`s
    carry exactly ONE bone, named `Bip01 R Hand` — the same bone `sub_444CB0` hardcodes — with one
    influence per vertex at weight `1.0` (measured over every `hold_model` cell,
    `tests/level_character.rs`'s `every_shipped_weapon_prop_is_a_one_bone_bip01_r_hand_mesh`). So a
    weapon's vertices already live in the wielder's hand-bone space, and
    `SkinMesh::rest_positions` + one matrix is the complete placement. This is a measurement about
    the shipped data, not an assumption: a prop with several bones, or with its own clips, would
    need a different design and would fail that test rather than render subtly wrong.
  - **The prop is transformed on the CPU into a per-body staging buffer, not by a GPU model-matrix
    uniform.** Both spell the same `objWorld ∘ boneMatrix ∘ localPoint`; the CPU variant reuses the
    body pipelines, bind groups and index buffers verbatim (no second shader, no second depth
    state), at the cost of one vertex buffer per ARMED BODY.
    **Cost, quoted as the corpus MAXIMUM (M4-review correction: the figure this bullet used to
    carry, `h_house`'s 5.208 MB, is the corpus MINIMUM among maps that arm anybody at all, and
    reading it as "what the feature costs" understated it by 3.1x).** Measured over all 31 shipped
    levels at phase 0 (`tests/level_character.rs::the_prop_budget_is_quoted_at_its_corpus_maximum`,
    printed per level with `--nocapture`):

    | map | bodies | armed | prop kinds | prop textures | + indices | + per-body staging | total | naive (no kind sharing) |
    |---|---|---|---|---|---|---|---|---|
    | `police_dept` | 65 | 37 | 17 | 16.062 MB (17 distinct) | 0.038 MB | 0.275 MB | **16.375 MB** | 36.415 MB |
    | `prison` | 56 | 37 | 13 | 11.094 MB | 0.031 MB | 0.316 MB | 11.440 MB | 35.503 MB |
    | `china_town` | 71 | 30 | 8 | 8.000 MB | 0.017 MB | 0.218 MB | 8.235 MB | 30.271 MB |
    | `h_house` | 31 | 17 | 6 | 5.062 MB | 0.010 MB | 0.135 MB | 5.208 MB | 16.235 MB |

    The number is almost entirely prop TEXTURES, and they are almost entirely `512x512` RGBA8
    (1 MiB each, no mip chain in `SkinPass`): a map's bill is ~1 MB per distinct weapon model it
    places, which is why it tracks the prop-KIND count (17 on `police_dept`) and not the armed-body
    count (37 there, 37 on `prison` too, for 5 MB less). Kind-level sharing is what keeps it there:
    the same props with one texture+index set per BODY would cost 36.415 MB on `police_dept`.
    For scale, every character texture the same map decodes (all kinds, props included) already
    costs **131.59 MB** on `police_dept`, **113.59 MB** on `china_town` and **75.12 MB** on
    `h_house` — the held props are **12.4 % / 7.2 % / 6.9 %** of that, a line item on an existing
    cost rather than a new class of expense.
  - **A held prop casts no shadow.** `level/shadow_pass.rs`'s silhouette is built from
    `SkinPass::character_world_triangles`, which yields the BODY's triangles only; the prop is not
    folded in. The original's `ComplexShadow` rasterizes the owner's mesh, and whether that mesh
    included the held item is unmeasured, so this is a scope cut rather than a decided difference.
  - **A body whose current clip has no `Bip01 R Hand` track draws no prop at all.** The shipped
    `mor_*` (monster) clips are the only ones like that on the character tree, and nothing carrying
    a weapon uses them, so the branch is never taken on real data — now measured rather than
    asserted: across all 31 levels, **0 of the 434 armed bodies** have a clip without that track in
    either their `Stay` or `Lazy` pool, i.e. `HeldProp::visible = false` never fires on shipped
    data. It is a guard against posing a prop off a bone that is not there, not an observed
    behaviour (`level/skin_pass.rs`'s "Held item" section says so too, as of the M4 review).
  - **Held props are not always opaque, and nothing sorts them (M4 review).** The design note
    "ordinary opaque geometry, nothing special about its material" was false as written: of the 149
    prop `(kind, piece)` material slots across the corpus, 147 are `Opaque`, one is
    `Blend { SrcAlpha, InvSrcAlpha }` and one `ModulateOpaqueFallback { DstColor, One }` (both on
    `energy`'s `mark21`; that same blended slot is also the corpus's only alpha-tested prop slot).
    They draw interleaved with opaque geometry, `depth_write_enabled: true`, no back-to-front pass
    — the same treatment the **139** blended slots among the **1077** NON-prop character
    `(kind, piece)` slots already get (measured over the same 31 levels). Recorded as a known
    divergence of the character pass as a whole (a real back-to-front pass over transparent
    character pieces does not exist in this port yet), not as a defect the held-prop work
    introduced.
- **RESOLVED (`m5-finish`, `docs/bugs/2026-08-04-walking-sideways.md`): the clock-hour conversion is
  no longer an assumption, and "hour times 30" was WRONG.** The spawn-table tokenizer `sub_54A140`
  converts the number where it reads it: `v4 = C; if (C > 12) v4 = C % 12; if (v4 == 0) v4 = 12;`
  then `out = -((30 * (v4 + 6)) * pi/180)`, i.e. **`facing_degrees = -(h + 6) * 30`**. That differs
  from the reading below by `60h + 180` — a mirroring that agrees only at 3 and 9 o'clock — and it
  reads as an ordinary world-space clock face once combined with the stored-facing invariant
  (`crate::logic::facing`, `sub_449660`/`sub_44F260`/`sub_5800B0`): 12 o'clock looks along `+Y`, 3
  along `+X`, and the hand sweeps clockwise. The conversion now lives in
  `logic::facing::facing_degrees_from_clock_hour` and nowhere else, and it now runs where the
  original runs it — **per token, inside `logic::spawn_runtime::parse_direction_arcs`**, before any
  arc is assembled or rolled. There is NO remaining difference in placement. An interim revision did
  convert after the roll (affine, so the angles agreed on every shipped endpoint — all 1377 are
  inside `1..=12`), but that put the `>12`/`==0` guard downstream of the empty-cell sentinel, which
  is itself a `0`, and turned "no direction data" into twelve o'clock: 180 degrees wrong on every
  carried squad member (`logic::squad::land` was then the only shipped caller that reached the
  sentinel — 0 of the 725 shipped spawn rows leave `direction` empty, measured in
  `tests/logic_spawn.rs`). **Since `U5` (2026-08-22) NOTHING reaches the sentinel at all:** `land`
  no longer takes the "no direction data" branch, it draws the arriving body's angle out of the
  engine's own real stream (`[ДИЗ 0x51098A…0x5109F6]`, see the M4 party-transfer section below), and
  no shipped spawn row leaves `direction` empty. The sentinel is now dead code kept for the shape of
  the branch. See `docs/bugs/2026-08-04-walking-sideways.md`'s own follow-up section.
  The rest of this entry is kept as the record of what the port believed before the tokenizer was
  disassembled:
- **`PlacedCharacterInstance::facing_degrees` is `PlacedCharacter::facing` (a clock-face reading)
  turned into world DEGREES about `+Z` by "hour times 30" — still an explicit assumption, but now
  one anchored to a measured data range, not the self-contradicting argument this replaces.**
  **Corrected in the M4.7 review** (`level/scene.rs`'s `CLOCK_HOUR_DEGREES`): a direct scan of
  every `direction` cell across all 31 shipped `Scripts/Spawn/*.txt` tables (1377 raw arc
  endpoints, once each `a`/`a-b` group is split) measures the value range as **exactly
  `[1.00, 12.00]`, with no exceptions** — the port's own "clock face" name for the shape
  (`spawn_runtime.rs`'s module doc, `tests::parse_direction_arcs_reads_the_shipped_clock_face_shape`)
  was already naming this correctly; only the CONSUMER of the number was not honoring it. The
  previous entry read the raw `[1, 12]` value directly as degrees, which puts the level's entire
  population inside one 12-degree sector instead of spanning a full circle — visibly wrong on a
  live frame (every body facing roughly the same way). Its own stated reason for not trying radians
  instead ("the alternative would put every body within roughly a 57x smaller arc") is not actually
  an argument for degrees specifically: reading `[1, 12]` as RADIANS is narrower still (`[1, 12]`
  radians wraps almost twice around the circle non-uniformly, nowhere near the shipped ranges'
  apparent intent either), but a THIRD option -- treating the number as an hour on a 12-hour dial
  and multiplying by `30°` -- was never considered at all, and is the one that actually turns the
  measured `[1, 12]` domain into the full `[30°, 360°]` (⁠≡ `[30°, 0°]`) a clock face implies. The
  shipped unit is still not established anywhere in the corpus or the disassembly
  (`logic::spawn_runtime::resolve_direction`'s own doc, still carried through unconverted at the
  point of measurement) -- this is the measured DATA RANGE ruling out the two units already
  considered and picking a third that fits it, not proof of what the original's renderer actually
  did with the number. Not verified against a live original capture.
- **Per-body clip re-pick is now real (`sub_44A000`), replacing M4.5's always-looping single clip.**
  Every body owns a private `Lehmer` stream (seeded once, at population time, by drawing from the
  SAME shared spawn RNG) that picks uniformly among its `(Stance, WeaponClass, Action)` cell's
  clips — for the very first clip and every time the current one finishes. A finished clip's last
  pose cross-fades into the new one over `Clip::blend_duration(0.5)`
  (`sub_455510`/`sub_4566E0`'s typical request); the very first clip a body ever plays cuts in with
  no blend (the original's own init passes a `0` blend request). `crate::model::skin_mesh::BoneBinding`
  is rebuilt on every switch, not just once, since two clips are not guaranteed to share a bone list.
- **Kind-level GPU dedup, measured on `h_house` (26 bodies, 15 distinct skins/kinds):** a naive
  per-BODY design would build 58 bind-group/texture slots (one per body per piece); this port
  builds 36 (one per KIND per piece, shared across every body of that kind) — 34 distinct textures
  referenced overall, and only 3 distinct `wgpu::RenderPipeline`s across the whole population (keyed
  by `BlendMode`, shared even across different kinds). The shader module, sampler and pipeline
  layout are built exactly once per `SkinPass`, not once per body or per kind. Textures fold into
  the SAME normalized-key pool `PreparedLevel`'s own level-geometry draws dedupe into
  (`PreparedLevel::with_characters`) **on the CPU side** — one shared `DecodedTexture` byte buffer,
  not 34 copies of it in host memory.
  **Correction (M4.7 review): that CPU-side sharing does NOT mean "never uploaded twice" on the
  GPU — measured false on `h_house`.** Before this fix, `GpuLevel::create` built a full,
  mip-chained `wgpu::Texture` + two bind groups for EVERY entry of the shared pool regardless of
  whether any level draw actually sampled it, and `SkinPass::create` separately uploaded its OWN
  (base-level-only) copy for every `(kind, piece)` slot — so all 34 character-only textures (of
  `h_house`'s 121-entry pool; 87 are sampled by a real level draw) were GPU-resident TWICE, and the
  level array's copy (with mips) was pure waste, since nothing ever samples it there. Measured on
  `h_house`: the level array's own upload was **145.28 MB** (83.13 MB legitimately sampled by level
  draws + **62.15 MB** for the 34 character-only entries, uploaded and immediately unused) on top of
  `SkinPass`'s own separate **63.81 MB** (36 base-level-only `(kind, piece)` slots) — **209.09 MB**
  of level-population-related texture memory total, of which 62.15 MB was never sampled by anything
  at all. Fixed by skipping the level array's own GPU upload for any texture index no
  `PreparedDraw`'s stage actually references (`GpuLevel::create`'s texture-creation loop, backed by
  a tiny 2x2 checkerboard placeholder so `self.textures` stays index-parallel to
  `prepared.textures`): the level array now uploads **83.13 MB** (down from 145.28 MB, a **43%**
  reduction of that array, **~30%** of the population's total texture footprint), `SkinPass`'s own
  63.81 MB is unchanged (it still needs its own bind groups; this fix does not attempt the OTHER
  option of routing `SkinPass` through the level's shared GPU textures instead), and the double
  residency for those 34 textures is gone.
- **The population draws between the opaque and transparent buckets, not after both.** M4.5 drew
  the one character after everything, including transparent draws; a body standing behind a glass
  pane therefore always won against it. `GpuLevel::draw_order` now returns the two buckets
  separately and `render` submits: opaque geometry → population → transparent geometry → halos →
  particles. Verified visually on a live `h_house` capture: a body seen through a window now
  renders dimmed/tinted behind the glass, not popped in front of it.
- **`GameScene` now parses `.grid` exactly once per load**, kept on `Self::grid` for both
  `load_population` and `Self::aim_camera_at_entry` (`-entry N`) — previously `-entry` re-read and
  re-parsed the same file a second time. `Self::grid_diagnostic` preserves the exact
  `"cannot read grid"`/`"cannot parse grid"` wording `tests/debug_flags.rs` matches on, now
  reconstructed from the load-time parse rather than a fresh one.
- **`GpuError::CharacterMaterialCount` split into `CharacterKindMaterialCount`/
  `CharacterTextureReference`/`CharacterKindReference`/`EmptyClipPool`**, and
  `PreparedLevel::merge` now genuinely COMBINES two halves' populations (remapping kind indices
  through the same texture `remap` table draws use) instead of the M4.5 "whichever half has one
  wins" rule — the old rule was only ever correct because a level could carry at most one body.
- **`SkinPass::stats` reports `(bodies, vertices, indices)`, not `(pieces, vertices)`.** The index
  count is reported so a test can catch an index buffer silently truncated to fewer triangles than
  the source `.SKIN` piece has — the vertex count alone cannot, since it comes from the mesh's own
  UV list, never touched by an index-buffer bug (`tests/level_character.rs`'s
  `h_house_gpu_stats_match_the_source_skins_piece_and_index_counts`).
- **`Assets::environment_shader_bytes` now delegates to `Assets::asset_bytes`** (both were the
  exact same `read_logical` call under two names); kept as a separate named method since callers
  reach for it under a different mental model (a shader path vs. arbitrary character data).

## M4.7 — character shadows (`level/shadow_pass.rs`)

Every placed body now casts a shadow. Recon: `sub_450F50`/`sub_43CF30` (which of `SimpleShadow`/
`ComplexShadow` an owner builds), `sub_451F10` (the silhouette bound), `sub_43D2E0` (the
light-perpendicular basis), `sub_451990` (light direction, empty-list fallback), `sub_451BB0`
(opacity, empty-list fallback), `sub_43D260` (rebuild throttle). Two deliberate scope cuts, plus
one recon fact worth flagging on its own:

- **`ComplexShadow` IS now implemented** (M4.10, closing this milestone's largest remaining
  fidelity gap; the text below replaces the earlier "not implemented, even though it is the shipped
  default" entry). `system.video.shadowquality`'s shipped default is `6`, which selects
  `ComplexShadow` (`sub_4516E0`/`sub_451270`) — the branch that RASTERIZES the projected silhouette
  into a dynamic texture every rebuild rather than sampling `textures.sys/simpleshadow.tga` (which
  is only what the original loads at `shadowquality == 1`, and which this port no longer reads at
  all). Reproduced from `sub_43F230` and its callees: `1 << shadowquality` = **64x64** texels per
  shadow (`sub_43DE80` @ `0x43DE80` / `sub_43E140` @ `0x43E140`, which also throw `CasusImprovisus`
  above quality `8`), the light-space bound stretched to fill that texture exactly with `+v` UP the
  image (`sub_43EA80`), an `i16`-per-texel coverage buffer scored one texel per scanline per
  silhouette edge (`sub_451500`, transcribed branch for branch and held to that transcription by
  `the_scanline_walker_matches_the_originals_special_cased_branches`), and a nonzero-winding run
  fill writing `RGB = 0` with alpha exactly `0xAF` (`sub_43F230`'s `v22 ^= 0xAF000000`, seeded from
  the literal `-1358954496`), modulated by the unchanged vertex alpha `0.95`. Remaining differences
  inside this branch, all deliberate:
  - **The silhouette-edge scoring is computed differently — to the same answer on a CLOSED,
    consistently wound mesh, and to a strictly larger one otherwise.** The original keeps a
    precomputed edge-adjacency table (`sub_43E5A0`) and scores each edge every rebuild by which side
    each adjacent face's opposite vertex projects to, leaving `0` on interior edges and `±2` on
    silhouette edges. The port flips every projected triangle to a positive signed area and adds
    `±1` per directed edge instead, which cancels interior edges exactly and doubles silhouette
    edges to the same `±2` — same coverage buffer, no adjacency table to build or keep
    (`interior_edges_cancel_and_silhouette_edges_double`; a triangle that projects to exactly zero
    area is skipped, matching the original's own `if (v54 != 0)` guard). **That equality holds only
    where every edge has exactly two adjacent faces wound in agreement.** Where it does not — a
    boundary edge with one face, a pair of faces wound against each other — the two rules genuinely
    part company: the adjacency table can leave such an edge unscored, while the port's flip makes
    every projected triangle contribute its own outline, so the filled region is the strict UNION of
    the projected triangles. That is the more correct silhouette of the two, but it is not "the same
    answer".
    **And the shipped `.SKIN` bodies are NOT closed — measured, not assumed.** Removing the flip
    (mutating `SilhouetteRaster::add_triangle` to keep every triangle's own winding, which is what a
    closed mesh's front and back faces would cancel to nothing) and re-rasterizing the real
    populations of `h_house`/`china_town`/`factory`/`bar` leaves a residue on **every one of the 165
    bodies, not one of them cancelling to zero**: 9 texels on `h_house`'s tightest body, median 95
    (`h_house`) / 202 (`china_town`) / 224 (`factory`) / 264 (`bar`), up to 2339. On this data the
    flip is not an optimisation of the original's rule, it is the reason a body's shadow is a body
    and not a scatter of loose edges.
  - **`system.video.shadowquality` is not configurable.** Nothing in `core::config::VideoConfig`
    parses the key, so the texture edge is pinned to the shipped default's `64`
    (`shadow_pass.rs`'s `SHADOW_QUALITY`). Every shipped `system.cfg` uses the default, so this is
    unobservable on shipped data.
  - **One texture ARRAY layer per body, not one dynamic surface per shadow object.** The original
    allocates a surface per `ComplexShadow` (`sub_4B4EC0(w, h, 32)`); the port allocates one
    `64x64` array layer per placed body inside a single texture, so the whole population still
    draws in one call. Same 16 KiB per body either way.
- **Geometry is a flat quad in the ground plane, not the original's own (unresolved) vertex
  source.** `sub_450F50` gets its shadow's world-space vertices from an indirect call through
  `mgr->vt[17]`, a vtable slot with no RTTI name recon could resolve to a real class or method —
  UNRESOLVED, not merely unread. Given the projection math measures a bound perpendicular to the
  light direction, that call almost certainly returns a decal clipped against the actual ground
  polygons under the owner. This port instead builds ONE parallelogram per shadow: the four corners
  of the light-space `(u, v)` bound `sub_43EA80` measured (i.e. exactly the rectangle the silhouette
  texture covers), each projected ALONG `LIGHT_DIR` onto the horizontal plane at the owner's own hex
  height (`PlacedCharacterInstance::position.z`, established by `skin_pass.rs`'s own doc to be
  exactly the owner's feet height in world space). So the shadow is correctly skewed and correctly
  thrown away from the body; but on a slope, a stairway or a raised platform the quad will float
  above or sink below the actual ground surface, and will never wrap around a step the way a real
  ground-clipped decal would. That hex height is also snapshotted at placement time
  (`ShadowPass::ground_positions`, which carries a `TODO(M5, movement)` saying so): harmless while
  M4 never walks a body, wrong by `Δheight / |LIGHT_DIR.z|` ≈ 1.4 world units of horizontal slip per
  unit climbed the moment M5 does.
  (Superseded here: M4.7 originally flattened the light basis into the ground plane with a
  `ground_axes` helper and centred a rectangle under the body. That was invisible while the texture
  was a radially symmetric blob; with a real silhouette it would have mirrored every shadow, so the
  helper is gone.)
- **The quad's UVs sample TEXEL CENTRES, not the texture's `0.0`/`1.0` border — a correction, and
  one the original cannot arbitrate.** `sub_43EA80` maps the light-space bound onto texel INDICES
  `0 ..= 63`, so the bound's own corner is the CENTRE of the corner texel, half a texel inside the
  texture border. The quad was originally textured `0.0`/`1.0` anyway, which stretched every
  silhouette by `64/63` (`+1.6 %`) and shifted it half a texel — the port's two own mappings
  disagreeing with each other, not with the engine. `SHADOW_TRIANGLE_UVS` now spells `0.5/64` and
  `63.5/64` (`the_quads_uvs_sample_the_texel_each_corner_was_rasterized_into` holds the two
  mappings together). What the ORIGINAL's quad does here is unmeasurable from the binary: its
  vertices come from the unresolved `sub_450F50` -> `vt[17]` call above, so there is no UV of its
  own to compare against — this is the port made self-consistent, not the port made faithful.
- **`mag_filter`/`min_filter` are `Linear`, and the original's sampler state was NOT measured.**
  The shipped `person_complex_shadow` stage carries no filter directive, and no recon covers the
  D3D7 `SetTextureStageState` calls behind the `ComplexShadow` surface, so the choice is this
  port's. It is visible rather than academic: the silhouette's alpha is hard `0x00` or `0xAF`, so a
  linear tap across the contour produces intermediate alphas that the stage's `alphafunc gt0` lets
  through — a soft edge one 64th of the quad wide, where `Nearest` would give a hard, visibly
  blocky contour of exactly the rasterized texels. Whichever the original did, this is a divergence
  until somebody measures it.
- **The `sub_43D260` shadow-rebuild-rate multiplier (×10 / ×1000 depending on an owner render-state
  flag) is not modeled.** Only the BASE period (`system.video.shadowrate`, default `0.1` s,
  `VideoConfig::shadow_rate`) is reproduced (`ShadowPass::update`'s throttle). The flag `sub_43D260`
  reads (`this+24`'s `+344` field, bits `&3` / `&0x80`) has no shipped-data source this pass
  resolved, so every shadow rebuilds on the same fixed `0.1` s cadence regardless of whatever that
  flag would have selected on a given owner in the original.
- **Light direction and shadow opacity are the engine's own EMPTY-LIST FALLBACK, not this port's
  invention, and this is a corpus fact, not an assumption.** `sub_451990`/`sub_451BB0` both walk the
  same global light list (`dword_70C560`) and only reach their fallback branch when it is empty;
  measured directly (prior M-series recon, restated here since this milestone depends on it): no
  node on any of the 32 shipped maps carries a property literally named `light` (the `light(A,B)`
  strings seen in `.mllev` are a DIFFERENT property, `Effect`, and are inert), so the list is always
  empty and the fallback ALWAYS runs. `LIGHT_DIR = normalize(0.7, 0.7, -1.0)` and
  `SHADOW_ALPHA = 0.95` (`0.94999999` in the disassembly, bit-identical to `0.95` at `f32`
  precision) are read directly off the disassembly rather than Hex-Rays's pseudocode, since this
  binary's decompiler has already been caught misreading float immediates three times elsewhere in
  this project (`level/halo.rs`'s `SIZE_SCALE`, `2.199` vs. the wrong `3.638` reading, is the prior
  case). See `shadow_pass.rs`'s own module doc for the exact instruction sequence this was read
  from.
- **Small incidental additions outside `shadow_pass.rs` itself, all minimal and additive:**
  `SkinPass::character_count`/`character_world_vertices`/`character_world_triangles`
  (`level/skin_pass.rs`) expose the ALREADY-deformed, already-world-space per-body vertex positions
  (and, for the `ComplexShadow` rasterizer, the same positions assembled through each piece's index
  list) that `SkinPass::update` computes every frame, so the shadow pass can measure and rasterize
  the CURRENT pose without deforming the same mesh a second time from its clip/pose state (which
  nothing outside `skin_pass.rs` otherwise has access to); and `VideoConfig::shadow_rate`
  (`core/config.rs`) reads `system.video.shadowrate` the same way its `lightmaps`/`gamma`/
  `effects_quality` neighbors already do.
- **`PreparedLevel::with_character_shadows` no longer returns a `Result`** (M4.10): the only error
  it could produce was an invalid shadow SPRITE, and `ComplexShadow` has no sprite. For the same
  reason `ShadowMaterial` lost its `texture` field and `level/scene.rs` now resolves
  `person_complex_shadow` rather than `person_simple_shadow` — the two shipped stages are byte for
  byte identical (`map _absent_ / blendfunc blend / alphagen vertex / alphafunc gt0`), so no
  pipeline state changed with the rename.
- **Cost of the change, re-measured on the current tree (2026-08-02).** Per placed body: `+16 KiB`
  of texture (one 64x64 `Rgba8Unorm` array layer), `-64 KiB` once for the no-longer-loaded 128x128
  `simpleshadow.tga`, and `+4` bytes per shadow vertex for the array-layer index. **The count of
  "placed bodies" is not stable across milestones and neither is this number**: a body here is
  anything `PreparedLevel::characters` carries, which since the tech-rendering work means people
  AND vehicles. At the time of measurement `h_house` places **31** (26 people + 5 tech) and
  `china_town` **71** (53 people + 18 tech) — the same maps read `26`/`53` before tech bodies drew,
  which is what the superseded figures in this bullet's earlier version were counting.
  - **GPU texture:** `h_house` `31 x 16 KiB = 0.48 MiB`, `china_town` `71 x 16 KiB = 1.11 MiB`.
  - **CPU:** one shared 16 KiB staging layer for the whole population, plus 8 bytes per body of
    upload hashes — not the `n x 16 KiB` second copy the first cut of this pass kept resident
    (`+1.11 MiB` on `china_town`, i.e. the real host cost was double the figure quoted above).
    `ShadowPass::capture_silhouettes` re-allocates that copy on demand, for tests only.
  - **Upload traffic**, measured over one simulated second (60 frames, shipped `shadowrate = 0.1`,
    `ShadowPass::silhouette_uploads`): the whole-array upload this replaces sent **5.08 MB/s**
    (`h_house`) / **11.63 MB/s** (`china_town`); per-layer uploads that skip an unchanged silhouette
    send **4.62 MB/s** / **10.26 MB/s** (-9 % / -12 %; 12 % of rebuilds on `china_town` re-produce
    the byte-identical image of an idle pose). The bulk is irreducible at this design: every body
    rebuilds on the same frame (this port's throttle is uniform, `sub_43D260`'s per-owner multiplier
    being unmodelled — see the entry above), and each rebuilt silhouette is genuinely 16 KiB of new
    bytes. What the per-layer write buys today is that a body that did NOT rebuild costs nothing,
    which is worth exactly zero while the throttle keeps every body in lockstep and worth
    `(n-1)/n` of the traffic the moment it does not. A 4x cut is available for the taking whenever
    it matters — the layer is `Rgba8Unorm` carrying a 1-bit mask in its alpha channel, and an `R8`
    layer would be byte-for-byte as expressive.

## M4 (final piece) — party transfer (`logic::squad`, `level/scene.rs`)

The last M4 gap: the player's squad now survives a level transition instead of being silently
re-created (or simply absent) on the destination. Recon status and the resulting design, in full,
in `logic::squad`'s own module doc; the divergences worth recording here:

- **What survives a crossing is not recovered from the binary at all** -- the task brief's own
  budget ran out on the abstract `PoL::Persistent` hierarchy (12 unopened constructors near
  `0x62xxxx`) before it could say which fields of a body outlive a level switch. Every shape
  decision below is this port's own engineering call, not a measured fact: what a squad member
  carries (`sys_name`, `label`, item lists -- no stats/HP yet, a placeholder for a future
  milestone), how many bodies form the squad, and what happens on overflow. **Arrival hex assignment
  and arrival facing came OFF that list on 2026-08-22** -- `U5` read them out of `sub_5107C0`; see
  the "CLOSED by `U5`" bullet further down.
- **The landing high-level "interactive, not automatic" recon finding (`HumanLandingManager`/
  `LandingCursorMgr` etc., already in this file's Milestone-boundary section from before M4 started)
  still applies, unchanged**: the original almost certainly lets the PLAYER place arriving bodies by
  mouse. This port seats them without asking, and since `U5` (2026-08-22) it does so **the way the
  engine's own automatic path does it** -- `logic::squad::land` DRAWS each arriving body's hex out of
  the crossing patch and its facing out of the real stream, calling the very slot the ordinary spawn
  pass calls (`[ДИЗ 0x5107C0]`'s loop, detailed further down this section). The scope cut that
  remains is the absent UI, not the placement rule: no mouse, so nobody is asked where to stand.
  ⛔ The old wording here -- "places them deterministically, one squad member per crossing hex in
  grid order" -- was true until `U5` and is false now.
- **`team == "player"` marks more than the one obvious protagonist.** Measured directly over the
  shipped `Scripts/Spawn/*.txt` corpus: only 3 of 31 tables carry ANY `team == "player"` row at all
  -- `h_house` (1: `player`), `cybercenter` (3: `player`/`job`/`tony`), `prison` (3:
  `jerom`/`tony`/`job`, the exact zone-contention losers `spawn_runtime`'s own corpus entry above
  already measures). `logic::squad::Squad::is_member`/`Squad::form` treat every one of these
  uniformly -- there is no shipped signal that distinguishes "the" protagonist from a
  companion-recruitment row. **Consequence, and the real cost of this divergence:** a level is only
  ever seen with its OWN `team == "player"` roster when NO squad is being carried in (a fresh
  `GameScene::load`/`-level` jump). Arrive at `cybercenter` or `prison` via a real transition instead
  (carrying, say, h_house's 1-member squad), and their own `job`/`tony`/`jerom` rows are suppressed
  in favor of the smaller carried squad -- this port does not model incremental companion
  recruitment (a body joining the squad mid-campaign), so "arriving with the party you already had"
  and "this level's own local roster" cannot both render at once with the data available.
- **How a "fresh" load differs from an "arriving" one is structural, not level-name-based.**
  `GameScene::load`/`load_with_phase`/`load_from_bytes*` (every existing public entry point) never
  carry a squad in -- they all resolve to the new private
  `load_from_bytes_with_trace_and_phase_and_incoming(.., incoming: None)`, preserving their exact
  pre-existing behavior byte for byte (this milestone changed no existing test). Only
  `GameScene::go_through_exit`'s `ExitOutcome::Arrives` arm ever constructs an `Incoming` and
  calls the new private `GameScene::load_arriving`. This means the distinction is "was a squad
  carried in", not "is this level named in `startlevel.txt`" -- deliberate, since a debug `-level`
  jump onto any map behaves exactly like a fresh session start (forms its own squad from its own
  `team == "player"` rows, however many that is, including zero).
- **No duplicate rendering, by construction:** `level/scene.rs::load_population` drops every
  `team == "player"` row from the ordinary spawn-table population WHENEVER a squad was carried in
  (`Squad::is_member`), then folds `squad::land`'s output into the SAME per-body kind/clip
  resolution loop the ordinary population already uses -- not a second rendering path. When no
  squad was carried in, nothing changes: `team == "player"` rows render exactly as any other
  spawn-table row always has, and `Squad::form` reads the squad back out of that same result
  afterward.
- **CLOSED by `U5` (2026-08-22): arrival hex and arrival facing are DRAWN, the way the original
  draws them.** Both used to be this port's own inventions and are no longer:
  - **Hex** -- `logic::squad::land` calls the same seat-picker the ordinary spawn pass calls
    (`spawn_runtime::draw_free_hex` ≙ slot 8, `sub_515B80`), over the crossing patch itself:
    `[ДИЗ 0x51097C…0x510980]`, and `[ДИЗ 0x5107E8…0x5107F1 + 0x51097F]` shows the candidate list is
    the crossing-point vector out of the event payload -- i.e. exactly what the port passes as
    `landing_hexes`. The picker's own behaviour is proven by execution: `oracle/gold/
    spawn_cell_draw.tsv` (task `U2`), 39 of 39 rows.
  - **Facing** -- one draw of the engine's REAL stream times 2π, i.e. a full turn in radians:
    `[ДИЗ 0x51098A…0x5109F6]`, with `[0x702B50]` = `0x30000000` = 2⁻³¹ and `[0x684A04]` =
    `0x40C90FDB` = `6.2831855` read straight out of the image.
  - **Order per body: hex first (integer stream), then facing (one real draw)** -- the same order
    the ordinary spawn pass uses.
  ⛔ The old wording -- "first-squad-member-to-first-patch-hex, in grid order" and "facing is always
  a fixed `0.0`" -- was true until `U5` and is false now. What REMAINS unproven here is narrower and
  worth keeping in mind: there is no diff-oracle on `sub_5107C0` itself, so "exactly two draws, in
  that order" is disassembler-read, not execution-proven, and `HumanLandingManager`'s interactive
  path (see the note above) is still unexplored.
  - **Still this port's own call, inside that:** the radians→degrees conversion (the port stores
    `facing_degrees`; the original hands slot 11 radians), and the width of the "is this hex free"
    test. On the last one the original does NOT use a constant -- it asks the body itself
    (`[ДИЗ 0x510971]` slot 3 of the body object, pushed at `0x510977`), and what that slot yields
    for a human was not read. The port passes "centre only", which for a human is the same answer.
- **Overflow (squad larger than the landing patch) is never exercised by the shipped corpus** -- the
  smallest measured patch is 6 hexes (`transitions.rs`'s own module doc), the largest squad this
  port ever forms is 3 -- but the task brief requires it not lose anybody regardless, so
  `logic::squad::land` falls back to the grid's own nearest still-UNCLAIMED hexes to the landing
  patch's centroid (ties broken by ascending grid index for determinism), now measured over all 87
  shipped-to-shipped transitions in `tests/logic_squad.rs`: `SQUAD_SIZES` up to 9 is enough to force
  the overflow path against every patch smaller than that, and it always lands every member on its
  own distinct hex regardless.
  - **FIXED (hex-occupancy task, 2026-08-01): `land` used to ignore hexes any ordinary spawned NPC
    already occupied** (`spawn_runtime::populate`'s hex-occupancy bookkeeping was a separate set
    `land` never saw) -- a documented scope cut at the time, not an oversight, since the shipped
    corpus never organically exercises this exact overlap (still true post-fix: measured zero
    real-corpus collisions between a landing squad and a destination's own population, at every
    squad size this corpus ever forms or forces into overflow -- `tests/logic_squad.rs::a_landing_
    squad_never_shares_a_hex_with_the_destinations_own_ordinary_population`). `land` now takes the
    SAME `&mut Occupancy` as `level::scene::load_population`'s ordinary spawn pass -- and since U4
    (2026-08-22) it draws from it FIRST, the spawn pass settling the map's own population around
    the arrivals (`[ДИЗ]` `sub_54DD60`: `0x54E267` puts the squad-reseat event on the bus,
    `0x54E294` only then calls the population pass). It
    skips any landing hex the set already marks claimed, and reuses the EXISTING
    `nearest_unclaimed_hexes` overflow fallback for the shortfall -- one mechanism now covers both
    "squad bigger than the patch" and "patch partly occupied already", not two. Proven with
    real shipped grid data by deliberately pre-claiming a real crossing hex
    (`tests/logic_squad.rs::a_squad_skips_a_real_landing_hex_already_claimed_by_an_ordinary_body`)
    and, at the `level::scene::load_population` integration boundary the organic corpus cannot
    reach, by a hand-built two-hex grid combined with `h_house`'s REAL spawn table
    (`level/scene.rs::tests::an_ordinary_body_does_not_seat_at_all_when_the_squad_took_its_zones_
    only_hex`, renamed from `an_arriving_squad_does_not_land_on_a_hex_...` when U4 flipped which
    side gets displaced) -- both fail on the pre-fix code and pass on the fixed code.
- **⭐ NEW, `U5` (2026-08-22): where the original THROWS, this port seats the body anyway.** When
  slot 8 finds no free hex for an arriving body, the original does not skip that body and does not
  carry on down the squad -- it **crashes the handler**: `[ДИЗ 0x510984 je 0x510a81]` lands on
  `0x510AC4 call 0x403B20` (build an `mll::debug` exception), `0x510AE0 call 0x63FB92`
  (`_CxxThrowException`), `0x510AE5 cc` (`int3`, no return); the message string is `0x68FC3C`
  `'UsualLevelEnter: '` and it points at `sub_5107C0`. The engine treats "no hex for an arriving
  body" as an impossible data state, not as a working branch.
  **This port does a third thing**: it seats the body on the nearest still-unclaimed hex to the
  patch's centroid (`nearest_unclaimed_hexes`) and draws its facing from the same stream. Copying
  the original literally would mean either losing a squad member across a level transition or
  bringing the game down, and neither is acceptable in a port whose squad IS the save game. **Never
  observed on shipped data:** every crossing patch is wider than any squad this package forms.
  - **Consequence that IS a real loss, and it is this port's own too:** if the WHOLE destination
    grid has no free hex left, `land` stops and **the rest of the squad does not arrive**. The
    original cannot reach this state (it has already thrown by then). Not reachable on shipped data
    either -- every shipped grid is orders of magnitude larger than any squad -- but if it ever
    happens the missing bodies are NAMED in `load_population`'s diagnostics rather than vanishing
    quietly (`level::scene::load_population`, `squad: ...`).
- **A one-way crossing (no declared `entry_N` back, 7 of the corpus's 87 shipped-to-shipped exits)
  still lands the squad SOMEWHERE**: `squad::land` receives an empty `landing_hexes` slice in this
  case (`Incoming::landing_point: None`) and falls back to the WHOLE destination grid's own
  centroid as the search anchor, rather than dropping the squad because the exact patch is unknown.
  Never measured against the original (no crossing exists there to compare against by construction).
- **A level whose `.grid` fails to read or parse loses no squad member either** -- the squad that
  was handed in carries through unrendered (`GameScene`'s own `squad` field stays the incoming one)
  rather than being reset to empty, so a transient grid problem cannot silently disband the party;
  it simply cannot be drawn on that particular level until a later one with a usable grid loads.
- **No stats, HP, or growth model exists yet.** A `SquadMember` carries exactly `person`/`label`/
  `items` -- the same identity/loadout data `PlacedCharacter` already carries for an ordinary spawned
  body, nothing more. Recruiting a companion mid-campaign, losing a squad member, or any state that
  would change between two visits to the same level are all out of scope for this milestone and
  unimplemented.

## M4.9 — idle-body dispatcher (`logic::idle`, `level::skin_pass`, `level::scene`)

Fixes a live play-test symptom: standing bodies re-picked a variant of their `Lazy` cell every time
its short clip finished (M4.5/M4.6's shape) -- with `f_st_lazy_01`-style clips typically ~2s long,
this looked like the whole population fidgeting every ~3 real seconds, nowhere near the original's
"almost never" feel. **SUPERSEDES M4.5/M4.6's "clip re-pick" entries above**: `crate::logic::idle`
(`sub_443880`/`sub_448B40`/`sub_44AF50`, see that module's own doc for the full disassembly-derived
state machine) is now what decides what a standing body plays next, not a blind same-cell re-pick.

- **Default idle action is now `Action::Stay`, not `Action::Lazy`.** `Stay`'s own
  `(SimpleStand, Freehands, Stay)` cell is typically a SINGLE clip (`f_st_stay_01`); `Lazy` is now
  only an occasional fidget a `Stay`-clip-finish rolls into (`idle::dispatch`'s `rand() < 2000`
  out of `32768`, ~6.1%), never the default. **Measured consequence for the play-test symptom**:
  `Data_unpacked/datavz/Animations/Anims/characters/f_st_stay_01.SKEL`'s real shipped duration is
  `3.9` (already-`anispeed`-scaled) `= 2.60` real seconds (measured directly with
  `Skel::parse`/`Clip::duration`, not assumed). The geometric mean number of `Stay`-clip-finishes
  before one finally rolls `Lazy` is `1 / (2000/32768) ~ 16.4`, so the expected real-time interval
  between two fidgets is `~16.4 * 2.60s ~ 43` real seconds -- an order of magnitude less frequent
  than the ~3s the bug report described, matching "the crowd barely fidgets" rather than "the crowd
  fidgets constantly". (`f_st_lazy_01`/`f_st_lazy_02`, the two `Lazy` variants, measure `4.42`/`4.02`
  real seconds respectively -- not relevant to the interval ABOVE the fidget itself, only to how
  long each fidget, once entered, lasts on screen.) **These real-second figures were recomputed on
  2026-08-04** when `DEFAULT_ANISPEED` was corrected from `2.0` to the shipped `1.5` (see the M5.5b
  entry below); the clip-time durations they divide (`3.9`, `6.633`, `6.033`) are properties of the
  shipped `.SKEL` files and did not change.
- **`Lazy -> Lazy` is impossible by construction, not just unlikely.** `idle::dispatch` only rolls
  when the FINISHING action is `Stay`; every other one-shot action (`Lazy` included) always
  resolves to `Stay`. A body can only reach `Lazy` again after at least one intervening `Stay` clip.
- **A species whose `Stay` cell is blank in the data (`Species::clips` returns empty -- the shipped
  `-` marker) borrows its own `Lazy` pool for `Stay` too** (`level::scene::resolve_idle_pools`,
  diagnosed via `diagnostics.insert`, not silent). Not observed to actually happen on the shipped
  corpus (not checked against every species file), but the data format permits it (the same `-`
  convention `Species::clips` already treats as "no clip" elsewhere), so this port needed an answer
  rather than an unhandled case; `Lazy` is the only other pool this cell resolution ever has on
  hand, so falling back to it (rather than failing the whole body) was the least-invented option.
  Covered by `logic::idle`'s pure-logic tests plus a dedicated `level/skin_pass.rs` integration test
  proving the WIRING (not just the pure logic) falls back correctly when a body's `lazy_pool` is
  empty.
- **`Person::update`'s own throttle (at most ~3 times/second per body, `idle::
  UPDATE_THROTTLE_SECONDS = 0.333333`, jittered per body by `idle::throttle_jitter_seconds`) now
  gates ONLY the "has the clip finished, what plays next" check** -- sampling/blending/uploading the
  CURRENT pose for rendering happens every `SkinPass::update` call regardless, so a still-playing
  clip never visibly stutters between two throttle checks. A body whose clip finishes between two
  throttle checks visibly HOLDS its last frame until the next check fires, rather than restarting
  the instant the clip ends -- an intentional, measured consequence of `sub_44AF50`'s own gating,
  not a bug, and directly exercised by
  `level::skin_pass::tests::a_finished_clip_freezes_until_the_throttle_allows_a_dispatch_check`.
- **`set_action`'s early-exit mask (`idle::RETRIGGERABLE_MASK`/`idle::should_restart`,
  `sub_448B40`'s `0x1C052`) is implemented and unit-tested as a general-purpose primitive, but is
  currently a DEAD BRANCH in this crate's own dispatch table**: every one-shot transition
  `idle::dispatch` ever actually requests either changes action (`Lazy`/`Hurt`/`Fall`/`Use`/
  `Knockout`/`Reload` finishing, always -> `Stay`, a genuinely different action, which always
  restarts regardless of the mask) or requests `Stay` while already on `Stay` (`Stay`'s own bit IS
  in `RETRIGGERABLE_MASK`, so it always restarts too) -- so `should_restart` never actually returns
  `false` for any call `Instance::update` makes today. It exists now because the task explicitly
  asked for it and because M5's `Walk -> Turn -> Walk`-style transitions (once wired) are exactly
  where a `false` result would first matter for real.
- **The original's "action locked" flag (`this + 596`, cleared specifically on a successful
  `Stay -> Lazy` roll) has no counterpart in this port.** Nothing in this crate currently reads or
  writes an analogous lock, so there is nothing to clear; noted here rather than silently dropped,
  since a future milestone modeling combat interruption may need to reconstruct what this flag
  actually gated (recon budget was not spent on it for this task).
- **The `Stay -> Lazy` roll and the throttle jitter both draw from `crate::logic::rng::Lehmer`, the
  SAME single-stream approximation of the original's `rand()` already documented as a divergence in
  `logic::rng`'s own module doc** (two probably-independent original generator instances,
  approximated here by one honest, uniform stream). Nothing new here, restated because `idle.rs` is
  a new, heavier consumer of that approximation than anything before it.
- **`Walk`/`Turn`/`Run` (the looping group, `idle::LOOPING_MASK`) and the "freeze" group
  (`Shoot`/`ShootRecoil`/`Death`/`AimShoot`/`AimShootRecoil`) are implemented structurally in
  `idle::dispatch` and unit-tested directly, but are UNREACHABLE through this crate's own dispatch
  table today** -- nothing anywhere sets a body's `current_action` to any of these 8 actions, since
  no transition into them is wired yet (M5: movement and combat). Not invented: the task explicitly
  asked for these branches to exist ahead of M5 needing them, without inventing when a body would
  actually enter them.
- **`PlacedCharacterInstance::clip_pool` now means the body's `Stay` cell, not `Lazy`'s** (a new
  `lazy_clip_pool` field carries `Lazy`'s own pool alongside it) -- this silently changes which REAL
  clip two existing integration tests read off a live corpus level (`tests/level_character.rs`,
  `tests/level_shadows.rs`), since `Stay` and `Lazy` are usually genuinely different shipped clips.
  `tests/level_shadows.rs`'s pinned shadow-silhouette regression values were re-measured against the
  new `Stay` clip (documented at the assertion itself) -- a real data-driven change, not a bug.
- **`SkinPass::create`'s public signature is unchanged** (this crate's shadow/mutation test fixtures
  construct `SkinInstanceSetup`/call `SkinPass::create` directly, so neither could be extended
  without breaking them) -- a body built through it always has an empty `Lazy` pool, so
  `idle::dispatch`'s `Stay -> Lazy` roll always falls back to `Stay` for it, matching M4.6's
  "spin one pool" shape exactly. The real population path
  (`level::gpu::GpuLevel::create`/`level::scene::load_population`) uses the new, additive
  `SkinPass::create_with_idle_pools`/`IdleInstanceSetup` instead.

## M5.3 — tactical hex overlay (`level::grid_pass`, `level::scene`)

The four-layer hex rasterizer (`sub_585BB0`'s ctor, `sub_585D60`'s per-frame draw) is faithfully
reconstructed for GEOMETRY/UV/draw order (see `level::grid_pass`'s own module doc for the
disassembled formulas and the corpus measurements behind its dedup threshold), but the SURROUNDING
control flow -- which layers are visible, and from what data -- is this milestone's own debug
scaffolding, not a recovered behaviour. Recorded here per this crate's own convention (see the
M4.6/M4.7 entries above) rather than left to be discovered by diffing against a live capture.

- **The four config-key gates (`game.mark_path`/`game.mark_wave_front`/`game.mark_exit_zone`/
  `game.mark_lands`) are not implemented at all.** In the original, `joint` (exit zones) and `land`
  (landing zones) cannot be switched off by the player and are presumably visible under whatever
  rule the campaign UI drives them by; in this port all four layers default to HIDDEN and are shown
  or hidden together by one debug key (`KeyG`, `level::scene::GameScene`), with no per-layer control
  and no notion of "always on" for `joint`/`land`.
- **`front_grid`'s own gate (`sub_5C3800`, `AccessibilityCalcer`'s `globalFlag`) is not
  reproduced.** `crate::logic::path::PassField::border`'s own doc already flags this as an open
  recon lead; this port draws `front` unconditionally whenever `KeyG` is on, rather than only when
  the original's still-unrecovered flag would have shown it.
- **`land_grid` is never populated.** Transport/landing-zone assignment is out of scope for M5.3;
  the material resolves (so a level always reports all four `grid_materials` slots present -- see
  `tests/level_grid_pass.rs`'s `h_house_resolves_all_four_grid_overlay_materials`) but
  `GridOverlayLayers::land` is always `Vec::new()`.
- ~~**`path` targets "the single farthest reachable hex from the squad anchor", not a cursor.**~~
  ✅ **СНЯТО 2026-08-15, вместе со своим наследником.** M5.4 заменил «дальний гекс» на «гекс под
  курсором», и это оказалось выдумкой уже целиком: оригинал предварительный маршрут **не рисует
  вовсе**. Слой `0` принадлежит `PathShowDrv` и только ему — наполняется из двух точек
  ([ДИЗ] `0x5C01F8` в ctor `0x5C0190`, `0x5C032D` в слоте 2 `0x5C0300`), включается/гасится из
  четырёх (`0x5C0208`, `0x5C0271`, `0x5C033D`, `0x5C0379`), а сам класс строится ровно одной
  фабрикой `sub_5AD870` под `test bl,0x10` (`0x5AD99C`), которая всегда заканчивается
  `sub_5BB5D0` = `MoveActivity::ctor`. Обработчика движения мыши в цепи нет ни одного
  (`docs/audit/recon-path-preview.md`). Теперь `GameScene::grid_overlay_layers` заполняет слой
  хвостом маршрута ИДУЩЕГО бойца, укорачивая его на гекс на каждом шаге и гася по завершении.
- ⚠️ **`-path-preview` — отладочная опция ПОРТА, воскрешающая ту самую выдумку.** По умолчанию
  **выключена**, и выключенное состояние — это и есть совпадение с оригиналом. Оставлена по прямому
  решению владельца («если выдумка — не удалять, а сделать дополнительной опцией», 2026-08-15),
  потому что предпросмотр маршрута полезен при разборе проходимости. ⛔ Ключа в реестре настроек у
  неё НЕТ и не будет: `sub_4908A0` пишет 56 дефолтов, и такого среди них нет — выдуманный 57-й был
  бы враньём про шипнутые данные. С опцией включённой порт ведёт себя ровно как до 2026-08-15,
  включая то, что маршрут переживает снятие выделения (якорь падает на отряд) — это и был косяк
  3.3 живого прогона, и именно поэтому опция выключена по умолчанию.
- ⚠️ **Слой `0` в порте гаснет на время хода противника, а в оригинале — нет.** Порт гейтит `path`
  и `front` по текущей форме (`PLAN.md` F7: во время хода компьютера текущая форма — `HMForm`), и
  это решение принималось про предпросмотр под курсором. Теперь, когда слой принадлежит движению,
  гейт остаётся: чужой ход в порте всё равно ничего бы не зажёг, потому что маска ИИ (`0x3A7` и
  прочие читанные) не несёт бита `0x10`. Разница видна только в одном сценарии — приказ игрока,
  доигрываемый под поднятой шторкой, — и он в порте не встречается.
- **The anchor itself (`GameScene::squad_anchor_hex`) is this port's own choice of "which body",
  not a recovered fact.** `crate::logic::squad::Squad` retains no position once formed (that
  module's own doc), so this reads the FIRST placed body matching `team == PLAYER_TEAM && section
  == Section::People` out of `GameScene::population_placements`, in placement order -- deterministic
  across runs of the same level, but arbitrary relative to whatever the original's own selection
  state would have been (there is no "selected unit" concept in this port at all yet).
- **The draw-order interleave with the level's own transparent bucket is this port's own choice.**
  `sub_585D60` is a wholly separate legacy render call in the original with no documented
  interleaving against the 3D world's transparent geometry; this port draws the overlay in the
  `Population` submission group (grouped with character shadows, before the transparent bucket) --
  see `GpuLevel::render`'s own comment at the draw call for the reasoning.
- **`occupant = |_| None` on both `PassField` queries feeding the overlay.** No turn/MP/occupancy
  state exists yet to decide who is "in the way" of a debug preview -- `crate::logic::
  spawn_runtime::Occupancy` (built once per level load for spawn placement) is never threaded
  through to `grid_overlay_layers`, so the zone-of-reach edge and route both currently ignore every
  placed body, including the squad's own other members. A real occupancy-aware overlay is M5.4/M5.5
  work, not attempted here.
- **The tiling `path_grid`/`front_grid`/`joint_grid`/`land_grid` textures have no mip chain**
  (matching every other sprite/decal pass in this renderer -- halo/particle/shadow textures are
  likewise mip-less), but unlike those, this decal is drawn essentially flat in the world plane and
  can be viewed from well above a level (the `shoot --grid` capture in this milestone's own report
  used exactly such a pose) -- at grazing minification the hex contour can alias/shimmer visibly.
  `level::mipmap` (already used elsewhere in this renderer, see `gpu.rs`'s own texture upload path)
  would fix this if it becomes a real visual problem; not applied here since M5.3's own capture did
  not show it at typical play distance.
- **The four `.tga` materials are ordinary Targa files, not headerless** (an earlier draft of this
  milestone's own task brief called them headerless): 262,188 bytes = an 18-byte type-2 header +
  `256*256*4` pixel bytes + a 26-byte footer, 32bpp, bottom-left origin. Corrected in
  `level::grid_pass`'s own module doc; noted here too since the task brief itself is not part of
  this crate's source and cannot carry its own correction.

## M5.4 — tactical cursor: picking, selection, possession (`logic::pick`, `logic::cursor_manager`,
`level::camera`, `level::scene`)

Screen-to-world picking and click-to-select now exist; this milestone's own simplifications, all
open (not planned to be revisited unless a future milestone specifically needs the fidelity):

- **Bodies are picked as fixed vertical cylinders, not their posed mesh/OBB.** `crate::logic::pick`
  module doc has the full reasoning: a faithful port would trace each candidate body's posed
  `Vis::MeshState` the way `vis_mesh::traceRay` already does for line-of-fire, but that needs a
  re-posed skeleton per candidate on every mouse move, which nothing in this crate currently
  builds outside the render path. `logic::pick::BODY_PICK_RADIUS` (`0.5`) is rounded up from the
  2026-08-01 overlapping-characters investigation's own corpus measurement (worst-case idle-clip
  silhouette radius `0.435`, regular clothing); `BODY_PICK_HEIGHT` (`1.9`) is not a measured fact at
  all, just a generous human-scale upper bound. **Both re-measured directly, M5.4 review**
  (`examples/zz_review_body_bounds.rs`, run over 180 shipped skins x 5 idle/lazy clips x 13 time
  samples): real shipped bodies (excluding one clear non-person outlier, `prison_gate`, a door
  object that shares the `Characters` skin folder) range `max_z` `1.65..1.84` and `max_r`
  `0.30..0.54` -- `BODY_PICK_HEIGHT` clears every real body by a comfortable margin, but
  `BODY_PICK_RADIUS = 0.5` is actually SMALLER than the widest real silhouette measured
  (`0.544`, the "space suit" skin variants, e.g. `anna_space`/`hacker_space`/`space_marine`): a
  click at the very outer edge of one of those specific bulky-suited bodies' visible silhouette can
  miss the pick cylinder. Not fixed here -- `BODY_PICK_RADIUS` was left at its bug-report-derived
  value rather than bumped to `0.544`, since the wider radius would then risk the OPPOSITE failure
  mode on adjacent hexes (see the next bullet's own neighbour-stealing measurement). A future
  session revisiting this should size the cylinder from `logic::spawn_runtime`'s own resolved
  skin/species (a per-body radius, not one constant), not just raise the one shared constant.
  **Neighbour-stealing, measured, not merely reasoned about**: adjacent hex centres sit exactly
  `1.0` apart (`crate::logic::hex`'s own corpus fact) and `BODY_PICK_RADIUS = 0.5` makes two
  occupied neighbouring hexes' cylinders exactly TANGENT, not overlapping, so aiming a ray at a
  neighbouring hex's own centre (`examples/zz_review_pick_probe.rs`'s own "neighbour centres stolen"
  check, straight down from `12` units above each of a body's six neighbour centres) never lands on
  the body's cylinder instead: `0/6` stolen on `h_house`, `china_town`, and `cybercenter` alike.
  This does not rule out ambiguity at the exact tangent BOUNDARY between two bodies (a vanishingly
  unlikely click target in practice), only at the neighbour hex's own centre, which is what a real
  click aimed at "the hex next door" actually targets.
- **CLOSED (M5-tactical followup, `logic::world_trace::WorldTrace`, `logic::pick::pick_ray_world`,
  `level::gpu::gameplay_trace_geometry`).** Level geometry picking now traces the SAME CPU triangle
  BVH the halo pass already built in M2 (`logic::world_trace`'s own module doc: "one primitive,
  three callers" — halo occlusion, cursor pick, vision LOS), resolving the hit point's `(x, y)` to
  a hex (`z` ignored, matching `world_to_hex_coords`'s own domain note) instead of ray-marching the
  grid's own height field. `logic::pick::ground_hit`/plain `logic::pick::pick_ray` are UNCHANGED
  and stay exported as the explicit fallback `pick_ray_world` uses whenever no `WorldTrace` is
  supplied, or the supplied one is empty (a level whose `general/basis` failed to load) --
  `logic::pick`'s own module doc, "Level geometry picking now has TWO paths".
  **Re-measured with the SAME `4800`-ray sweep and the SAME camera construction as the original
  M5.4 review** (now a proper gated test, `tests/logic_pick.rs`, not a throwaway script): the
  ORIGINAL wall-only metric (`through_a_solid_wall_column`, reproducing
  `examples/zz_review_pick_probe.rs`'s own check exactly, as a harness sanity check) still reads
  `50.2%` `h_house` / `66.0%` `china_town` / `30.4%` `cybercenter`, unchanged, confirming the
  measurement methodology itself did not drift. The number that actually matters now -- how many of
  those `4800` picks per level land on a DIFFERENT hex once resolved against the real trace instead
  of the height field -- is **`52.2%` `h_house`, `64.9%` `china_town`, `94.7%` `cybercenter`**: close
  to the wall-only number on the two corridor-heavy interiors, but noticeably ABOVE it on
  `cybercenter`, because a real triangle trace also resolves a click against decorative
  clutter/uneven ground the height field never modeled at all (curbs, props, terrain bumps -- not
  just walls), which the broader "hex changed at all" metric counts too. This is not a bug; see
  `level::gpu::gameplay_trace_geometry`'s own doc for the full reasoning, including the
  roof-exclusion fix that measurement drove (see the floor-index bullet immediately below).
  **A roof-exclusion bug was found and fixed by this SAME measurement before the numbers above were
  final**: `gameplay_trace_geometry`'s first cut did NOT exclude `general/basis` faces tagged floor
  index `> 1` (unlike the halo pass's own `occlusion_geometry`, on the theory that a real upper
  story ought to legitimately block a ray) -- with that first cut, the same sweep found `99-100%`
  of picks changing hex on every sampled level, because the port's own default overview camera
  looks down at roofs from outside/above on nearly every ray, the EXACT "halo blocked by a roof the
  frame does not even draw" failure mode already fixed once for halos. This crate's own recon
  finding on `general/basis`'s floor-index field (project memory `kdr-basis-face-floor-index`:
  floor index only ever takes `{1, 2}` across all 32 shipped maps, and `2` means "this level's own
  roof cap", not a genuine second story) settled that the "upper story" theory does not hold for
  this data, so `gameplay_trace_geometry` now excludes floor `> 1`, matching the halo pass exactly.
  Building this CPU triangle-soup tracer against the renderer's own assembled `general/basis`
  pieces was flagged out of scope for M5.4 itself; it turned out to already exist (the halo pass's
  own `occlusion.rs`, since relocated to `logic::world_trace`) by the time this followup started.
- **`logic::pick::MISS_DISTANCE` (`50.0`, the disassembled miss-report literal) and the trace's own
  search CUTOFF are now two independent things, after a CRITICAL fix the M5.4 review found.** An
  earlier revision reused the one literal for both, which left picking completely dead at this
  port's own DEFAULT camera pose: `Camera::from_bounds` frames a level from `2.2 * bounds_radius`
  away, and on `h_house` that is `88.0` units (`bounds_radius = 40.0`) -- already past `50` before
  the player has moved the camera at all. The search cutoff is now `Camera::far_plane()`
  (`level::scene::GameScene::update_cursor_pick`'s own doc has the exact numbers, reproduced by
  `tests::picking_straight_ahead_from_the_scenes_default_camera_does_not_miss`); `MISS_DISTANCE`
  itself is untouched and still only ever used for the `Pick::Miss` fallback POINT.
- **`TargetSide::Enemy` is unreachable from live data.** `logic::cursor_manager`'s own module doc:
  no team-string -> side-integer table (`sub_549160`'s `player`/`p` -> `4`, generalised to every
  OTHER team) has been recovered anywhere in this crate's corpus. `GameScene::cursor_target` maps
  `team == "player"` to `TargetSide::Player` and every other team to `TargetSide::Other`, never
  `TargetSide::Enemy` -- so `CursorManager::Attack` is exercised by `logic::cursor_manager`'s own
  unit tests but not reachable through a live session yet. `CursorManager::Select`/`::Use` both
  currently do the same thing (select the hovered body, gated by `squad::can_select`) since this
  port has no separate "use" interaction system either.
- **Selection diagnostics print to stderr, not an on-screen overlay.** `GameScene` is a direct-wgpu
  `GpuScene` with no text-compositing path of its own (unlike the Canvas-based `DiagnosticScene` in
  the same file, a completely different CPU-raster code path) -- building one only for this single
  diagnostic line was judged out of scope. `GameScene::select`'s own doc has the full reasoning;
  the printed line carries exactly what the 2026-08-01 overlapping-characters investigation's
  closing checklist asked for (`sys_name`, `record`, hex, world position, nearest-neighbour
  distance).
- **`click on a hex never moves anybody, even a reachable one`** -- task brief requirement 7,
  reproduced literally: `GameScene::handle_tactical_click`'s `CursorManager::Move` arm is an
  explicit `TODO(M5.5)`, not a partial implementation. Hovering already shows the route/cost
  (`grid_overlay_layers`'s `path`), a click just does not act on it yet.
- **The occupancy id fed to `PassField::compute`/`PassField::border` is a placement-list INDEX,
  not a recovered entity id.** `GameScene::occupancy_by_hex`'s own doc: the original's blocker
  table keys on an engine-side entity id this port never recovered (`logic::path`'s own module
  doc); a `population_placements` index uniquely identifies a body for exactly as long as one
  `PassField` computation needs it, which is everything `PassField::compute`'s `occupant` contract
  requires, but it is not the SAME id space the original's own blocker table would report if
  inspected directly.
- **No sticky cursor-mode chain exists to "extinguish" before `Escape` clears a selection.** The
  task brief describes `Escape` as clearing sticky modes FIRST, selection second; this port models
  none of the original's sticky modes (only 6 of 13 cursor managers exist at all,
  `logic::cursor_manager`'s own module doc), so `Escape` clearing the selection first, then
  releasing the mouse, then opening the menu, IS the whole chain -- there is no earlier stage to
  add once a future milestone recovers one.
- **~~`Shift+1..8` selects a squad slot; bare `1..8` still leaves through `exit_N`.~~** СНЯТО
  2026-08-16 живым прогоном: игрок нажал `1` на `china_town` и уехал в «Свободную зону»
  (`china_town`'s `exit_1`). Цифры теперь ТОЛЬКО выделяют бойцов, как в оригинале
  (`sub_569D80` читает `byte_70DB8A..93` = `DIK_1..DIK_0`), а собственный приём порта
  `Shift`+цифра удалён целиком: уход с карты остался ровно у конца хода на стыке
  (`GameScene::request_end_turn` ≙ `sub_569F30` состояние `6`), и второго входа у него нет.
  `KeyT` toggles the tactical cursor mode itself (mouse free + picking) against the pre-M5.4
  free-look inspection mode (mouse captured on any click) -- neither binding exists in the
  original, which has no such mode switch at all (the mouse is always the tactical cursor).

## M5.5a — movement-point arithmetic (`logic::unit_inv`, `logic::movepoints`, `level::scene`)

Pure MP arithmetic (per-hex cost, turn-start MP, route pricing, turn/stance-change cost) reproduced
from `Scripts/pol/unit_inv.txt` and the task brief's disassembly of `sub_57EA80`/`sub_5165F0`/
`sub_572470`. No body actually walks a path or spends MP live yet -- that is M5.5b.

- **The task brief's own `turn_cost` worked examples do not match its own stated formula, and this
  port follows the FORMULA, not the examples.** The brief states the threshold as `pi/360`
  (confirmed independently: `turn_angle_for_1mp = 90.0`, so `90 * pi/360 = pi/4`, 45 degrees) and
  gives the worked example "90 -> 1", but `ceil(90 / 45) = 2`, not `1` -- and "180 -> 2" contradicts
  the SAME brief's own separate claim two paragraphs earlier that "Максимум на разворот 180° — 4
  MP". Re-derived directly from the stated formula (`logic::movepoints::turn_cost`'s own doc has
  the full derivation): `45 -> 1`, `90 -> 2`, `91 -> 3`, `180 -> 4` (matching the brief's OWN
  180-degree/4-MP claim), a full circle costs `8` MP total across two chained 180-degree calls (not
  from one call spanning 360 degrees, which folds to `delta == 0`, cost `0`, by the formula's own
  "shorter side of the circle" rule). `tests::turn_cost_threshold_is_pi_over_four_not_pi_over_two`
  in `movepoints.rs` pins the corrected numbers and also demonstrates the specific `pi/180` mix-up
  that would produce the brief's wrong "90 -> 1".
- **The crouch/run statement order in `mp_per_hex` is UNOBSERVABLE on the shipped
  `hex_cost_crouch_factor = 2.0` specifically -- a mathematical fact about `2.0`, not a general
  property of the arithmetic.** Multiplying by an exact IEEE-754 power of two is lossless, so
  `(cost * 2.0) / run` and `(cost / run) * 2.0` are bit-identical for every dexterity value tried
  (a `0..300` regression sweep). This does NOT generalize to arbitrary factors: an earlier draft of
  this port's own doc additionally claimed a 200,000-sample randomized sweep of ARBITRARY
  crouch/run factors "never once" diverged and implied that was a property of real-number
  multiplication/division commuting; an independent review's larger 2,000,000-sample sweep found 4
  divergent pairs (consistent with `200,000` trials at a ~2×10⁻⁶-per-trial rate landing zero by
  chance, not proof of "never"). The source still codes the spec's literal order (crouch first, run
  second, `mp_per_hex`'s own doc); a dedicated test with a SYNTHETIC, non-shipped `UnitInv` (chosen
  so the order genuinely is observable, plus an `#[ignore]`d in-repo search
  (`tests::derive_a_crouch_run_order_divergence`) that finds such triples from scratch rather than
  pointing at an external, unreproducible script) proves the implementation really is
  crouch-then-run, not merely numerically compatible with either order.
- **`strength_bonus` (implants/traits, the original's `+0x54`) is always `0` at every current call
  site.** This port has no implant/trait system; `movepoints::turn_start_mp` takes the bonus as an
  explicit parameter rather than hardcoding it, and `level::scene::load_population`'s one call site
  passes `0` with its own `TODO(M5.5)` comment, per the task brief's own "не зашивай ноль молча".
- **CLOSED in M5.7 (see that milestone's own section below): `sub_5C3800` is combat mode**, derived
  live from vision, and the flag reaches `movepoints::route_cost`/`spend_mp` as a real value instead
  of a hardcoded `true`. Left here, struck through in spirit rather than deleted, so a reader
  following an M5.5a-era reference lands on the correction.
- **CLOSED in M5.7: MP is a live, spendable balance** (`PopulationPlacement::current_mp`), deducted
  per hex entered and assigned afresh at the start of each turn. `PopulationPlacement::movement`
  remains a load-time snapshot of the FORMULAS (per-hex price, carried weight, what a fresh turn
  would hand out) and is still always computed at `Stance::SimpleStand` + `Gait::Walk` -- no live
  stance/gait state exists yet.
- **`tech.txt` bodies (`Section::Vehicles`) and traders never get a `movepoints::CharacterMovement`
  at all.** `unit_inv.txt`'s formulas are shown (task brief's own worked examples) to apply to
  `people.txt` stats only; `tech.txt` carries its own separate `movepoints` column
  (`logic::people::TechInfo::movepoints`) that nothing in this milestone's brief describes how to
  spend. `movepoints::character_movement` structurally returns `None` for a `character.person` that
  does not resolve in `people.people` -- correct for vehicles/traders, not merely an oversight.
- **CORRECTED (post-review): `PlacedCharacter::items` names are `item_sets.txt` KEYS, not bare
  `sys_name`s -- an earlier revision of `character_movement` ran `ItemTables::kind_of` on the
  equipment CELL NAME directly and was consequently wrong about most of a body's weight.** A
  `Scripts/Spawn/<level>.txt` equipment cell (`hands`, `body`, `backpack`, ...) names a ROW of
  `item_sets.txt` (`item_sets.rs`'s own module doc: "a character's `hands`/`backpack`/`body`
  columns... refer to a set by that name"), whose `content` column is a
  [`crate::logic::things::ThingScript`] that expands to the real item(s) -- `armor_2` expands to
  `armor(some_armor_sys_name)`, `eagle6_normal` expands to `weapon(eagle6, standart_police_shell,
  7)`, and NEITHER expansion's item shares its name with the set. Measured on the shipped corpus
  (31 maps, both spawn passes, every `Section::People` body): **100% of the 3,166 equipment cells
  are `item_sets.txt` keys**, and the pre-fix `kind_of`-on-the-cell-name approach left **1,562 of
  them (49%) unweighed** -- whole weapons and armour pieces vanishing from `carried_weight`
  entirely, because a set's own name is essentially never itself a `weapons.txt`/`armors.txt` row.
  The regression this caused, measured corpus-wide: `turn_start_mp` differed on 435/735 bodies (up
  to `+48` MP), `hex_budget` on 363/735 (up to `+9` hexes), and the corpus's one genuinely
  overloaded body (`energy/spacemarine`, real weight `43.2`, `0.00` under the bug) was invisible.
  `character_movement` now expands every cell through [`crate::logic::inventory::fill`] (that
  module's own doc already warns "resolution reads the table the call itself names, not
  `ItemTables::kind_of`") and falls back to a direct `kind_of` lookup only when a cell name is not
  an `item_sets.txt` key at all (measured: zero shipped cells take that path).
  `CharacterMovement::unweighed_items` now holds only `ammo(...)` (no `weight` column on
  `ammunition.txt` at all), `key(...)` and `money(...)` -- pinned by category and exact count on the
  whole corpus by `tests/logic_movepoints.rs::every_placed_bodys_weight_and_mp_after_expanding_item_sets`.
  The `fiery_grenade` ambiguity (both a grenade AND an ammunition record sharing a name,
  `logic::items`'s own module doc) is real but NARROW, not the main gap an earlier draft of this
  entry implied: `fiery_grenade` classifies as `Ammo` (no `weight` column) via `ItemTables::
  kind_of`'s table-order fallback, so this port under-counts its `~0.8` kg weight wherever it is
  carried as a thrown grenade rather than a fired round -- a review's own isolated corpus
  measurement (not independently re-run by this port) found this affects 8 bodies total
  corpus-wide, shifting `turn_start_mp` by `0` on 7 of them and `1` on the eighth, and `hex_budget`
  by `0` on all 8. This is one narrow, still-open item, not "a grenade's weight is generally lost".
- **`GameScene::cursor_route_cost`'s underlying budget is computed once per anchor, not
  per-render.** `GridOverlayKey` gained no new `limit` field for this milestone (that struct's own
  doc): since MP is not yet a live, turn-to-turn-changing balance, the real `hex_budget` this
  milestone wires into `front_grid` is already a pure function of `GameScene::overlay_anchor_hex`
  alone, so the existing `anchor` cache key already invalidates it correctly. A `limit` field
  becomes necessary again the moment M5.5b starts spending MP turn to turn.
- **`movepoints::route_cost` uses `i32::saturating_mul` (and clamps a `u32` hex count into
  `i32::MAX`), not the original's plain `imul`.** Unobservable on any reachable input (the largest
  shipped grid, `cybercenter.grid`, is 8134 hexes; even at the walking dex=0 ceiling of 12 MP/hex
  the product is nowhere near overflowing either representation), but "saturate" and "wrap" are
  different behaviours on overflow, so a future session feeding this function adversarial or modded
  input should know the port does not reproduce `imul`'s wraparound.
- **`crate::model::species::Stance` (the 4-way animation posture) and
  `crate::logic::movepoints::Stance` (the 3-way, crouch-only-matters movement-cost posture) are two
  separate types, not one enum reused.** `logic` cannot depend on `model` (that would cycle --
  `model::species` already depends on `logic::table`), so a single shared type would have to live in
  `logic` and `species.rs` would need to adopt it wholesale for its OWN four-way animation state
  machine, which is a bigger merge than this milestone's own scope. Bridged instead by lossless
  `From` conversions in `model::species` (`SimpleStand`<->`SimpleStand`, `GuardStand`<->
  `GuardStand`, `Sit`<->`Crouch`; `Suit` -> `SimpleStand`, since `unit_inv.txt`'s formula has no
  scuba-specific cost and only ever reads a binary crouch/not-crouch flag) -- see
  `movepoints::Stance`'s own doc for the full reasoning and `species.rs`'s own `From` impls +
  round-trip tests.

## M5.5b — body movement (`logic::movement`, `level::scene`, `level::gpu`, `level::skin_pass`)

A body actually walks a hex path now: click = order to move. `logic::movement::MovingBody`
reproduces the mover (`sub_44E1C0` ctor, `sub_4501A0` tick, `sub_4504F0` spline) as pure,
wgpu-free logic; `GameScene::start_move_to_cursor`/`advance_active_movement` wire it into a real
`CursorManager::Move` click and the per-frame tick; `GpuLevel::set_character_transform_override`
feeds the live position/facing to the renderer.

- **`sub_4504F0`'s exact spline curve basis is not recovered — this port uses piecewise-linear
  through the documented control points, reparametrized by arc length, not a smooth spline.** The
  recon this module was built from is Hex-Rays pseudocode only (unlike `logic::path`'s
  `sub_55A720`, which is fully disassembled) and only establishes WHICH points the curve passes
  through (start position, each hex's own midpoint control point, the last hex's exact centre),
  never the interpolation basis connecting them (Catmull-Rom? a cardinal spline with some tension?
  something else?). Rather than invent a specific smooth basis this port cannot verify,
  `logic::movement::Spline` connects the control points with straight segments. This satisfies
  every OBSERVABLE property the recon states (exact pass-through of every control point, corners
  cut at every interior hex, monotonic arc length) without asserting more than is known. A body's
  path therefore has visible straight-line facets at each hex crossing rather than a smoothly
  curved corner — a real, visible (if subtle at normal walking distances) shape difference from
  whatever the original's true curve looks like.
- **Node crossing is detected by precomputed arc-length milestones, not by re-deriving the hex
  from a world-space sample the way `sub_4501A0`'s own `0.1`-unit stepping loop does.** Since
  `logic::movement::Spline` is built FROM the exact same path a caller already found, exactly
  where each hex is "reached" is already known precisely at spline-build time (the midpoint
  control point for every hex but the last, the exact-centre point for the last) — so
  `MovingBody::advance` walks the tick's WHOLE `speed * dt` distance in one pass, crossing as many
  milestones as that covers, rather than sampling in fixed `0.1`-unit steps and mapping each
  sample back to a hex via `world_to_hex_coords`. Behaviourally equivalent for any velocity that
  does not skip an entire hex within one `0.1`-unit step (true of every measured shipped speed
  against every shipped `mp_per_hex`), and avoids re-deriving a hex identity that could, in
  principle, disagree with the path the flood already computed near a corner-cut curve.
- **Walking speed is measured off the FIRST clip in a body's own `SimpleStand`/`class`/`Walk`
  pool, not averaged across the whole pool, and not wired into a live per-turn balance.**
  `PopulationPlacement::walk_speed`'s own doc: any clip in the pool is an equally valid speed
  sample under the recon's own formula (root motion over a walk cycle), and the original's own
  formula only ever looks at ONE clip (the one the mover was constructed against) too — this is
  not a simplification relative to the original, just a specific, deterministic choice of WHICH
  clip when several exist.
- **CORRECTED (`m5-finish`, 2026-08-04, `docs/bugs/2026-08-04-walk-speed-too-fast.md`): the whole
  game ran 33% too fast, because `DEFAULT_ANISPEED` was read off the wrong word.** M4 took the
  `2.0` (`0x40000000`) sitting in `.data` at `0x6F1EAC` for `game.anispeed`'s compile-time default.
  That word is a static initializer `Person`'s ctor (`sub_441F00`) overwrites with the config
  lookup before anything reads it; the real default is in `sub_4908A0`'s config-default list, read
  as instruction bytes at `0x4909d4` (`C7 04 24 00 00 C0 3F` = `mov dword [esp], 1.5f`, right
  before `push offset "game.anispeed"`), and the shipped `system.cfg` overrides nothing. The
  formula in `walking_speed` was never wrong -- `anispeed` enters exactly once, as `sub_44E1C0`
  does it -- only the constant was. Measured effect on shipped data: `p_st_walk` (human/Pistol)
  went from `3.601` to `2.700` u/s (= hexes/s, the grid pitch is `1.0`), `f_st_civwalk` from
  `1.900` to `1.425`; the in-place turn rate (`sub_443A50` scales by the same `anispeed`) went from
  `480 deg/s` to `360 deg/s`; every animation now plays at 3/4 of its former rate. Every real-second
  figure anywhere in this file that divides a clip-time duration by `anispeed` was recomputed with
  it (the M4.9 entry's fidget interval above).
- **`game.anispeed` is a compile-time constant in this port, not a config lookup.** The original
  reads it from the settings registry, and its options screen writes it there
  (`gameplay.anispeed.track`, range `0.5..=5.0`). This port's `core::config::SystemConfig` covers
  the `system.*` boot keys only; wiring a live `game.anispeed` would have to reach `level::skin_pass`'s
  per-body playback clock and `logic::movement`'s speed/turn rate in one step, or a body's legs
  would stop matching its travel. With no such key in the shipped `system.cfg`, and no settings
  screen in this port to write one, the observable behaviour is identical.
- **CLOSED in M5.5c (see that milestone's own section below): the renderer now DOES switch a
  walking body's clip to `Action::Walk`/`Turn`, and back to `Action::Stay` once it stops.** Left
  here, struck through in spirit rather than deleted, so a reader following an M5.5b-era reference
  to this bullet lands on the explanation of what changed rather than a dangling citation.
- **CLOSED in M5.8 (gait) and M5.9 (stance): both posture axes are live per body now.** The
  paragraph below is the M5.5c-era statement, left in place so an older reference lands on the
  correction rather than on a dangling citation.
- **Crouch (`Stance::Sit`) and a live `Gait::Run` toggle are STILL not wired into a live walk at
  all (unchanged by M5.5c).** `PlacedCharacterInstance` and `PopulationPlacement::movement` are
  still always computed at `Stance::SimpleStand` + `Gait::Walk` (M5.5a's own snapshot default) —
  nothing in this port currently lets a body crouch or run while walking, so
  `logic::movement::action_for`'s `Gait::Run` arm and the `Stance::Sit` "no faster than walking"
  data fact (`species.rs`'s own module doc) are exercised by unit/corpus tests
  (`crate::logic::movement::walking_clip_pool`, `tests/logic_movement.rs`) reading real
  `species/*.txt` data directly, not by a live session driving a crouch/run key. See M5.5c's own
  section for the pure function (`logic::movement::walking_clip_pool`) this is now ready to reach
  once a future milestone adds live posture/gait state.
- **CLOSED in M5.7: MP is no longer spent once, up front, by truncating the path.** `MovingBody`
  now walks the WHOLE route and deducts per hex entered against a live balance, exactly as
  `sub_5BBA40` does; a second click in the same turn starts from what the first move left. See M5.7's
  own section below for what replaced this and for the one pre-check this port keeps that the
  original does not have.
- **CLOSED in M5.5c: turning-in-place before the first step now plays `Action::Turn`'s own clip**
  (falling back to `Action::Stay` when a species' own `Turn` cell is empty, same convention as
  `Action::Lazy`'s existing fallback) — see M5.5c's own section below.
- **Absolute MP-budget numbers measured in this milestone's own tests/report are NOT stable
  constants.** A parallel review of `logic::movepoints`/`logic::items` (independent of this
  milestone) found `carried_weight` under-counts on a majority of shipped bodies (`Scripts/Spawn/
  *.txt` equipment cells are `item_sets.txt` keys, not item `sys_name`s, in the carried-weight
  lookup) — a fix to that will change every body's `turn_start_mp`/`hex_budget` this milestone's
  own numeric examples (h_house's `14 of 75 hexes`, etc.) were measured against. This module's own
  code never hardcodes those numbers — `MovingBody::start` always calls
  `crate::logic::movepoints::hex_budget` live — only the numbers PRINTED in this milestone's task
  report and doc comments will drift once that fix lands; nothing here needs to change alongside
  it.

## M5.5c — a walking body's clip actually switches (`logic::movement`, `level::skin_pass`,
`level::gpu`, `level::scene`)

Closes the two M5.5b bullets above: `crate::level::skin_pass::Instance` now carries `walk_pool`/
`turn_pool` alongside its existing `stay_pool`/`lazy_pool` (`IdleInstanceSetup`'s own doc), and a
new `Instance::request_action`/`SkinPass::set_character_action` (`sub_448B40`'s own externally
-triggered switch, as opposed to `Instance::update`'s internal `sub_443880` clip-finished dispatch)
lets `GameScene`'s one walker (`ActiveMovement`) put a body into `Action::Walk` the instant it
starts moving, `Action::Turn` while it orients toward its first step, and `Action::Stay` the
instant it stops (`GameScene::active_movement_action`/`take_stopped_movement_action`, pushed
through the new `GpuLevel::set_character_action_override` alongside the existing
`set_character_transform_override`). `crate::logic::movement::action_for` (already implemented
and unit-tested in M5.5b) is the only decision logic in the loop; this milestone's own work was
entirely plumbing it through to a live `Instance`.

- **`Instance::update`'s own auto-dispatch (`crate::logic::idle::dispatch`'s `LOOPING_MASK`
  branch) is now live for `Action::Walk`/`Action::Turn` for the first time.** Before this
  milestone nothing in this crate ever set `current_action` to anything but `Stay`/`Lazy`, so
  `dispatch(Action::Walk, ..)`/`dispatch(Action::Turn, ..)` were only ever exercised by
  `logic::idle`'s own synthetic unit tests. A body walking longer than one `Walk` clip's own
  duration now re-picks a fresh variant of the SAME pool live, through the exact code path a
  `Stay`-only body already used for its own reroll.
- **Gait is still hardcoded to `Gait::Walk` at the one call site that matters
  (`GameScene::active_movement_action`), mirroring `load_population`'s own pre-existing
  `movepoints::Gait::Walk` hardcode.** This port has no live running toggle (`movepoints`'s own
  "what this module does NOT track" section, unchanged) — `action_for`'s `Gait::Run` arm, and a
  live `Action::Run` clip pool, remain untested by anything but `logic::movement`'s own unit tests
  until a future milestone adds one. `IdlePools`/`PlacedCharacterInstance` do NOT carry a separate
  `run_clip_pool` for this reason: nothing would ever read it (`pool_for`'s own doc lists `Action::
  Run` among the actions this crate's request surface cannot currently produce).
- **The outgoing half of an externally requested cross-fade (`Instance::request_action`) freezes
  whatever pose is on screen AT THE INSTANT of the request, not the outgoing clip's own last
  frame.** This is a deliberate generalization of `Instance::update`'s own freeze (which samples
  at exactly `raw_time == duration`, i.e. the clip's last frame) to the case `sub_448B40` actually
  needs to cover: interrupting a clip that has NOT finished (a body starting to walk mid-`Stay`).
  Both are the same one-line formula (`pool[current_clip].sample(clamped_raw_time)`); nothing here
  reproduces a SEPARATE, more elaborate original blend path this port cannot verify exists.
- **A body's position can lag its exact final hex centre by up to one tick's worth of movement in
  the LIVE render, even though `PopulationPlacement::position` itself snaps to the centre exactly
  (`tests/logic_movement.rs`'s own corpus assertion).** Found while wiring this milestone's own
  `Action::Stay` push, not fixed by it (out of this milestone's scope — it is a position, not a
  clip, gap, and pre-dates M5.5c): `GameScene::active_movement_transform` returns `None` the
  instant a walk arrives (`Self::active_movement` is already cleared), so
  `GpuLevel::set_character_transform_override` never receives one final push for the EXACT snapped
  position — the body's drawn placement stays wherever the last mid-walk tick left it.
  `Self::just_stopped_movement`'s new one-shot `Action::Stay` push does not carry a position for
  the same reason `active_movement_transform` does not: `MovingBody` itself is already gone by
  then. A future session closing this would need `advance_active_movement` to remember the FINAL
  position/facing the same way it now remembers the index to stop, not just the action.

## M5.6 — turn order and vision (`logic::turn`, `logic::vision`, `level::scene`)

Whose turn it is, and who can see whom, both now exist; both rest on Hex-Rays-only pseudocode for
the turn side and on a hex-grid approximation (not a real triangle trace) for the LOS half of
vision. Recorded here per this crate's own convention (see every entry above).

- **`sub_557150` (turn passing) is Hex-Rays pseudocode only** -- it has not been walked
  instruction-by-instruction, unlike `sub_5800B0`/`sub_5801B0`/`sub_5193A0` (the vision half, all
  three disassembled in full). `logic::turn`'s own module doc carries the same evidence-quality
  caveat `logic::path`'s own flood (`sub_55A080`) already established for this crate.
  **`sub_530710` (start-of-turn) is no longer in this bucket: M6 walked it with the disassembler in
  full** (recon note `0x530710`, 2026-08-05) -- see the M6 bullet below for what that changed.
- **Start-of-turn implements ONLY step 1 (restore MP) of `sub_530710`'s six-step list.** HP
  regeneration, periodic damage/status effects (and the turn-history snapshot shift that goes with
  them), standing-effect updates, hex triggers (fire/acid on the standing hex), and the death check
  are all `TODO` — this crate has no live HP field, no status-effect system, and no hex-trigger
  reader at all yet. A second pass `sub_530710` runs for the PLAYER side only, over bodies of OTHER
  sides matching an internal predicate recon could not resolve (guessed: player-controlled
  drones/vehicles) — not implemented at all, deliberately, rather than guess at an unrecovered
  predicate's shape and risk restoring MP to bodies the original never touches.
- **M6: `sub_530710` has since been walked instruction-by-instruction (recon note `0x530710`,
  2026-08-05) — this bullet's "step 1 only" gap is now KNOWN to matter, not just incomplete.**
  Step 1 (`sub_51FCC0`) ASSIGNS `pool[+3]` (this port's `PopulationPlacement::current_mp`) the
  fresh turn-start balance; step 5 (`sub_518DF0`, a non-zero `person[+0xE8]`) SUBTRACTS from that
  SAME `pool[+3]` field afterwards, through the identical function `movepoints::spend_mp` already
  uses for per-hex deduction. **Divergence: this port, implementing step 1 alone, hands every body
  MORE movement points than the original would for any body whose `+0xE8` field is non-zero at the
  start of its turn** (step 5's subtraction never runs here). **Cause: known** — step 5 is simply
  unported, same as steps 2-4 and 6 already were. **Not fixed, because there is nothing to fix it
  with**: recon could not identify who writes `person[+0xE8]` or what game-facts drive it (recon
  note `0x530710`'s own "UNRESOLVED" line) — reproducing step 5 today would mean inventing the
  write side of a field this port has no reader for at all, not porting a recovered behaviour.
- **CLOSED (turn26, 2026-09-07): the MP-correction mechanism is ported, the M5.6 over-grant
  divergence above is gone structurally.** `begin_side_turn` now runs `sub_530710`'s steps 2-6 for
  the same bodies it refills: step 2a raises MORALE by `(int)(fibre*10)` while below the ceiling
  (`sub_514480` = `Experience::apply_morale_delta`, KDR-9; the gate `pool[+0x24] < statblock[+8]`
  re-verified by disassembly, `recon/annotations/kdgame-turn26.jsonl`), step 2b applies
  `periodic_damage` (`person[+0xC4]`, flame type 6) through `Health::apply_delta` +
  `StatPenalties`, killing the body at its own turn start through `retire_dead_body` with the
  handler's literal early `ret`, step 4 subtracts `mp_correction` (`person[+0xE8]`) through
  `spend_mp` (combat gate and zero clamp included), and the handler's second empty-pool death
  check is reproduced. The READ side is exact; NO WRITER yet exists for `+0xC4`/`+0xE8` — in the
  port (fields default 0) AND in the original (recon's own UNRESOLVED), so no observable number
  changes; when a writer is identified (e.g. KDR-50's burning ground for `+0xC4`), it sets the
  field and the wired behaviour fires, no wiring changes needed. STILL UNPORTED, with the reason
  on record: step 3 (standing ACCURACY modifiers — the channels `pool[+0x28]/[+0x34]` and the
  snapshot fields `+0x104/+0x108/+0x110` plus their live sources `+0xD0/+0xDC/+0xF4` are not
  modelled, writers UNRESOLVED), the `sub_51FED0` snapshot ring (its only in-handler consumers
  are step 3's reads), and the LABEL_19 tail (`sub_5142C0` with delta `*(*pool[+0x4C])`, meaning
  unresolved). The hex trigger (code 15, `cell+44`) is DEAD CODE in the shipped game — no writer
  of `cell+44` exists anywhere in `.text` (recon note `0x5B54F0`, 2026-08-10) — so not
  reproducing it is exact; the damage path it would call (`EntityDamagerImp` slot 2 = `sub_584A50`:
  amount = `source->vtable[1]` float, type 6 flame, effect mask 15 vs PassDrv's 47 differing by
  the 0x20 real-combat-accounting bit) is documented in recon notes `0x584A50`/`0x584B60`/`0x530710`
  for KDR-50.
- **CLOSED in M5.7: restoring MP now writes into a real live balance**
  (`PopulationPlacement::current_mp`), as an ASSIGNMENT (`sub_51FCC0`) — see that milestone's own
  section below.
- **CLOSED in M5.7: `sub_5C3800` is combat mode**, derived from vision, and
  `TurnManager::advance_turn` is now handed a real value — so the special case it gates (the
  player's own turn refusing to pass out of combat) IS reachable in this port. See M5.7 below,
  including how weak the evidence for the flag's own semantics is.
- **`team` -> `Side` is derived from the shipped `Scripts/Spawn/*.txt` corpus, not a recovered
  binary fact.** `logic::turn::side_of_team` maps exactly the three strings measured to matter
  (`player`/`enemy`/`civilian`); the `none` spelling (35 rows, all `Section::Vehicles`) and empty
  (15 rows, all `Section::Traders`) map to no registered side at all — see that module's own doc
  for the full corpus count. A real `team` -> faction-code table has never been recovered from the
  binary.
- **STILL OPEN: vision's per-entity sample points (two: ground position and eye position) are this
  port's own stand-in, not a recovered fact.** `sub_5801B0` asks the target for "a vector of sample
  points" but recon never established their count or placement; `logic::vision::sample_points`'s
  own doc covers the reasoning. Unaffected by the world-ray-trace fix below: the real trace is now
  applied to these SAME two invented points, it does not change what or how many of them there are.
  A future session with a real posed-mesh silhouette sampler (the same gap `logic::pick`'s own
  module doc already flags for body picking) could replace this with something closer to the
  original.
- **CLOSED (M5-tactical followup, `logic::world_trace::WorldTrace`, `logic::vision::body_visible`,
  `level::gpu::gameplay_trace_geometry`).** The world ray trace is now the SAME real CPU triangle
  BVH `logic::pick::pick_ray_world` traces (`logic::world_trace`'s own module doc: "one primitive,
  three callers"), checked PER SAMPLE point rather than once for the pair (`body_visible`'s own
  doc: a low wall can plausibly clear a target's raised eye sample while blocking its ground
  sample, a real distinction a single shared grid check could never express). The hex-grid walk
  (`logic::vision::grid_line_of_sight`) is UNCHANGED and stays exported as the explicit fallback
  `body_visible` uses whenever no `WorldTrace` is supplied, or the supplied one is empty (a level
  whose `general/basis` failed to load).
  **Re-measured with the SAME four maps, same deterministic population, same 80-body sample cap as
  the original M5.6 measurement** (now `tests/logic_vision.rs`'s
  `real_trace_vs_grid_fallback_divergence_across_a_few_shipped_maps`, alongside the ORIGINAL
  grid-only-cost test kept unchanged as a fallback-cost baseline -- both still read the exact same
  **h_house 35.4% (62/175), police_dept 53.0% (116/219), radar 30.3% (119/393), bar 50.2%
  (127/253)** the grid-only fallback pays, confirming nothing about that path drifted): of the
  SAME in-cone pairs, how many change their VISIBLE/NOT-VISIBLE answer once the real trace replaces
  the grid fallback is **h_house 29.1% (51/175), police_dept 14.6% (32/219), radar 30.3%
  (119/393), bar 42.7% (108/253)**. Overwhelmingly in ONE direction -- the grid fallback was mostly
  too CONSERVATIVE, not too permissive: `h_house`/`radar`/`bar` see every changed pair become
  newly VISIBLE (0 newly blocked), and `police_dept` is the only sampled map where the real trace
  additionally BLOCKS a pair the grid fallback had wrongly allowed (`8` of its `32` changed pairs) --
  a low obstacle the level editor never marked as a movement-blocking edge, now caught by a real
  wall the hex-edge walk had no way to see. This is a real, measured shift in this port's own
  vision answers, not a rounding error. The grid-LOS approximation's other known gap -- it cannot
  reason about two floors stacked at different heights over the same hex -- is now closed too by
  construction: `gameplay_trace_geometry` traces the level's real geometry regardless of which hex
  a body stands on.
- **SUPERSEDED by KDR-107 (2026-09-06): the vision half no longer traces against
  `gameplay_trace_geometry`.** That trace's exclusions turned out to be the halo/cursor
  masks' rule; the vision query has its own ([ДИЗ sub_581CA0] mask `1`, [ДИЗ sub_425B50]),
  now built as `vision_trace_geometry` and carried by `GameScene::vision_world_trace` -- see
  the KDR-107 section at the end of this file. The 29.1%/14.6%/30.3%/42.7% re-measurement
  quoted below described the gameplay trace as the vision source and is historical.
- **WITHDRAWN — this was not a divergence, it was the bug (`m5-finish`,
  `docs/bugs/2026-08-04-walking-sideways.md`).** M5.6 shipped `Spectator::new` computing its
  forward vector as `(cos(facing), sin(facing))` instead of `sub_5800B0`'s literal
  `(cos(facing - pi/2), sin(facing - pi/2))`, reasoning that the port's stored facing was in a
  different convention from the original's. It was not: the original's stored `Person+0x170` is
  `heading + pi/2` (`sub_449660` hands that very scalar to a pure `RotZ`, `sub_44F260` writes
  `atan2(dx, -dy)`), and the port's own `logic::movement` was the thing that had drifted, storing a
  bare `atan2(dy, dx)`. The visible symptom was a body walking sideways; the cone had simply been
  lined up with the wrongly-rotated body. Both sides are fixed and the `-pi/2` is back, literal.
  The conversion now exists in exactly one place, `logic::facing`, and no consumer may compensate
  locally — see that module's doc for the invariant and its four disassembled proofs, and
  `logic::vision::tests::the_cone_looks_along_the_direction_its_own_facing_came_from` for the
  regression test.
- **No fog of war, deliberately.** Neither this port nor the disassembly has one — see
  `logic::vision`'s own module doc's "no fog of war" section. `GameScene::visible_bodies` recomputes
  fresh on every call (currently only from `GameScene::select`'s own diagnostic line), with no
  cached per-tile memory of anything ever seen.
- ⛔ **REVOKED 2026-08-16: combat mode was never a visibility aggregator.** This entry used to read
  "a team-wide visibility aggregator now exists, but only as a BOOLEAN — `recompute_combat_mode`
  asks *does ANY player-side body see ANY enemy-side body*". That was this port's invention:
  `sub_5C38F0` walks the whole entity table with a pure TYPE filter and asks `sub_576A80` (faction
  relations), with no visibility, distance or line-of-sight term anywhere in it
  (`docs/audit/recon-combat-mode-k1-k3.md` §2.1, disassembler-grounded). The invented vision term
  is what made combat mode flicker mid-walk. There is still no per-target team visibility (`is this
  specific enemy visible to my side`), which is what a fog/marker layer would need.
- **No on-screen visibility overlay.** The task's own "минимально" bar is met by
  `GameScene::select`'s stderr `sees=[...]` list (the same diagnostic line M5.5a already extended
  for movement stats); this direct-`wgpu` scene has no text/HUD compositing path to draw a real
  overlay through at all (the same gap `GameScene::select`'s own doc already explains for why its
  diagnostic goes to stderr, not the screen).

## M5.7 — a live, spendable movement-point balance (`logic::movepoints`, `logic::movement`,
`logic::turn`, `level::scene`)

Closes the "MP is a snapshot" gap M5.5a/M5.5b/M5.6 each recorded from their own side. MP is now one
live `i32` per placed body (`level::scene::PopulationPlacement::current_mp`, the original's
`stats[+0x0C]`), ASSIGNED at the start of its side's turn (`sub_51FCC0`), deducted per hex ENTERED
(`sub_518DF0` through `movepoints::spend_mp`), and read by every consumer that used to read the
turn-start snapshot. Recon for all four addresses (`0x518DF0`, `0x51FCC0`, `0x5BBA40`, `0x5C3800`)
is in `recon/annotations/kdgame.jsonl`.

- **NOT a divergence, and this entry used to claim it was: the pre-check in `MovingBody::start`.**
  The M5.7 revision of this list recorded "the original would take one hex for free, this port
  refuses to start" as a known divergence, reasoning from `sub_5BBA40` alone (deduct first, ask
  second). A follow-up disassembly of `sub_5BB8B0` (`MoveActivity::step`, vtable `0x697E8C` slot 1)
  disproved it: the activity's one-shot first-step block calls `head->slot2(activity, 1)` — the
  QUERY, not the deduction — BEFORE the mover is ever started, and on a `0` answer calls `sub_55CD10`
  to re-attach the body to the hex it is standing on. `StepLimitDrv::slot2` is `sub_5C03E0`, whose
  `[this+0x14]` flag is cleared only when `sub_581A90` (`MP / mp_per_hex`, or `0` when overloaded)
  returns `0`. So `MP = 2` at `price = 4` walks **zero** hexes in the original too, and the port's
  refusal is a faithful reproduction, not an invention. The related theory that
  `AccessibilityCalcer`'s `+1` (`sub_530530`) was "the same free-step mechanism" is likewise
  disproved: `blockTable` stores the cost of entering an OCCUPIED hex and the mover has to stand
  NEXT to it, so reaching an entity needs `cost - 1` steps — that `+1` is about `use`/line-of-fire
  accessibility, not about movement. Recon notes `0x5BB8B0` and `0x530530` carry both findings.
- **The first-step gate has no combat term, and this port no longer adds one.** Neither `sub_581A90`
  nor `sub_5C03E0` consults `sub_5C3800`; only the DEDUCTION (`sub_518DF0`) does. An M5.7 revision
  wrote the gate as `mp_accounting_enabled && hex_budget(…) == 0`, which switched the whole
  pre-check off out of combat. It is now unconditional.
  **It changes the behaviour of four shipped bodies, not one** — measured over all 735
  `Section::People` bodies the 31 maps place, both spawn passes
  (`tests/logic_movepoints.rs`'s `the_bodies_the_first_step_gate_refuses_in_both_modes`, which names
  them so this claim cannot rot again):

  | body | `turn_start_mp` | `mp_per_hex` | overloaded |
  | --- | --- | --- | --- |
  | `cybercenter/mortimer` | 0 | 12 | no |
  | `police_dept/bik14` | 34 | 7 | **yes** |
  | `prison/speaker` | 0 | 12 | no |
  | `reactor/roby_soul` | 0 | 12 | no |

  Each of them walked its whole route out of combat before this change and now refuses to move in
  either mode, which is what `sub_581A90` (`MP / price`, no combat term) does too.
  **The earlier wording here — "on shipped data this changes nothing for a body with MP … every
  body always has a full turn's worth" — was wrong on its own terms**: a full turn's worth can BE
  `0`, because `sub_5165F0` is `max(0, strength * 1.5 - carried_weight * 1.1)` and it bottoms out
  for three shipped story bodies. Overload is one of the two roads onto this list, not the only one.
  Crouching (which doubles the hex price) adds nobody to the list — also measured, same test: the
  three `turn_start_mp = 0` bodies are refused at any price at all, and no other shipped body's
  turn-start balance is small enough to be refused at double price either.
- **An overloaded body could not be stopped by anything, and now is.** `sub_581A90` tests
  `carriedWeight > maxWeight` before it divides anything and returns `0`. `movepoints::hex_budget`
  used to document a contract — "an overloaded body's caller passes `mp = 0`" — that not one of its
  three callers honoured, so an overloaded body kept its full move range and walked normally.
  Overload is now an argument of `hex_budget` itself, threaded through `MovingBody` (both the
  first-step gate and the per-step re-ask) and `GameScene::overlay_anchor_budget_hexes`.
  **It is observable on shipped data, on exactly one body**: `police_dept`'s `bik14` carries `20.4`
  against a `15.2` limit — the only overloaded body among all 735 placed `Section::People` bodies on
  all 31 maps (`tests/logic_movepoints.rs` now names it, not just counts it). It holds `34` MP at
  `7` MP/hex, so before this fix it walked 4 hexes; it now cannot be walked at all, in or out of
  combat (`tests/logic_movement.rs`'s `the_one_overloaded_shipped_body_cannot_be_walked_at_all`).
- **Combat mode (`sub_5C3800`) is derived from THIS PORT's vision, and the flag's own semantics are
  Hex-Rays only.** `GameScene::combat_mode` = "any player-side body sees any enemy-side body" via
  `vision::body_visible`. In the original the question is `sub_5C38F0`'s entity walk (mask `1792`,
  side `255`) asking `sub_576A80(sub_576080(), e)`, whose "hostile AND visible" reading is an
  INFERENCE from context (recon note `0x5C3800`, status `partial`); neither it nor
  `sub_5C3A80`/`sub_5C3D60`/`sub_5C3800` has been walked instruction-by-instruction. "Hostile" here
  is the shipped `team` column via `turn::side_of_team`, not a recovered faction-relations table,
  and only the PLAYER's side is treated as doing the looking.
- **Combat mode is recomputed every frame, not on a visibility event.** The original subscribes
  `sub_5C3A80` to a visibility EVENT, so it flips the instant a body steps into view — mid-walk
  included. This port re-derives the flag once per frame from its own vision (`pump_turn_ring`), and
  additionally at the end of a walk and after a stance change. The one consequence still not
  reproduced is that **a walk already under way is never interrupted by an enemy coming into view**:
  `MovingBody` snapshots the flag when the activity is built, so a route started out of combat is
  walked out at zero cost even if the flag flips mid-route.
  `GameScene::debug_pin_combat_mode` is the test/capture seam that pins the flag explicitly.
  *(`sub_5C39D0`'s refill on a flip used to be listed here as "not implemented at all"; it is
  implemented since 2026-08-16 — `GameScene::restore_mp_on_combat_flip`.)*
- **⭐ СНЯТО `R9`, 2026-09-04: досрочный возврат по трупу и вторая половина `sub_5C3AE0`
  перенесены.** Прежняя запись («stop at the first corpse ... держится долгом задачи `R9`»)
  описывала поведение, противоположное оригиналу: порт ПРОПУСКАЛ мёртвых (фильтр
  `!placement.is_gone()`), оригинал ОБРЫВАЕТ весь обход (`[ДИЗ 0x5C3A42: je 0x5C3A6B]` вход,
  `[ДИЗ 0x5C3B7A: je 0x5C3D4E]` выход — эпилог мимо хвоста). Теперь: досрочный возврат
  воспроизведён (`GameScene::combat_enter_handout` / `combat_exit_recalc`, итог —
  `CombatFlipWalk`), проверка HP стоит ДО заливки MP текущего тела (порядок снят дизассемблером),
  вторая половина `sub_5C3AE0` перенесена НАСТОЛЬКО, насколько у порта есть поля:
  лечение HP до полного (`[ДИЗ 0x5C3CAA]`, цель `sub_516500` = максимум — сверено с
  `sub_5697A0`/`sub_526B50`) и сброс пяти слотов ранений (`[ДИЗ 0x5C3C60..0x5C3C6E]` =
  `pool+23..+27` ≙ `PopulationPlacement::stat_penalties`). Остальное по-прежнему здесь нет
  (см. следующую запись).
- **⭐ `R9`: что в `sub_5C3AE0` осталось НЕ перенесённым — с адресами.** Эти шаги читают/пишут
  поля и шины, которых у порта нет, и заводить их нечем:
  1. восстановление пула статов к базовым значениям: `[ДИЗ 0x5C3BE9 call 0x514480]` (пул+9 к
     `*(параметры+2)`), `[ДИЗ 0x5C3C22 call 0x5140D0]` (пул+10 к `*(параметры+3)`),
     `[ДИЗ 0x5C3C51 call 0x514140]` (ловкость, пул+13, к `*(параметры+7)`) — у порта нет живого
     пула статов (см. `PopulationPlacement::strength`'s doc);
  2. `[ДИЗ 0x5C3C58 call 0x514BC0]` — обнуление ~41 dword'а накопителей пула — там же, поля нет;
  3. оповещения: `[ДИЗ 0x5C3CC9 call 0x529C10]` («aiu_got_health» ИИ-юниту) и
     `[ДИЗ 0x5C3CD2 call 0x5C3770]` (синхронизация статов по событию) — подписчиков в порте нет;
  4. `[ДИЗ 0x5C3CE5 call 0x51FD80(C, 0)]` — курсор быстрого доступа := 0 (у порта поле
     `PopulationPlacement::fast_access_slot` есть, а гейта, который требует его сброса на выходе
     из боя, не разведано — вопрос открыт);
  5. `[ДИЗ 0x5C3CF3 call 0x547770]` — сброс боевого состояния оружия (стрелявший перестаёт
     «быть в бою»); у порта боевого состояния оружия нет;
  6. хвост функции: `[ДИЗ 0x5C3D42]` — `sub_52BBF0()` → слот 1 `AIUtilsDetail::RiskAreaImp`
     (`sub_52F740`: рассылка «сброситься» списку risk-site'ов и очистка вектора) — risk-area
     подсистемы у порта нет; СТРУКТУРА управления перенесена (`CombatFlipWalk`: досрочный
     возврат пропускает хвост, `break` — нет, и проверка на это краснеет);
  7. ветка ТЕХНИКИ `[ДИЗ 0x5C3D08]` (+28 слот → `sub_51FD00`: пул очков машины) — техники в
     порте очков не моделируются вовсе (запись «Vehicles have no MP» ниже).
  **Открытый вопрос к разведке:** что именно за стат в `pool+9`/`pool+10` (базы —
  `*(параметры+2)`/`*(параметры+3)`), и кто пишет `pool+23..+27` кроме урона/начала хода.
- **⭐ `R9`: `sub_579E10` у порта НЕТ, и не должно быть, пока не найден вызывающий.** Это
  узел пакета Б с маской отряда: `[ПСК]` `sub_5205F0(registry, it, 512, 4, 0x3B0000)` —
  «техника (`0x200`) стороны `4`», на каждую запись — вызов слота 1 `this-2` (сосед по
  vtable-хозяину), отдельная ветка `a3 == 4` уходит в `sub_57A390`. НО в графе прямых
  вызовов у него `callers: NONE` (и список «готовых» задачи `R9` это фиксирует: шесть
  соседей — `sub_5814D0`, `sub_598770`, `sub_56EA70`, `sub_56FF10`, `sub_5C38F0`,
  `sub_5C6A50` — переведены на маски, а этому вызывающего не нашлось). Перенос узла без
  вызывающего = мёртвая запись в реестре соответствий (инвариант 4 `HANDOFF.md`, ошибка №1
  реестра); возможность vtable-пути корпус не исключает (`callers: NONE` ≠ мёртвая).
  **Ждёт разведки вызывающего** — внесено в `docs/backlog.md`.
- **⭐ `R9` (находка приёмочного прогона): техника ОТРЯДА, переведённая в отряд по слову
  (`sandbox team`), на новую карту не переезжает.** Пассажир-человек при этом доезжает
  (`scenarios/kdr8_exit.kdr`: troll на h_house есть, city_bus — нет). У оригинала переход
  `sub_5107C0` сохраняет все записи стороны 4 (включая технику отряда, проход ④
  `sub_566740` считает её отрядом). Где рвётся у порта (пересборка населения не переносит
 Body со словом 4 без `SquadMember`-записи, или переносит, но с пустым размещением) — не
  копалось: не входит в объём `R9`, внесено в `docs/backlog.md`.
- **MP is still spent on nothing but movement.** A turn (`movepoints::turn_cost`, 1 MP per 45° on
  the shipped data) and a `use` (`unit_inv.txt`'s `movepoints_for_use`, 3) are real costs in the
  original and are deducted nowhere — no live facing or interaction state exists to trigger them.
  Adding either is one `movepoints::spend_mp` call against the same balance; the deduction path
  itself needs no change (`movepoints::spend_mp`'s own doc).
- **`sub_518DF0`'s `owner_flags & 0x100000` early-out is not reproduced.** The original checks an
  entity-flag bit BEFORE the combat gate, so a body carrying it never pays MP at all. Recon never
  established what the bit means and this port carries no entity-flag word to read it from.
- **The MP MAXIMUM is not stored anywhere, in the original or here.** The original's HUD
  (`sub_56C440`) recomputes `sub_5165F0` every frame as the bar's denominator, so the scale drifts
  with backpack weight mid-turn. This port keeps `CharacterMovement::turn_start_mp` as the same
  recomputable "what a fresh turn would give" number and never treats it as a cap.
- **Vehicles (`Section::Vehicles`) still have no MP at all.** The original gives them a separate
  pool (`core[+64]`, setters `sub_51FD00`/`sub_518E70`); `current_mp` is `None` for exactly the
  bodies `movement` is `None` for, which is a different statement from `Some(0)`.
- **The move-range overlay is unbounded out of combat.** `sub_530530`'s
  `sub_5C3800() || cost <= budget + 1` makes every reachable hex accessible out of combat;
  `GameScene::overlay_anchor_budget_hexes` returns `u32::MAX` for that case rather than calling
  `PassField::accessible` (which nothing in this port calls yet). That check now runs FIRST, before
  the anchor's movement snapshot is looked at — an M5.7 revision asked for the snapshot first, so
  out of combat a person got `u32::MAX` while a vehicle/trader got the 6-hex debug fallback.
- **The move-range highlight is NOT rebuilt per hex entered, and an M5.7 revision made it so.**
  Keying the `AnchoredOverlay` cache on the live budget re-ran a full `PassField::compute` flood on
  every hex a body walked over, and every one of those floods was drawn from the body's STALE hex,
  because `placement.hex` is only written on arrival — a shape the original never produces.
  Measured on `radar`, one 643-tick walk with `grid_overlay_layers` called every tick: **87.2 ms**
  keyed on the budget against **15.1 ms** keyed on the anchor alone. Recon settles what the original
  does: the highlight is grid layer `1`
  (`sub_5478C0(1, …)`), published by exactly two functions — `sub_527060` (from selection,
  `sub_572720`/`sub_572760`, and from `Switch2Run`/`Switch2Sit`/`Switch2Stand`,
  `sub_5731D0`/`sub_573240`/`sub_5732F0`) and `sub_5C1E80`, whose only caller `sub_5C27D0` runs it
  on the branch that has just unlinked a FINISHED activity and found the queue empty. What visibly
  shrinks DURING a walk is layer `0`, the path line, which `PathShowDrv` (`sub_5C0300`) pops one
  point off per step. So the cache is now keyed on the anchor hex alone and dropped explicitly at
  selection, at `set_gait`, and on arrival — plus on a combat-mode flip, which is this port's own
  addition (its out-of-combat range is unbounded, so the flag changes the width). **Evidence level:
  Hex-Rays only** for all five functions named. What the original DOES update live mid-walk is the
  MP number, through `sub_518DF0`'s `0x0A` event — `PopulationPlacement::current_mp` is still
  written home on every tick, and `tests/logic_movement.rs`'s
  `the_live_balance_comes_down_hex_by_hex_while_the_body_is_still_walking` samples it mid-walk
  rather than after arrival (every other MP test in that file reads it only once the walk is over,
  which a port that wrote the balance home on arrival alone would pass too).
- **Numbers measured on real data (`tests/logic_movement.rs`), for the record, not as constants:**
  `h_house` body #0 walks 26 of a 69-hex route on 104 MP at 4 MP/hex, ending on 0; `science` 10 of
  83 on 21 MP at 2; `bar` 10 of 79 on 21 at 2; `police_dept` 28 of 84 on 115 at 4 (3 left);
  `radar` 59 of 82 on 119 at 2 (1 left). After that walk `h_house`'s move-range border falls from
  214 hexes to 1 and a 44-hex route prices at `-176` (a shortfall, not a price). These drift with
  any change to carried-weight resolution — see M5.5b's own closing bullet.

## M5.8 — walk and run, live (`logic::movepoints`, `logic::movement`, `level::scene`,
`level::skin_pass`, `level::gpu`)

Gait becomes a live per-body field (`level::scene::PopulationPlacement::gait`, the original's
`GraphHuman+44`: `1` running, `2` walking), written only through `GameScene::set_gait` —
`sub_545F70` — with `sub_514A70`'s veto applied by `movepoints::can_run`. Changing it reprices the
body's hex on the spot (`sub_583730`), redraws the move range, picks the species matrix's `Run` row
instead of its `Walk` row (`sub_5476B0`'s mask `0x100` vs `8`) and moves the body at that clip's own
root-motion speed. Recon for all four addresses (`0x545F70`, `0x514A70`, `0x583730`, `0x5476B0`) is
in `recon/annotations/kdgame.jsonl`.

- **`KeyB` toggles the gait, and the original has NO hotkey for this at all.** The original ships two
  two-state buttons in the bottom panel (`game.button.run`/`game.button.sit`,
  `Scripts/Interface/Game.txt`); recon found nothing in `Scripts/Interface/*.txt` binding a key to
  either. This port has no HUD to click, so the toggle is a key, and the key is this port's own
  addition. `KeyR` — the obvious mnemonic — has been the camera reset since M2; `KeyB` is the initial
  of the label the original's own button carries in Russian («бег»). It acts on the SELECTED body,
  which is what the original's button does too. (M5.9 took `KeyC` for the crouch toggle, which M5.8
  had left unbound for exactly that.)
- **CLOSED in M5.9: `Switch2Run` was only half implemented.** `sub_5731D0` writes TWO fields — gait
  `1` AND stance `2` (stand up) — and its siblings `Switch2Sit`/`Switch2Stand` are the other two
  combinations. Through M5.8 this port had no live stance field, so `toggle_selected_gait` wrote the
  gait alone. All three are now assembled from the two setters
  (`GameScene::switch_to_run`/`switch_to_sit`/`switch_to_stand`) — see the M5.9 section below.
- **`can_run` asks a THIRD question the original does not.** `sub_514A70` refuses a scuba suit
  (`armour[+100] == 6`) and two weapon classes (`weapon[+180] == 4`/`5`); this port refuses those AND
  a body whose own `(stance, class, Run)` species cell resolves no clip. The extra term is what makes
  the veto's purpose explicit — measured over all 35 bipedal `species/*.txt` across both overlays,
  88 stance blocks carry any `Run` clip, and 61 of them blank exactly the `Autocannon` and `Rocket`
  columns of that row while filling the same columns of `Walk` (21 more blank nothing, because their
  `Walk` row has no clip in those columns either; 6 differ). Consequences:
  - **This port refuses where the original would not**, for the 10 species whose `Simple Stand`
    `Run` CELLS are all blank and for `armyuser.txt`/`newarmyuser.txt`'s `Cannon` column (a `Walk`
    clip, no `Run` clip; `sub_514A70` does not test `cannon`). **Zero shipped bodies reach the
    `Cannon` case** (measured, `tests/logic_movepoints.rs`); the original would run them into a
    blank cell.
    - **CORRECTED, M5.9 review: "no `Run` row at all" was wrong wording.** The `Run` ROW is present
      in every stance-matrix file; the CELLS are what is empty. Nine of the ten (`armchair`,
      `bardrinker`, `laybench`, `layground`, `personnel`, `rg`, `sleeper`, `stripper`, `stripper3`)
      have a `Run` row of eight `-` markers. The tenth, `small_rat.txt`, is not a stance matrix at
      all: it is a two-line `vehicle.txt`-shaped row (measured), so it genuinely has no `Run` row —
      and this port's `Species::parse` never resolves it to a matrix either.
    - **The 17-body divergence this produces is UNOBSERVABLE, not merely rare.** All nine
      stance-matrix files above have an equally blank `Walk` row: they are decorative bodies (an
      armchair, a bar drinker, a sleeper, a stripper) that cannot walk anywhere in this port at all
      (`GameScene::start_move_to_cursor` refuses a body with no measurable walk speed). A body that
      never moves cannot be observed to run or not run.
  - **The class term is not redundant**: `big_rat.txt` DOES fill its `Autocannon`/`Run` cell, and
    `police_dept`'s `bik14` is a real shipped body carrying an autocannon. Without the class term
    this port would let it run where `sub_514A70` does not.
- **The `4`/`5`/`6` codes were never disassembled**, and this port does not claim otherwise. The
  `hold_type` enum table behind `weapon[+180]` was not read (recon note `0x514A70`, `status:
  partial`); `movepoints::SCUBA_SUIT` records the same for `armour[+100] == 6` meaning
  `armors.txt`'s `suit = scuba` — that mapping is an inference from the six shipped spellings being
  1-based in the order the column first spells them. **CORRECTED, M5.9 review.** Two things in the
  sentence above were wrong when it was written:
  - The order of first appearance in `armors.txt` is `norm`, `suit1`, `suit2`, **`suit4`, `suit3`**,
    `scuba` — NOT the numeric order. Re-measured off the shipped file. `scuba` is last either way,
    so it is still `6`, but the inference rests on the measured order, not on a guessed one.
  - "corroborated by `space.txt` being the only species whose `Suit Stand` block carries clips" is
    false. Re-measured over all 34 stance-matrix `species/*.txt`: **18 files carry an
    identical-by-content, fully populated `Suit` block of 39 clip references each** — 23 filled
    cells, under `Freehands` and `Cannon` only — (`army`, `armyuser`, `art_master`,
    `dancer1`..`dancer9`, `destroyer`, `giant`, `newarmy`, `newarmyuser`, `space`, `women_army`),
    and **all 18 fill that block's `Run` row** (`space_f_run`/`space_run`). **"Byte-identical" was
    itself over-stated (M5.9 review):** hashing the 16 raw records of each block gives 2 distinct
    hashes, not 1 — `art_master.txt`'s block differs from the other 17 in trailing tab padding
    alone, and the two hashes collapse to one once trailing whitespace is stripped. So the
    `Suit` block says nothing about scuba armour, and it also weakens the "the veto exists so the
    engine is never asked for a missing clip" reading: for the scuba half of `sub_514A70`, that
    reading does not hold. **The `6 == scuba` conclusion now stands on ONE leg, not two.** Settling
    it properly means disassembling `armors.txt`'s own loader, which nobody has done.
- **On shipped data the scuba term changes no verdict.** All 6 scuba-wearing bodies (`spacemarine`
  on `crossroad`/`energy`, wearing `armor_5` = `armor (mars_dril_m2)`) belong to `space.txt`, whose
  `Simple Stand` block has no `Run` clip in any column — so the clip-count term already refuses them.
  Deleting `!wears_scuba` from `can_run` fails only that module's unit tests, never the corpus gate
  (verified by mutation). The corpus test now asserts the coincidence explicitly so a data change
  that breaks it is a failure rather than a silent drift.
- **Re-validation on equipment change is not reproduced, because equipment cannot change.**
  `sub_520290` re-runs `setGait` after an equipment change and the same veto walks a running body;
  the original also re-runs `canRun` when loading a save. This port fixes a body's `hands`/`body`
  cells at spawn and has no saves, so `PopulationPlacement::can_run` is resolved once at load. The
  veto lives in a `pub` predicate precisely so the seam exists the moment inventory becomes mutable.
- **A gait change mid-route does not reprice the route already under way**, in either the original
  (`sub_5AD870` snapshots the price into `UpdateMPDrv+12` when the mover is built) or here
  (`MovingBody` keeps `mp_per_hex` as a plain field). **The SPEED half of this bullet used to cite
  the same `sub_5AD870` and was wrong to (M5.9 review): that function snapshots the PRICE, not the
  speed.** The original derives a moving body's speed from the clip that is actually playing
  (`sub_44E1C0`), and a mid-route gait or stance change swaps that clip — so the original's body
  would change speed mid-stride and this port's does not, because `MovingBody` was handed a single
  `speed` at `start`. That is a port simplification with no disassembled backing, not a reproduced
  behaviour. Both halves stay as they are (the CLIP does switch mid-route here, M5.5c/M5.8/M5.9, so
  a mid-route change is visibly inconsistent: new animation, old travel rate); fixing it means
  giving `MovingBody` a live speed source rather than a number, which is a `logic::movement` change
  no milestone has needed yet.
- **Run speed is not a constant anywhere, and is not a multiplier here.** The original derives every
  speed from the clip actually playing (`sub_44E1C0`); this port measures the `Run` row's first clip
  the same way it already measured the `Walk` row's, into
  `PopulationPlacement::run_speed`/`walk_speed`. Measured on the shipped data at the shipped
  `anispeed = 1.5`: `human`/`Pistol` `p_st_walk` `2.70 u/s` vs `p_st_run` `5.14 u/s`;
  `h_house`'s `loris` (`women_army`/`Freehands`) `w_f_st_walk` `2.195 u/s` vs `w_f_st_run`
  `5.823 u/s`. These are measurements, not targets — nothing in the original states them.
- **Numbers measured on real data, for the record.** `h_house` body #0 (`loris`, dexterity 80):
  `4` MP/hex walking, `3` running; its move range widens from 26 hexes (565 grid hexes in range,
  214-hex border) to 34 (1200 in range, 364-hex border) the instant the gait flips; the same 70-hex
  route takes 982 ticks walking and 376 running at 1/30 s. Corpus-wide, 682 of 735 placed
  `Section::People` bodies may run (30 refused for an autocannon/rocket, 17 for a blank `Run` cell,
  6 for a scuba suit).
- **Gait survives the end of a turn and is never billed.** `sub_545F70` touches no MP (unlike
  `sub_545FC0`, the stance setter, which bills `mps_for_pose_change` = 7), and
  `turn::mp_restore` does not reset the field — matching the original, which keeps it
  across turns and writes it to the save.
- **Only the PLAYER's own selected body can be put into `Gait::Run` in practice.** The original also
  lets scripts (`sub_5B6C50`/`sub_5B6DD0` = `SetRun`/`SetWalk`) and panic (`sub_598AB0`, a 10-tick
  flight) set it, and AI (`sub_5AD870`) reads the TARGET's gait. None of those systems exists in this
  port, so nothing but `KeyB`/`GameScene::set_gait` ever writes the field.

## M5.9 — crouch, live (`logic::movepoints`, `level::scene`, `level::skin_pass`, `level::gpu`)

Stance becomes a live per-body field (`level::scene::PopulationPlacement::stance`, the original's
`GraphHuman+48`: `1` crouching, `2` standing), written only through `GameScene::set_stance` —
`sub_545FC0` with its `sub_527F40` pre-check — with `sub_514AF0`'s scuba veto applied by
`movepoints::can_crouch`. A real standing↔crouching flip bills `mps_for_pose_change` (`7`) through
the one deduction seam (`movepoints::spend_mp`), reprices the body's hex (`sub_583730`: crouching
multiplies by `hex_cost_crouch_factor` = `2.0`, first, before the run divide), redraws the move
range, recomputes `can_run` for the new stance, and hands the renderer the `Sit` block's own clip
pools (`sub_449800`). The three UI buttons reach it through `GameScene::switch_posture`, which is
where the `sub_527F40` gate that covers BOTH field writes lives. Recon for all of it is in
`recon/annotations/kdgame.jsonl` (`0x545FC0`, `0x449800`, `0x527930`, `0x514A70`, `0x4463A0`,
`0x573240`, `0x545720`).

**Measured on real data by `tests/logic_stance.rs`, for the record, not as constants.** `h_house`
body #0 (`loris`, `women_army`/`Freehands`, dexterity 80): `mp_per_hex` 4 standing → 8 crouched; MP
104 → 97 → 90 across two flips; walk speed `w_f_st_walk` 2.195 u/s standing vs `w_f_sit_walk`
1.765 u/s crouched, so the same 70-hex route takes 982 ticks standing and 1219 crouched at 1/30 s.
`crossroad` + `energy` place 6 scuba-suited bodies, all of which are refused the crouch. `h_house`
body #0's move range falls from 26 hexes to 12 the instant it crouches, and the drawn border with
it, from 214 hexes to 65. Across all 32 shipped maps, **26 of 735 placed people have a
stance-dependent `can_run` verdict**.

- **`KeyC` toggles the crouch, and the original has NO hotkey for this either.** Same standing as
  M5.8's `KeyB`: the original ships two mutually exclusive two-state buttons in the bottom panel
  (`game.button.run`/`game.button.sit`, `Scripts/Interface/Game.txt`) and recon found nothing in
  `Scripts/Interface/*.txt` binding a key to either. `KeyC` was left deliberately unbound by M5.8
  for exactly this. It acts on the SELECTED body, which is what the original's button does.
- ⭐ **`R7`: `GuardStand` ДОСТИЖИМ — запись «unreachable, on purpose» снята 2026-08-26.**
  Производитель нашёлся там, где его и не искали: `sub_510000` + `sub_528D60`, последний
  содержательный шаг загрузки уровня (`[ДИЗ 0x50C87C]`). Он пишет `GraphHuman+52` — `1`, если тело
  само видит кого-то, к кому враждебно, иначе `2`, — а `sub_545FC0` превращает подрежим в позу
  (`GameScene::recompute_alert_stances`, `PopulationPlacement::alert`). Прежняя запись гласила, что
  «этот порт не моделирует alertness нигде», и это перестало быть правдой.
- **Карта видимости оригинала (`dword_70FE60`) не переносится — порт спрашивает видимость живьём.**
  У движка «кто кого видит» лежит разреженной таблицей «смотрящий × цель → `1`/`2`», строки и
  столбцы которой заводит покадровая синхронизация (`sub_517360`), а клетки считают `sub_5800B0`/
  `sub_5801B0` — те самые функции, что порт уже перенёс в `logic::vision`. Переносится ПРАВИЛО,
  а не хранение: `recompute_alert_stances` задаёт тот же вопрос напрямую. Наблюдаемая разница одна
  — оригинал решает стойку по снимку карты на момент вызова, порт по состоянию мира; на загрузке,
  где карта только что построена, разницы нет вовсе. Разбор — `docs/audit/2026-08-26-registry-10-level-life.md` §4.
- ⭐ **KDR-7 (N3), три обхода маски `0x0A` («кем игрок не командует») перенесены — с тремя
  названными расхождениями.**
  - **«Кого видит группа» (`sub_5B4AC0` → `GameScene::group_visible_hostiles`) читает видимость
    живьём**, а не матрицу `dword_70FE60` — та же статья, что у записи выше. Кроме того, КАКУЮ
    из целей группы получает тело, разведка не читала (`sub_59D950` не разобран до выбора из
    множества); порт отдаёт ПЕРВУЮ по возрастанию номера (порядок итерации `std::set`).
  - **Оповещение `0x23` («перекрась подпись», `sub_577A20` → `EntityEvent::FACTION_LABEL_REPAINT`)
    рассылается, но подписчика у порта нет**: цвет подписи тела считается каждым кадром по живым
    данным (`banners::colour` от `is_hostile_to_player`), поэтому перекраска наступает и без
    события. Обход слушателей менеджера отношений («пересчитай сущность N») не перенесён вовсе —
    `EnemyDetector` у порта отсутствует. Точка входа живая: событие доходит ровно до тех записей,
    до которых доходило у оригинала.
  - **«Безопасен ли бросок» (`sub_5B5E50` → `GameScene::throw_is_safe`) перенесён с дефектом
    оригинала буквально**: `[ДИЗ 0x5B6070]` `mov ecx, ebx` — имя подкоманды бросающего
    сравнивается с САМИМ СОБОЙ, поэтому запрет «рядом своя группа» на деле означает «рядом ЛЮБАЯ
    сущность стороны `2`/`8`». «Исправленная» версия краснит проверку
    `a_nearby_civilian_of_another_faction_forbids_the_ai_throw`.
- **Сторож «`type == civilian` не встаёт в боевую стойку» перенесён, но на шипнутых данных
  недостижим.** Обход `(0x100, 6, 0x3B0000)` берёт стороны `2` и `4`, а тела с `type == civilian`
  стоят на стороне `8`: замер по всем 32 картам игры (2026-08-26) не нашёл в обходе ни одного
  такого тела. Проверка `a_civilian_never_takes_the_guard_stance` строит случай вручную.
- **A crouched body whose species has a blank `Sit` block keeps its STANDING idle clips**, instead
  of playing nothing. `StancePools::stay` is every other action's fallback and must be non-empty
  (`GpuError::EmptyClipPool` validates that at build time), and whole shipped species leave the
  entire `Sit` block blank — `civilian.txt` does, and `prostitute.txt`'s `Sit`/`Freehands` column
  has neither a `Stay` nor a `Lazy` clip (both measured, both diagnosed at load). The original has
  no such fallback: `sub_44A000` would index a cell whose count is `0`. **This is a port
  necessity, not a reproduced behaviour**, and it is deliberately a RENDER fallback and not a
  tactical one: such a body still crouches, still pays 7 MP, still pays the doubled hex price, and
  **still walks** (next bullet), because the original's own stance path never looks at a clip
  (`movepoints::can_crouch`'s own doc).
- **A crouched body whose own `Sit`/`<class>`/`Walk` cell is blank travels at its STANDING measured
  speed, and used to be frozen solid instead.** `PopulationPlacement::move_speed` returned `None`
  for such a body and `start_move_to_cursor` refuses to route a body it has no speed for, so
  crouching immobilised it — a tactical veto the original does not have (movement while crouched is
  ungated; recon note `0x527930` swept every reader of the stance flag) and a direct contradiction
  of the previous bullet's own "render fallback, not a tactical one". `move_speed` now falls back to
  the standing cell (`crouch_walk_speed.or(walk_speed)`, and the same for the run row). **The
  M5.9 corpus gate could not see this**: `tests/logic_stance.rs::first_crouchable` requires
  `crouch_walk_speed.is_some()`, i.e. it selected around exactly the affected population.
  `first_without_a_crouch_walk_clip` is its complement and
  `a_crouched_body_with_no_sit_walk_clip_still_moves_at_its_standing_rate` drives one.
  - **Re-measured, because the count that motivated this was over-stated.** 11 of the 34
    stance-matrix `species/*.txt` leave the whole `Sit`/`Walk` ROW blank (`armchair`,
    `bardrinker`, `civilian`, `laybench`, `layground`, `personnel`, `rg`, `sleeper`, `space`,
    `stripper`, `stripper3`) — but the population that matters is per `(species, weapon class)`
    CELL and per placed body, and it is neither those 11 species nor all of their bodies. Over
    all 32 shipped maps: **31 of the 718 routable placed `Section::People` bodies** lose their
    crouched walk clip — **25 `prostitute.txt`/`Freehands`** (a species that is NOT in the
    blank-row 11: its `Sit`/`Walk` row is 5/8 filled, just not in the column every placed
    prostitute sits in) and **6 `space.txt`/`Cannon`** — spread over 11 maps (`redhot` 11, then
    `command`/`crossroad`/`energy`/`freezone` 3 each, `china_town`/`club_out` 2,
    `bar`/`gigamarket`/`stone_park`/`suburbia` 1). Of the other 10 blank-row species, three
    (`civilian`, `laybench`, `personnel`) are never placed at all, and the remaining seven place
    17 bodies that have **no standing walk speed either** — they were already unroutable in every
    stance, so the crouch takes nothing from them.
  - **Residual, cosmetic, unfixed:** those 31 bodies play a standing IDLE while they travel, not a
    walk cycle, because `SkinPass`'s empty-pool fallback (`Instance::pool_for`) resolves an empty
    `Walk` pool to `Stay`. Extending the crouch block's `stay_fallback` to `walk`/`run` as well
    would fix the look, but the `run` half would also change `run_clips_by_stance[1]` and with it
    the measured "26 of 735 bodies have a stance-dependent `can_run` verdict" — a bigger, untested
    change than the visual is worth today. Flagged here rather than done.
- **`can_run` is now recomputed per stance, and used to be wrong.** M5.8 resolved `sub_514A70`'s
  clip-count term once, at `SimpleStand`, and treated the verdict as a property of the BODY. It is a
  property of the `(stance, class, Run)` CELL: `mortimer.txt` fills `Run` under seven of eight
  weapon classes standing and under `Grenade` alone crouched (measured), so the same Mortimer's
  verdict genuinely differs between the two postures. `PopulationPlacement::run_clips_by_stance`
  keeps both counts and `set_stance` re-runs both `can_run` and `sub_545F70`'s own veto, so a body
  that loses its `Run` clip by crouching is walked rather than left running into a blank cell —
  the same thing `sub_520290` does after an equipment change.
- **The three posture buttons gate BOTH of their field writes on MP, and this port used to apply
  half a refused click.** Disassembled from the shipped binary (recon note `0x573240`; the
  pseudocode this was first read out of had the shape wrong): `Switch2Sit`/`Switch2Run`/
  `Switch2Stand` are one function with two immediates swapped — `cmp [+0x30], 1`, then
  `call sub_561630` (which wraps `sub_527F40`), then `test al, al / je ret`, and only then
  `sub_545F70(gait)` + `sub_545FC0(stance)`. **That `je ret` jumps over both writes**, so a body
  that cannot afford `mps_for_pose_change` keeps its stance AND its gait: a running body refused
  the crouch goes on running. M5.9 shipped with `set_stance` and `set_gait` called
  unconditionally, on the (doubly false) reading that the handler writes both fields regardless and
  that `sub_527F40` merely greys the button out — the observed symptom was a live `h_house` body
  with 3 MP being walked by a refused crouch, and a crouched body assembling the crouch+run
  combination the next bullet calls unreachable. Now shared as `GameScene::switch_posture`, gate
  first, pinned by `tests/logic_stance.rs::a_gated_posture_button_writes_neither_field`.
  - The head test means **the gate applies only when the button actually flips the tactical
    field**: `Switch2Run`/`Switch2Stand` on an already standing body take `jne skip_gate` and set
    the gait at `0` MP. `Switch2Sit` on an already crouching body takes an early `ret` and writes
    nothing at all — reproduced, but behaviourally unobservable through the buttons alone (a
    crouching body is always already walking), and reported as an unkilled mutation in the test.
  - **Within the writes this port still runs the stance half FIRST, where the original runs the
    gait half first**, so that `sub_545F70`'s `can_run` veto is evaluated against the stance the
    body ends up in (`run_clips_by_stance`). That ordering choice is unchanged from M5.9 and cannot
    change an outcome the gate already decided.
  - **Refusal code `3` is a MESSAGE, not a greyed-out button.** `sub_561630` feeds it to
    `sub_52F380` case `3` → the string `aiu_no_mps` → `sub_56E350`, i.e. the player clicks a live
    button and is told why. What greys the buttons is `sub_571D00`:
    `sub_464830(v3, 1, sub_514AF0(...))` for `game.button.sit` and
    `sub_464830(v3, 0, sub_514A70(...))` for `game.button.run` — the `canCrouch`/`canRun`
    predicates, which never look at a balance. M5.9's docs said code `3` greyed the button;
    corrected in place.
  - **A third gate exists and is not modelled: `sub_56CBF0`.** It reads `sub_515EE0` (`*(this+280)`
    off `sub_538050`) and, when non-zero, shows reason `6` (`aiu_in_crew`) and swallows the click —
    apparently "this fighter is riding in a vehicle crew". Harmless today (this port has no crews,
    so the predicate is constantly false) and recorded so it is not mistaken for a missing check.
  - **The vetoes are ordered MP-then-suit, which is the original's order and not the port's first
    guess.** `sub_527F40` runs in the handler, before `sub_545FC0` is entered; `sub_514AF0` (scuba)
    lives *inside* `sub_545FC0`'s crouch branch. So a scuba body that is also too poor is refused
    with code `3`, not silently by the suit. Same non-change either way, different reason handed
    out; `movepoints::set_stance` is now ordered to match
    (`tests::the_mp_gate_is_checked_before_the_scuba_veto`, which previously asserted the reverse).
  - **A body this port keeps no MP balance for is not gated at all.** `PopulationPlacement::
    current_mp` is `None` for a vehicle/trader; `set_stance` used to read that as a balance of `0`
    and refuse every such body outright, while `set_gait` wrote its field happily. `movepoints::
    set_stance` now takes `Option<i32>` and skips the gate on `None` — the original always has a
    real balance to read, so refusing was the invention, not skipping.
- **The original's very first stance flip may be free, and this port always bills it.**
  `sub_545720` constructs `GraphHuman` with `+44 = 0`, `+48 = 0`, `+52 = 2` (disassembled) — *not*
  the `2`/`2` an earlier revision of `movepoints::Stance`'s doc claimed. Behaviourally that is
  "walking, not crouching", because every reader tests `== 1`, so the port's `SimpleStand`/`Walk`
  default is right. But `sub_545FC0`'s billing test is `(new == 1 && old == 2) || (new == 2 &&
  old == 1)`, which `old == 0` satisfies neither: the first crouch of a body still holding the
  constructor's `0` writes the field, fires `0x18`, and never calls `sub_518DF0`. Whether any live
  body ever reaches the button in that state is **unresolved** — it depends on whether spawn
  overwrites `+48` (candidates `sub_547770`, `sub_4463A0`, `sub_633AB0`, none traced; recon note
  `0x545720`). Not reproduced: a fourth "never posed" stance would be a larger invention than a
  possibly-unreachable 7 MP discount.
- **Crouch+run is unreachable through this port's UI, exactly as it is through the original's.**
  `Switch2Sit` (`sub_573240`) forces a walk and `Switch2Run` (`sub_5731D0`) forces standing, so the
  two toggles are mutually exclusive; the combination is reachable in the ENGINE (the script-level
  `SetRun`, `sub_5B6C50`, does not touch stance) and nothing in this port plays that role.
  Consequence for the data: the `Sit`/`Run` cells are effectively dead. Measured across the 34
  stance-matrix `species/*.txt`, of the 272 `(species, class)` cells of the `Sit` block, **166 leave
  `Run` blank, 100 name a clip DIFFERENT from the same column's `Sit`/`Walk` — and almost all of
  those name a STANDING run (`f_st_run`, `p_st_run`), so a crouched body told to run would visibly
  stand up and sprint — and only 6 name the same clip as `Walk`.** (An earlier revision of
  `logic::movement::walking_clip_pool`'s doc claimed the `Sit` block's `Run` cell "resolves to the
  IDENTICAL crawl clip its own `Walk` cell does on every species measured". That was false and was
  never backed by a test; it is corrected in place.)
- **The stance flag does NOT make this port's cylindrical body picking wrong**, which an earlier
  reading of `logic::pick`'s own simplification assumed it would. Recon's exhaustive sweep of all
  seven readers of `*(sub_5164E0(x) + 48) == 1` (note `0x527930`) found the hit/pick volume is not
  among them, and neither are eye height, line of sight or visibility: the original never consults
  a body's posture when sizing what a ray can hit or what a spectator can see. So neither
  `BODY_PICK_RADIUS`/`BODY_PICK_HEIGHT` nor `logic::vision::sample_points` becomes less faithful
  because bodies can now crouch. What is still open is unchanged and has nothing to do with stance:
  the original traces the POSED MESH, so a crouched body's real silhouette is shorter than `1.9`
  there and the cylinder over-covers it — as it already over-covers a standing body mid-clip.
- **Accuracy is NOT wired.** `sub_527930` multiplies the SHOOTER's accuracy by
  `1 + accuracy_sit_factor` (`×1.25` on the shipped file) when the shooter is crouched, read off the
  shooter (`a4`), not the target (`a5`). There is no shooting in this port yet, so the factor is
  read by nothing; the recon note records it and `unit_inv.rs` already parses the constant.
- **A stance change mid-route swaps the clip but not the speed.** Same divergence M5.8's own
  mid-route bullet now states honestly for the gait: `MovingBody` is handed one `speed` at `start`,
  while the original derives speed from the clip that is playing (`sub_44E1C0`). Both a gait and a
  stance change mid-walk are therefore visibly inconsistent here (new animation, old travel rate).
  Neither is forbidden, because forbidding one would be an invention too.
- **`GameScene::set_gait`/`set_stance` dropping `anchored_overlay` is load-bearing, not "dead
  insurance".** An M5.8 review reported that mutation survived the removal of that line, on the
  reading that the overlay cache invalidates itself by comparing the budget. It does not:
  `grid_overlay_layers` keys `AnchoredOverlay` on the anchor HEX alone and is deliberately NOT keyed
  on the budget (an M5.7 revision that was cost 87.2 ms against 15.1 ms on `radar`), so without the
  explicit drop the DRAWN border keeps its old width until the body moves. Nothing tested the drawn
  border, which is why the mutation survived; `tests/logic_stance.rs::crouching_shrinks_the_
  highlighted_move_range` now asserts it, and re-running that mutation kills it (measured: `h_house`
  body #0's border stays at 214 hexes instead of falling to 65, while the budget number still
  correctly reads 26 -> 12). The line stays, now shared as `GameScene::invalidate_move_range`.
- **`Species::parse` is now called once per species file per level, not once per placed body.**
  `ClipCaches::species` was added when the crouch block became a second reader of the same file.
  Not a behaviour change; recorded because the old cost was quietly quadratic in a level's roster.
- **The M5.8 corpus gate counted the wrong thing, and the correction changes no number today.**
  `tests/logic_movepoints.rs` measured `can_run`'s clip-count term as `species.clips(...).len()`
  (names a cell SPELLS) while the live loader counts `IdlePools::run.len()` (names whose `.SKEL`
  actually opened — `resolve_clip_pool` drops the rest, diagnosed). The gate now resolves clips the
  same way. Re-measured over all 32 shipped maps through the live path: **682 of 735 placed
  `Section::People` bodies may run (6 refused for a scuba suit, 30 for an autocannon/rocket, 17 for
  no resolved `Run` clip) — identical to the old numbers, because 0 shipped bodies name a `Run` clip
  whose `.SKEL` fails to resolve.** The fix is about the gate measuring the predicate the game runs,
  not about a number that was wrong.

## M6 — combat: fire, damage, grenades, blast, death, treatment (`logic::{attack,accuracy,damage,
hit_zone,shot,blast,explosion,grenade,death,health,treatment,implants,carried}`)

Added 2026-08-08, reconciling `docs/audit/m6-combat.md` into the registry. M6 is roughly the size
of M4/M5/M7, each of which has its own section above, and 8 of the oracle's 12 gold tables
(`oracle/gold/*.tsv`) are combat arithmetic — this was a real process gap, not a sign M6 was
divergence-free. This section is a reconciliation of that audit's findings, not a fresh recon pass
of its own; confidence tags (`proved-by-disasm`/`proved-by-data`/`hypothesis`/`note`) are carried
through from it unchanged. **Two of the findings below (F1, F6) are being actively wired by a
concurrent session as of 2026-08-08** — marked inline; treat them as "documented as of the audit",
not "closed by this edit".

### Verified against the original — no divergence

1. **The three damage slots and their asymmetry** (`damage::apply_block`, `sub_5844B0`). Slot 1
   (the round's base damage) bypasses `sub_5844B0`/resist entirely and is assigned straight into
   the running total; slots 2 and 3 route through `sub_5844B0`, get resisted, and only their
   PHYSICAL types add to the total (`contributes_to_total`). The zero/type skip check
   (`is_skipped()`) runs AFTER armour/range scaling for all three slots unconditionally — matches
   the task brief's own wording and `HANDOFF.md:455-469`.
2. **No resist clamp.** `damage::resisted()` clamps neither above `1.0` nor below `0.0`; the
   `motty` scenario (`electric_res=100` base plus an implant bonus that pushes it past 100 →
   multiplier `-0.90`, damage becomes healing) is a dedicated test in both `damage.rs` and
   `implants.rs`. The formula itself is correct — do not confuse with F1 below, where the bug is
   that an implant bonus never actually reaches this formula in a live game.
3. **The body tear-apart threshold and hit-reaction codes.** `explosion_damage_base` is the
   tear-apart threshold (not the blast's own damage), `explosion_damage_factor == 0` (no data
   column for it, a zeroed `.bss`), rule `total >= 70`; `hit_reaction` is `>40` → heavy, `<=40` →
   light; shock/electric/flame never contribute to `total` (`contributes_to_total` is exhaustively
   tested). Oracle-verified: `oracle/gold/damage_tears_body_apart.tsv`.
4. **The shot accuracy formula.** The weapon-weight term sits INSIDE the subtraction bracket (the
   data file's own comment claims otherwise), the two-threshold spread cone with its range
   substitution and linear blend toward 100, and the final `clamp(0,100)` before truncation are all
   three oracle-verified (`oracle/gold/shot_accuracy.tsv`, 6918 rows; `shot_cone_gate.tsv`).
   `unit_inv.txt`'s comment is deliberately NOT trusted; the disagreement between comment and code
   is itself a test (`the_weapon_term_damps_the_range_penalty_and_does_not_scale_the_shooter`).
5. **Hit-zone thresholds.** `0.1/0.3/0.6`, non-strict boundaries resolving in favour of the lower
   code, code order `1,3,4,2` (not ascending) — reproduced exactly, including the non-obvious
   non-strictness (`hit_zone.rs`).
6. **Grenades: both formulas, and both data comments that lie about them (differently).**
   `scatter_radius`'s data comment is literally true; `throw_accuracy_percent`'s data comment is
   false (claims division by distance; the code divides by scatter radius instead) — both variants
   are tested as deliberately DISAGREEING (`the_accuracy_comment_disagrees_with_the_code`).
   Oracle-verified: `oracle/gold/grenade_scatter_radius.tsv`, `grenade_throw_accuracy.tsv`.
7. **Explosion: two DIFFERENT falloffs, object vs body.** A `1.0` m plateau for objects vs
   `radius/3` for bodies; both use a CUBE (not a square) falloff, but the body case measures from
   the edge of its own plateau, not from the centre; distance is measured to the target's AABB, not
   to its centre. Oracle-verified: `explosion_distance.tsv`, `explosion_falloff.tsv`,
   `explosion_body_falloff.tsv` (the third specifically guards "not a square").
8. **Death: the seven-group inventory split parses correctly.** Boundaries from `0x690014`,
   verified against the disassembled `mov dword ptr [ebp-N], imm` stores at `0x54C916..0x54C978`
   (see the M4 section's two now-SUPERSEDED entries above — this same finding is what corrected a
   previous project error naming `grenades`/`weapons`/`armour`/`ammunition` columns that do not
   exist); implants-before-drop ordering tested independently; slot 0 unreachable.
9. **Dropped-item scatter.** Constants `0.45`/`0.5` bit-matched; the four-draw order (mag-x, mag-y,
   sign-x, sign-y) and the non-strict `<` threshold (not `<=`) are tested.
10. **`mp_cost` of the three fire modes.** `mp_to_shot` is the AIMED-mode cost; the other two
    divide by compiled-in (not data-driven) divisors `2.5`/`1.5`; the port correctly distinguishes
    "no burst mode" (`qty_in_auto_shot <= 1`) from "has one". The formulas are correct — do not
    confuse with F4 below, where the bug is that no mode but Aimed is ever SELECTED at runtime.
11. **The shot trace mask vs the cursor-pick mask.** `128` vs `103`, all four unpacked bits
    inverted correctly, the third independent channel (`level_query_flags`) reproduced with one
    condition honestly flagged as unrecognised.
12. **`Health::apply_delta` and `StatPenalties`'s own arithmetic are correct in isolation.** Health
    clamps to `[0, max]`, a `delta == 0` is a true no-op before the pool is even read, death is
    strictly `current == 0` (not `<= 0`); `StatPenalties` divides by 5 with an integer floor and a
    minimum step of `1`, and resets fully at full health, tested before the delta is read.
    Disassembler-level evidence, not oracle-verified. Correct arithmetic does not mean the mechanic
    runs anywhere — see F3 below.
13. **`HumanDeathStrategy` is the only death strategy the cited roadmap gate requires.** The other
    three (`Vehicle`/`FeralCar`/`TraderDeathStrategy`, all `UNTOUCHED` in `classes.tsv`) are outside
    the quoted M6 scope; their absence is not a defect against that gate.

### Written and oracle-verified, but not reachable in the live game — F1–F7

- **F1. ✅ ЗАКРЫТО волной 1, 2026-08-08.** Импланты доведены до боевого резиста:
  `scene.rs` снимает инвентарь один раз и складывает базу `people.txt` с
  `implants::Bonuses::from_worn(...).resistances(...)` по группам `Group::Body` + `Group::Implants`.
  Клампа по-прежнему нет — это поведение оригинала, а не недосмотр. Закреплено двумя тестами на
  живых данных: `oilrill` на карте `science` даёт shock 70 / flame 145 / electric 50 (числа сняты
  руками с `people.txt` + `equipment.txt`), а `police` с четырьмя имплантами `always`, ни один из
  которых не резистный, остаётся на 0/0/0 — то есть тест ловит и «бонус не пришёл», и «пришёл
  лишний».
  ⚠️ **Решение порта, факта нет:** какие карманы дают бонус. Писатель поля бонуса в оригинале не
  найден; порт читает `Group::Implants` (колонка `implants` спавн-таблиц) и `Group::Body` (набор из
  `item_sets.txt` может содержать вложенный `implant(...)`); голова, колени и рюкзак не читаются.
  ⚠️ Резист техники и торговцев оставлен нулевым: колонок `*_res` в `tech.txt` нет (замерено).
  Исходная формулировка находки — ниже, сохранена намеренно.
  <s>**Implants never reach combat resist, so the formula they exist for never fires — `MISSING`,
  severity `high`.**</s>
  `Bonuses::resistances()` (`implants.rs:119-136`) correctly sums the `people.txt` base with the
  equipment bonus, but it is called only from the module's own unit tests. The only runtime
  construction of `damage::Resistances` for a live body (`scene.rs:6224-6235`) uses `people.txt`'s
  base alone — no equipment bonus is added. Consequence: the entire scenario the module was built
  for (base+bonus exceeding 100 → negative multiplier → damage heals) cannot happen in the actual
  game, only in isolated unit tests. Confidence: `proved-by-disasm` (the formula and vocabulary),
  `proved-by-data` (the missing wiring — empty grep). Fix: replace the literal
  `damage::Resistances { .. }` at `scene.rs:6224` with `implants::Bonuses::from_worn(worn_items)
  .resistances(...)`; `worn_items` is already read for armour two lines above (`scene.rs:4159-4162`).
  Cost S.
- **F2. ✅ ЗАКРЫТО волной 3, 2026-08-08.** Гранаты и площадной взрыв доведены до игрового цикла:
  `GameScene::throw_between` (клавиша `V` — бросок в точку под курсором; ИИ приходит туда же через
  `GameScene::fire_between`). `explosion`, `grenade`, `blast` сняты из `UNWIRED_WAIVERS.md`, файл
  отсрочек теперь пуст.
  **Что при этом РАЗВЕДАНО заново, а не выдумано** (три находки, каждая с адресом):
  * **Броска «попал / не попал» у гранаты НЕТ.** Порт до этого катал `attack::hits` против
    процента и помечал это INFERENCE. Оригинал делает другое: `sub_527310 * 0.01f`
    (`0x5B7114 mulss xmm0,[0x6822ec]` — та же константа, что у выстрела) кладётся в
    `ThrowActivity+0x24` (`sub_5AE600` → `sub_5BC4A0`), а `ThrowActivity` слот `0xD`
    (`sub_5BC750`, `0x5BC872`: `movss xmm0,[0x68210c]; subss xmm0,[edi+0x24]; mulss xmm1,xmm0`)
    УМЕНЬШАЕТ на `1 − p` радиус разлёта. Точность сжимает круг, а не решает исход. Оба места,
    строящие активность (`sub_5B6E20` — ИИ, `sub_567EE0` — игрок), делают это одинаково.
  * **Направление разлёта НАЙДЕНО** — `sub_5BC640` (`0x5BC640..0x5BC747`, дизассемблировано):
    `offset = (1,0,0)·radius` (`[0x708B88]`), `offset *= rand()`, `angle = rand()·2π`
    (`[0x684A04] = 0x40C90FDB`), кватернион `(cos a, (0,0,1)·sin a)` (`sub_4B0950`, ось
    `[0x708B94]`), поворот `sub_4B07C0`, `landing = aim + offset`. **ДВА броска ГПСЧ, сначала
    модуль, потом угол**; распределение равномерно по РАДИУСУ (плотнее к центру), а поворот идёт на
    `2·angle`, потому что угол подан туда, где ждут ПОЛОВИННЫЙ. Порт воспроизводит и то и другое.
  * **Радиус взрыва — это колонка `range` из `grenades.txt`**, а не «UNRESOLVED», как было записано
    в `grenade.rs`. Три независимых чтения: загрузчик (`sub_541E70` вяжет `range` к
    `dword_704184`, `sub_53FA70` в `0x5400E1..0x54011F` кладёт её `operator>>(float&)` в `+0x80`),
    потребитель (`sub_537850` = `fld [ecx+0x80]`, результат уходит в `sub_5BE550` и ложится в
    `movss [esi+0x18]` — то самое слово, с которым сравнивает `reaches` на `0x430E90`) и тултип
    (`sub_539BE0` печатает `+128` под меткой `tp_dmg_radius`). Шипнутые значения `4..7`.
  * **Пары урона переставляются по дороге, и это делает сам оригинал.** В записи предмета лежит
    `(amount, type)` (`+0x64/+0x68`, `+0x6C/+0x70`), `sub_5BE9C0` копирует их в блок как есть, а
    `sub_521550` меняет местами: `this[8] = (float)*(int*)(a2+7)` (величина) и
    `this[7] = sub_523950(a2[8])` (вид). `explosion::Blast::from_grenade` — вся эта цепочка разом.
  ⚠️ **Решения порта, факта нет:**
  * **клавиша `V` — добавка порта.** У оригинала бросок начинается с кнопки нижней панели, которая
    переводит курсор в режим прицеливания `GrenadeThrowManager`; интерфейса и такого курс-менеджера
    в порте нет. То же основание, что у `KeyB`/`KeyC`/`KeyM`/`KeyH`.
  * **MP за бросок НЕ списывается.** Колонка `grenades.txt::mp_to_activate` заполнена у всех девяти
    строк (15…33) и загрузчик кладёт её в `+0x74`, но единственный аксессор этого поля
    (`sub_537FB0`) все семь его вызывающих читают как ДАЛЬНОСТЬ (`sub_5B3880` складывает её с
    дальностью магазина для оружия и подменяет на `sub_527CC0` для гранаты) — то есть это поле
    другой таблицы по тому же смещению. Код, дебетующий бросок, разведкой не найден. Ровно то же
    основание, по которому бесплатен медкомплект (F3).
  * **Полёта, отскока и цепной детонации нет.** `sub_40DA40` строит настоящую параболу с
    `grenade_max_bounce` отскоками и трассирует её; порт взрывает прямо в точке приземления. Значит
    граната, брошенная в стену, взорвётся за стеной, а пять входов взрыва, которые `sub_5BE6C0`
    выбирает по исходу трассировки (ничего / геометрия / сущность / именованный объект / спрайты),
    схлопываются в один.
  * **Декорации взрывом не ломаются.** `explosion::Blast::breaks_body` — ОБЪЕКТНАЯ кривая, а реестра
    разрушаемых объектов у порта нет; поэтому `explosion::MAX_CHAIN_DEPTH` нечего ограничивать.
  * **Бросающий не исключается из зоны поражения** — `sub_401760` не пропускает сущность, которая
    бросила, и порт тоже не пропускает.
  * **Броня к урону взрыва не применяется** — это записанное допущение самого
    `blast::BlastTarget` (`sub_401760` шага, читающего поля брони, не содержит).
  * **`strength`/`dexterity` берутся БАЗОВЫМИ.** У оригинала сила — `sub_516760 = pool[+11] +
    pool[+21]` (база плюс живой модификатор), ловкость — `sub_581860 = pool[+13]` без модификатора
    вовсе. Живого пула характеристик у порта нет (см. F3), поэтому слагаемое-модификатор
    недоступно, а не проигнорировано.
  * **ИИ бросает только потому, что держит гранату.** Отдельной ветки «решить бросить» в порте нет:
    `AiWorld::fire` уходит в `fire_between`, а тот переключается по предмету в руках. Это ветка
    самого оригинала (`sub_5B6E20` читает предмет один раз и смотрит `sub_4FB390`: `1` — стрелять,
    `4` — бросать), но узел дерева, который РЕШАЕТ достать гранату, не разобран, и файлы
    `ai_node.rs`/`ai_turn.rs` этой волной не трогались.
  <s>**F2. Grenades and the area blast are unreachable in the live game — `MISSING`, severity
  `high`.**</s> Исходная формулировка: `grenade.rs`/`blast.rs`/`explosion.rs` — три полных,
  оракл-верифицированных модуля, но
  `grep -rln "logic::blast\|logic::explosion\|logic::grenade" crates/kdgame/src` находил только
  `examples/combat_bench.rs`; `scene.rs` не ссылался ни на один из трёх.
- **F3. ✅ ЗАКРЫТО волной 2, 2026-08-08.** Штраф характеристик заведён полем
  `PopulationPlacement::stat_penalties` и пересчитывается через
  `StatPenalties::after_health_change` при КАЖДОМ изменении здоровья в `GameScene::fire_between`;
  лечение доступно действием `GameScene::use_medikit` (клавиша `H`, лечит выбранное тело им же
  носимым медкомплектом). `treatment` снят из `UNWIRED_WAIVERS.md`.
  ⚠️ **Решения порта, факта нет:**
  * **клавиша `H` — добавка порта.** У оригинала это действие инвентарного экрана, которого в порте
    нет вовсе; ровно то же основание, что у `KeyB`/`KeyC` вехи M5.9 и у `KeyM` ниже.
  * **MP за применение НЕ списывается.** Колонка `equipment.txt::mp_to_activate` существует и у всех
    пяти строк `medic` заполнена (`standart_medikit` = 6), но код, который её дебетует, разведкой не
    найден. Выстрел платит MP потому, что цену доказывает тултип `sub_53AFE0`; у лечения такого
    доказательства нет, поэтому оно бесплатно до находки дебета.
  * **лечится только сам себя, без проверки дистанции.** `sub_52E540` принимает пациента аргументом
    — значит оригинал лечит и других; какой селектор выбирает пациента и нужна ли смежность, не
    прочитано. Самолечение — единственный случай, которому не нужно ни одного невосстановленного
    правила.
  * **какой карман обыскивается.** Порт сметает `Group::Everything` (слот 1..конец) в порядке
    слотов — тот же порядок, которым `sub_582180` обходит хранилище. Как выбирает предмет кнопка
    оригинала, не прочитано.
  * **потраченный медкомплект НЕ уничтожается**, остаётся с зарядом `0`.
  * **тик автолечения имплантами (`metabolism_accelerator` +6, `auto_medikit` +9) НЕ заведён** — это
    прямо названный UNRESOLVED самого модуля, и он остаётся долгом разведки.
  ⚠️ Само вычитание штрафа из живой характеристики по-прежнему НЕ сделано: порт нигде не
  пересчитывает живые статы (`accuracy` берётся снимком с `people.txt`), потребителя нет. Закрыта
  половина «штраф возникает и движется», не «штраф на что-то влияет».
  Исходная формулировка находки — ниже, сохранена намеренно.
  <s>**F3. Treatment (medkits, wound stat penalties) is never invoked — `MISSING`, severity
  `high`.**</s>
  `treatment.rs::treat()`/`StatPenalties` are implemented and tested; the module's own doc admits
  it (`treatment.rs:22-25`): "not yet subtracted from anything ... modelled and tested here, ready
  to be read, rather than wired into stats." `grep -n "StatPenalties\|treatment::treat\b" scene.rs
  turn.rs` — zero hits. The roadmap's M6 gate ("stats drop from wounds and heal ONLY through
  treatment, not HP regen") is unmet on both halves: nothing ever heals, and no penalty is ever
  applied or read (no body struct stores a `StatPenalties`). Confidence: `proved-by-data`. Fix:
  (1) add a `StatPenalties` field to the scene body, run an `after_health_change` hook on every
  `Health::apply_delta`; (2) give medkits a command (key or AI action) calling `treatment::treat`.
  The source of implant auto-heal tick frequency is a separate UNRESOLVED item below — do not
  invent a tick rate. Cost M.
- **F4. ⚠️ ЗАКРЫТО ЧАСТИЧНО волной 2, 2026-08-08: патроны и режимы — да, перезарядка — нет.**
  Цепочка списания снята дизассемблером целиком и разложена в `shot::rounds_per_pull` /
  `shot::has_rounds` / `carried::spend_rounds`:
  `sub_5BA9C0` пишет число выстрелов в `+60` своего инициализатора, `sub_5B9E60` копирует его в
  `+0x44` шут-менеджера, а само число даёт `sub_537FF0`:
  `mode == 2 ? weaponInfo[+0x88] : weaponInfo[+0x7C]`, зажатое сверху тем, что реально заряжено
  (`magazine[+0x18]`). Какая колонка какая — доказано инструкциями тултипа `sub_53AFE0`
  (`0x53B802 mov edi,[esi+0x7c]` печатается и для прицельного, и для навскидку; `0x53B83B` +
  `0x53B841 cmp eax,1` — это `qty_in_auto_shot`), потому что Hex-Rays теряет оба назначения.
  Далее `sub_5BA800` (одно событие выстрела): `cmp dword ptr [edi+0x44], 0` — при нуле выстрела НЕТ,
  `0x5BA857 dec` — минус один, и после вылета пули строится визитёр `ShootManagerDetails::AmmoDec`
  (`0x5BA8C6` vtable `0x697e28`, `0x5BA8D0` **величина = 1**), тело которого (`sub_5BA990`) —
  `set(count − amount)` с полом на нуле в сеттере `sub_51FA60`.
  ⇒ **списывается ПРИ ВЫСТРЕЛЕ, а не при попадании, по одному патрону на выстрел**, и одно нажатие
  тратит `min(qty_режима, заряжено)`.
  Режимы: `PopulationPlacement::fire_mode` — состояние ТЕЛА (оригинал читает режим со стреляющей
  сущности, `sub_516640` = `*(this+21)`), переключается `GameScene::toggle_selected_fire_mode`;
  `fire_between` и `ai_can_fire` больше не содержат литерала `Aimed`.
  ⚠️ **Решения порта, факта нет:**
  * **клавиша `M` — добавка порта.** У оригинала это три кнопки интерфейса
    (`GameFormDetail::WeaponSelector`: `Switch2Aimshot`/`Switch2Snapshot`/`Switch2Autoshot`),
    интерфейса в порте нет. Один трёхтактный цикл вместо трёх клавиш — потому что кнопки оригинала
    взаимоисключающие, и попасть в конкретный режим за одно нажатие никому здесь не нужно.
    Режим очереди в цикле ПРОПУСКАЕТСЯ, когда `qty_in_auto_shot <= 1` (ветка `"-"` того же тултипа,
    21 из 49 шипнутых стволов).
  * **✅ ЗАКРЫТО волной 3, 2026-08-08: очередь стреляет N раз.** `attack::resolve_pull` прогоняет
    выстрел `rounds_per_pull` раз, у каждой пули свой бросок точности (`sub_5BDF90`), свой бросок
    зоны (`sub_584AF0`, только на попадании) и свой блок урона; `fire_between` передаёт туда ровно
    то число, на которое дебетует магазин. Цена хода по-прежнему за НАЖАТИЕ, а не за пулю
    (`shot::mp_cost` считает режим), и `accuracy_percent` считается один раз на нажатие — оригинал
    держит вероятность в `+0x58` шут-менеджера и каждый `sub_5BDF90` сравнивает с этим же словом.
    Расход ГПСЧ закреплён тестами `a_burst_spends_exactly_as_many_draws_as_it_has_bullets` и
    `a_landing_bullet_costs_two_draws_and_a_missing_one_costs_one`.
    ⚠️ **Решение порта, факта нет: очередь НЕ обрывается на смерти цели.** Ничего в прочитанном
    `sub_5BA800` не проверяет здоровье цели перед выстрелом, а пули оригинала — события, уже
    запущенные анимацией; поэтому все `rounds` разрешаются, пул зажимается нулём в
    `Health::apply_delta`, а `died` защёлкивается. Обрыв тратил бы МЕНЬШЕ бросков, чем пуль, — ровно
    то, что этой функции нельзя переврать.
    <s>**порт стреляет ОДНОЙ пулей за нажатие, а списывает ВСЕ.**</s>
  * **опустевший магазин НЕ уничтожается — и это оказалось ПРАВИЛЬНО.** Формулировка «оригинал при
    нуле зовёт `sub_53BCF0(weapon, 0)`» не подтвердилась: визитёр `ShootManagerDetails::AmmoDec`
    (`sub_5BA990`) весь состоит из `sub_51FA60(magazine, count - amount)` — это СЕТТЕР счётчика с
    полом в нуле, никакого уничтожения объекта в нём нет. Значит опустевший магазин у оригинала
    продолжает существовать, и перезарядка попадает в ветку «долить в имеющийся», требующую
    совпадения имени патрона, — ровно то, что делает порт с `ammo: Some(name), rounds: Some(0)`.
  * **`rounds == None` — это «магазин не отслеживается», а не «пуст»**, и такое оружие стреляет и
    ничего не тратит. Техника (`tech_weapon`) сюда же: её ствол — строка `tech.txt`, не предмет
    инвентаря, а визитёр оригинала добирается до магазина ЧЕРЕЗ предмет в руках.
  * **✅ ЗАКРЫТО волной 4, 2026-08-08: ПЕРЕЗАРЯДКА ЕСТЬ.** Действие — `sub_568A90` (единственные
    вызывающие — `sub_56A420` и `sub_56DE20`, оба сразу за предикатом `sub_566AD0`), в порте
    `carried::reload` + `carried::can_reload` + `carried::reload_affordable`, живой вызов —
    `GameScene::reload_body` на клавише `L`.
    * **Ёмкость магазина найдена: это колонка `basic_quality` из `weapons.txt`** (`WeaponInfo+0x80`,
      геттер `0x537F70: mov eax,[ecx+0x80]`). Имя колонки — ложный след, доказательств три и все
      по байтам: парсер `sub_5401D0` (`0x005407B7 mov eax,[0x7042D4]` … `0x005407EE lea eax,[ebx+0x80]`,
      где `dword_7042D4` — индекс колонки `basic_quality`; тем же чтением `qty_in_aim_shot` ложится
      в `+0x7C`, а `mp_to_shot` в `+0x90` — два смещения, которые порт установил РАНЬШЕ и другим
      путём, из тултипа), кламп при навешивании магазина (`sub_53BCF0` режет счётчик по
      `*(weaponInfo+128)`), и метка, которую видит игрок: тултип `sub_53AFE0` печатает это поле под
      ключом `tp_bquality`, а `str_res.txt` расшифровывает его как **«Количество в обойме:»**.
      Шипнутые значения читаются только как ёмкости: РПГ `energic`/`mark4` — 1, `du` — 5,
      автопушка `mark8` — 100.
    * **Совместимость патрона — это равенство калибров и ничего больше.** `sub_52D030(a, b)` = «одна
      сторона — патрон (`info+0x14 == 2`), другая — ствол (`== 1`), и `fld [ammo+0x80]` равен
      `fld [weapon+0x94]`», а нераскрытый разведкой fallback `sub_528780(b, a)` — та же функция с
      переставленными аргументами, то есть проверка симметрична, а не двойная.
    * **Переносится не «магазин», а до ёмкости, из скольких угодно стопок за одно нажатие.**
      Опустевшая стопка удаляется (`sub_51F670`), частично истощённая остаётся; пустому стволу
      большая стопка РЕЖЕТСЯ ровно по ёмкости, а стопка не больше ёмкости уходит в ствол целиком;
      магазин чужого патрона пропускается, а не меняется.
    * **Цена хода — `mp2reload` (`WeaponInfo+0xF4`, `0x537F50`), списывается БЕЗУСЛОВНО**, а
      проверка «хватает ли» — только в бою (`if (mp < cost && sub_5C3800() == 0)`); вне боя
      перезарядка проходит при любом остатке, но списание всё равно происходит.
    * **Выстрел с пустым магазином — простой отказ, авто-перезарядки нет.** `sub_528330` отдаёт код
      `1`, `sub_52F380` превращает его в `aiu_no_ammo` = «Магазин пуст»; ни `sub_528330`, ни
      `sub_5B6E20` не касаются `sub_568A90`. Порт связи тоже не заводит.
    ⚠️ **Решения порта, факта нет:**
    * **клавиша `L` — добавка порта.** У оригинала это кнопка нижней панели
      (`GameFormDetail::ReloadButtonSelector`, `sub_572E10`), интерфейса в порте нет; ровно то же
      основание, что у `KeyB`/`KeyC`/`KeyM`/`KeyH`/`KeyV`/`KeyX`. `R` — очевидная мнемоника — занята
      сбросом камеры с вехи M2, поэтому взята начальная буква «load».
    * **оружие с `ammo: Some(_)`, но `rounds: None` перезарядить нельзя.** У оригинала счётчик есть
      всегда; у порта его может не быть (двухаргументная запись `weapon(имя, патрон)`), а шаг
      «в магазине уже `>= ёмкости`?» без числа не задать. Отказ — единственный ответ, который
      ничего не выдумывает; в шипнутом `item_sets.txt` такой записи нет (89 из 92 вызовов `weapon`
      дают все три аргумента, остальные — только имя).
    * **стопка с `count: None` пропускается** по тому же основанию; в шипнутых данных таких нет
      (107 вызовов `ammo(...)` из 107 дают счёт).
    * **«ничего не сдвинулось» порт отдаёт как `None`.** У `sub_568A90` такого ответа нет — он
      прогоняет цикл и записывает те же числа обратно, — но входят в него только через
      `sub_566AD0`, который единственный нулевой случай (магазин уже полон) уже исключил.
    * **кламп счёта стопки по `AmmoInfo::basic_quality` (`+0x78`, `sub_544DC0`) воспроизведён, хотя
      на шипнутых таблицах он никогда не срабатывает** — у каждого калибра потолок патрона не меньше
      самого большого магазина этого калибра.
    ⚠️ **Долг, не закрытый этой волной:** `sub_53BCF0` режет счётчик навешиваемого магазина по
    ёмкости ствола, а порт при СПАВНЕ этого не делает — шипнутая строка
    `set_hands weapon(wolf2, bursting_cannon_shell, 10000)` даёт в порте 10000 патронов там, где
    оригинал оставил бы 64. Трогать спавн этой волной не стали: это чужой файл и чужие голдены.
    <s>**ПЕРЕЗАРЯДКА НЕ СДЕЛАНА И ЧИСЛО НЕ ВЫДУМАНО.** Найден только предикат доступности кнопки
    `sub_566AD0`; само ДЕЙСТВИЕ не найдено — остаётся долгом разведки.</s>
  Исходная формулировка находки — ниже, сохранена намеренно.
  <s>**F4. Ammo, reload, and fire-mode selection are not wired — every shot is free and infinite,
  mode is always Aimed — `MISSING`, severity `high`.**</s> `Carried::Weapon.rounds` (`carried.rs:34-38`) is
  never read or decremented anywhere (`grep` across `attack.rs`/`scene.rs`/`ai_turn.rs` — zero
  hits); no reload exists anywhere (`grep -rln "reload\|Reload" crates/kdgame/src` finds only the
  data field name `mp_to_reload`). `FireMode`'s three multipliers and their MP costs are correct
  (`shot.rs::mp_cost`, see item 10 above) but `grep -n "FireMode::" scene.rs` shows exactly two call
  sites, both the literal `Aimed` (`scene.rs:4186, 4470`) — Snapshot/Autoshot are never selected by
  player or AI. `WeaponSelector`/`ReloadButtonSelector` (both `UNTOUCHED` in `classes.tsv`) have no
  analogue at all. Confidence: `proved-by-data`. Fix: (1) decrement `rounds` on fire, block firing
  at `rounds == Some(0)`; (2) a reload action moving rounds `Carried::Ammo → Carried::Weapon.rounds`
  (order/cost unread, `sub_5401D0` neighbours — see UNRESOLVED below); (3) a key/state for mode
  choice using the already-ready `FireMode::{Snapshot,Autoshot}`. Cost M — arithmetic is ready,
  needs wiring plus a reload-cost recon pass.
- **F5. Armour applies regardless of damage type — `armor_type` is parsed but never read —
  `WRONG`, severity `medium`.** `damage.rs:343-347`'s own module doc admits it: "multiplies by
  whatever armour the target wears for every slot." `armour_multiplier()` (`damage.rs:112-122`)
  takes `zone`/`from_rear` but not `damage_type`; `grep -rn "armor_type" logic/*.rs` finds only the
  field's declaration and test literals. The original (`sub_537790`, same module doc) returns `0.0`
  when the armour row's own type differs from the slot's — armour in the original protects ONLY
  against its matching damage type and does nothing at all against the rest. The port applies the
  zonal multiplier to all three damage slots regardless of type, systematically UNDER-damaging a
  body wearing armour of the wrong type. Confidence: `note` — a divergence the port itself already
  documents, but not numerically confirmed by any gold table (no `oracle/gold/*.tsv` targets
  `sub_537790`/`armour_multiplier`). Fix: disassemble `sub_537790`, confirm which of
  `+0x74/+0x6C/+0x78/+0x70` maps to which damage type, add the comparison. Cost M.
- **F6. ✅ ЗАКРЫТО волной 1, 2026-08-08 — и предикат оказался НАЙДЕН, а не выдуман.**
  Аудит предполагал, что порог «сзади» придётся выбрать самим. Он нашёлся: `sub_584D60` берёт флаг
  виртуальным слотом у драйвера (`*(this+52)+8`) → `EntityDamagerImpDetails::UsualHumanDriver`,
  vtable `0x694B30`, слот 2 = **`sub_584B90`**. Разобран дизассемблером (`0x584B90..0x584C05`),
  **и Hex-Rays там врёт про порядок операций**. Настоящий предикат:
  `dot(v.xy, forward(facing_цели)) > v.z * v.z`, где `forward` строится из `cosf`/`sinf` угла,
  сдвинутого на константу `[0x689a2c]` = `1.5707963` = π/2 (прочитана из образа), финал —
  `comiss xmm0, xmm1` + `seta`. Член `v.z²` — родная особенность оригинала, воспроизведён как есть.
  Порт: `facing::is_from_rear` + `GameScene::shot_from_rear`, литерал `false` убран; поле
  `last_shot_from_rear` заведено специально, чтобы тест мог отличить вычисленный флаг от
  захардкоженного — без него тест прошёл бы на старом коде.
  ⚠️ **Две посылки порта, факта нет:** что вектор `v` (`driver+8`) — это направление
  **стрелок→цель**, а не наоборот, и что он **единичный**. Второе не косметика: при неединичном
  векторе член `v.z²` (десятки единиц²) забил бы скалярное произведение, и «сзади» не случилось бы
  никогда. Конструктор драйвера не восстановлен — вот где это проверять.
  Исходная формулировка находки — ниже, сохранена намеренно.
  <s>**`from_rear` is hardcoded `false` — the rear-hit damage amplifier never fires — `PARTIAL`,
  severity `medium`.**</s>
  `scene.rs:4166` (the only runtime constructor of `attack::Target`) writes the literal
  `from_rear: false`; `armour_multiplier`'s `rear_amplify` handling is itself correct and tested
  (`a_shot_from_behind_multiplies_by_rear_amplify`, `damage.rs:891-897`), but the input feeding it
  is fixed at "never from behind" — no geometry computing shooter-vs-target facing exists at all.
  Confidence: `proved-by-data`. Fix: compute the angle between the target's `facing` (already used
  for M5/M7 turning) and the shooter's direction inside `fire_between`, pass the result instead of
  the literal. Cost S.
- **F7. ⚠️ ЗАКРЫТО ЛОГИЧЕСКИ волной 2, 2026-08-08; визуальное снятие тела осталось долгом
  рендера.** `GameScene::retire_dead_body(index, torn_apart)` теперь исполняет `sub_582180`
  целиком: `death::die_over_hex` (группа 6 уничтожается, затем группа 8 падает на землю с разбросом
  `0.9×0.9`, четыре броска ГПСЧ на предмет) в новый реестр `GameScene::world_drops`, потом
  `death::corpse_fate` пишет судьбу в `PopulationPlacement::corpse`. Индекс НЕ удаляется — именно
  это и было блокером аудита; поле `corpse` и есть состояние «мертво и пусто», оно же гарантия
  однократности.
  Бит разрыва вычисляется на месте: `damage::tears_the_body_apart(block.total, &unit_inv)` от
  фактического блока урона убившего выстрела.
  **Попутно поправлен собственный docstring `logic/death.rs`:** его фраза «тело, потерявшее 70+ за
  один удар, не оставляет ни трупа, ни вещей на земле» противоречит разобранному порядку
  `0x582180` — оба инвентарных прохода (включая `sub_53DD60`) идут ДО ветвления на `0x200000`, то
  есть вещи падают всегда, а бит убирает только ТЕЛО. Порт следует коду, и на это есть отдельный
  тест `a_torn_apart_body_still_drops_its_loot_and_only_its_fate_changes`.
  ⚠️ **Долг рендера:** `CorpseFate::RemovedFromScene` записывается, но не рисуется —
  `level/skin_pass.rs` не умеет прятать отдельное тело вовсе, так что разорванное тело сохраняет
  модель и тень. Вся ЛОГИКА уже считает его выбывшим (`is_dead` закрывает выделение, стрельбу,
  refill MP, ростер ИИ и `occupancy_by_hex`), поэтому это долг картинки, а не правил.
  ⚠️ **Ничего не подбирается и не рисуется на земле:** `WorldDrops::take` — это шов оригинала для
  подбора, но инвентарного экрана и модели предмета на земле в порте нет; выпавшее сегодня — запись
  в реестре и строка в логе.
  ⭐ **`R4b`, 2026-08-23: у трупа появился свой дом** — `GameScene::corpses`
  (`logic::death::Corpses`), список показа осиротевших узлов. `[ДИЗ 0x518C5B..0x518C63]` смерть
  узел со сцены не снимает, `[ДИЗ 0x545AD0..0x545B5D]` разрушитель `GraphHuman` место в складе
  сцены не освобождает ⇒ труп у оригинала — только показ. Дом несёт четыре поля (номер рисуемого
  тела, место, поворот, строка клипов) — ровно то, что порт переустанавливает после каждой
  пересборки уровня. Поведение `R4b` не менял: запись из реестра пока остаётся, её снимает `R4c`.
  ⚠️ **Расхождение, вскрытое `R4b`: у трупа порта в руке пусто, у оригинала — оружие.** Порт
  считает предмет в руке живьём (`all_body_held_kinds` → `active_prop_kind`), а склад к моменту
  смерти уже опустошён, так что после пересборки уровня трупу гасится модель предмета. Оригинал
  на пути смерти `sub_548020` не зовёт вовсе, и модель остаётся с оружием.
  ⛔ **`R4d` этого НЕ закрыла, и это сказано вслух.** Задача переносила владение ТЕКУЩИМ ДВИЖЕНИЕМ;
  предмет в руке трупа и движение №3 (`Death`) — два других поля, и второе упирается в то, что
  строки `Death` у порта нет вовсе (запись ниже, в блоке `L15`). Оба остаются открытыми.
  ⭐ **ЗАКРЫТО KDR-34, 2026-09-04: предмет в руке трупа больше не гасится.** Модель в руке у
  оригинала — часть узла показа (`sub_548020`, слот 9 `GraphHuman`, читает активный предмет
  `sub_516A10`), и стратегия гибели её не трогает: в диапазоне `sub_582180..0x5823CE` вызова
  `0x548020` нет вовсе (сплошной список call-целей). Вид предмета у порта теперь захватывается
  ДО раздевания склада ([`GameScene::retire_dead_body`], тот же расчёт `sub_548020` — активный
  предмет → вид) и едет из дома трупа ([`CorpseDisplay::held_kind`], `CorpseFacts` — шестым
  числом) и в мгновенный пуш, и через любое число пересборок. Сторожит
  `a_corpse_that_died_holding_an_item_pushes_it_to_the_rebuild`.
  ⭐ **`R4c`, 2026-08-24: смерть СНИМАЕТ запись из реестра, спросив стратегию гибели.**
  `[ДИЗ 0x518C04..0x518C16]` `sub_518BC0` зовёт слот 3 объекта по `начинка+0x2C` и берёт ответ в
  `bl`; `[ДИЗ 0x518C28..0x518C63]` при ненулевом ответе — `mov ecx, 0x70F648; call 0x51F590`.
  У человека `sub_582180` отвечает `1` `[ДИЗ 0x5823BB]`, у одичавшей машины `sub_582050` — `0`
  `[ДИЗ 0x582164]`. Порт держит ответ логическим (`logic::death::DeathStrategy`), а не правилом.
  Тем самым закрыт и сам блокер F7 («индекс НЕ удаляется»): удаляется.
  ⛔ **ПЕРЕНЕСЁН ВМЕСТЕ С ДЕФЕКТОМ ОРИГИНАЛА — решение владельца 2026-08-23.** Номер
  освобождается сразу и достаётся следующему созданному телу: `[ДИЗ 0x516EB7..0x516ECC]` поиск
  свободного слота идёт с единицы, метки поколения нет ни одного бита. Очередь приказов ИИ хранит
  цель НОМЕРОМ (`[ДИЗ 0x5BA71B: push dword [edi+0x3c]]` → `sub_515C40`, проверка только «слот не
  пуст»), поэтому приказ может уехать НОВОМУ ЖИЛЬЦУ освободившегося слота. Защиты от этого в
  движке нет; чинить это в порту запрещено — расхождением было бы как раз исправление.
  ⚠️ **Чего у порта нет: писателя стратегии `FeralCarDeathStrategy`.** Её ставят подменой на живой
  сущности — `[ПСК 0x51FB70]` `sub_51FB70(начинка, стратегия)` = «удалить старую, записать новую» в
  то же поле `начинка+0x2C`, дизассемблером НЕ сверена. Единственный, кто зовёт `sub_5806C0(3)`, —
  `sub_596E20` `[ДАН, граф вызовов]`; сама подмена внутри него прочитана `[ПСК 0x596E20:86..96]`, а
  то, что его зовут разборщики ключевых слов поведения (`nonstop`, `a_bot`, `t_bot`, `r_bot`,
  `fixednpc`, …), — `[ВЫВ]` по соседству строк `[ДАН, strings.tsv]`, и разведка сама себя
  оговаривает: «соседство строк — не доказательство назначения».
  Какому ключевому слову это соответствует, разведкой НЕ установлено
  (`docs/audit/2026-08-23-registry-04-death.md` §Сомнения 5), поэтому порт стратегию завёл, ответ
  её перенёс, а раздаёт её только шов проверок `GameScene::debug_set_death_strategy`. ⇒ **в живой
  игре сегодня уходит запись ЛЮБОГО погибшего**, включая ту технику, которой у оригинала запись
  осталась бы. Закрывать — разведкой по данным уровней, не догадкой.
  ⭐ **`R4e`, 2026-08-24: соответствие «фабрика → стратегия» снято дизассемблером у всех трёх, и
  прежняя оговорка «взято из псевдокода» была ложной.** `[ДИЗ 0x514F03: push 0]` человек,
  `[ДИЗ 0x5156F2: push 1]` торговец, `[ДИЗ 0x515864: push 2]` техника — у каждого следом
  `call 0x5806C0`. Сама фабрика: `[ДИЗ 0x5806C6: cmp eax, 3]`,
  `[ДИЗ 0x5806CB: jmp dword [eax*4 + 0x580730]]`, таблица по `0x580730` = `0x5806D2 / 0x5806E8 /
  0x5806FE / 0x580714`, и каждая ветка пишет свою таблицу методов
  (`[ДИЗ 0x5806E0: mov [eax], 0x694764]`, `0x694808`, `0x6947AC`, `0x694858`).
  Исходная формулировка находки — ниже, сохранена намеренно.
  <s>**F7. Death does not drop loot or remove the body — deliberately unwired, not forgotten —
  `MISSING`, severity `medium`.**</s> `death.rs`'s `strip_on_death`/`die_over_hex`/`corpse_fate` are
  fully implemented and independently tested (implants-before-drop order, `0.9×0.9` scatter, a
  hole-reusing registry), but `scene.rs::retire_dead_body` (4278-4288, also 2124) says outright:
  "does NOT remove the body, drop its loot, or set the tear-apart bit ... `corpse_fate` models all
  three and is not wired." `grep -n "strip_on_death\|die_over_hex\|corpse_fate\|WorldDrops" scene.rs`
  — zero calls, only the two doc comments. Roadmap's gate: "an enemy dies with an animation and
  drops its things." A deliberate compromise (removing the index risks a body-id reindexing bug —
  `population_placements` is used as a flat list everywhere), hence `medium` not `high`, but still
  an unmet gate item. Confidence: `proved-by-data`. Fix: not index removal — a logical "dead and
  empty" state plus a `WorldDrops` registry the API is already shaped for. Cost M.

### Open questions carried from the audit

- **Damage falloff-by-distance coefficient source** (`ammunition.txt::falloff_level` vs
  `damage_falloff`) — `damage.rs` takes it as a parameter; the constructor that fills `this+52` for
  `sub_584750` was not found. The one live caller (`scene.rs:4191`) passes the neutral `0.0`, i.e.
  distance falloff on damage is currently OFF for the entire live game — honestly flagged in code
  as a stand-in, worth a dedicated follow-up.
- **Accuracy formula's `falloff` term source** (`ShotInputs::falloff`) — same status: a parameter
  whose source is unknown, called with the neutral `1.0` (`scene.rs:4190`). Not established whether
  "neutral" is actually neutral here — the formula is logarithmic in this term, so an unverified
  default carries real risk of being wrong, not just incomplete.
- **`accuracy_fall_factor`** (running-accuracy penalty) — the column is read into `UnitInv` but
  consulted by no formula in the port (only test fixtures reference it); `accuracy.rs`'s own module
  doc names this as a separate, not-yet-found formula. Debt for M6/M7, not a divergence against an
  already-ported branch.
- **Reload cost and rules** (`sub_5401D0` neighbours, `ReloadButtonSelector`) — **всё ещё не
  найдено, волна 2 дошла только до предиката кнопки.** Прочитано: `GameFormDetail::ReloadButtonSelector`
  = `sub_572E10`/`sub_572EB0`, обе просто гоняют состояние кнопки через `sub_4647E0`; условие
  доступности — `sub_566AD0` (разбор в F4 выше), из него дополнительно следуют два факта о записи
  оружия: **`sub_537F70(weaponInfo)` = ёмкость магазина** и **`sub_537F80(info)` = строка, по
  которой сверяются патрон и заряженное** (сравнение по длине + `char_traits::compare`). Не найдено:
  кто исполняет само действие, сколько патронов переносится за раз и списывается ли
  `weapons.txt::mp2reload` (его собственное смещение в `WeaponInfo` тоже не дизассемблировано —
  тултип печатает его без делителя, но откуда — не прослежено). Следующий лид: `sub_566AD0`'s
  остальные вызывающие `sub_56A420`/`sub_56DE20` и то, что висит на самой кнопке.
- **Частота автолечения имплантами** (`sub_5B4490`'s callers `sub_5A0BB0`/`sub_5B85B0`) — раз в ход,
  по получению урона или каждый кадр. Волна 2 тик НЕ выдумывала: `metabolism_accelerator` (+6) и
  `auto_medikit` (+9) в порте не срабатывают вовсе, лечение доступно только явным действием.
- **`equipment.txt::mp_to_activate`** — колонка заполнена у всех пяти строк `medic`, но код, который
  её дебетует при применении, не найден; лечение в порте поэтому бесплатно (F3).
- **Кто выбирает пациента у медкомплекта** (`sub_52E540` принимает его аргументом) и требуется ли
  смежность — не прочитано; порт умеет только самолечение.
- **`sub_537790`'s numeric zone code → armour column mapping — ✅ ЗАКРЫТО разведкой волны 1,
  2026-08-08** (`docs/audit/recon-armor-and-rotate.md`). Противоречие разрешено в пользу
  `hit_zone.rs`: соответствие доказано двойной перекрёстной проверкой — бросок `sub_584AF0` даёт
  порядок кодов `1,3,4,2`, а загрузчик `sub_53E580` читает поля в файловом порядке
  `body→legs→hands→head`. `damage.rs`'s doc просто устарел и правится волной 2.
  Попутно найдено то, что делает эту ветку рабочей: **загрузчик строки типа в число —
  `sub_52FB70`** (`none=0, strike=1, shock=2, energy=3, electric=4, explosive=5, flame=6`), и
  `logic/items.rs` уже использует ровно эту нумерацию. И **множитель `0.0` при несовпадении типа
  подтверждён дизассемблером** (`fldz` на VA `0x53779e`), а не только псевдокодом — то есть F5
  выше это не гипотеза. Данными измерен и вес: в шипнутых `armors.txt` только `strike` (7 строк) и
  `energy` (6), ни одна броня не защищает от `shock`/`electric`/`explosive`/`flame`.
- **Damager-flag `bit 2` gate**, which decides whether slot 1 and all of `sub_5844B0` apply at all
  — the port assumes the bit is always set (`damage.rs:336-341`); the finding's own author calls
  this an incomplete reproduction, and the writer of the bit was never found. Not independently
  re-checked in this edit.
- **`tests/oracle_m6_math.rs`/`oracle_m7_math.rs` were not read line-by-line against
  `tools/gen_gold_m6.py`'s/`tools/gen_gold_explosion.py`'s VA lists.** If the asserted functions do
  not 1:1 match the addresses those generators target, some "oracle-verified" claims in the
  Verified section above could be weaker than they look. A future session should reconcile the two
  lists directly. See `docs/audit/m6-combat.md` for the full audit this section reconciles.

## M7 (AI, factions, panic) — the port's own inventions, listed so they can be REPLACED

⚠️ **Read this before extending the AI.** M7 wired six recovered modules into a running game, and
to make a turn play out at all it had to invent the parts recon has not read. Everything below is
this port's own decision, not a finding — the next milestone replaces each of them with the
original's own behaviour rather than building on top.

**The shape of a turn**

- **One action per side per frame.** The original drives every body's activity chain in parallel
  and lets the camera decorator decide who is watched (`sub_5AD870` → `sub_5BB5D0`); this port has
  one active mover and no activity chain at all, so `ai_turn::AiSide` performs the action of the
  first body that has not played out and ticks the rest.
- **`Act::GaveUp`** — a body the world refuses every action for is declared played out. The
  original has no such branch: its handlers reach subsystems that always answer something.
- **The frames-without-progress safety net** (`ai_turn::MAX_FRAMES_PER_TURN`). The original has no
  bound. Reaching it is a port bug, and `SideTick::exhausted` says so.
- **The state BODIES are all this port's own.** `ai_node` reproduces the recovered DISPATCHER and
  transitions; what a node DOES in a state (fire, walk toward the target, walk a patrol leg) is the
  port's minimum. Every handler of the original is unread — `sub_59D950`, `sub_59E110`,
  `sub_59CEB0`, `sub_59E8E0`, `sub_59EC80`, `sub_59F030`, and the patrol family `sub_5A13D0`,
  `sub_5A00D0`, `sub_5A2B60`, `sub_5A2330`, `sub_5A30A0`, `sub_5A0BB0`, `sub_5A1E80`.

**Choices inside those bodies**

- **Target choice is "the nearest visible hostile body".** The original uses `EnemyComparator`
  (vtable `0x695B94`) and its `*WeaponComparator` siblings, none of them read.
- **Route choice is "walk straight at it".** The original uses `HexComparator` and its
  per-behaviour subclasses (`0x697B70`…), unread — which is exactly what would tell `fixed` from
  `patrol` from `assault`.
- **`aimed_at_target` means "the shot would not be rejected"** (clear line of fire, affordable).
  The original turns onto its target over several frames first; no recovered step for that exists.
- **The patrol point is a random reachable hex in range.** The RADIUS is the original's and
  disassembler-grade (`22.0`, VA `0x697C30`, bytes `00 00 B0 41`, recon note `0x5A13D0`); what
  `sub_596A40`'s list holds and which element it returns are unread.
- **`at_home` is always true**, so `Return2Base` falls straight back to `Base`: this port does not
  record where a body started.
- **`route_to_target` is a cheap predicate** ("could walk if it had somewhere to go"), because the
  real answer costs a whole-grid `PassField` flood per body per frame.

**Panic**

- **A panic roll happens when a body is hit and survives.** When the ORIGINAL evaluates is unknown
  (the parser's only caller, `sub_581930`, was not followed to a call site).
- **`Mood::Frozen` costs the whole turn**; the original freezes for about one second of game clock
  (`sub_5B8B80`), which needs an activity timer this port does not have.
- **`Mood::Berserk` acts exactly like a calm body** — the recovered difference is picking the best
  assault weapon and switching to it, and there is no weapon swap here.
- **Panic never takes a body away from the PLAYER.** `PanicPlayerImp` has no assignment site
  anywhere in the corpus; guessing one was refused.

**Hidden movement**

- **The checkbox default is `0`** (every category hidden). `Options.exe` writes the ten
  `game.hidden_movement.*` keys and the shipped `system.cfg` has none, so the original's default is
  unrecovered. With M7.7's patrols and every leg animated, an enemy turn takes over a minute of
  wall clock, which is what settled it — a reason, not evidence.
- **An unshown move is completed instantly** instead of being decorated by a camera. Same
  observable split as the original's (`sub_5BB5D0` builds an `EntityFocus`, the activity reports
  "still busy" while it plays), but reached without an activity chain. ⚠️ **Consequence a live run
  showed: with the default mask, nothing appears to move on screen at all** — bodies simply are
  somewhere else next frame.

**Factions**

- **A body of `turn::Side::Player` is given the subteam `player`.** The `label → ai.txt → subteam`
  chain is proved by data (51 of 51 labels resolve), but the player's own body says `subteam none`
  and where the original binds it to the `player` faction of `alignment.txt` was not found.

**Death**

- **A dead body stays on its hex, keeps its model and drops nothing.** `logic::death::corpse_fate`
  models the tear-apart bit, the corpse and the loot, and is NOT wired: removing a placement would
  renumber every index this scene uses as a body id. What M7.6 does instead is refuse a corpse
  every ACTION (selection, firing either way, move points, movement, hex occupancy).

## M7.10 (cell occupancy, body footprints) — what is now recovered, and what is left

⚠️ Numbering: this is the tenth STAGE of roadmap milestone **M7** (AI, factions, panic), not
roadmap `M10` (which is Save/Load and has not been started). HANDOFF.md's own numbering block has
the mapping for the "M8"/"M9"/"M10" labels older commit messages use.

**Recovered and implemented** (recon notes `0x55D210`, `0x55AC80`, `0x55D3B0`, `0x532750`):

- the entity's vtable slot 4 is a **double dispatch** into the visitor, not a cell walk — a person
  reaches the visitor's slot 3, a vehicle its slot 1;
- **only the vehicle branch states a size**, so a `people.txt` body always occupies exactly one
  cell and rings are a `tech.txt` matter alone;
- `size` parses to **`tiny` 0, `huge` 1, `small` 2, `large` 3** (`sub_513780`), and `sub_55B580`'s
  two nested tests turn those into **1 / 7 / 19 cells**;
- the patrol candidate set is bounded by the body's **hex budget**, the same number the player's
  move-range outline uses — previously carried here as a choice by analogy, now a finding;
- the spawn seat search is a **draw with `n` retries then a linear scan** (`sub_515B80`), tested on
  the CENTRE cell only (`sub_54C000` passes the "size not stated" sentinel), while the claim covers
  the whole footprint.

**Refuted, and the port deliberately does NOT do it:**

- **Scenery does not occupy cells.** An earlier note read the cell table's occupant field as "any
  object"; an exhaustive pass over every write to it in the corpus shows all seven writers are
  entity link/unlink branches. `GameScene::occupancy_by_hex` is therefore entity-only ON PURPOSE —
  adding bins and crates to it would be an invention, not a fix.

**Still divergent:**

- ~~**A door never closes.**~~ **Resolved 2026-08-09** by the section "Doors — the player's own
  trigger" below: `Doors::seal_all` (`sub_436100`'s tail) shuts every registered object at load, and
  `Doors::toggle` (`sub_4370F0`) both opens and shuts it at runtime. The paragraph is kept struck
  through rather than deleted because the FILE measurement it rests on is still true and still
  quoted by `tests/logic_grid.rs` — the shipped `.grid` really does leave those hexes passable; what
  was missing was the post-load pass, not a passability reading.
- **A body can stand where a bin or a crate is drawn.** Same measurement: the editor blocked
  `securitystolb02`/`sofa02`/`strecl` and left `trash01..03`, `texbox01/03`, `cartonbox_*` and the
  barrels open. The `r6` run's drone standing under a bin is what the data says.

## Sound (M11) — what plays, what names it, and what is still guessed

Recon: `docs/audit/recon-sound-danger-respawn.md` §1 plus this task's own reading of
`sub_40FC70`/`sub_410060`/`sub_426BD0`/`sub_427EE0` (placed-object player), `sub_4FA660`/
`sub_4FA810` (`ActiveSound`/`FixedSound`), `sub_448240`/`sub_448F40`/`sub_447440`/`sub_491DD0`
(character voices) and `sub_448890`/`sub_448930` (their groups). Port: `crates/kdgame/src/logic/sound.rs`.

**Settled by disassembly, and reproduced verbatim:**

- the call shape is always `resolve(group)` once + `(group handle, variant)` per event, and the
  **variant is a VFS path**, never an effect name;
- `sub_558650` builds it as `"sounds/" + lowercase(name)` + `".wav"` **iff `rfind(".wav")` misses
  anywhere in the string** — not "unless it ends with `.wav`";
- every other builder (`sub_410060`, `sub_4FA660`, `sub_4FA810`, `sub_4210E0`) concatenates
  `"sounds/" + name + ".wav"` **unconditionally and without lower-casing**. Two different rules,
  two functions in the port;
- the placed-object player's five `sounds=` slots: slot 0 never plays, slots 1/2 are one-shot
  (`lodinamic`) and fire when movement STARTS (1 from open, 2 from shut), slots 3/4 are looping
  (`lodinamiccycled`) and are the settled states (3 open, 4 shut). The shipped door
  `none;<door>;<door>;none;none` is exactly this shape;
- an effect system's sound is its `3DEffects.txt` `Sound File` cell, and its `SndMov` cell chooses
  `ActiveSound`/`looping` over `FixedSound`/`amb_onetime`; an EMPTY cell builds `EmptySound` and
  never touches `ISound`;
- `Scripts/species/sounds.txt` is a scheme×event table keyed **column first** (`sub_448F40`), each
  cell parsed by `sub_448240` into `name,name,… = NN%` with **all whitespace removed** (not
  trimmed) and an optional per-row sub-key (`2d:`, `high:`, `come:`, `dismiss:`, `leave:`).

**Divergent / вывод, listed so nobody mistakes them for findings:**

1. **Which group a weapon shot plays in.** The FILE is data (`weapons.txt:shot_sound` /
   `autoshot_sound`) and the path rule is `sub_558650`. The routing is not: `ShootSndPlayer::
   sub_583AE0` → `sub_547660` hands out an `int` and the table that maps that `int` to a name was
   not found. The port emits in `onetime`, the only 3-D one-shot group `SndPlayerImp` has.
2. **Which scheme column a body uses.** The port looks it up by the body's `people.txt` `sys_name`,
   because 97 of the 112 column headers of `sounds.txt` are `sys_name` values verbatim. The call
   that hands `sub_447440` its scheme name was not read. A body whose name matches no column is
   simply mute.
3. ~~**The percentage roll.**~~ **Закрыто 2026-08-21.** Место, читающее процент, нашлось — это
   `sub_445AD0`, конец всех трёх веток `sub_444510`: сперва `sub_4FAB30` (`rand() * 1/32767`)
   против `процент * 0.01`, затем `rand() % количество имён`. Порт теперь идёт тем же путём
   (`SoundBridge::roll_cue` на общем `logic::rng::crt_rand`), а собственного зерна `SOUND_SEED`
   у моста больше нет.
4. **The listener.** Nothing was read that moves it; the port pins it to the camera. Left at the
   origin every 3-D group's `distance 20.0 100.0` would silence the whole map, so this is stated
   rather than skipped.
5. **Emitter lifetime.** `sub_558870` releases its `IEmitter` reference immediately after `play()`;
   this port's `muffle::Emitter` stops its voices on drop, so `SoundBridge` parks one-shots until
   `is_playing()` goes false (once a frame, from `GpuScene::tick`).
6. **`sounds/none.wav`.** The shipped `sounds=` slots spell silence as the literal `none`, and
   `sub_410060` tests `empty()`, not `"none"` — so the original really does ask for a file that was
   never shipped. The port asks too, and `muffle` logs one "file not found" per attempt.

**Not wired, because the name has no data source in this port yet:** reload
(`ammo_load_sound` is parsed, no reload sound site was written), footsteps (`levels.txt`'s
`step sounds` column + `sounds/units/…`, parser present in `logic::sound` but no per-step site),
`equipment.txt:use_sound`, `tech.txt`'s `move_sound`/`lazy_sound`/`engine_sound`, the whole
`Scripts/Logic/logic_sounds.txt` UI table (drag&drop, trade, quest, level-up — the port has no
inventory UI to raise those events), and the `hurt` row of `sounds.txt` (the port has no
non-fatal-damage site that is not also the death site).

## Doors (M11) — the blast trigger, and the four things that were not found

⚠️ Superseded in part by "Doors — the player's own trigger (2026-08-09)" below: the second trigger
this section calls non-existent does exist. Read both.


Recon: `docs/audit/recon-doors.md`. Port: `crates/kdgame/src/logic/doors.rs`,
`GameScene::blow_doors_open`.

**Implemented, settled by disassembly:** `sub_437170`'s edge write (`0` open / `100` shut, on the
hex's own edge AND the neighbour's return edge `(d+3)%6`), the per-name cell registry
(`ManObjName`), the default-shut construction (`sub_436100`), and the ONLY runtime trigger the
corpus has — `sub_430BD0` (explosion damage) → `sub_4368E0` (`Entity::ForceOpen`), including its
`byte(base+400)` "already forced" latch.

**Deliberately absent — do not add these without recon:**

- ~~**"the player clicks a door and it opens" DOES NOT EXIST in the port.**~~ **Withdrawn
  2026-08-09 — the claim was false.** The chain exists, is disassembled end to end, and is now in
  the port; see "Doors — the player's own trigger" below. The three passes that reported "no direct
  callers at all" were reading a grep for `+ 392)` alone, and Hex-Rays prints that same field as
  `*(this + 98)` too;
- ~~`usekey` / `usewisdom`: parsed by `DynObjectOldData::ReadVars`, never read back anywhere.~~
  **Withdrawn 2026-08-10 (B0.2)** — `sub_566F50` IS the reader, was read end to end, and is in the
  port as `logic::doors::use_permission`. See "Doors — the use gate" below for what of it is still
  missing;
- the SECOND cell registry (`dword_70FC4C+56`), which `sub_4370A0` drives in antiphase with the
  first. Which cells go to which registry is decided at load by `sub_532750` and is unresolved, so
  the port drives one registry and a door only ever gains passability;
- the open-path guard in `sub_437170` (`sub_43A950(cell)==0 && cell.room != neighbour.room` skips
  the write). The port's parsed `.grid` carries no room id, so there is nothing to test against.
  The SHUT path has no such guard and is exact;
- the per-object "a blast may not break this one" bit (`+401`, from object data byte `+24 & 0x80`).
  Its source property is unidentified, so the port force-opens **every** door the blast reaches
  rather than some of them;
- lifts. `ElevatorProperty` shares the door interface but adds slot 6 (`sub_4379C0` → `sub_437A10`,
  not disassembled), and six shipped maps do name lifts. Nothing lift-specific is implemented.

## Doors — the player's own trigger (2026-08-09), and what is still not there

Recon: `docs/audit/recon-doors-open.md` (fourth pass). Port: `logic::doors::Doors::toggle` /
`::is_usable` / `::is_usable_and_closed` / `::object_on_cell`, `GameScene::use_object_at_cursor`,
bound to `KeyU`.

**Why this mattered more than its size suggests.** With only `seal_all` and no way to open anything,
`h_house` went from **2168** reachable hexes to **46**, and **2084** of the 2122 lost were cut off by
`Door05` alone, on one cell. The map was not walkable. `tests/logic_grid.rs::
a_used_door_gives_h_house_its_map_back` pins all three numbers.

**Implemented, settled by disassembly:**

- `Entity::Toggle` (`sub_4370F0`): `mov ecx, [ecx+0x188]` (the property, byte offset 392) then
  `mov eax, [eax+0xC]` (slot 3), i.e. `DoorProperty::Toggle` (`sub_426740`), which flips its own
  bool `+8` and calls `sub_4370A0` → `sub_437170` — **the same six edge costs `seal_all` and
  `force_open` already write**. There is no second passability channel: `Entity::ForceOpen`
  (`sub_4368E0`) was re-read in full to test the opposite hypothesis and writes only those edges
  plus the persistent byte `+400`, and `+400` is read only by serialisation and by the lift-floor
  gate `sub_4372B0`;
- `Toggle` does **not** touch `+400` and does not test it, so unlike `force_open` it has no
  once-only latch and can shut a door again;
- the click predicate `sub_436BC0` = `(entity+32 & 4) && property->IsClosed()`, where bit 4 comes
  from a non-empty `use` in the `.mllev` and the value of `use` is a caption key in
  `Scripts/Logic/str_res.txt` (`uo_wooddoor` → «Деревянная дверь»). Split in the port into
  `is_usable` (the click) and `is_usable_and_closed` (the cursor caption, `sub_522080`'s reader),
  because the click itself is gated by neither.

**Deliberately absent — do not add these without recon:**

- ~~**`sub_566F50`, the use gate, is UNRESOLVED**~~ — **closed 2026-08-10 (B0.2).** See the
  section below;
- **`U` is this port's own key.** The original uses a left click routed through `ObjectUseManager`
  slot 2 (`sub_567E20`); this port's click already belongs to `handle_tactical_click`'s manager
  chain and `logic::cursor_manager` models six of the original's thirteen managers, none of them a
  use cursor over a non-body pick. Same standing as `KeyB`/`KeyC`/`KeyM`/`KeyH`/`KeyL`/`KeyX`/
  `KeyV`; an interface is milestone M8;
- **the object is resolved from the hex, not from a ray against its mesh.** The original picks the
  entity (`sub_42D340` by name, after `ObjectUseManager` picked it by ray) and looks its cells up;
  `use_object_at_cursor` goes the other way, from the hovered hex to the name registered on it
  (`Doors::object_on_cell`). Same registry, opposite direction — the port has no per-object pick
  geometry. Consequence: a door has to be hovered ON ITS OWN HEX, and an object whose cells are
  several hexes wide answers to any of them;
- ~~**the door opens instantly.**~~ **Partially closed 2026-09-06 (KDR-97), partially still true.**
  The port now carries the move window (`Doors::toggle`/`set_open`, KDR-90), the door PHASE
  (`Door::phase_at` ≙ `sub_427EE0`'s linear advance), the whole key tracks
  (`ObjectPlacement::anim`, `level::keyanim` — lerp/slerp/`sub_4B0EA0` matrix), and the scene
  pushes the sampled part matrix into the frame every tick (`GpuLevel::set_draw_model_override`;
  acceptance: `scenarios/kdr97_door_leaf.kdr`, `door <имя> phase<CMP><n>`). STILL TRUE: there is no
  `UseActivity`, so nobody WAITS on the window — the click's own path (slot-2 manager) does not
  bill the approach deadline the original stores at `[esi+0x18]`; and a forced door's in-flight
  move is not frozen mid-frame the way `sub_437120`'s `+400` gate freezes it — the port simply
  keeps drawing the load-time closed matrix;
- **no move points are charged and no walk-up happens.** The original's `UseActivity` first brings
  the body to the object; this port toggles from wherever the cursor is, with no selected body
  required at all;
- **`Entity::SetOpen` (slot 4, `sub_4367F0`) is not ported on purpose.** Its only caller is
  `sub_57A810`, the save/load loop over the name tree, and this port has no saves.

## Turning on the spot is billed (P0-8, 2026-08-08) — what is reproduced and what is not

Recon: `docs/audit/recon-rotate-billing.md`. Port: `logic::movepoints::turn_cost` (`sub_527830`),
`level::scene::ActiveRotation` + `::bill`, `GameScene::queue_rotation` /
`::advance_active_rotation`.

Until this change **a turn on the spot cost a body nothing.** `turn_cost` was written, tested and
never called from the game — the exact "written, proven, never wired" defect
`docs/06-spec-driven-porting.md` exists for. An AI body could swing round all turn for free and
still have its full budget to walk with.

**Implemented, settled by disassembly:** the price (`sub_527830`, all four float constants read as
bytes out of the image), its snapshot into the activity's reserve at construction (`sub_5AE170` →
`sub_5ADFC0` → `sub_5BC980+0x2C`), the per-crossing deduction of exactly one point
(`sub_5BCBC0` step 5 → `UpdateMPDrv` `sub_5BF9F0` → `sub_518DF0`), and the flush of the unspent
remainder when the turn lands (`sub_5BCB50` called with a NEGATED argument on a function that
ADDS — a charge, not the refund an earlier session read it as). The deduction goes through the
port's single seam `movepoints::spend_mp`, so the clamp at zero and the `sub_5C3800` out-of-combat
gate are the same ones a walk and a stance change already use.

**Deliberately absent / knowingly different:**

- **the CANCEL path does not flush.** `sub_5BCDA0` bills the leftover reserve when a rotation is
  destroyed without reaching its angle; this port drops `GameScene::active_rotation` outright when
  the body leaves the level, and simply overwrites the slot if something queues another rotation
  mid-swing. Both cases lose the remainder, so an interrupted turn is CHEAPER here than in the
  original. Not fixed because the port has no activity-destruction hook to hang it on; the recon
  itself records that a third destruction path (end of turn?) was neither found nor looked for;
- **no shortest-arc fold in the tick.** `ActiveRotation::bill` compares `|heading - mark|` raw,
  which is what the disassembly does — but this port's facings are normalised to `[0, 2pi)`, so a
  turn crossing the seam reads one huge delta and bills a point EARLY. The total is unaffected (the
  reserve caps the per-crossing half and the landing flush makes up any shortfall), and folding
  would be an invention, so it is left alone and recorded here;
- **the 10-degree visual mark is not ported.** `+0x20`/`+0x28` and slot 2 of the `Drv` chain drive a
  cosmetic update every 10 degrees of swing. This port has no `Drv` chain and re-renders the body
  from its live facing every frame anyway, so the mark has nothing to trigger;
- **"refuse to start with 0 MP" is not a second gate.** `sub_5BCBC0`'s first tick raises interrupt
  code `7` ("закончились мувпоинты") and refuses to turn when the body has no points at all. In
  this port that decision already happens one level up and earlier: `GameScene::sense` sets
  `can_act = current_mp > 0`, and `ai_turn::inputs_from` turns a `false` there into
  `Interrupt::OutOfMovePoints` — the same code `7` — before any `think*` ever reaches
  `turn_toward`/`sweep_turn`. A duplicate check inside the rotation would be unreachable code, so
  it was not added;
- **the `owner_flags & 0x100000` early-out** is still unreproduced, as it already is for every other
  MP deduction (`spend_mp`'s own doc);
- **a `turn_angle_for_1mp` of `0` prices every turn at `i32::MIN` in the original and at `0` here.**
  `sub_527830` has no guard on its threshold at all: `divss` divides by zero, the CRT `ceil` passes
  `inf`/`NaN` straight through, and `cvttss2si` answers with the x86 "integer indefinite" pattern
  `0x80000000` on EVERY input. `turn_cost` returns `u32` and Rust's `as` saturates, so the pattern
  is not reproducible without special-casing; the early return on `threshold <= 0.0` stands. Not
  reachable from shipped data (`unit_inv.txt` says `90.0`) but now pinned by EXECUTION —
  `oracle/gold/turn_cost.tsv` carries 208 such rows and
  `oracle_m5_movepoints::the_zero_threshold_is_the_ports_single_knowing_divergence` asserts both
  halves of the disagreement.

**Upgraded 2026-08-09 from `verified: test` to `verified: gold`.** The price above is no longer
believed on the strength of our reading of `sub_527830`: `oracle/gold/turn_cost.tsv` (1248 points,
`tools/gen_gold_movepoints.py`) is the answer the ORIGINAL BYTES give, executed in the emulator over
8 headings × 26 targets × 6 thresholds, and the port matched all 1040 non-degenerate points bit for
bit on the first run. Two claims the table moved off our reading and onto execution: the threshold
column is produced by running the parser's own `mulss` plate at `0x5313B8` (so
`UnitInv::turn_threshold_radians`'s `π/360` multiplier is executed, not recomputed), and the pair of
`cvtss2sd`/`cvtpd2ps` round trips around the CRT `fmod` and `ceil` — invisible in the doc's earlier
instruction listing — is proved harmless rather than assumed so.

## `AssaultEnemyNode`, second recon pass (P1-10, 2026-08-09) — what round 2 changed and what it did not

Recon: `docs/audit/recon-assault-node.md` (first pass) and
`docs/audit/recon-assault-node-round2.md` (second pass, which OVERRULES three of the first pass's
conclusions). Port: `logic::ai_node::{AssaultNode, AssaultState, LeafNode, State}`,
`logic::ai_turn::{AiSide, Node}`, `level::scene::{note_shot_landed, alert_allies,
take_pursuit_trigger, forget_being_shot_at}`.

The class itself, its two pursuit triggers and their two writers landed earlier (commit `59039fa`)
and are wired: `GameScene::sense` picks the class off the `ai.txt` row, `note_shot_landed`
(`sub_5A44A0`, radius `5.0`) runs on every resolved shot AND every thrown grenade, and
`alert_allies` (`sub_596A40`, radius `22.0`) runs whenever an assault leaf prints "я увидел врага!".
What follows is what the SECOND pass added or corrected on top of that.

**Now implemented:**

- **state `6` is not dead code.** Vtable slot 8 (`sub_5A4B90`, `state = 6`) and slot 7
  (`sub_59CE60`, `state == 6 && *(this+4) == 0`) are the SAME two functions for `FixedEnemyNode` and
  `AssaultEnemyNode`, so both leaves now carry `stop()` / `is_stopped()` and `State::Stopped` /
  `AssaultState::Stopped`. The first pass called the state unreachable; it is "this node is switched
  off";
- **`thinkWeaponSearch` (`sub_5A7480`) and `thinkWeaponTake` (`sub_5A7860`)** carry the engine's own
  control flow instead of the do-nothing arms the port shipped first. `sub_5A7480` never writes
  `state`; `sub_5A7860` always returns `0` and always exits to `state = 0`.

**Deliberately absent / knowingly different:**

- **who calls slot 8 is the port's own decision.** Round 2 leaves the engine's call site UNRESOLVED
  (no direct callers; the dispatch is virtual). This port stops a node when its body leaves the
  side's living roster — death or removal — from `AiSide::tick`. That is a choice, not a reading;
- **the grenade branch of `thinkAttack` is not taken.** Its gate is `sub_5B7900(unit) && (my weapon
  is not assault-class || sub_5B4310(...))`, and `sub_5B4310` means **"would the grenade catch at
  least one enemy besides the target"** — a group test, NOT the "may I throw from here" the first
  pass guessed. Implementing that guess would have had assault bodies lobbing grenades at lone
  targets. This port cannot take the branch either way: it throws only when the HANDS already hold a
  grenade (`carried::grenade_slot`, hands-only, as `sub_516A10(storage, 4)` is), and nothing moves a
  grenade out of the backpack. With a grenade in the hands the engine's own disjunct is already
  true, so the two agree on every case this port can reach; the group test only decides the case it
  cannot. **So the port UNDER-throws: an assault body with a rifle in hand and grenades in the pack
  never uses them, where the engine would when enemies bunch up.** Closing this needs an equip step
  that is not recovered;
- **the health-driven weapon switch is not reproduced.** Round 2 settled the reading
  (`0x5A627F..0x5A6297`: `0.6 <= health` picks `sub_5B6D80`, `health < 0.6` picks `sub_5B6D30`), but
  what those two functions SWITCH is unread and the port has no weapon-mode seam. The threshold is
  recorded in `AssaultNode::tick_attack`'s doc rather than carried as an unused constant;
- **no body ever picks a weapon up.** `sub_5A4980` (the shared pickup helper), `sub_5B8460` (does
  the weapon on that cell pass `AssaultWeaponComparator`) and the router's candidate query
  (`sub_55C270`) have nothing behind them here, so `Inputs::weapon_taken` answers for all of the
  first two and is permanently false. An unarmed assault body consequently gives its turn up in
  `thinkWeaponSearch` every turn — which is also the engine's answer on a map with nothing to walk
  to, but for a different reason;
- **`sub_5B59A0(unit, &cell)` and "cell == the unit's own square" are not told apart.** Round 2
  records both against the same field `+72/+76` without distinguishing them; the port reads "no
  remembered cell" as both, and the branch they share is identical in either reading.

## The `*HexComparator` family (P1-11, 2026-08-09) — all four predicates, and what is still missing

Recon: `docs/audit/recon-hex-comparators.md` (two passes; §§6–15 correct §§1–5).
Port: `logic::ai_node::{HexComparator, HexComparatorKind, LeafNode::comparator_kind,
ASSAULT_STANDOFF}`, `logic::ai_turn::{AiSide::comparator_for, AiWorld::reposition,
Sensed::target_in_weapon_range}`, `level::scene::GameScene::ai_reposition_route`.

The finding this closes is not a formula, it is a shape: **an AI class's walking habit IS its
comparator**, and everything around it — the candidate disc (`sub_5B47D0`), the reachability filter
(`sub_5B54F0`), the reducer (`sub_5B48A0`), the planar distance (`sub_530F60`) — is shared by all
four classes.

**Ported and disassembler-proved (all four predicates):**

- `FixedHexComparator` `sub_5B3880` — nearer to my own point wins (this one predated P1-11);
- `PatrolHexComparator` `sub_5B3C10` — **farther** wins, in both of its branches;
- `WalkingTechHexComparator` `sub_5B4130` — like `fixed`, plus the branch `fixed` has not got:
  with nothing in range at all, walking armour closes on the target;
- `AssaultHexComparator` `sub_5B31E0` — **its TAIL only**, the `5.0` stand-off ring.

Operand order was re-read in instructions for every one of them, because `fixed` compares
`best > candidate` and `patrol` compares `candidate >= best` — transcribing both from Hex-Rays
inverts one, and an inverted predicate passes a formula test written from the same misreading.

**Wired into the running game:** the two sites of `FixedEnemyNode`, which are the only ones whose
CANDIDATE SET is also proved.

- `sub_59CEB0` `thinkAttack`, its `*(this+12) == 1` block — `sub_5B30F0`, always `Fixed`;
- `sub_59D950` `thinkBase`, the turn a target first appears — `sub_5B30D0` (saw it himself) or
  `sub_5B30F0` (told by the team), and only when `sub_5B6130` says the body cannot engage from
  where it stands.

**Deliberately absent / knowingly different:**

- ~~**`AssaultHexComparator`'s three lexicographic keys are NOT reproduced — only its tail is.**~~
  **CLOSED at P1-17** — see the section below. K1 and K2 are ported; K3 turned out to be
  unreachable **in the original**; the `__usercall` warning about `sub_527930` was false.
- ~~**`Patrol` and `WalkingTech` are ported, proved, unit-tested and NOT CALLED by the game.**~~
  **CLOSED at P1-17** — see the section below. The "angular arithmetic two recon passes failed to
  decode" was a misreading: there is no angle in the candidate set and no radius constant in the
  image.
- **`sub_5B6130` is answered with less than the engine asks.** The engine's gate is: weapon loaded,
  effective range after the spread penalty covers the distance (`sub_527130` vs `ai[+416]`), hit
  chance reaches `ai[+420]` (`sub_527930`) — the same unread machinery as the assault keys above.
  `Sensed::target_in_weapon_range` carries the RANGE test alone, `range >= dist(me, him)`, with the
  same number the comparators gate on. Standing `aimed_at_target` in for it instead (line of fire
  plus affordability) was tried and measurably wrong.
- **`LeafNode::comparator_kind(false)` — the "моя команда засекла врага!" branch — is unreachable,
  and the gap is in TARGETING, not in the comparator.** A leaf only ever attacks what its own
  vision found (`GameScene::ai_target_for`); the group's report reaches a body as a CELL
  (`PopulationPlacement::reported_enemy_at`) that only `AssaultNode`'s pursuit reads, never as a
  body to shoot at. So every stationary guard in this port takes the `sub_5B30D0` branch. Closing
  it needs the engine's group enemy set (`sub_5B4AC0` / `sub_5B5240` over `EnemyComparator`).
- **`AssaultEnemyNode` still never repositions.** Its comparator exists now; the step that would
  call it, `sub_5A5730` ("take this target"), is unread. The port already does that function's
  other half — `state = 2`, `phase = 2` at its top — unconditionally, so `Inputs::repositioning`
  stays permanently `false`.
- **`FixedTechEnemyNode` chooses no cell at all, and that is a MEASURED negative.** It is the one
  enemy class with no caller of the reducer anywhere in it: stationary armour does not drive.
- **the `strict` flag of `sub_5B54F0` is still a no-op.** Every observed call site passes `1`, so
  the extra `basis[+52] == 0` test IS active in the original — but two recon passes failed to find
  a writer of `+52`, and guessing what it gates would invent a rule. Carried and ignored.
- **an empty candidate vector gives `None`, where the engine walks into the map corner.** With
  nothing reachable `sub_5B48A0` writes the cell `(0, 0)` and signals nothing, so the node routes to
  a real cell on the far corner of every map — a native 1.64 bug. `pick_best` returns `None`
  instead. Deliberate, and NOT to be "fixed" back.

**Promoted from inference to reading:** the POST a stationary body's disc is built around. It was
flagged in `ai_reposition_route` as a guess for want of a writer of the node's `+44/+48`; the writer
is `FixedEnemyNode`'s own constructor, `0x0059c8a4 call 0x5b5370` / `0x0059c8ae lea esi, [ebx+0x2c]`
— the cell the body stands on when its node is created, which for a level-built node is the cell it
was placed on. The guess was right.

## M12 (P1-12) — `CivilianNode`, the eleven states

The class is ported (`logic::ai_node::CivilianNode`, `sub_59A760` + nine handlers) and driven from
`logic::ai_turn::AiSide::civilian_step`. What follows is everything that is NOT the engine, listed
so nobody has to rediscover it from the code.

**Left out on purpose, because the port has no subsystem for it:**

- **Speech, and therefore three things at once.** The reply fields `+12`/`+16`/`+20` and the
  epilogue that pumps them (`sub_59A0E0`), the whole body of state `7` (`sub_599CB0`, "comment on
  the objects within `1.0`"), and the ENTIRE noise event (`sub_59AD60` id `6` → `sub_599750`,
  radius `10.0` from `0x682AC4`) exist for `sub_544D00` and nothing else. A civilian that hears a
  shot within ten units starts TALKING and changes no state, so with no voice there is nothing to
  reproduce. State `7`'s transition (back to `0`) is kept because state `8` reaches it.
  Re-checked in wave 2 by reading every access to `+12`/`+16`/`+20`/`+24` across all sixteen
  functions of the class: nothing outside `sub_59A0E0` and the case-`10` gate reads them, and the
  threshold is now proved rather than paraphrased — `0x005997cc movss xmm0, [0x682ac4] / comiss
  xmm0, xmm2 / jbe`, and the four bytes at `0x682AC4` are `00 00 c8 42` = `100.0`, compared against
  a SQUARED distance, hence a radius of 10.0. A second blocker was found besides the missing voice:
  the pump re-arms `+24` from `(*(vtbl+24))(bodyData->+16, 6 | 9)`, an accessor nobody has
  identified, so even with a voice the cadence would have to be invented.
- **The ground-hunting branch of case `9`** — `sub_516A10(character, 2047)` plus the type-8/mode-1
  scan `sub_527F80` accepts. Nothing in this port can pick an item up off the ground, so the
  engine's own "found nothing" outcome (state `8`) is what runs. The recon report also flags its
  "stay in `9`" tail as a possible in-tick loop (it returns `1`, re-entering itself) that must be
  checked on live data before it is copied; it is not copied.

**Two of the three items above used to have a fourth companion, and M12 wave 2 removed it by
disproving its premise — see the next section.**

**Answered with less than the engine asks:**

- **`sub_597BA0` ("is there a type-8 mode-1 item to be had") is permanently `false`.** No dropped
  item exists in this port. The visible consequence: a civilian that gets shot ALWAYS raises its
  alarm flag, so it always RUNS (state `4`) on the tick after the hit and never takes the "grab
  that weapon" branch straight into state `6`. It still reaches `6` on a later tick through the
  grudge mask, which is the engine's other route in.
- **`sub_5B59A0` ("nearest object of type `7`") is permanently `None`**, so the 40% branch of state
  `8` can never be taken and every civilian falls through to its route point. Approximating type-7
  objects with some other object list would send civilians to places the engine never sends them.
- **Two unidentified scalars are both fed the move-range budget in hexes.** `sub_5993A0`'s
  `(*(vtbl+12))(character)` (tested `>= 2`, then used as a distance in CELLS) and `sub_598EB0`'s
  `sub_5B23E0(sub_516680(character))` (tested `> 3`) are different accessors on different objects.
  That either is move points is a **conclusion from how it is used, not a proof**; one Frida
  snapshot closes both. Getting them wrong changes how often a civilian bothers to move and how far
  it runs, not whether the machine works.
- **The engine's "cell is occupied" rejection (`*(cells + 56*i + 52) != 0`) is answered as "a
  living body stands there".** What `+52` really holds is the same unread word the `strict` flag of
  `sub_5B54F0` gates on, above.

**Wiring that is narrower than the engine's:**

- **Only a SHOT delivers the hit event.** `GameScene::note_civilian_hit` is called from
  `fire_between`; a civilian caught by a grenade or an explosion is told nothing, because those
  paths do not resolve a single "who did this to me" body. A civilian in a shelled street therefore
  keeps wandering.
- **The event is delivered on the civilian side's next frame, not at the instant of the damage.**
  The node lives on `AiSide`, which only runs on its own turn. A civilian cannot act between the
  two moments, so nothing observable rides on it.
- **The dispatcher's `default` arm is not reproduced as a loop.** In the engine any state above
  `10` spins inside `tick` forever, and slot 8 (`sub_59ADE0`) writes exactly `11`. That is a
  contract on the owner, not behaviour: `AiSide` asks slot 7 first, and `CivilianState::Finished`
  leaves the loop.

**Behaviour this CHANGED, deliberately:** a civilian is no longer declared played out after one
action per turn. The node reports its turn spent only through its own case `1` (`*a2 = 1`), the
same as the two combat classes, so a civilian with budget left keeps walking — which is what the
engine does and what the port's earlier one-walk-per-turn stand-in did not.

## M12 (P1-12, wave 2) — two omissions were readings, not missing subsystems

The list above claimed two things this port could not do. Both claims were wrong, and both are
corrected in `logic::ai_node::CivilianNode`.

- **"The frightened POSE, whose argument has not been shown to mean anything this port models."**
  It is the GAIT. `0x00598ae7 push 1` / `0x00598aeb call [edx+0x10]` / `0x00598af0 call 0x545f70`
  and `0x00598f39 push 2` / … / `0x00598f42 call 0x545f70`: the vtable call between the push and
  `sub_545F70` takes no argument (it fetches the `GraphHuman`), `sub_545F70` is `ret 4` and takes
  the pushed one, and Hex-Rays reads it the same way (`sub_545F70(v7, 1)`). `sub_545F70` is
  `movepoints::set_gait`, which this port has had since M5.8, and `1`/`2` are `Run`/`Walk` there
  as they are for the engine's three posture buttons (`sub_5731D0`/`sub_573240`/`sub_5732F0`, the
  other callers of the same function). **A civilian that is shot runs for ten ticks and then goes
  back to walking**, at the port's own `mp_per_hex` price.
- **"Case `10` exists only for a pickup off the ground."** The branch that writes `10` opens its
  iterator on `sub_520630(sub_538050(body), .., 8, 2)` — the body's OWN container — and accepts the
  item whose type matches the weapon's ammunition type. **It is a reload**, and it is
  `carried::reload`. Case `10` is the cooldown it leaves behind and is now a real state.

**What is still short, and by how much:**

- **The state `10` wait is zero.** Its deadline `+24` comes from `(*(vtbl+24))(bodyData->+16, 8)`,
  an accessor whose meaning is UNRESOLVED (the reply pump uses indices `6` and `9` of the same one,
  and `FixedNPCNode` uses `9`). With no value there is no honest deadline, so the gate is left open
  and the wait costs the one tick the transition itself costs — the engine's floor, never more.
- ~~**Three world seams are still answered by their defaults in the live game.**~~ **CLOSED at
  P1-17, same day.** `GameScene` now overrides `civilian_set_gait` (`self.set_gait`),
  `civilian_has_weapon` (`Self::body_weapon(..).is_some()`) and `civilian_reload`
  (`self.reload_body(body).is_some()`), and `civilian_loaded_weapon` was narrowed from "a weapon in
  the hands" to "a weapon **with rounds**" (`carried::armed_slot`) in the same commit — without
  that narrowing the two seams answered the same question and the reload arm was unreachable by
  any body. Pinned by
  `level::scene::tests::a_civilian_with_an_empty_magazine_reloads_and_can_be_told_to_run`, which
  asserts through the TRAIT rather than through the inherent methods, because a present inherent
  method with a missing trait impl was exactly the defect.
  **[ДОКАЗАНО ДАННЫМИ] no shipped `h_house` body carries a spare box of its own caliber** — the
  test had to plant one. So on that level the reload arm still cannot fire for want of ammunition,
  which is the data's answer, not the port's.

## M12 (P1-14) — the bots, the bus and the alarmist (`logic::{ai_bot, ai_bus, ai_civil}`, `logic::panic`)

Five node classes came out of `level::scene::sense` as `CivilianBehaviour::Still` — a stand-in that
said so — covering **43 placements** of the shipped data (`r_bot` 12, `bus` 15, `a_bot` 6,
`alarmist` 6, `t_bot` 4). All five now have their own machines, wired through
`ai_turn::AiSide::act`. Recon: `docs/audit/recon-bots-and-buses.md`.

### What this CLOSED, and it is the biggest item

**`sub_5AD060` is the assignment site of `PanicPlayerDetails::PanicPlayerImp`**, which
`logic/panic.rs` had carried as an open question since M7.3 ("no code assigning a body to it was
found"). It is not an obscure corner: it is the gate **every peaceful node opens its turn with**,
eleven callers. `logic::panic::PanicPlayer` is that gate, and it is wired into `AiSide` for every
civilian body.

**And byte `+36` — which `docs/audit/recon-bots-and-buses.md` records as an unresolved write with
no reader — is `panic.txt`'s own forced-shock flag.** `AlarmistNode::tick` writes it into
`entity->slot5()`; `sub_5834E0` (the panic selector's slot 3) reads exactly that object's `a2[36]`
and answers `shock` without touching the generator. So an `alarmist` is a body that forces itself
into shock on every turn of the game, for ever — the class name is literal, and the mechanism is
`panic.txt`'s and not a private one. The port had the flag with no writer and the writer with no
meaning; the two are the same thing.

### Not reproduced, with the reason

- ~~**`sub_5B4CB0`'s mask `256` is UNMAPPED; the filter is the port's own subteam hostility.**~~
  **CLOSED at KDR-147/D6** (`docs/audit/2026-09-11-recon-contracts.md` §7.3): `[ДИЗ 516AC0]`
  answers `entity.word & 0x700`, so bit `256` is the KIND "human" — a VIEW mask, not a relation.
  `GameScene::bot_visible_targets` filters by `kind() & KIND_PEOPLE` now; the subteam-hostility
  rule KDR-51 had substituted (below) is gone. A VISIBLE PEACEFUL HUMAN is a legal target — an
  advertising bot walks after a passer-by — and a visible vehicle fails the mask. KDR-51's own
  fix (the free approach cell from the wave, `bot_approach_cell`) stays correct: it addressed
  where the bot WALKS, not whom it chases. The ZONE half of `sub_5B4E00` **is** reproduced.
  <details><summary>Прежняя запись (опровергнута аудитом)</summary>

  All three bots pass `ctx[2] & 0x700` with `0x100`, and nothing in the corpus says which
  relation the bit encodes (recon negative result 8) — the reading is not invented. Instead
  KDR-51 gives `GameScene::bot_visible_targets` an honest rule the port already had:
  `GameScene::hostile_between` (`sub_5767A0`, the `alignment.txt` graph, `player`/`2`/`8`
  keyed by side word or subteam). A peaceful passer-by and a fellow bot no longer flip a bot
  into `Attack` — before KDR-51 the seam was answered with plain vision, no filter at all,
  which is what sent street bots chasing pedestrians and burning their turns
  (`docs/bugs/2026-08-19-bot-walks-into-the-occupied-cell.md`). When the bit's relation is
  recovered, the filter's predicate is the one place to rewrite.
  </details>
- ~~**The repair bot's shot never happens.**~~ **CLOSED at P1-18 — and the entry above was wrong
  about WHY.** It read: "every shot path in this port needs a target BODY, because the damage chain
  is written against one". The damage chain was never the obstacle. `sub_5B71F0` builds its target
  descriptor from **the shooter's own entity id**, so the pull it starts has no target at all:

  ```text
  0x5b748d  53          push ebx     ; sub_5B7360 (mask 0x17087): EBX = [ebp+0xC], the TARGET's id
  0x5b72f0  56          push esi     ; sub_5B71F0 (mask 0x10085): ESI = [ebp+8],  the SHOOTER's id
  ```

  `esi` is loaded once (`0x5B7217 mov esi, [ebp+8]`) and is the same value the function resolves the
  shooter from and checks the line of fire for. The float triple the caller hands in reaches exactly
  two calls — `sub_5283B0` (reach) and `sub_5B5D60` (safe line of fire) — and is stored nowhere.
  Confirmed twice over: mask `0x10085` omits `0x2000`/`0x4000`, the two bits that make `sub_5AE2E0`
  build the target-side objects (`sub_5B9460` → `mgr+80`, `sub_5BAE00` → `mgr+88`) out of the
  descriptor; and the one caller, `sub_59B200` = `RepairBotNode::thinkAttack` (`|RBOT|` strings at
  `0x695AC4`/`0x695AE8`), passes its own position plus `(1, 1, 1)`.
  ⇒ **an `r_bot` "repairs" by firing its `tech.txt` weapon at its own feet.** The missing piece was
  a TYPE (`shoot_activity::ShootTarget`), not a subsystem. `GameScene::shoot_at_point` is the
  factory, `bot_repair_shot` calls it, and
  `level::scene::tests::a_repair_bot_fires_at_a_point_inside_a_real_civilian_turn` plays two whole
  turns of the shipped `factory` through `AiSide` + `GameScene::tick` and catches the pull.
- **A point shot's OUTCOME CODE is UNRESOLVED, so the bullet applies nothing when it lands.**
  `sub_5BA230` writes a code into `rec+80` and `sub_5BA080` switches on it across six arms, each
  calling a slot of the singleton `sub_5228E0()` **with the target entity as its first argument**.
  With no target entity there is nothing to pass, and which of the six codes a trace ending inside
  the shooter's own cell produces was not read. `fire_one_bullet_at_point` therefore puts a record
  in the air whose outcome hits nothing (`PendingHit::target: None`) and `apply_bullet_arrival`
  returns on it. Everything upstream of the outcome IS reproduced: the counter, one pass of state
  `13` per round, the muzzle sound (`sub_5BA440`), and the ammunition (`0x10085` lacks `0x40000`,
  so `ShootManagerDetails::AmmoDec` runs).
- **And no draw is taken from the generator for a point bullet.** The original rolls inside the
  trace (`sub_5BDF90`). A port that consumed a fabricated draw here and one that consumes none are
  both wrong; consuming none is the one that cannot silently shift every LATER shot's roll.
- **`sub_5283B0` ("can this body reach the point?") is not reproduced** in `shoot_at_point`. It asks
  a `PassFieldCalcer` this port has no equivalent of. Permissive direction, and the only caller aims
  1.7 units from its own feet, so the branch could not fire in shipped data anyway.
- **The bus has no route, so it does not move.** `SimpleBusRoute` is not ported and the name
  `train01` does not resolve to coordinates: the lookup is lazy through `sub_403F60()` → slot 32 →
  slot 100(name), and neither recon pass identified that manager. The six-state machine IS ported
  and runs correctly over an empty route — classify, mark, hand the turn back, find no leg next
  turn. Closing it is a separate task (`sub_522EB0`, `sub_522730`, `sub_522C60` + the resolution).
  All 15 bus placements therefore still stand still, now for a stated reason instead of a stand-in.
- **`sub_598770`'s `CasusImprovisus` is softened.** A bus at a stop with no free cell for a
  passenger drops the game in the original (string `0x6954D0`); `bus_drop_passengers` returns
  `false` instead. Deliberate: crashing a level because a passenger has nowhere to stand is a
  fidelity nobody asked for.
- ~~**`sub_55CC20`/`sub_55CAA0` are answered with the target's OWN cell.**~~ **CLOSED at KDR-51.**
  The engine's answer lives in `dword_70FFD0`, the wave's own "what did the wave hit" table
  (`docs/audit/2026-09-09-kdr51-approach-cell.md` §1): per occupant, the cheapest bump distance
  and the FREE frontier cell the wave backed off from (`[ДИЗ 0x55AD0B]` — the EXPANDING hex, not
  the occupied one). This port's wave already builds exactly that table —
  [`crate::logic::path::PassField`]'s blocker map, min-rule and frontier hex included — so
  `GameScene::bot_approach_cell` now floods from the bot's own cell and answers the target's
  recorded frontier cell, `None` when the wave never met the body (the engine's «к цели нельзя
  подойти», rest gate `0x6956B0`). The old answer routed every chase into an occupied cell — no
  route, a parked node, a lost turn, `0..2` of five street bots moving per turn.
- **The two pass-field MODES are collapsed.** `thinkSearching` floods in mode `4`
  (`0x59c116 push 4`) and `thinkAttack` in mode `5` (`0x59b03b push 5`); this port has one flood
  (`PassField`, bounded by move points) and cannot tell them apart. What KDR-51 recovered narrows
  the gap without closing it: per the mode table (`docs/audit/2026-09-09-kdr51-approach-cell.md`
  §3), mode `4` is the border-vector flood and mode `5` is the same flood WRITING the approach
  records — the record-writing half of mode `5` is now reproduced (the blocker table the approach
  seam reads), but the searching state still reuses one bounded flood for both questions, and the
  exact bit semantics of the mode argument (b0 records / b1 occupant-relaxation / b3 step-through,
  ГИП) stay unrecovered.
- **Event `7` («кончились мувпоинты») is read off `Sensed::can_act`.** This port has no activity
  observer, so `AiSide::tick` delivers the event when the body has no move points left. The node
  then ends its own turn from inside the machine, which is the part that matters — the caller does
  not end it over the node's head. **The bus has no such observer in the engine either**, so a bus
  out of move points is declared played out by the caller: that one IS this port's own answer.
- **`sub_5AD010`'s "is the reaction still playing?" is always `false`.** The three behaviour
  objects (`sub_5B8B80` shock timer, `sub_5B8C20` flee, `sub_5B8A40` berserk) have no playable
  ACTIVITY here; `ai_turn::Mood` resolves the same three states into one act apiece in the same
  frame. So the panic gate is faithfully reproduced and never holds a turn open. The visible
  consequence is nil today and would not be the moment a reaction subsystem lands.
- **`PanicPlayer` is one per `AiSide`, not one per game.** No behavioural weight while the seam
  above answers `false` (assign and release happen inside one frame, so two sides cannot contend),
  and it would have weight the moment a reaction can span frames.
- **None of the three classes has a "switch this node off" slot** (`sub_5A4B90`'s equivalent).
  `Node::stop` is a no-op for them, which is a measured absence, not an omission: a bot, bus or
  alarmist that leaves the side is simply not ticked again.
- **`ACTIVITY_BOT` (`0x47`) and `ACTIVITY_BUS` (`0x42`) have no consumer** and show as
  `no-callers` in `portmap.generated.json`. Both are disassembler-measured, both are genuinely
  different from each other and from the civilian `0x27` and the enemy `0x3A7`, and this port's
  mover reads no move mask at all — the same standing as `activity::MASK_MOVE_REMEMBERED`.

### `FeralCarNode` — NOT ported, and that is the finding

`[ДОКАЗАНО ДАННЫМИ]` `Scripts/Spawn/ai.txt` contains **not one** `car(...)` row across all 31
placement files (805 lines). The civilian factory `sub_5526E0` knows the key; no `label` uses it,
so no placement can ever create the class. Its four-state machine is fully disassembled in the
recon report and is deliberately **not** in the port — writing it would be 200 lines the game can
never reach, which is the exact defect `docs/06-spec-driven-porting.md` exists to stop.

Its one unresolved number is recorded here so a later pass does not have to re-derive it: the only
threshold in `sub_598CB0` is `sub_5164F0(data) >= 3`, where `sub_5164F0` returns dword `+64` of the
data object. "Movement points of a vehicle, from `tech.txt`" is plausible from context and is
**not proved** by disassembler or by data.

### Corrections this made to the port's own notes

- `logic/panic.rs`'s closing paragraph ("no code assigning a body to `PanicPlayerImp` was found")
  was out of date and is replaced.
- `ai_turn::CivilianBehaviour`'s note ("`AlarmistNode` and the three bot nodes are not modelled at
  all") was true and is no longer.
- The recon report's own claim that the three bot dispatchers and the bus share one convention is
  wrong in one respect that matters: **a handler returning `0` re-dispatches in `BusNode` and ends
  the pass in the bot classes.** Read from `sub_59A660`'s `if (sub_598F90(a1) == 0) continue;`
  against `sub_59A520`'s `if (v7 == 0) { ...return... }`.

## `RealEntity`'s active-mover pair (P1-15, 2026-08-09) — slot 8 is the port's walk, slot 7 is script-only

The audit filed `sub_448EA0` (slot 7) / `sub_449ED0` (slot 8) as unported `RealEntity` debt, and the
recon that followed (`docs/audit/recon-realentity-mover.md`) proved both live. This pass read the
chain to its top and found the pair is **half already ported and half unreachable here**. All of it
is Hex-Rays pseudocode out of the corpus; no instruction was walked for this entry.

```text
sub_5BB8B0  MoveActivity::step, the one-shot first-step block (= MovingBody::start's gate)
  entity = activity[+56];  observer = sub_5164E0(entity) = entity[+16]
  activity[+76] != 0 ? observer->slot7(path, controller)   // FORCED
                     : observer->slot8(path, controller)   // DEFAULT
sub_547550 / sub_5475A0   GraphHuman::slot8 / GraphVehicle::slot8
  -> entity->slot8(flags, path, controller)     // flags 8, or 0x100 when GraphHuman+44 == 1
sub_449ED0  RealEntity::slot8:  if (this[+596] == 0) { this[+44] = new mover(sub_44E1C0); }
sub_448EA0  RealEntity::slot7:  the same, unconditional, plus this[+596] = 1
```

`activity[+76]` is `sub_5BB5D0`'s last constructor argument, which `sub_5AD870` fills with
`(mask & 0x80000) != 0`. **All 22 call sites of `sub_5AD870` were read.** Click-to-move
(`sub_5683A0`, `sub_568480`, `sub_568640`) passes `0x8FBB`; every AI `think*` passes
`0x3A7`/`0x227`/`0x47`/`0x27`/`0x42`, plus `0x87`/`0x187`/`0x3` through the generic
`sub_5B81B0`. **Exactly one caller in the image sets `0x80000`: `sub_633810`, slot 5 of the scripted
scenario action `PoL::MovePersonAct`.** So the player and the AI both take the DEFAULT branch, and
only a script forces.

### What that means for the port

- **`sub_449ED0` is `GameScene::start_move_along`** — every walk in this port (click, AI, patrol)
  goes through it, and it is the same slot the original's own click and AI reach. Its `if
  (this[+596] == 0)` test is missing because nothing here can make the byte non-zero (below); the
  method's own doc comment carries the chain.
- **`sub_448EA0` (the forced set) is NOT ported, and neither is the latch.** Its only caller is a
  scenario-script action, and this port has no script-action runtime at all. Writing the pair would
  add a `mover_forced` field with no code path able to set it — the exact defect
  `docs/06-spec-driven-porting.md` exists to stop, so it is recorded here instead of written.
- **`RealEntity`'s slot 4, `sub_449280`, is not ported for the same reason.** It reads the same
  latch: while the latch is up it returns its `speed` argument unchanged instead of calling
  `sub_448B40(this, kind, speed)`. With the latch permanently down its `else` branch is the only
  reachable one, and that branch is inside the mover construction this port already does.
- **The latch is written in four places, and only one raises it**: `sub_442070` (the `RealEntity`
  constructor — this also answers the class file's "constructors: NONE found") zeroes it,
  `sub_443880` (the clip-family picker, ported as `logic::movement::action_for`) zeroes it twice
  before delegating to slot 4, `sub_44AF50` (`Person::update`) zeroes it when the mover's tick
  answers `0`, and `sub_448EA0` sets it. The `Person::update` clear is
  `GameScene::advance_active_movement` dropping `active_movement` on arrival.

### Two corrections to the recon report

- **`DragDropManager::slot3` (`sub_5B26F0`) is NOT a caller of `GraphEntity::slot7`.** The report
  offered it as an inference from argument arity alone. The whole `sub_5B1xxx`/`sub_5B2xxx` block
  it belongs to is INVENTORY drag-and-drop (`vtables.tsv`:
  `DragDropManagerDetails::{Market,Ground,Human,Implant,Body}SlotStrategy`), and the offsets `28`
  and `32` there are slots of the slot-strategy interface, not of `IEntity`. The arity match was a
  coincidence, which is what the report's own §7 already suspected for its siblings
  `sub_5B1840`/`sub_5B12C0`.
- **The report's open question "who else calls `GraphEntity::slot7/8`" is closed**: nobody. The one
  and only construction site of a `MoveActivity` is `sub_5AD870`, and the one and only place that
  activity reaches the pair is `sub_5BB8B0`.

### The M5 "root motion" conflict — there was never a conflict

The recon report flagged `sub_44E1C0`'s closing `|pose(end) - pose(begin)| / (end - begin)` against
the project's memory of M5 having "disproved root-motion speed". `docs/history/2026-08-05-m5-finish.md`
says the opposite in its own words: *«скорости движения нет ни в одной таблице — она берётся из
root-motion клипа»*. What M5 disproved was **speed coming from a data table**; the finding it
established is root motion itself, and it is what `logic::movement::walking_speed` computes and what
the 2026-08-05 play-test measured live (`speed=2.700u/s` walking, `5.143u/s` running). The topic list
in the project's memory index compressed "root-motion speed" into a line that reads like a
refutation. Nothing about `sub_44E1C0` needs revisiting.

### Also identified while reading the chain

`sub_44E1C0`'s fifth argument (the mover's own `+16`) is the activity's `MovementController`
subobject: `sub_5BB5D0` writes `PoL::MovementController::vftable` at `this + 20`, and `this + 20` is
exactly what `sub_5BB8B0` passes as the third argument of the slot-7/8 call. That is the per-hex
deduct-then-ask chain `logic::movement::MovingBody::advance` already runs inline.

## M13 (P1-16) — `ShootActivity`: the shot spread over frames

The user's 2026-08-09 run: *«хакера на каком-то ходу застрелили, но непонятно кто, потому что
анимации стрельбы нету»*. The animation was never lost; nothing ever asked for it. `fire_between`
resolved a whole trigger pull in one call, so no object survived the frame to drive the shooter's
clips. `crates/kdgame/src/logic/shoot_activity.rs` is the port of `sub_5BBE30`/`sub_5BC260` and
`level/scene.rs` now drives it once per frame beside the walk and the turn.

Four things reproduced literally, each with its evidence:

- **The anim-code table is disassembled, not decompiled.** `sub_545CF0` (`GraphEntity` slot 6) is a
  16-arm jump table at `0x545EB8`; every arm pushes a one-bit mask to `RealEntity` slot 4, and the
  bit number is the `species/*.txt` ROW index. `12 -> 0x20` = `Shoot`, `13 -> 0x40` = `Shoot Recoil`,
  `1 -> 0x8` = `Walk`, `2 -> 0x2` = `Stay`. Codes `6` and `9` name bits past the fifteen shipped rows
  and `10`/`11` land on the `fldz` default; all four answer `None` rather than being guessed at.
- **The deadline is an absolute time the ANIMATION returns.** Hex-Rays showed it as an argument
  (`double a2`); `0x5BC45A` is `fstp dword ptr [esi+0x58]`, a value popped off the FPU stack, and
  every exit is `ret 4`. This is the third float-shaped lie the decompiler has told this project.
- **The blend for the two RECOIL rows is `0.01`, not `1.5`** (`sub_448B40`'s `cmp ebx, 0x40` /
  `cmp ebx, 0x4000` arms load `[0x6822EC]` = `0a d7 23 3c`). `logic::idle::requested_blend_seconds`
  had them on the `_ => 1.5` fallthrough, which would have turned each shot into a cross-fade longer
  than the clip itself.
- **The damage is applied when the BULLET lands, not when the trigger is pulled.** `sub_5BA800`
  fills a record and pushes it on `mgr+96`; `sub_5BA6B0`, pumped from the activity's tick, calls the
  damage only once the clock has passed `rec+76`. The outcome is fixed at the pull and only its
  application is delayed.

### Divergences this milestone knowingly carries

- **Bullet flight time is zero.** `rec+76` comes from `EffectPlayer` slot 3, and WHICH effect player
  and what speed is UNRESOLVED. Rather than invent a muzzle velocity, the port takes the original's
  OWN other branch — `if (sub_4037C0() == 0) *((_DWORD *)rec + 19) = dword_70D960;`, the one it uses
  with effects off — so a bullet lands on the frame after it is fired. `sub_5BA6B0`'s
  `clock <= arrive_at` test still makes it a genuinely later frame, so the "resolve now, apply
  later" shape is exercised rather than papered over.
- **The animation length is measured off the FIRST clip of the cell; the renderer picks a random
  one** (`GameScene::anim_seconds`). In the original the animation and the timer are one call, so
  the deadline is the length of the clip that actually started. This is the same "any clip in the
  pool is an equally valid sample" rule `PopulationPlacement::walk_speed` already runs on, and it
  only shifts the frame a burst's next round leaves on.
- **State `1`'s walk home is a no-op.** `sub_5475E0(entity, remembered cell)` walks a shooter that
  was pushed off its firing cell back onto it; nothing in this port moves a body during a shot, so
  it is always already home and state `1` lasts one frame — which is what the original does too when
  the body never left. The remembered cell and the `0.2` tolerance (`0x5BC41A`, `0x3E4CCCCD`) are
  reproduced, only the walk is missing.
- **`sub_547630`'s aim test is answered with `AIM_EPSILON`.** The original asks `RealEntity` slot 23
  (`sub_446EC0`), which compares `cos(threshold)` against the dot product of two normalized
  headings; the field that threshold is read from is UNRESOLVED. The port answers with
  `activity::is_turned_onto`, the 6-degree test (`0x7088D0`) the AI's own aim gate already uses.
- **`sub_5AE2E0`'s mask bits are recorded, not acted on.** `activity::MASK_SHOOT_AI` (`0x17087`,
  `sub_5B7360`) and `MASK_SHOOT_PLAYER` (`0x1F083`, `sub_567BC0`) are both carried verbatim; the two
  bits they differ in (`0x8004`) are not in the recovered switch, so what they decorate is unknown.
  The port builds no `Drv` chain and no shot notifier.
- **The move-point price is charged once, at the factory**, and each per-bullet
  `attack::resolve_pull` is handed the balance the pull was PRICED against (`ActiveShot::mp_at_pull`)
  rather than the live one. Otherwise the resolver's own move-point gate would refuse the second
  round of any burst that cost a body its whole budget. Where the original's `UpdateMPDrv` link
  actually takes the points from a shot is not traced.
- **Only ONE body can shoot at a time**, the same single-slot limitation
  `GameScene::active_movement`/`active_rotation` already carry.

## M12 (P1-17) — the walking classes' candidate set, and `AssaultHexComparator`'s middle

Recon: `docs/audit/recon-patrol-radius.md`, `docs/audit/recon-assault-comparator-mid.md`.
Port: `logic::ai_node::{angle_mp, mp_radius_hexes, walk_candidate_radius, WalkRadius,
AssaultArmament, AI_MIN_DAMAGE_DEFAULT, HexComparator::{with_armament, assault_prefers}}`,
`logic::unit_inv::{UnitInv::damage_fall_off_factor, DAMAGE_FALL_OFF_FACTOR_DEFAULT}`,
`logic::ai_turn::AiSide::comparator_for`,
`level::scene::GameScene::{ai_walk_radius, ai_assault_armament, ai_reposition_route}`.

Three P1-11 entries above are struck out by this pass, and one earlier claim of the port is
retracted outright.

### Closed

- **`Patrol` and `WalkingTech` are called by the running game.** Their candidate set is
  `candidate_disc` around the body's CURRENT cell, radius `walk_candidate_radius`. There is **no
  angular arithmetic and no radius constant**: `sub_5B56C0` (read whole, `0x5B56C0`–`0x5B5734`) has
  not one immediate in its body, and the only float in `sub_59FD00` is the `2*pi` handed to
  `sub_527720` to price a full sweep. The reserve — a full sweep, a pose change and one shot,
  subtracted BEFORE the divide — is what keeps a patrolling body in the fight, and it is what the
  first attempt at this wiring was missing.
- **`AssaultHexComparator`'s K1 and K2 are ported.** K1 is a grenadier's reach
  (`max(strength/grenade_distance_factor - 1, 1)`); K2 is **damage left at that distance**
  (`R - d*W/damage_fall_off_factor` against `ai_min_damage * R`), not the effective-range test
  `docs/audit/recon-hex-comparators.md` §12–§13 called it.
- **Three `people.txt`/table columns stopped being anonymous**, all four by the same
  literal → index-pair → store-offset walk that pinned `range` at P1-11:
  `+100` = `basic_damage` (weapons AND ammunition — was `[ВЫВ]`, now `[ДИЗ]`);
  cartridge `+136` = `damage_falloff`, stored through `operator>>(float&)` at `[0x681844]`;
  `ai[+416]` = `people.txt`'s `ai_min_damage / 100`, `ai[+420]` = `ai_min_accuracy`.

### Closed at KDR-108 — the patrol in-range gate is LIFTED, and the entry that guarded it

- **A `patrol` body that can already hit from where it stands now re-picks a cell here, as the
  engine's does.** The gate `sub_5B6130` used to be applied to the walking classes as a port
  decision ("this port runs ONE leaf machine"), with the caveat that lifting it needs
  `PatrolEnemyNode`'s state machine. The machine has now been read whole, and the gate is not in
  it — three sites:
  `sub_59FD00` (the pick-a-cell itself, 969 bytes, read whole) contains no `sub_5B6130` call at
  all; `sub_5A13D0` (`thinkPatrol`) calls it directly on the spotting turn, right after
  `|P|thinkPatrol: я увидел врага!` (`0x696124`) and the `sub_596A40(..., 22.0)` broadcast, with
  `state = 1; phase = 2`; `sub_5A00D0` (`thinkAttack`) calls it under
  `|P|thinkAttack: выбираем лучшую точку и идем в нее` (`0x696318`) in the `*(this+12) == 1`
  block, which re-opens EVERY turn. The gate's only caller in the image is still `sub_59D950`,
  the STATIONARY leaf's `thinkBase`, and the fixed branch keeps it. Pinned by
  `logic::ai_turn::tests::a_patrol_body_that_already_covers_the_target_repicks_its_cell_every_turn`
  and `level::scene::tests::an_in_range_patrol_enemy_walks_during_its_own_turn` (red before the
  lift: `reposition_calls == []` / no `walk_start` by the staged body). This was the port-side
  cause of the owner's `h_house` report — five enemy bodies, every one a `patrol` row
  (`ss_p`/`p_p`/`sst_p`), that only TURNED and SHOOTed.
- **What reading `PatrolEnemyNode` showed that is STILL not ported** (the shared-leaf stand-in
  remains, and these are its remaining known gaps, both out of the gate's way):
  the `|P|thinkAttack: подойдем поближе` branch (`0x6963F8`, interrupt `1` — every target
  ignored for want of a line of fire → walk to the first REACHABLE enemy, route truncated to its
  first half by `sub_530FD0`, or a random reachable cell within `6` of the last-seen position),
  and state `6` `thinkPursuit` (`sub_5A1E80`) with its three triggers
  (`|P|thinkPatrol: в меня стреляли` disc radius `3` around the shooter; `мне сообщили` radius
  `1`; `врагов нет - будем преследовать последнего` chasing `+92/+96`). The port feeds interrupt
  `1` to the ASSAULT class only, and the fixed leaf it shares with the patrol has no pursuit
  state — so a patrol body with NO line of fire stands instead of approaching. Untouched here:
  `h_house`'s five all HAVE their line of fire, and `PatrolEnemyNode` as a separate machine is
  milestone-scale.

### Retracted — an earlier claim of this project that was wrong

- **`sub_527930` is a plain `__cdecl`, not the `__usercall` with an `edi` mix-up the P1-11 note
  recorded.** Prologue `55 8bec 83ec2c`, it reads only `[ebp+8]`/`[ebp+0xc]`/`[ebp+0x10]`, its
  exits are bare `ret`, and the call site cleans 24 bytes for two calls. The registers in the
  Hex-Rays signature are fiction. Nothing had to be carried from it anyway (below).
- **`candidate_disc` admitted one ring too few.** `sub_5B47D0` truncates the root into an integer
  BEFORE comparing (`0x5B481F cvttss2si`), so `trunc(sqrt(d2)) <= r`, not `sqrt(d2) <= r`. Every
  cell whose true distance falls in `(r, r+1)` was being dropped — on the `fixed` leaf's disc too,
  since P1-11. Corrected, and pinned in both directions.

### K3 is not reproduced, and that is NOT a divergence — it is unreachable in the ORIGINAL

K3 ("hit chance ≥ `ai[+420]`", `sub_527930`) is **computed** only when the two K2 flags DISAGREE
(`0x5B3470 cmp byte ptr [ebp-1], cl` / `0x5B3473 je 0x5B34C4`) and is **compared** only when they
AGREE (`0x5B3544 cmp bl, cl` / `0x5B3546 je 0x5B3635`), and `bl`/`cl` are reloaded from those very
slots at `0x5B3532`/`0x5B3535`. The two sets are disjoint: on every path reaching `cmp bh, [ebp-6]`
both K3 flags are still the prologue's zero. `sub_527930` runs twice per cell comparison and its
answer is discarded every time — almost certainly a 1.64 bug (the guard reads as if it meant `==`).
**Written here so the next pass does not re-derive it.** Do not "add K3".

### Deliberately absent / knowingly different

- **`sub_527160`, the ladder's early exit, is not reproduced.** `sub_59FD00`'s ladder loop breaks
  out when it answers non-zero (`0x59FDAC`); it is a distance-vs-`damage_falloff` predicate of the
  `sub_527130` family (it loads the cartridge's `+136` at `0x5271FE`) that was not read to its end.
  The consequence is bounded and one-directional: without it the ladder always runs to exhaustion,
  so the reserve can only come out CHEAPER than the engine's — never dearer — and the gap is at
  most the price of one shot.
- **`shot::mp_cost`'s `qty_in_auto_shot > 1` gate is bypassed for the ladder.** `sub_537EF0`
  (`0x537EF0`–`0x537F34`, read whole) divides by `autoshot_mps_factor` with no such gate; the gate
  comes from the weapon TOOLTIP and belongs there. `GameScene::ai_walk_radius` redoes the division
  directly for that one case, with the same `shot::AUTOSHOT_MP_FACTOR` constant.
- **`AssaultHexComparator`'s VEHICLE branch is not reproduced, because it crashes 1.64.**
  `0x5B3557` runs the same shape off `tech.txt`'s `+132`/`+172` and then calls `sub_5B23E0` twice
  with `ecx` explicitly zeroed (`33c9` at `0x5B35F2` and at `0x5B3611`), dereferencing
  `*(int*)0x0C`. So an `AssaultTechEnemyNode` that reaches a reposition takes an access violation
  in the original. **A lead for "the original crashes under wine without obvious cause", NOT a
  diagnosis** — it has not been observed live. `GameScene::ai_assault_armament` answers `None` for
  every vehicle and the `5.0` tail decides.
- **A grenadier's reach is short by the strength modifier.** `sub_527CC0` divides
  `sub_516760 = pool[+11] + pool[+21]`, a base plus a live modifier;
  `PopulationPlacement::strength` carries the base column only, as its own doc already records.

### What the shipped data does to all of this — read this before calling K2 "dead code"

- **[ДОКАЗАНО ДАННЫМИ] 58 of the 61 `ammunition.txt` rows have `damage_falloff 0`.** Only
  `standart_shot` (14), `heavy_shot` (21) and `fiery_shot` (21) — the shotgun shells — are
  non-zero, and `W == 0.0` forces both K2 flags to `1`, i.e. a tie. So **key K2 moves the chosen
  cell for shotgunners and for nobody else** on the shipped corpus.
- **[ДОКАЗАНО ДАННЫМИ] `people.txt` ships NO `ai_*` column at all** (24 columns), so
  `dword_703144` stays zero, `sub_5193A0`'s file branch never runs and every body in the game uses
  the image default: `0x42480000` = `50.0f`, scaled by `[0x6822EC]` = `f32(0.01)` → exactly `0.5`.
  Modelling `ai_min_damage` as a column would model a value no shipped row can supply.
- **[ДОКАЗАНО ДАННЫМИ] `unit_inv.txt` ships no `damage_fall_off_factor` row**, so the image's
  `10.0` (`00 00 20 41` at `0x703F0C`) stands. `UnitInv` recognizes the key — an overlay can set
  it — but defaults instead of erroring, which is the only key of that struct that does.
- **The `8` MP full sweep is a property of the DATA, not of the engine.** `turn_angle_for_1mp 90`
  × `pi/360` = `pi/4`, and `2*pi / (pi/4)` is exactly `8.0` in `f32`. The image's own built-in
  threshold `0x3FC90FDA` is one ULP below `pi/2` and would give `ceil 5`. Nothing is hardcoded;
  `ai_node::tests::a_full_sweep_costs_eight_mp_on_shipped_data_and_five_on_the_images_own_default`
  pins all three numbers.

## Doors — the use gate `sub_566F50` (2026-08-10, B0.2)

Recon note `0x566F50` (+ `0x42B440` for the reader rule). Port:
`logic::doors::use_permission` / `Doors::was_used` / `Doors::mark_used`,
`logic::objects::KEY_ONLY_WISDOM`, `PopulationPlacement::wisdom`, called from
`GameScene::use_object_at_cursor`.

**Implemented, settled by disassembly:**

- the order of decision — already-used set → `usekey` against the body's `key(...)` items →
  `usewisdom` **strictly** below the body's wisdom (`0x567256 cmp eax, esi; jle fail`) → refusal;
- the trap that a missing key still falls through to the wisdom arm, and the reader rule that makes
  that safe: `if (!usekey.empty() && usewisdom == 0) usewisdom = 150` (`0x42BDC7`..`0x42BDD0`,
  read in bytes). 31 shipped placements are key-only because of it and 15 are pickable at an
  authored `50`..`100` (`tests/logic_items.rs::a_shipped_lock_is_either_pickable_at_an_authored_skill_or_key_only`);
- threshold `0` opens with no sound and no message (`0x56725E test esi,esi; je`);
- **the key is spent** — `0x567213` unlinks it from the body, `0x567226` runs its deleting
  destructor. `picklock`, which 25 of the 46 shipped locks want, is consumed like any other key.

**Deliberately absent — do not add these without recon:**

- **the five `str_res` lines go to the log, not to the screen.** `gf_key_used`, `open_success`,
  `gf_need_key`, `gf_no_wisdom`, `open_fail` are printed by `sub_56E350` into the message pane;
  this port has no HUD until M8. Sound events `0x30` (fail) and `0x31` (success), and the key
  item's own use sound (`SndPlayer` slot 5 with the item prototype's `+100`), are not played;
- **a refused use still walks the body over in the original.** The gate's answer changes the
  activity mask (`0x28083` → `0x8083`), and the two differ in exactly one bit, `0x20000`, which
  `sub_5AE860` turns into the `UseActivity` flag that reaches `Entity::Toggle`. Every preamble bit
  is identical. This port has no `UseActivity` and no walk-to-object, so a refusal simply does
  nothing;
- **when the "already used" set is written is UNRESOLVED.** The writer is `sub_57A960` called from
  `sub_56FE80`, a sibling slot of `sub_567E20` on the same class (same `+92` target name, same
  `+120` actor), and nothing in the corpus says which frame calls it. `Doors::mark_used` fires on a
  successful gate pass, because that is the only reading under which the mechanism is
  self-consistent: the key is destroyed on use, so without the memo the second `U` — the one that
  shuts the door again — would refuse a door the body had just unlocked;
- **the wisdom BONUS term is not modelled.** `sub_516C50` is `*(params+32) + *(params+72)`, base
  plus equipment/implant bonus (the strength accessor `sub_516760` has the identical shape).
  `PopulationPlacement::wisdom` carries only `people.txt`'s column, because this port applies no
  bonus to `wisdom` anywhere and a term that is always zero would only look reproduced;
- **the container arm is not here.** `sub_567E20` takes a different branch entirely
  (`sub_56CD00` → mask `0xC083`, `UseActivity` flag `4`) for an object with `storage=`, and that
  branch does not run the gate at all — it has its own skill check with its own message,
  `aui_no_wisdom` (`sub_52BD10` code 4). This port has no container UI.

## Interface — text on screen (2026-08-10, M8.3)

Recon: notes `0x4B9E40` (the `.mlf` reader), `0x4B9580` (the pen), `0x4B9B00` (the orientation
correction). Port: `model::font`, `logic::str_res`, `GameScene::post_message`.
⚠️ `level::text_pass` and `GpuLevel::set_text_font`/`set_text` were **removed by M8.4** — see the
section below; the glyph transport is now `level::ui_pass`, in device pixels rather than in the
virtual 800x600 this section's third bullet still describes.

**Implemented, settled by disassembly and by the shipped files:** the whole `.mlf` layout, the pen
(`x + left`, advance `left + ink + right`), the line advance, the CP1251 byte index, the one-byte
atlas, and `sub_5230E0`'s blank answer for an unknown key (`byte_6820FC` is a zero byte, read out
of the image).

**Deliberately absent — do not add these without recon:**

- **the message pane is this port's own.** The original's is a widget defined in
  `Scripts/interface/*.txt` and drawn by `sub_48DB70`, with its own position, height and fade.
  Nothing of that has been read yet, so `MESSAGE_WINDOW_LINES = 8` (the VISIBLE window only —
  since TD-L04 the `messages` model itself keeps the whole accumulated history),
  `MESSAGE_MARGIN = 8`, white, bottom left, never expiring — all port numbers, all marked as such
  at their definition;
- **word wrap and word spacing.** `sub_4B9F50` draws a paragraph that is ALREADY laid out (lines of
  28 bytes, words of 12) and puts a `0x20` between words itself. Who builds that layout is the
  widget engine, unread. `Font::layout_line` does one line and no wrapping;
- **the blit flag `0x8000` is UNRESOLVED**, and it decides the glyph EDGES. The candidate is
  `DDBLT_KEYSRC`: with a colour key, a pixel whose byte is non-zero draws opaque and only `0` is
  transparent, so the original's glyphs would have hard edges. This port alpha-blends on the byte.
  The two agree at `0` and `255` and differ on the antialiased fringe;
- **`sub_56E350`'s second argument is not modelled.** `sub_566F50` passes `0` for the ordinary
  lines and `1` for `open_fail`; whether that is a colour, a chime or a priority is unread, so the
  port carries no distinction;
- **the interface is drawn in a virtual 800x600 space stretched onto the window.** The original
  runs at 800x600 and has no other mode, so it never faces the question; the stretch is
  non-uniform, because a widget authored at `x = 799` has to stay at the right edge;
- **`.mlff` (`FastFont`, `sub_4F41C0`) is not read at all.** One file ships, `debug.mlff`, and it
  is the debug overlay's face.

⚠️ **A registry defect found while checking this in:** `tools/portmap_gen.py` classifies
`verified` by the symbol's LEAF name, so any symbol whose leaf appears anywhere inside a test
function that calls `gold(...)` is marked `gold`. `model::font::Font::parse` is marked that way and
should read `test` — it is proved by the shipped files, not by executed original bytes. It is not
alone: `level::basis::parse` and `logic::sound::SoundSchemes::parse` already carried the same false
class before this change. Left as found rather than patched, because re-classifying would move
entries across the whole registry and needs its own verification pass.

## Hacking robots (2026-08-10, M8 block 8)

Recon: `docs/audit/m8/recon-hack.md`. Port: `logic::hack`,
`logic::cursor_manager::choose_cursor_manager_in_mode`, `GameScene::toggle_hack_mode` /
`hack_at_cursor` / `hack_body` / `hack_attempt` / `hack_reachable`.

**Implemented and held by executed original bytes** (`oracle/gold/hack_chance.tsv`,
`hack_wisdom_eff.tsv`): the chance formula `sub_527440` with its truncation, its `> 100` branch and
its `* 0.01f`; the effective-wisdom sum `sub_516C50`. **Implemented and held by the disassembler:**
the six gates of `sub_562040` in their own order and with their own `str_res` keys, the NON-strict
wisdom gate (`0x56276B jge`), the strict success test (`chance <= roll` is `sub_56FBF0`'s failure
branch), the flat 10 MP charged on both outcomes (`sub_567AD0` → `sub_518DF0(stats, -10)`), the
irreversible move to side `4`, the `expirience_for_hack` payment, and the hacked robot becoming the
selected unit.

**Deliberately absent — do not add these without recon:**

- **the cursor HINT is not shown.** `sub_562040` builds a tip of type 6 («имя / шанс % / цена / —»)
  under the cursor, including the shown price `(cells - 1) * mp_per_hex + 10` (`0x5625DD`). This
  port has no widget engine yet, so the chance is computed AT THE CLICK instead of at the hover.
  The number is the same — nothing between hover and click can change it — but the player does not
  see it before committing;
- ~~a hack that needs an approach is refused instead of walking there~~ — **СНЯТО 2026-08-29.**
  Подход перенесён: слот 4 (`sub_56DA70`) → `hack::needs_approach`, слот 1 (`sub_5683A0`) →
  `GameScene::start_hack_approach`, а конец ходьбы разбирает `finish_hack_approach` ≙ `sub_570460`
  в состоянии `2`. ⛔ Вместе с этим снято и НЕВЕРНОЕ чтение: `dword_70FFD0[3 * id]` — не размер
  тела, а выход `PathUtilsDetail::PassFieldCalcer`, то есть [`logic::path::Blocker`]. Подход
  пропускается ровно тогда, когда цель уже вплотную (`cost == 1`), и размер робота ни при чём.
  Прежняя запись «нужен лишь четырём робо-строкам из 22» была следствием той ошибки;
- **поворота к цели перед взломом всё ещё нет.** У оригинала за подходом идёт состояние `3`: слот 5
  (`sub_56DBF0`) спрашивает, надо ли повернуться, слот 3 (`sub_5687D0`) строит `RotateActivity`.
  Механизм общий для всех менеджеров действий, поэтому подключать его надо сразу всем, а не одному
  взлому — отдельная задача;
- **своей позы у взлома нет — и у оригинала тоже.** Слот 2 `EntityHackManager` (активность самого
  действия) это `sub_4ED350`, то есть `return 0`. Видимое движение при взломе — только подход и
  (когда появится) поворот;
- **gate 4 is this port's own `AccessibilityCalcer`, not `sub_52CBC0`.** That function builds a
  visitor on the stack and its rule was never read; `PassField::accessible` (`sub_530530`) is the
  same subsystem answering the same question, and it is what runs;
- **the level-up half of `sub_514190` is not reproduced.** The experience is added to a live pool
  (`PopulationPlacement::experience`); the level recompute (`sub_52B570`), event `0x32` and
  `sub_558BF0(25, …)` need a character level this port does not model;
- **entity events `0x30`/`0x31` are logged, not played.** Which sound or animation they name is
  unread (recon §8.5). ⚠️ `0x31` is also the door mechanic's "the lock opened" cue — the collision
  is real, both go through the same dispatcher;
- **the `HackVehicleMgr` panel is not built.** Measured: 3080 of its 3320 bytes are a generic
  39-slot widget. It is the "my hacked bots" row of the HUD and belongs to the widget engine.

**Two port-side notes that are not the original's fault:**

- **`H` was the medikit and is now the hack mode.** The medikit key was this port's own invention
  (M11-fix), while `H` is the ORIGINAL's own binding (`pol/locale.txt`, `str_res.txt::gs_tip_special`
  «Взломать (Заж. H)»); a port-authored key does not keep a letter the original had already spent.
  The medikit moved to `K`;
- **the door gate still compares the BASE wisdom only.** `sub_566F50` and `sub_562040` read the same
  `sub_516C50`, and this task made its second term (the implant bonus) real for the hack path.
  Changing what `logic::doors` compares is a behaviour change to a shipped, tested mechanic and was
  left to a task that can measure it.

## Interface — the drawing half of the widget engine (2026-08-11, M8.4)

Recon: `docs/audit/m8/recon-widget-engine.md` (both passes), `docs/audit/m8/recon-screens.md`,
`docs/audit/m8/recon-hidden-movement-screen.md` §3.1. Port: `level::ui`, `level::ui_pass`,
`logic::screens`, `model::font_mgr`, `GameScene::interface_overlay`, `GpuLevel::set_ui`.

**Implemented, settled by disassembly or by the shipped files:**

- **the anchor `link` in full** (`Dialog::ApplyAnchors` slot 40, `sub_45CC10`): the delta against
  the last applied size (seeded 640x480 by `sub_45C8F0` @ `0x45C9AD`), the early return on a zero
  delta, the EMPTY `left_top` branch (`add eax,-2; cmp eax,3; ja default`), `SetPos` relative vs
  `MoveTo` absolute, the signed `/2` that truncates toward zero (`cdq; sub; sar 1`, **not** `>>1`),
  and the screen's own region stretched to `(0, 0, W, H)`;
- **absolute device pixels, no virtual canvas anywhere.** The 800x600 `text_pass.rs` used to
  assume never existed — see the refutation below;
- ⭐ **the colour key is CYAN**, disassembled at `0x4BC7EA..0x4BC82F` inside `SurfaceMgr::Load`
  (`sub_4BC680`): `GetPixelFormat` on the primary surface, then
  `dwBBitMask | dwGBitMask` (red left out) installed with `SetColorKey(DDCKEY_SRCBLT)`. Confirmed
  independently by the art: 300 of the 774 shipped 24-bit interface `.tga` files are more than 15%
  the byte triple `FF FF 00`, which is TGA's B,G,R order for R=0, G=255, B=255;
- the eleven states of `Screens::show` (`sub_4816D0`) and the file each names;
- `Static::SetState`'s bound check (`sub_4BC060`), the clip intersection of `sub_4BAE00`, the
  paragraph walk of `sub_4B9F50` including both of its vertical guards, and the glyph blit of
  `sub_4B9580` with its destination and source clipped by the same amounts.

**Deliberately absent — do not add these without recon:**

- **there is no screen STACK.** `sub_4816D0` itself keeps none: it activates one named child of
  `GameScreen` and nothing else. Whether something above it does is UNRESOLVED and recon said so
  (`recon-screens.md` §6): the transport is event `0xE` through `sub_50F660`, and its receiver —
  `BaseForm` plus `GameFormImp`/`InventoryFormImp3`/`ShopFormImp`/`HMForm`/`PanicForm` — was never
  read. `logic::screens::Screens` therefore holds ONE current state. If the receiver turns out to
  be a LIFO, that type is where it goes;
- **`Widget::SetVisible` moves the flag and nothing else.** The original also drops both focuses
  through the screen (`parent->vt[31]`); this port has no `WidgetFocus` yet — input still runs
  through `logic::cursor_manager` — so there is nothing to drop;
- **the text colour is taken as OPAQUE.** `sub_48D3B0`/`sub_48D700` put `text_color` into the four
  vertices' diffuse with an **alpha of zero**. Honouring that would make every string in the game
  invisible, so the original's blend state plainly does not read it; the port writes alpha 1;
- ✅ **the message pane, the live widgets and the HUD's input are DONE — see the M8 block 4 section
  below.** The three bullets that used to stand here (a top-left pane of this port's own, no widget
  driven by live data, no input reaching a widget) are closed and have been removed rather than
  left to mislead;
- **`slider`, the button STATES and the caret are not drawn.** `sub_48B910`/`sub_48B0E0` were never
  disassembled, and no `GameScreen.txt` row is one; a `button` draws its `Normal` picture because
  that is what its constructor selects;
- **`.bik` states are skipped, not played.** `GameScreen.txt`'s `journal` widget genuinely lists
  `binks-kdr/sign.bik` as state 2. `level::ui::screen_assets` filters it out rather than letting
  the texture-extension fallback quietly substitute the unrelated `sign.tga` beside it;
- **the tooltip is resolved and never shown.** `Screen::resolve_tips` runs at load (`sub_48C2B0`),
  but who displays the string, after what delay and in what frame (`MenuMgr::ic_Tip`) is unread.

**Refuted — a claim this port itself used to make:**

- 🔴 **`level/text_pass.rs`'s "the interface is authored for 800x600" was WRONG**, and with it
  `VIRTUAL_WIDTH`/`VIRTUAL_HEIGHT`. There is no virtual canvas in the image at all: a linear pass
  over all 10041 decompiled functions for `/ 800.0`, `/ 600.0`, `/ 640.0` and `/ 480.0` finds
  **zero** hits. The authored base is 640x480 and it is a `Dialog` field, not a resolution; a
  bigger screen is served by the `link` anchor and by nothing else. The module has been deleted and
  its work folded into `level::ui_pass`, which is in device pixels throughout.


## M8 block 4 — the HUD shows the world, and the keyboard is the original's

_Added 2026-08-11. `level::hud::Hud` is `GameScreen` (`sub_461C70`) with its three nested panels;
`GameScene::hud_state` fills it every frame; `GameScene::handle_hud_click` dispatches clicks
through `sub_4657B0`/`sub_56DEE0`._

### What is faithful and measured

* The four body silhouettes, the three status lamps, the fourteen toggles, the three enable/grey
  states, the weapon icon, the ammunition caption, the three shot prices and their green/red rule,
  and both person-monitor number pairs all move with the game — every one through the original's
  own setter, and the thresholds/colours are disassembled (`hud.rs`'s module doc).
* ⭐ **The interface pass no longer double-encodes gamma.** `level::ui_pass` uploaded every picture
  as `Rgba8Unorm` while `GameScene::render` hands it the SURFACE format, which is sRGB — so
  already-encoded bytes were declared linear and encoded again. Measured on
  `GameScreen/metal.tga` under `weapon_icon`: source `(100,41,71)` used to reach the frame as
  `(168,112,144)`, exactly `1.055·c^(1/2.4) − 0.055`. The textures are `Rgba8UnormSrgb` against an
  sRGB target now and the round trip is byte-exact on every sample; the per-quad tint is
  sRGB-decoded in `ui.wgsl` for the same reason (a glyph writes `text_color` straight out).
  The colour key is unaffected — cyan is `0x00`/`0xFF` per channel and both are fixed points of the
  transfer curve, verified by counting zero pure-cyan pixels in the capture.

### Divergences this block ADDS or keeps

* **The status mask is always zero.** `sub_516DF0(person, {2,4,6})` reads three effect timers
  (shock, electric, flame) that this port models nowhere — `logic::damage` routes exactly those two
  types into `DamageOutcome::UnmodelledPool`. The three lamps are wired to the right question and
  have no answer yet.
* **The four body parts move together**, because `sub_526B50` — the only writer this port has for
  `pool+23..+27` — steps all five slots by the same amount. Whether the original has a per-zone
  writer as well is UNRESOLVED.
* **Nested `Dialog` placement is the port's reading.** `PersonMonitor`/`MessageWindow` are moved as
  a UNIT by the corner rule their own rows carry, because WHEN the original calls slot 40 on a
  nested dialog was never read (`recon-widget-engine.md` §B.6 finds only two callers, both
  top-level screen constructors).
* **`weapon_icon` keeps its authored region and the picture is centred at draw time**, where
  `sub_466B30` shrinks the region itself. Same pixels; the region survives a resize.
* **The portrait, the heartbeat and the four monitor overlays are hidden.** `icon` needs
  `pictures/interface/portraits/`, and `heartbeat` is a five-state Bink video.
* **A click is delivered as PRESS and then CLICK in one gesture**, because a winit
  button-down is all `GameScene` sees; the original raises the two separately.
* **The five in-game screens are FRAMES.** They are built, anchored, hit-tested, drawn, opened by
  `Screens::show` (`sub_4816D0`) and closed by `Esc`/`back`/`ok`/`power`; nothing fills their slots
  or their text. `JournalScreen`'s three tabs switch which sheet draws and nothing more.
* **The world is NOT stopped under an open screen.** The original calls `sub_522510(0)` before
  every `sub_4816D0`; this port keeps ticking and only refuses input.

### Hotkeys: what moved, and what is still this port's own

The bindings are `sub_56A420`'s, cross-checked against the Russian tips in `str_res.txt`
(`docs/audit/m8/recon-screens.md` §5.3). The camera moved onto the ARROWS and `PageUp`/`PageDown`,
which is also the original's — `WASDQE` had to go because `W`, `S` and `E` are the original's
"stand up", "crouch" and "reload".

Additions of this port that survive, each because the original's own route does not exist here:

| key | what | why it is not the original's |
|---|---|---|
| `F` | camera reset | M2's, moved off `R` (the original's run toggle) |
| `G` | debug hex overlay, and the `swap` cursor modifier while held | a debug view the original has no key for |
| `T` | free-look ⇄ tactical cursor | the original has no free-look mode |
| `P` | `-possess-any` | debug |
| `K` | medikit on the selected body | an inventory-screen action in the original |
| `V` | throw a grenade at the cursor | the original starts a throw from the panel through `GrenadeThrowManager`'s aiming cursor, which this port has no model of. **The one deliberate "add rather than replace"**, and it is recorded here rather than left silent |
| `Z` | подобрать предмет с земли под ногами выбранного бойца (M8 блок 3, `GameScene::pick_up_from_ground`) | у оригинала это перетаскивание из слота `S_GROUND` экрана инвентаря, а экрана у порта нет. Буква произвольна: мнемоничные заняты, а `U` («use») снята НАМЕРЕННО — Alt-клик уже разрешает `CursorManager::Use`, и возвращать её значило бы отменять решение соседней строки этой же таблицы |

Removed outright, because the original's own route now works: `X` (the shot — Ctrl-click resolves
`CursorManager::Attack`), `U` (use — Alt-click resolves `CursorManager::Use`), the bare
`WASDQE`/`Tab` camera and scroller keys, и `Shift`+`1`..`8` (уход через `exit_N` — снят
2026-08-16, когда конец хода на стыке стал настоящей дорогой к переходу; см. запись M5.4 выше).

Not reproduced at all: `F5`/`F9` (no save/load), `Num+`/`Num−` (nothing off-screen to scroll to),
`Y` («Вид из глаз» — recon found NO keyboard array entry for it anywhere in the image, §11.3),
`Tab` held (`sub_547CC0(1, …)`, a second overlay nobody identified), and the `alternate-sit-key`
config flag (`scripts/version.txt` does not ship, so the default column is the only one that runs).

## M8 block 9 — the hidden-movement curtain

Recon: `docs/audit/m8/recon-hidden-movement-screen.md`. Code:
`crates/kdgame/src/logic/hidden_movement_screen.rs`.

What is reproduced exactly: the `Clear(dwColor = 0)` that opens slot 15 (`sub_474CC0`), so the
frame really is black under the backdrop; the clipping wrapper's arithmetic
(`x2 = (int)(full_width * f + x1)`, `sub_475000`); the backdrop draw
(`rand() % half [+ half]`, `sub_474D10`) over the shipped twelve pictures with `half = 6`,
including the padding defect that puts two ENEMY backdrops in the "civilian" half; the three-second
re-assert of `HMForm::tick`; and the fact that `sub_550490` ignores its argument and always enters
`GameForm`.

Divergences:

* **`HMForm`'s `+0xC` byte is `true` here and UNINITIALISED in the original.** All three inline
  constructors (`0x54FDD0`, `0x5511D0`, `0x550B40`) write exactly vptr / `next_time = 0` /
  `period = 3.0f` over an `operator new(0x10)`, and `sub_54F740` then reads `[ecx+0xC]` every three
  seconds to decide whether the curtain stays up. Nothing writes it, ever. Reproducing heap garbage
  would be reproducing a coin flip, so the port uses a `bool` seeded `true` — the value that makes
  the curtain behave as the game plainly intends.
* **Which three sound groups the curtain silences is ASSUMED, not proven** (2026-08-12; supersedes
  the older "no sound is muted / semantics UNRESOLVED" entry, which is now only half true).
  Proven: `sub_522520(on)` calls `ISound` slot 13 with `(id, on == 0)` for ids `3`, `5`, `2`, so the
  second argument is "silence it". Proven: inside `muffle.dll` slot 13 (`0x10016F10`) indexes a
  **7**-slot group array by that id (`0x1001AEE2`), and the array is one root plus six children
  (`mov ebx, 6` @ `0x10019CB9`); nothing else in the DLL indexes it, so no slot has a name there.
  **Assumed**: root = 0 and categories = 1..6 in the `.seng` lexer's own token order
  (`theme` `effect` `speech` `menu` `ambient` `debug`), which makes `3`, `5`, `2` mean
  **speech, ambient, effect**. `muffle::group_index` carries the assumption in its own doc.
  If it is wrong, the curtain silences the wrong three of six groups — audible, not structural.
  Settling it needs a live capture of the original, not more static reading.
* **`byte_70BC94` is now modelled** (`logic::screens::Gates::world_render`) but nothing in this port
  SKIPS the 3-D frame on it yet: the port draws the curtain over the world instead of suppressing
  the world pass, which is what `hm 0` mode looks like in the original.
* **The curtain is raised by the TURN RING, not by a side player.** The original gives every
  `ComputerPlayer`/`EnemyPlayer`/`CivilianPlayer` a second vtable whose slot 1 (`sub_5574D0`)
  receives `{side, phase}` and calls `FormMgr::enter_hm` when the side is its own; this port has one
  listener on `TurnEvent::Started` in `GameScene::pump_turn_ring` instead of one per seat. Same two
  cases, one dispatch point.
* ~~**`FormMgr::enter_panic` (`sub_550B40`) is not ported.**~~ ⭐ **Ported 2026-08-13 (блок F-b), и
  ДВА утверждения этого пункта были неверны.** (1) `PanicScreen.txt` шипнут — он лежит в стоковом
  оверлее `datavz/Scripts/Interface/PanicScreen.txt` (один текстовый виджет `PANIC`, шрифт
  `biggest`, белый, по центру), и порт грузит его как один из девяти внутриигровых экранов
  наравне с остальными; проверено `in_game_screens.contains_key("PanicScreen")` на настоящем
  `h_house`. (2) «У порта нет паники на уровне формы, откуда её поднять» — поднимает её
  `GameScene::roll_panic`: сперва `PanicPlayer::assign` (`sub_5AD060`), и если у состояния есть
  поведение — `sub_550B40`.
* ~~⛔ **У экрана паники в порту ДВЕ двери, а у оригинала одна (задача `R5.6`, запись `R5f`).**~~
  ⭐ **Снято КДР-35, 2026-09-09 (решение владельца «делаем как в оригинале»).** Дверь «по
  попаданию» (`GameScene::roll_panic`, «Блок F-b») удалена целиком — оригинал оценивает панику
  ТОЛЬКО в начале хода: `sub_5AD060` из гейта узла (`AiSide::panic_gate`, через новую оценку
  `AiWorld::refresh_panic` ≙ первую половину `sub_5AD200`) и из обхода хода игрока
  (`GameScene::visit_player_turn_walk`). Одновременно ДВА исправления устройства, доказанных
  дизассемблером и словом владельца: (1) `sub_550B40` — НЕ экран, а СТРОКА в ленту сообщений:
  строит «<имя> <сообщение>» по ключам `aiu_shock_panic`/`aiu_usual_panic`/`aiu_berserk_panic`
  (`str_res.txt`: «%s в шоке»/«%s в панике»/«%s в ярости», формат `sub_492000`, лента — синглтон
  `dword_70D7B8` через `sub_4828D0`); экрана этот вызов не поднимает ни для какой стороны. (2)
  forced-shock флаг `+36` (`sub_59C6C0` ставит, `sub_5834E0` читает первой веткой) смоделирован
  на селекторе честно (`PanicSelector::force_shock`/`take_forced_shock`) и съедается первой
  после него оценкой. `PanicScreen.txt` грузится портом из стокового оверлея `datavz` как один
  из девяти экранов, но ни один путь его больше не открывает — в КДР-поставке его нет.
* ⭐ **У оригинала `PanicPlayerImp` ОДИН на всю игру, у порта их `N + 1`.** Одна копия на каждый
  `AiSide` (вызывающие первого рода — узлы ИИ, `sub_5AD060` как гейт хода) плюс одна на
  `GameScene` (вызывающий второго рода — обход хода игрока `visit_player_turn_walk`). Причина
  чисто структурная: `AiSide` не держит ссылки на сцену. Пока `AiWorld::panic_reaction_playing`
  отвечает `false`, обе копии назначаются и освобождаются внутри одного кадра и делить им нечего;
  это перестанет быть верным ровно тогда, когда появится реакция, живущая дольше кадра.
* **The `hm` console command has no console.** `byte_70D3CA` is reproduced as
  `FormMgr::set_bar_only` and reached through `GameScene::debug_set_hidden_movement_bar_only`.
* **`Esc` cannot take the curtain down.** Nothing in the original can either — the guard is in
  `GameScene::on_event` so this port's own screen-closing key does not undo the engine's decision
  to hide the turn.
* **Event `0xE` is not broadcast.** `enter_hm` posts payload `3` and `enter_game` payload `1`
  through `sub_50F660`; this port has no event bus and no reader for them (the same gap
  `crate::logic::screens`' module doc records for the screen stack).

## M8 camera block, second pass (2026-08-12) — the focus, the flight, the pivot and the aspect

Closes the five live-run defects of 2026-08-11 (`HANDOFF.md` section A). What follows is what the
port does DIFFERENTLY, and why; what it reproduces faithfully is in `docs/history/`.

### The aspect is derived from the frame, and that is the ONLY way widescreen can work

The original hardwires its horizontal projection scale:

```asm
0x4B107D  c7463c0000403f   mov dword ptr [esi + 0x3c], 0x3f400000   ; 0.75 = 1/(4:3)
0x4B171C  mulss xmm1, [edi + 0x3c]                                  ; m00 = cot(fov/2) * 0.75
```

That constant does not depend on the render target, because in 2002 the engine only ever enumerated
4:3 modes — on such a mode `0.75` IS the geometrically correct value and carries no extra
information. Reproducing it literally on a 16:9 frame would stretch the picture horizontally;
reproducing it with black bars would throw away the frame the player asked for. So
`Camera::projection_matrix` holds the original's vertical 60° (`[esi+0x38] = 0x3F860A92 = π/3`,
faithful) and derives the horizontal field from the frame: a wide frame shows MORE at the sides,
nothing is squashed, and modern resolutions work.

⚠️ **It never shows LESS than the original, though.** Below 4:3 a vertical-FOV-preserving derivation
would start cropping the sides the original showed, so under that ratio the HORIZONTAL field is
pinned at the original's own 75.18° and the vertical one opens instead
(`Camera::vertical_fov_for_aspect`, and `Camera::cursor_ray` unprojects through the same field so a
click still lands on the pixel it was on).

This entry supersedes the recon note's «это осознанное расхождение, но его надо записать» — it is
recorded here as a consequence of supporting widescreen at all, not as debt.

### The focus angle IS reproduced — this fixes «тупой зум», it does not diverge

`sub_4939E0` is ported whole into `logic::camera_focus`: sixteen candidate camera positions on a
45° cone above the target (`[0x689A30]`), 22.5° apart, each scored by clearance × alignment, the
scores smoothed circularly and the best taken. Divergences inside it:

* **One collision world, not two.** The original measures clearance with the level object's own
  trace (vtable slot 52) AND a second walker `sub_433960` that advances `0.01` at a time until it
  clears a `0.75` segment. This port measures with the one trace it has
  (`logic::world_trace::WorldTrace`, the same one the cursor picker uses). Measured on `h_sandbox`
  the port's own trace does discriminate — five of sixteen candidates unobstructed, the rest between
  1.23 and 5.41 units — so the search chooses, it does not tie and fall through.
* **A camera exactly above its target keeps azimuth zero.** The original rolls dice there
  (`sub_494300`'s `|dir| < 1e-4` loop calls `sub_4FAB30`); a random camera is not something a port
  that is deterministic everywhere else should acquire.
* **The elevation constant is one ULP below `(float)(π/4)`** (`0x3F490FDA` against `0x3F490FDB`) and
  is kept as the image's bits, matching the same one-ULP-low π/2 (`0x3FC90FDA`) the project already
  found. Nothing "corrects" it to `FRAC_PI_4`.

### The flight duration is the original's, the CURVE is not

`Camera::fly_to`/`advance_flight` interpolate position linearly and yaw along the short arc, over
the original's own proven durations (0.2 s `LookAt`, 0.5 s follow, 1.0 s person-camera exit).

⚠️ The original almost certainly EASES instead: `sub_4C65B0` writes the camera's current pose into a
keyframe track at `t = -0.1` (`0xBDCCCCCD`) and appends a holding key at `last + 1.0`, which is how
a spline's end segments get padded. Its evaluator is not read (recon note on `0x4C65B0`, status
`partial`), and inventing an easing curve would be inventing behaviour.

Additionally: **manual camera control cancels a flight in progress.** The original clears the
cameraman's queue on every new `LookAt` (`sub_523EA0`) but was not read on the manual path; a camera
that snapped back a frame after `WASDQE` would be unusable, so `look`/`zoom`/`update` cancel.

### The orbit pivot is measured, not read from `sub_4C56C0`

`sub_4C56C0` (974 bytes) is read only as far as its header; that it intersects the view ray with the
level is inferred from the fields it writes (`cam+260`, `cam+272`). This port measures the distance
along the view with its own trace (`GameScene::distance_to_view_target`) and feeds it to
`Camera::aim_orbit_at`, clamped to the proven `[7, 40]`. A view that hits nothing leaves the orbit
distance alone rather than inventing a pivot.

### The level clamp bounds the right point, from a different box

`Camera::clamp_to_level` bounds `eye + forward * 15.0` — the point the original bounds
(`sub_4C5C40`), not the eye. Two differences:

* **The box comes from the parsed grid's hex centres**, not from the level object's integer grid
  dimensions (`dword_70FC4C+4`/`+8`); half a hex of slack sits far below the 15-unit probe.
* **The original multiplies the Y size by a `sin(...)` whose argument Hex-Rays lost.** The hex
  grid's own 0.866 shear is the obvious candidate and is NOT proven, so it is not applied.
* The original pushes the camera back through `sub_4C5A90`; the port clamps the position directly,
  which cannot overshoot.

### The opening camera move is a HYPOTHESIS, and the entry selection is not invented

**Where the original puts the camera on entering a level is UNRESOLVED.** Ruled out by recon
(`docs/audit/m8/recon-camera.md` §7.1): `left`/`top` in `levels.txt` (zero on all 39 levels),
`Scripts/camera.txt`, `sub_4B0FD0`, `sub_4C5540`. The recon's own most-likely hypothesis — no start
pose at all, just a `LookAt(squad, 0.2)` right after the squad is placed — is what this port does,
once, on the first frame that has a squad (`GameScene::squad_introduced`).

**Whether the original enters a level with the squad already SELECTED is also UNRESOLVED**, so the
port does not invent a selection. `Space` instead falls back to the squad's anchor body when nothing
is selected (`GameScene::focus_subject_position`), which fixes the dead key without claiming
anything about the original's selection state.

## M8 camera block, third pass (2026-08-12) — the rest of the layer

Closes the four items the second pass listed as "not done": the flight was too fast, there was no
orbit, the original's input was not ported, and there was no camera reaction to a shown activity.

### Three recon findings that CORRECT this project's own notes

1. **The flight interpolation is LINEAR, not a spline.** The second pass guessed a spline from the
   `t = -0.1` key and the trailing hold key. Wrong: `sub_440100` (position, 16-byte records) is a
   binary search plus `p0*(1-t) + p1*t`, and `sub_440010` (rotation, 20-byte records) hands the same
   fraction to `sub_4B0B70`. That guess is retracted.
2. ⭐ **`MoveTo`'s `seconds` is a KEYFRAME TIME, not a duration.** The track's clock starts at
   `-0.1` (`0x4C6A29 mov dword ptr [edi+0x104], 0xbdcccccd`), the departure pose is keyed there
   (`0x4C66C2`), and the tick advances by real `dt` until the last key (`0x4C6CFC addss xmm0,
   [edi+0x104]`, `0x4C6D1A comiss`). So a `LookAt(point, 0.2)` flies for **0.3 s**, a follow for
   0.6, a person-camera exit for 1.1. The port was 50% fast, which is what the user reported.
3. **`PoL::CamFollowAct` is NOT the tactical camera following a walking body.** `sub_633E20` is a
   `.act` SCRIPT command (its target may be an entity, a named point or a body; it stamps its own
   completion time), and this port has no script runtime. What the tactical camera really does is
   `sub_5B8B80`: **one** `LookAt(entity, 0.2)` when a shown activity begins, latched by `this[9]` so
   it never repeats, then a 1-second hold. Recon §7.6 said otherwise and is corrected.

### The camera keys were never unknown — they are arithmetic

Recon §7.3 left the scan codes UNRESOLVED. They are offsets into the held-key array `byte_70DC88[256]`
that `sub_56A420` indexes by DirectInput code: `byte_70DD50` is `+0xC8` = `DIK_UP`, and the rest
follow (`0xC9` PageUp, `0xCB` Left, `0xCD` Right, `0xD0` Down, `0xD1` PageDown, `0x2A`/`0x36`
LShift/RShift). Six consecutive globals landing on six consecutive arrow-block codes settles it.

### Divergences this pass ADDS

* **Which mouse button is which is a GUESS.** `dword_70DA68` (orbit), `dword_70DA5C` (its zoom-drag
  partner) and `dword_70DA74` (scene drag) are not identified in the image. The SHAPE is known —
  one orbits, that one plus a second drags the zoom, a third drags the scene — and this port maps
  them to right, left+right and middle, the only assignment compatible with the left button already
  being the tactical click.
* **`game.camera_speed` is not read from a config.** Its default (`flt_6F1008` = `1.0` at
  `0x6F1008`) is used, because the shipped `system.cfg` is 47 bytes holding `system.video.gamma`
  alone and the key goes through a different accessor (`sub_48F3F0`) with no shipped value.
  `Shift`+wheel scales it, standing in for the original's options slider
  (`Scripts/interface/System.txt:6`), and is clamped to `[0.05, 20]` — a port-only guard.
* **`-freelook` keeps this port's fly-around.** It is a debug mode the original has no equivalent
  of; giving it the original's ground-locked panning would remove the only way to inspect geometry
  from an arbitrary angle.
* **The mouse's `1/30` normalizer is reproduced as-is.** `sub_402CF0` multiplies every mouse path by
  `0.033333335` rather than by `dt`. That is correct for a per-frame delta and is kept; the WHEEL's
  `dt` is not (see the second pass's entry).

## M8 (A) — the view from a soldier (2026-08-12)

Ported and wired: the HUD's `eyes` button toggles camera mode `2`, the eye rides the selected body's
`view_bone`, and the body the camera is inside is not drawn (`sub_445B70`). What is NOT the
original's:

* **Which axis of the bone is "forward" is this port's reading.** `sub_4B84E0` builds a 3x3 out of
  the bone basis, converts it to Euler angles (`sub_4B09C0`) and negates the first; which of its
  rows becomes forward was not resolved. This port takes the bone's local `+Y`, the engine's own
  world-forward convention. **Measured** on `h_sandbox` (`examples/hud`, `KDR_HUD_EYES=1`): the eye
  lands `1.50` above the body's feet and the yaw is within `3.5°` of the body's stored facing — a
  wrong axis would miss by 90° or 180°. Agreement is not proof that the original picks the same
  row, so it stays here.
* **The pose is ONE FRAME old.** `SkinPass::update` runs inside `GpuLevel::render`, and the camera is
  rebuilt before it, so the eye sits on the previous frame's bone. Re-sampling the clip a second
  time to get today's would put the eye on a pose the body is not drawn in.
* ~~**The mode is look-only.**~~ ⭐ **Снято 2026-08-13 (блок F-c): мышь в режиме `2` работает.**
  Обе функции прочитаны дизассемблером целиком: `sub_4B8410` (наклон, поле `+0x10C`) зажимает
  сумму в **ровно ±81.0°** (иммедиаты `0x3FB4F4AA`/`0xBFB4F4AA` и PE `0x68A370`/`0x68A374`);
  `sub_4B8460` (поворот, поле `+0x110`) пределов не имеет вовсе, только `fmod` на PE `0x6849F8` =
  `6.2831854820251465` — это `float`-овое `2π`, расширенное до `double`, а НЕ точное `TAU`. Вход
  ([ДИЗ] `0x40320E–0x4032F5`) — уже нормализованная дельта `camera_speed * пиксели / сторона
  экрана`, без `dt`, без `1/30` и без сглаживания, и только пока зажата правая кнопка при
  отпущенных левой и средней. Осталось три отличия, все названы ниже.
* ⚠️ **Чувствительность мыши в режиме `2` зависит от размера окна — и это ВОСПРОИЗВЕДЕНО, а не
  починено.** Оригинал делит на ширину и высоту окна, поэтому проход мышью на всю ось даёт ровно
  `1.0` рад = `57.30°` при любом разрешении, и на широком экране камера крутится медленнее по
  горизонтали. Постоянная чувствительность была бы расхождением; здесь его нет.
* ⚠️ **[ВЫВ], НЕ прочитано дизассемблером: как углы стратегии складываются с позой кости.**
  `sub_4B84E0` собирает ориентацию кватернионами — `q_yaw` вокруг **−Z**, `q_pitch` вокруг **+X**
  (это чтение, а не исполнение). В эйлеровых углах порта это обычное сложение, и знак вертикали
  (мышь вниз поднимает взгляд) проверять глазами; при инверсии менять знак `dy` НА СТОРОНЕ ВВОДА
  (`GameScene::drive_person_camera_input`), а не формулу `clamp`.
* **Итоговый наклон зажат в `±(π/2 − 0.001)` — цена представления, а не правило оригинала.** Тот
  держит ориентацию кватернионом, которому наклон за 90° ничем не мешает; поза этого порта — пара
  эйлеровых углов, и наклон за `±90°` вывернул бы поворот наизнанку. Сама рамка стратегии (`±81°`)
  применена там, где она у оригинала, — в `Camera::add_person_pitch`.
* **Where the free camera returns to is this port's choice.** The original keeps its pre-mode state
  inside the strategy object it destroys (`sub_4942B0`); this port has no such object, so it
  remembers the pose the camera had when the mode was entered and flies back to it over the
  original's own `1.0 + 0.1` seconds.
* **The near clip does not change.** The strategy has its own `0.1` against the free camera's `1.0`;
  this port's free camera already runs at `0.1`, so entering the mode changes nothing. That is a
  pre-existing divergence of the free camera, not of this mode.
* **The mode ends by itself only when the body leaves the population.** A missing bone matrix for a
  frame leaves the pose alone: the original checks the bone ONCE, at attach (`sub_4B7C10`'s
  `sub_444E70` gate), and an earlier revision of this port that detached on any missing matrix
  dropped the mode before it drew its first frame.

## M8/B3 — экраны инвентаря и торговли (`logic/slot_view.rs`, `slot_drag.rs`)

Собрано 2026-08-12/13; разбор — `docs/history/2026-08-12-m8-slots-screen.md` и четыре отчёта
`docs/audit/m8/recon-{drag-begin,drop-tail,item-view,trade-sheet}.md`. Здесь только осознанные
отличия; закрытые дефекты живут в истории.

### ✅ Раскладка предметов переживает кадр (блок A, 2026-08-13) — и что в ней осталось недоказанным

Прежняя редакция этого пункта («порт не хранит ячейку предмета, чинится хранением `(cell_x,
cell_y)` рядом с предметом») была неверна в РЕЦЕПТЕ. Разведка показала, что **координаты ячейки
нет и в модели предмета оригинала**: модель (`sub_520630`/`sub_516F50`/`sub_51F670`) знает только
группу и номер слота, а координата живёт в объекте вида, по `+8`/`+0x0C` ([ДИЗ]
`0x48436C–0x48437C`), и умирает вместе с экраном.

Сделано соответственно: `logic::slot_view::CellMemory` — карта `(группа, слот) → ячейка`, живущая
у `GameScene` (`inventory_cells`, `trade_cells`), а не у предмета. `SlotLayout::build_with_memory`
кладёт запомненные предметы в их ячейки ДО first-fit'а, `drop_into` возвращает ячейку сброса
(`DropOutcome::{Placed,Merged,Swapped}::cell`), `open_screen` обнуляет память.

Что здесь **воспроизведено буквально, а не «починено»**: **ручное выравнивание не переживает
закрытие экрана.** `SlotStrategy::Fill` при открытии раскладывает заново четырьмя проходами по
типам, и порт делает то же самое. Это не дефект порта.

⚠️ **Тела `sub_5B2190` (порядок четырёх проходов `Fill`) и `sub_486600` (укладка в заданную
ячейку) дизассемблером НЕ прочитаны.** Прочитан вход в `sub_486600` ([ДИЗ] `0x484E00–0x484E42`:
при ненулевой желаемой позиции — `jmp`, скана нет) и порядок проходов `Fill`. Порт воспроизводит
КОНТРАКТ обеих функций, а не их текст; расхождение в деталях внутри них было бы незаметно и гейту,
и оракулу.

⚠️ **Поведение сброса, для которого запомненная ячейка больше не годится** (сетка изменилась,
предмет вырос, ячейку занял сосед), у оригинала не измерено. Порт откатывается на first-fit и
память не чистит. Решение порта.

⚠️ `CellMemory::rebased` — **чистая портовая сантехника, адреса у неё нет.** `TradeScreen` в этом
порте собирает раскладку двумя вызовами `build_with_memory` и склеивает группы, перенумеровывая
их; `rebased` переводит номера между склеенной и локальной нумерацией. У оригинала такой склейки
нет вовсе.

⚠️ Отдельно неизвестно, как ведёт себя «Власть закона / Код доступа: Рай» именно этой сборки —
пользователь помнит ручное выравнивание по оригиналу, но не по 1.64. Сверять на оригинале.

### Что воспроизведено буквально, включая неудобное

* **Отказ при сбросе не откатывается.** Предмет остаётся на курсоре, а прежнее место уже
  освобождено — так делает `sub_5B1530`, вернув `0`; обработчика этого нуля нет ни у кого.
* **Установленный имплант не вынимается молча** — `sub_5B1020` (`0x5B1048: xor al,al; ret 4`),
  без сообщения и без звука.
* **`BodySlotStrategy` получает `SlotId = 8`, а не 2** (`0x5B09DF`) — баг оригинала, не чиненный.
* **Частичное слияние стопок возвращает «не слиплось»**, уже изменив оба предмета (`sub_5B2F50`).

### Мелочи, оставленные с названной причиной

* **`can_use_scuba` при сбросе передаётся `false`** — поля `people.txt::can_use_scuba` нет на
  `PopulationPlacement`. В отличие от подъёма с земли, здесь это НАСТОЯЩАЯ неточность: сброс
  скафандра в `S_BODY` может отказать бойцу, который на деле обучен его носить.
* **Точка захвата вытесненного при свопе предмета** — `(0, 0)`, дизассемблером не измерена.
* **Взаимный порядок слияния стопок и свопа** внутри `sub_5B1530` не разобран ни одной
  разведкой; порт выбрал «слияние первым» — это решение порта, а не факт.
* **Вес на экране торговли — снимок на момент загрузки** (`PopulationPlacement::movement`), после
  покупки он не пересчитывается.
* **Контрагент торговли — первый посаженный торговец уровня.** Настоящая точка входа в экран в
  оригинале не разобрана (`recon-trade.md`, UNRESOLVED 8).
* **Купленный предмет падает в `Backpack`** — единственную группу, которая структурно не
  отказывает; чем это выбирает оригинал, не прочитано.
* **Имя бойца на экранах — `sys_name`**, а не локализованное отображаемое имя.

### Курсор мыши — что подключено (блок B, 2026-08-13) и что осталось неверным

**Закрыто.** Прежняя запись гласила «курсор мыши не рисуется вовсе»: `logic::cursors`
(`CursorTable`, `Scripts/Interface/Cursors.txt`) не вызывался ниоткуда, и в игре был виден
системный курсор. Теперь таблица читается в `load_interface`, кадровый менеджер считает
`GameScene::refresh_cursor_manager` (`0x570DA0`), `level::cursor_draw::cursor_blit` (`0x47AB80`)
кладёт картинку последним квадом кадра, а системная стрелка прячется через новый
`skin_ui::CursorMode::Hidden`. Картинки нашлись в `datavz/Pictures/interface/Cursors/` — прежнее
«файлы не найдены» искало их не в том оверлее.

Что при этом ОСТАЛОСЬ расхождением:

* ⛔ **Горячая точка не вычитается.** Колонки `x`/`y` из `Cursors.txt` парсятся (`sub_478430`
  кладёт их в `+20`/`+24`), но `sub_47AB80` их НЕ читает, и потребителя в образе разведка не
  нашла (`recon-cursor-managers.md` UNRESOLVED §11.5). Порт кладёт картинку левым верхним углом
  ровно в позицию мыши. Это воспроизведение дизассемблера, а не выдумка — но если потребитель
  когда-нибудь найдётся, курсор поедет на 1..14 пикселей.
* ⛔ **Отказная картинка не показывается НИКОГДА.** Различает «принял»/«отказал» слот 2
  (`mgr->test`) каждого из тринадцати менеджеров, а порт воспроизводит только СЕЛЕКТОР
  `sub_56ED30`. Поэтому рисуется всегда `CursorManager::accepted_kind`, а `refused_kind`
  (`CT_CANNOTMOVE`, 39 мест в оригинале; `CT_CANNOTATTACK` у Attack) не вызывается ниоткуда.
  Практическое следствие: над стеной или недостижимым гексом курсор покажет «идти можно».
* ⚠️ **`accepted_kind == None` → `CT_NORMAL`.** У `Menu`, `Hack`, `Swap`, `Null` и `Debug`
  разведка не прочитала, что именно пишет их `test`; порт оставляет умолчание конструктора
  снимка (`0x55F5C3`), а не угадывает.
* ⚠️ **Во время активности рисуется стрелка.** `sub_570DA0` при заблокированном вводе не
  выполняется, а `runManager` (`sub_56AE20`) начинает активность со сброса в `CT_NORMAL`
  (`sub_47B760(0, nullptr, …)`). Что рисует ВСЮ активность `ActivityInputManager`'s слот 1
  (`sub_569E80`), не прочитано — порт держит стрелку. Это ВЫВОД, не дизассемблер.
* ⛔ **Четыре строки подсказок под курсором не рисуются.** `sub_47AB80` ставит четыре текстовых
  виджета по `text_xy_1..4`, но их содержимое приходит из `Params` менеджера, а `Params` в порт
  не перенесены вовсе. Смещения парсятся и хранятся, виджетов нет.
* ⚠️ **Каталог картинок измерен по данным, а не прочитан из образа.** `off_6F2A54` (аргумент
  `sub_404920`) остался непрочитанным; `logic::cursors::PICTURE_PREFIX` — это то место, где файлы
  фактически лежат в шипнутом дереве.
* ⚠️ **«Мышь над интерфейсом» — наведение, а не проглоченный клик.** Первый аргумент
  `select_manager` теперь даёт `GameScene::cursor_over_ui` (открытый экран забирает весь кадр,
  иначе `Hud::hit_test`), как `device->widget(0)` в `sub_56ED30`. Ответ `screen_click` в цепочку
  больше не подаётся; сам вызов остался ради нажатия виджета.

⚠️ **Дыра гейта `check_wiring.py` этим НЕ закрыта.** Он считал `logic/cursors.rs` достижимым и
тогда, когда его полезная нагрузка была мертва, — потому что живой `cursor_manager` импортирует
из него ОДИН enum (`CursorKind`). Достижимость меряется текстом, и «импортируют ради типа»
от «импортируют ради работы» текстом не отличить. Первый известный случай этого класса; сейчас
модуль подключён по-настоящему, но детектор так и не научился видеть разницу.

---

## Блок D (2026-08-13) — боевые визуальные эффекты: менеджер есть, классов четыре из тридцати четырёх

Появился `level/effects.rs` — `EffectManager` (`0x4A2490`, `0x49BF30`, `0x49CE60`, `0x49EA10`,
`0x4A0270`), проведённый в `GameScene::tick` (кадровый тик), `pump_turn_ring` (походовый),
`apply_bullet_arrival` (попадание, кровь), `fire_one_bullet` (трассер) и `throw_between` (взрыв,
поджог земли). Взрыв **садится на землю** (`sub_546EA0`), а не остаётся на высоте удара.

Что при этом ОСТАЛОСЬ расхождением:

* ⛔ **30 классов эффектов из 34 не перенесены** (шаг D3). Порт рисует `FireEffect`,
  `SmokeEffect`, `HeavySmokeEffect`, `FlyEffect`; слой любого другого класса просто не
  порождается. Практическое следствие: обычная пуля по-прежнему **визуально нема** — её
  `hit_small_sparks` целиком состоит из `DirectSparkles` и `MarkEffect`. Видны только системы с
  огнём и дымом: взрыв `hit_huge_g_explosion*`, `hit_*_flame`, `ground_flame`.
* ⛔ **Кровь не идёт.** `fresh_meat` (`sub_49E780`) зовётся из `apply_bullet_arrival`, но его
  единственный слой — `MeatEffect` (id 43), класс не перенесён. Соседний `sub_584AF0` (тяжесть
  попадания 1..4) не перенесён СОЗНАТЕЛЬНО: он сравнивает с тремя глобальными float
  `dword_703EFC`/`703F00`/`703F04`, значений которых нет ни в разведке, ни в порте.
* ⛔ **Горящая земля — один очаг вместо диска клеток.** `sub_52CA00` берёт диск радиусом
  `(int)(radius * 0.8 + 1.0)` и заводит по объекту на КАЖДУЮ ТРОЙКУ клеток (шаг 12 байт), каждый
  со своим `play_at("ground_flame", центроид)`. Порт зажигает один огонь в центре взрыва: порядок
  обхода диска и разбиение на тройки не восстановлены. Поле `cell+0x2C` (то, по которому `PassDrv`
  находит горящую клетку, и с ним урон от огня) не пишется — это остаётся вне блока D.
* ⚠️ **На каком событии смены хода висит походовый тик — не установлено.** Разведка называет
  `sub_557510`, но не говорит, зовут ли его на каждую смену стороны или раз за круг кольца. Порт
  выбрал «каждая смена стороны» (`TurnEvent::Ended`), то есть более КОРОТКУЮ жизнь огня из двух
  возможных. Число ходов (`3`) — литерал из `sub_52E7A0`, доказан дизассемблером.
* ⚠️ **Правило окончания эффекта прочитано по ПСЕВДОКОДУ.** `TurnsNum == 0` взводит гашение,
  `ReduceTime` его длит, байт `this+152`/`this+164` объявляет конец (`sub_4D71E0`, `sub_4D4AA0`).
  Дизассемблером не перепроверено; проверяемое следствие в данных — `TurnsNum=-1` у вечных
  `small_flame`/`ground_flame` против `TurnsNum=0` у `hit_*_explosion_fire`.
* ⚠️ **Живой список ограничен 48 эффектами с вытеснением старейшего.** У оригинала это RB-дерево
  без границы. Граница нужна порту потому, что вершинные буферы прохода событийных эффектов
  выделяются один раз (`EVENT_SPRITE_RESERVE`, 2048 спрайтов на материал); без неё переполнение
  теряло бы СЛУЧАЙНЫЕ спрайты вместо самых старых эффектов.
* ⚠️ **Код исхода `rec+80` порт не считает.** `ShotEffects::name_for` перенесён целиком, но
  вызывается с `OUTCOME_HIT_ENTITY = 3`: какой из кодов `2/3/4` трасса выдаёт для живой цели —
  UNRESOLVED. Все три дают одно имя, так что выбор поведения не меняет; ветка `5` → `"hit_shield"`
  недостижима, потому что щита порт в исходе не различает.
* ⚠️ **Трассер брошенной гранаты НЕ проведён, и это находка, а не пропуск.** Колонка
  `trace_effect` в `grenades.txt` не читается оригиналом вовсе — её нет среди имён, которые
  резолвит `sub_541E70`; параболический трассёр получает `item_model` (`+0x58`), то есть летит
  МОДЕЛЬ гранаты (пресет `TracerParabolaModel`, id 39), а не система частиц.
* ⚠️ **`play(name, from, to)` кладёт систему в `from`.** Какую из двух точек берёт конструктор
  слоя, не установлено. Сегодня это ни на что не влияет: ни один из четырёх реализованных классов
  двухточечной перегрузкой в шипнутых данных не достигается.
* ⚠️ **Число `1.7f` из `sub_546EA0` не используется** (`effects::GROUND_PLAY_ARG`). Посадка на
  землю доказана дизассемблером, смысл пятого аргумента — нет.

---

## Блок E (2026-08-13) — камера едет за действующим телом: что воспроизведено и что решено

Появился `logic/camera_take.rs` — `AIUtilsDetail::EntityTake` (`0x52AA30`, создаётся
`CameramanImp` слотом 3 `0x52AB50`), проведённый в `GameScene::look_at_shown_activity` (создание,
первый `LookAt`) и `GameScene::advance_camera_take` (тик, `GpuScene::tick`). Раз в **0.2 с**
переиздаётся `CameraDevice::LookAt(позиция_тела + (0,0,1.0), 0.2)` → `Cameraman::MoveTo`
(`0x494300`). Период равен длительности твина, поэтому камера едет непрерывно.

Что при этом ОСТАЛОСЬ расхождением или недоказанным:

* ⚠️ **Ручной ввод камеры гасит слежение до конца активности — РЕШЕНИЕ ПОРТА, не
  воспроизведение** (`EntityTake::suspend`, зовётся из `drive_camera_input`, колеса и
  `RelativeMouseMotion`). Причина: любой ручной жест зовёт `Camera::cancel_flight`, а таймер через
  0.2 с выдал бы новый `LookAt` и вырвал камеру обратно — игрок физически не смог бы отвести
  взгляд, пока тело идёт. В оригинале ответа нет: разобран только гейт «показывать ли активность
  вообще» (`sub_5284D0`, битовая маска опций камеры в `CameramanImp+4`), а что делает мышь ВО ВРЕМЯ
  показа — не разобрано. Погашенный таймер не оживает: слежение вернётся со следующей активностью.
* ⚠️ **Кто и когда заводит `EntityTake` — воспроизведён ГЕЙТ, а не событие.** Какое событие дёргает
  `CameramanImp` слот 3 (ход игрока, ИИ, или оба), не установлено; лид — `AIUtilsDetail::CameraSpectator`
  и `NewsInfo*`. Порт заводит объект там, где уже спрашивает маску — при постройке активности с
  `camera_follows == true`. Влияет на то, *когда* включается слежение, не на то, *как* оно работает.
* ⚠️ **`next_at` при рождении отличается.** У оригинала поле `+0x0C` равно `0`, то есть первый
  `Update` срабатывает сразу; порт выдаёт первое наведение сам, в момент постройки активности, и
  заводит таймер на `now + 0.2`. Наблюдаемо то же самое, но это не тот же текст.
* ⚠️ **Кривая полёта по-прежнему линейная** (это старое расхождение `Camera::advance_flight`, но
  слежение делает его заметнее): оригинал кладёт позу в сплайновый трек, порт интерполирует
  линейно. Плюс каждый полёт длится `0.2 + 0.1 = 0.3 с` (`FLIGHT_START_KEY_SECONDS`), а
  переиздаётся раз в 0.2 с ⇒ полёт НИКОГДА не долетает до конца, камера едет с постоянным
  отставанием от тела. У оригинала та же арифметика, но кривая другая, поэтому величина отставания
  не совпадёт.
* ⚠️ **Только ОДНА активность за раз.** У порта `active_movement`/`active_rotation`/`active_shot` —
  по одному слоту, и таймер соответственно один. В оригинале `EntityTake` живёт на активности, а
  активностей может быть несколько; какая из них получает камеру при совпадении — не разобрано.
* ✅ **Непрерывность досталась даром и это ПРОВЕРЕНО, а не предположено.** `Camera::fly_to` кладёт
  начало полёта в `self.pose` — текущую, уже интерполированную позу, — поэтому переиздание
  продолжает движение с того места, где камера сейчас, а не с того, откуда стартовал прошлый полёт
  (`tests/camera.rs::a_reissued_focus_continues_from_where_the_camera_currently_is`).

---

## Блок C (2026-08-13) — экран торговли открывается: что воспроизведено и что осталось решением порта

Цепочка снята разведкой целиком, и у открывателя `sub_550E90` (`0x550E90`) во всём образе **ровно
один вызывающий** — `sub_572110` (`0x572110`), визитор торговца, вызванный `TraderEntity::Accept`
(`0x5AFC70`, слот 2) из слота 6 `EntityUseManager` (`sub_56FD70`) по завершении подхода. То есть
экран открывает **левый клик по телу торговца при use-курсоре**, и открывает его не в момент клика,
а когда боец сам дойдёт. Ни кнопки HUD, ни пункта диалога, ни сценарного акта на этом пути нет —
единственность вызывающего закрывает все три гипотезы разом.

Что при этом ОСТАЛОСЬ расхождением или недоказанным:

* ⛔ **Гейт 5 (`sub_5C2060()` — «очередь сценария непуста → молча отменить торговлю») НЕ
  воспроизведён.** Сценарного рантайма в порте нет вовсе, очереди не существует, и любой её
  суррогат был бы выдумкой. Практическое следствие: в порте нет ни одного случая, когда подход к
  торговцу заканчивается молчанием.
* ⚠️ **Гейт 6 (отношения, `sub_5767A0`) стоит на месте, но на шипнутых данных не отказывает ни
  разу.** Порт спрашивает отношения единственным доступным способом —
  `logic::squad::side_of(team)`, — а эта функция **никогда** не возвращает `TargetSide::Enemy`:
  таблица «строка команды → код стороны» в корпусе не восстановлена (её собственный doc). ⇒ строка
  `gf_cant_trade` («Ты мой враг! Я с тобой не торгую!») не показывается никогда. Гейт заработает в
  тот день, когда таблица сторон найдётся.
* ⚠️ **Красный цвет подсказки гейта 3 потерян.** Оригинал печатает `gf_out_of_rng` («Вне пределов
  досягаемости») цветом `0xFF0000`; у порта одна общая лента сообщений без цвета
  (`GameScene::post_message`), так что текст тот же, а цвет — нет.
* ⚠️ **Гейт 3 воспроизводит КЛАСС ответа, а не текст `sub_52CBC0`.** `AIUtilsDetail::AccessibilityCalcer`
  собирает визитор на стеке, и его правило не прочитано (та же оговорка, что у
  `GameScene::hack_reachable`). Порт спрашивает собственную уже портированную проходимость:
  существует ли спуск `PassField::path_to` от клетки бойца до клетки торговца.
* ⚠️ **«Маршрут оборвался — экрана нет» — РЕШЕНИЕ ПОРТА.** Подход может кончиться на полпути
  (кончились очки хода, `MovingBody`'s own doc), и `MoveActivity` при этом всё равно завершается.
  Что делает в этом случае оригинал, дизассемблером не прочитано. Порт требует, чтобы боец дошёл
  ИМЕННО до клетки торговца, и отказывается открывать прилавок через полкарты
  (`GameScene::finish_trade_approach`).
* ⚠️ **Поле `GameScene::trade_with` — сантехника порта.** В оригинале торговец приходит `sub_550E90`
  аргументом и живёт внутри формы; у порта экран и его данные живут в `GameScene`, поэтому аргумент
  приходится держать в поле и гасить его при закрытии экрана.
* ⚠️ **Кого именно перебирает `RadiusHeroScroller` — не прочитано.** [ДАН] прочитаны только его
  ЦЕНТР (позиция торговца) и РАДИУС (`dword_710C18 = 0x40A00000 = 5.0f`); тело самого скроллера —
  нет. Порт берёт `squad::can_select` **плюс** `Section::People` (секция добавлена сверх, иначе
  отладочный `-possess-any` втащил бы в список соседних торговцев и технику), считает расстояние
  ТРЁХМЕРНЫМ (плоское дало бы другой ответ для бойца этажом выше) и листает список **с заворотом**
  — заворот тоже не доказан, клампинг выглядел бы так же на списках длиной 1.
* ⚠️ **Отладочный шов `debug_open_screen(Trade)` подставляет ПЕРВОГО посаженного торговца**, если
  игрок ещё ни к кому не подошёл. Это нужно снимку `KDR_HUD_SCREEN=Trade` (иначе полки пустые) и
  живёт только в отладочном методе; игровая логика («первый торговец уровня»), которая стояла в
  `trade_partner` до этого блока, снята.

## Блок G (2026-08-13) — иконки врагов и взламываемой техники в HUD

Порт: `crates/kdgame/src/level/enemy_icons.rs` (раскладка чистыми функциями),
`GameScene::icon_frame` / `draw_icons` / `GameScene::click_icon` (проводка),
`Hud::free_panel_top` / `Hud::monitor_panel_right` (границы панелей).

Воспроизведено с числами из дизассемблера: обе раскладки (`sub_468060` — правый край снизу вверх,
переполнение столбцом левее; `sub_4681A0` — верх экрана слева направо, переполнение строкой ниже),
литералы `0xaa`/`0x15e`/`-0x32` и деление на шаг, содержимое иконки (`sub_4618F0`: две текстуры,
кадр по `selected`, номер шрифтом `"oskar"` цветом `0xFFFF00`, с единицы; ни полосок здоровья, ни
портрета), разные критерии двух списков и разные значения «selected».

Что при этом ОСТАЛОСЬ расхождением или недоказанным:

* ✅ **ЗАКРЫТО 2026-09-06 (KDR-94): у колонки ВРАГОВ появилась событийная модель —
  `GameScene::enemy_icon_roster`.** Список значков оригинала — СОСТОЯНИЕ на форме (+148):
  дописывание в конец при первом появлении цели (`sub_56C300`), удаление узла при
  смерти/исчезновении (`sub_466260`) или потере враждебности (`sub_5738A0`), восстановление
  из всех ключей матрицы при пересоздании формы (`sub_55DD70`). Значение ячейки
  ([ДИЗ sub_585720]) НЕ содержит «виден сейчас», поэтому потеря ЛОС значок не гаснет.
  Порт держит упорядоченный список (`enemy_icon_roster`): пополнение в тех же событиях
  замечания, что и KDR-92 (`start_move_along`, `interrupt_walk_on_new_enemy`) плюс
  кадровое наблюдение `observe_squad_sight` из `tick` (враг вошёл в поле зрения сам);
  вычитание — только `is_gone` и потеря враждебности; ВОЗВРАТ враждебности возвращает
  значок и БЕЗ повторной видимости — проход пополняет список из памяти «уже видели»
  (`ever_seen_hostiles` ≙ ключи матрицы), потому что у добавления `sub_56C300` слагаемого
  видимости нет ([ДИЗ `0x56C3CA..0x56C3E3`]), обработчик отношений вверх стреляет
  событием ([ДИЗ `sub_5738A0`: `0x5738FA` → `0x57390C`]), а восстановление из ключей
  (`sub_55DD70`) — тем более. Все три отличия из прежней
  формулировки сняты: потерянный из виду враг ОСТАЁТСЯ со своим номером, нумерация
  стабильна порядком замечания, Ctrl+цифра ведёт и на невидимого замеченного.
  ⚠️ Уточнение разведки KDR-94 к прежней строке «значок гаснет, номер сохраняется»
  (KDR-73): механизм оригинала — ИМЕННО удаление узла (событие 2 → `sub_466260`), но
  стреляет оно только при пересчёте ячейки в 0 — смерть/исчезновение, смена
  враждебности, глобальный выключатель {4,1}; на одной потере видимости — никогда.
  ⚠️ Остатки расхождения колонки: подсветка `seen_by_selected` у порта — живая видимость
  выбранного, у оригинала — ячейка строки выделенного (тот же ленивый кэш; пофайловых
  строк тумана у порта нет); при смене враждебности ВНИЗ-ВВЕРХ между соседними проходами
  наблюдения порт держит телу старый слот списка, у оригинала удаление-с-добавлением
  переносило бы значок в конец. Отправитель глобального события {4, detail} (байт +20
  `PlayerTeamSpectator`) не найден ни KDR-92, ни KDR-94 — UNRESOLVED.
* ⛔ **Панель ТЕХНИКИ по-прежнему пересобирается КАЖДЫЙ КАДР.**
  `GameScene::visible_bodies` считается заново на каждый вызов, кеша и тумана войны нет.
  Оригинал ведёт список по событиям (`RobotIcons` подписан на Spawn + EntityObserver,
  наполнение — только событие 3 `ChangeTeam`). Для колонки врагов расхождение снято
  KDR-94 (см. выше).
* ⚠️ **Открытые вопросы ОРИГИНАЛА по той же разведке (это не расхождения порта):** Ctrl+цифра на
  скрытую запись списка — не проверено; vismap `PlayerTeamSpectator` при конфликте «А врага видит,
  Б уже потерял» — last-writer-wins? — не сверено; исключение трупов из обхода красных подписей
  (Tab, `sub_443F20`/`sub_547EE0`) — не доказано.
* ⚠️ **Шаг сетки `22×15` — размер ТЕКСТУРЫ порта, а не измеренная поверхность оригинала.** Дефолты
  в `.data` (`0x6F20EC`/`0x6F20F0`, `0x6F2118`/`0x6F211C`) — `32/32`, и `sub_4618F0` перезаписывает
  их через `sub_460290` → `GetSurfaceDesc`, то есть размером поверхности DirectDraw, а не файла.
  Шипнутые `.tga` — 22×15 (измерено по заголовкам всех четырёх), но загрузчик, округляющий до
  степени двойки (типично для D3D7), дал бы шаг `32×16`. **Вопрос решается только прогоном
  оригинала**; порт берёт 22×15 и говорит об этом здесь, а не выбирает наугад.
* ✅ **ЗАКРЫТО 2026-09-04 (KDR-68): словарь кодов события виджета (`msg+0x50`) прочитан.**
  Писатель — `sub_4BBF40` (слот 33 `Static`): виджет-потомок «icon» сам вычисляет код события
  мыши за кадр в СВОЁ поле `+0x50` и уведомляет родителя слотом 12, после чего гасит поле в 0.
  Словарь `[ДИЗ 0x4BBF40..0x4BBFF3]`: `1` = только наведение, `2` = фронт нажатия ЛКМ
  (одинарный клик, со звуком), `3` = отпускание ЛКМ, `4` = ЛКМ удерживается, `5/6/7` = то же
  для ПКМ, `8` = ДВОЙНОЙ клик ЛКМ (глобал `0x70DA78`), `9` = двойной ПКМ (`0x70DA7C`);
  поздний присвоенный код сильнее, двойной перекрывает клик. Потребители: значок врага
  (`sub_4654A0`, `cmp [eax+0x50],8` @ `0x4654a6`) — только `8` → камера `0.2f`, одинарный клик
  НЕ ДЕЛАЕТ НИЧЕГО; значок техники (`sub_465730`, jump-таблица 2→1, 5→2, 8→3, 9→4 →
  `sub_56E060`) — `2` = выделить (`sub_56B0E0`), `8` = камера `0.2f`, ПКМ игнорируется;
  14 HUD-кнопок (`sub_4657B0`, `cmp [esi+0x50],2`) — только `2`. Гипотеза «2 = одинарный,
  8 = двойной» подтверждена. Порт: `GameScene::click_icon` + детектор пары
  `crate::level::double_click` ≙ `CMouse` (`sub_4AD130`: окно `GetDoubleClickTime()`,
  допуск 2.0 px включительно, строго `<`, клики парами). ⚠️ Осталось решением порта: окно
  пары = 0.5 с (дефолт Windows; системную настройку кроссплатформенно не прочитать), время
  пары — часы уровня, а не штамп DirectInput (клики в меню до тактической ветки не доходят,
  так что расхождение не видно). Прежняя формулировка «порт вешает оба действия на один левый
  клик» снята.
* ⚠️ **Ширина `VehicleMonitor` в раскладке техники — константа `154` из
  `Scripts/interface/VehicleMonitor.txt` (`485,0,639,66`), а не измерение живой панели.** Порт этой
  панели не строит вовсе (`Hud` держит только `GameScreen`, шесть `PersonMonitor` и
  `MessageWindow`), а `sub_4681A0` вычитает именно её ширину.
* ⚠️ **Прототипного признака `hackable` (`+52`) в шипнутых данных НЕТ.** Шапка `tech.txt` его не
  содержит (измерено), так что поле выводится где-то в движке. Порт читает критерий как
  `is_vehicle && is_robot` (`sub_517300`, `type == robot`) — ближайшее, что у него есть, и это
  оставляет открытым, попадают ли в оригинальный список `type = tech` машины (ворота, автобусы).
* ⛔ **F4 (2026-08-13): оригинал ведёт СПИСОК техники, порт пересобирает ПРЕДИКАТ каждый кадр.**
  Список `HackVehicleMgr` (`GameScreen+0x98`) пополняет только `sub_570D30`, и только по событию
  `3` (`je 0x570D5D` @ `0x570D3C`), которое рождается ровно в одном месте образа — `ChangeTeam`
  (`sub_5287F0`, `push 3` @ `0x528AC9`). Внутри — `vehicle_size == robot` (`0x570D7B` →
  `0x517302`) и маска команды РОВНО `player` (`0x570D86` → `sub_516670`, `cmp eax,4` / `jne` @
  `0x570D8B`). Удаление — по событиям сущности `1`/`6`, очистка — по событию Spawner `4`. Порт
  вместо этого фильтрует `is_vehicle && is_robot && team == player && !dead` на каждом кадре. Два
  следствия расхождения, поимённо:
  1. **Роботы, стоящие в команде игрока ИЗНАЧАЛЬНО**, у порта получают панель с первого кадра —
     предикат не спрашивает, как тело попало в команду. Проходит ли по такому роботу событие `3`
     в оригинале (зовётся ли `ChangeTeam` при расстановке) — ⛔ **UNRESOLVED**, путь не прослежен.
  2. **Список оригинала пишется в сейв** (`sub_56D630`), то есть это СОСТОЯНИЕ, а не производная
     величина. У порта сохранять нечего, панели пересчитываются ⇒ любое расхождение списка с
     предикатом оригинал пронёс бы через save/load, а порт — нет.
* ⛔ **F4: подсветка иконки техники — «это ТЕКУЩЕЕ выделенное тело», а не «взломана».** До правки
  порт (и его модульный док) утверждал «взломана ли машина»; это невозможно по построению —
  не-взломанных в списке нет, флаг был бы константой. Настоящий признак — «активность»
  (`IconExtended::SetState` `0x466690`; `ActiveContext::SetActive` `0x51F950` сама рождает событие
  `11`, по нему `sub_570CE0` переписывает состояние). Порт читает его как
  `GameScene::selected == Some(body)`.
* ⛔ **F4: «носитель подсвечивается вместе с седоком» НЕ воспроизведено.** `sub_572F80` (слот 3
  `Selector`) активирует заодно носителя через `sub_515EE0`, `sub_571F50` (`Deselector`)
  симметрично гасит. Понятия «боец сидит в машине» у порта нет вовсе: `cursor_selection` пишет
  `in_vehicle: false` литералом, `CarrierTarget` нигде не заполняется. Пункт отложен намеренно —
  заводить механизм ради подсветки значило бы его выдумать.
* ⚠️ **«Отношение к `"player"` == враг» читается как `turn::side_of_team == Side::Enemy`** — то же
  приближение и с той же оговоркой, что у `GameScene::recompute_combat_mode`: настоящей таблицы
  отношений фракций порт не восстановил.
* ⛔ **Мёртвые тела исключены из обоих списков решением порта.** Ни `sub_56C300`, ни `sub_570D30` про
  смерть не говорят; оригинал ведёт списки по событиям, порт — перебором, и без этого фильтра иконка
  осталась бы висеть на трупе.
* ⛔ **Подсказка не рисуется.** Строки построены и покрыты тестом (`enemy_icons::vehicle_tip`:
  `"{имя} ({cur}/{max})"` из `entity+60`/`entity+64`; у врага — голое имя), но слоя всплывающих
  подсказок в порте нет вообще — `Hud::tip_at` существует и тоже никем не вызван. Имя при этом
  `sys_name`, а не локализованная строка.
* ⚠️ **Рект дочернего виджета `"number"` не прочитан.** Известны только шрифт, высота `12` и цвет;
  порт кладёт номер в левый верхний угол иконки со сдвигом `(1, 1)` — `enemy_icons::number_origin`,
  помечено как решение порта прямо на месте.
* ⚠️ **Что такое «первая свободная панель» — прочитано как число живых мониторов.** Оригинал скачет
  по шести парам `{Widget*, bool used}` с шагом 8 от `GameScreen+0x58`; порт отдаёт панель с
  номером `live_monitors`. На шипнутых данных полный отряд из шести кладёт её на `348`, а `baseY` на
  родных `640x480` равен `310` — то есть места под колонку врагов не остаётся вовсе, и зажим `350`
  там не срабатывает никогда. Порт вместо деления на отрицательное число рисует один ряд
  (`EnemyGrid::new`); что делает в этом случае оригинал, не прочитано.

---

## A3 (2026-08-13) — значения реестра настроек доехали до потребителей

Разведка: `docs/audit/recon-config-readers.md` (полный список xref каждого литерала из
`strings.tsv`, то есть включая недекомпилированные функции). Реестр — `sub_4908A0`, 56 ключей,
таблица `DEFAULTS` в `crates/kdgame/src/core/config.rs`.

### Что подключено

* **`game.anispeed`** → `GameScene::anispeed`, читается один раз при загрузке уровня и кормит ОБЕ
  половины: логику (`movement::walking_speed`, `movement::step_turn`, `GameScene::anim_seconds`) и
  рендер (`SkinPass::set_anispeed` через `GpuLevel::set_anispeed`). До этого везде стояла
  compile-time константа `DEFAULT_ANISPEED`; она осталась как значение по умолчанию для
  потребителя без конфига (и равна дефолту реестра, `1.5`, — то есть чистая установка ведёт себя
  ровно как раньше).
* **`game.camera_speed`** → `Camera::set_camera_speed` при загрузке уровня.
* **`game.type`** → `Difficulty::from_config_int` (был подключён раньше; правка только в том, что
  чтение идёт через `SystemConfig::int`, то есть через реестр, а не через
  `get_int().unwrap_or(DEFAULT_GAME_TYPE)`).
* **`game.environment`** → гейт скайбокса: `0` — куб не строится вовсе.

### Расхождения, которые эта работа ЗНАЕТ и оставляет

* ✅ **Скриптовая подмена `game.anispeed` на `2.0` СДЕЛАНА (задача D3, 2026-08-19).** Строка
  «не реализована» снята. `PoL::ScriptSceneAct` на время сцены пишет `2.0` в оба глобала
  (`0x634CFC`, `0x634D06`), парная `sub_6350B0` возвращает прежнее (`0x635380`, `0x63538D`);
  в порте это `GameScene::set_anispeed`, вызываемая из `ScriptWorld::enter_scene_mode` /
  `leave_scene_mode` (`logic/script_scene.rs`). Реестр настроек при этом НЕ трогается — ровно
  поэтому значение игрока и остаётся, чему возвращаться.
* ⚠️ **Момент чтения `game.camera_speed` другой, значение — то же.** Оригинал читает ЛЕНИВО, на
  первом тике уровня, за одноразовой защёлкой `byte_6F11BA` (`sub_402CF0` @ `0x402CF0`); порт
  применяет значение при загрузке. Наблюдаемой разницы нет: до первого тика камерой никто не
  двигает, а перечитывания не бывает — защёлку никто не взводит обратно.
* ⚠️ **Два глобала оригинала (`0x6F1008` мышь/край/вращение и `0x6F1004` клавиатура/поворот)
  сведены в одно поле `Camera::camera_speed`.** В оригинале они всегда равны (пишутся одной
  парой инструкций и слайдером), но это ДВА поля, и порт этого различия не держит.
* ⚠️ **`game.anispeed` в порте — состояние уровня, в оригинале — глобал, перечитываемый в ctor
  КАЖДОГО тела.** Структурная разница осталась, наблюдаемая — нет: `GameScene::refresh_live_settings`
  подхватывает смену настройки на ходу и пересчитывает измеренные скорости
  (`rescale_walk_speeds`), а `R4e` довела её и до рендера — `GpuLevel::set_anispeed` зовётся каждый
  кадр. Прежняя формулировка «в порте — только до следующей загрузки» была верна до задачи `A3`.
* ⚠️ **`game.environment 0` в порте убирает скайбокс целиком, включая диагностику.** Оригинал
  пишет в поле `LongShot+2004` (`0x413AA3`) число граней — `6` либо `0`, — то есть объект
  существует всегда и просто рисует ноль граней. Разница ненаблюдаема, но структурная.

### Ключи, у которых потребителя в ПОРТЕ нет (не подключено намеренно)

Все четыре в оригинале читаются, то есть это долг порта, а не мёртвая настройка:

* **`system.input.sensitivity`** (`sub_4AE070`, поле +12 менеджера ввода) — у порта нет
  множителя чувствительности мыши вообще: `logic/camera_input.rs` берёт пиксели кадра напрямую.
* **`game.marks_on_walls`** (поле уровня +2269) — следов от пуль на стенах порт не рисует.
* **`game.dynamic_lights`** (поле уровня +2268) — динамического света в порте нет.
* **`game.sound.{voicesvol,ambientvol,effectsvol,musicvol}`** — оригинал шлёт каждую как
  `ISound::vt[40](канал, знач*0.01)` в каналы `2/5/3/1`. У `muffle` есть группы и
  `set_group_muted`, но **громкости у группы нет** — только `set_master_volume`, которого сам
  `kdgame` не вызывает ни разу. Хуже того, отображение категорий на слоты в
  `crates/muffle/src/mixer.rs` помечено «Assumption, not proven» и ПРОТИВОРЕЧИТ измеренным
  каналам: порт держит `Effect=2, Speech=3`, оригинал — `voices=2, effects=3`. Четыре независимые
  громкости — отдельная задача со своим ораклом (и заодно проверкой этого отображения), а не
  проводка.

### Ключи, которых в оригинале не читает НИКТО — трогать нечего

`game.helper` (пишется, не читается), `system.sound.type`, `system.sound.update_freq`,
`system.sound.themes`, `game.cursor_refreshtime`, `game.show_fos`, `game.show_banner`. Плюс
`game.movies` — не настройка, а битовая маска просмотренных роликов (read-modify-write прогресса,
`sub_40C790`/`sub_40C880`). Список продублирован в док-комментарии `DEFAULTS`, чтобы следующая
сессия не «протянула» их наугад.

⚠️ Оговорка к `game.movies`, добавлена 2026-08-16: этот ключ и читают, и пишут — просто не как
настройку. С раунда 13 порт пишет его тоже, см. раздел «Ролики: маска `game.movies` растёт» в
конце файла. Остальные семь ключей списка по-прежнему трогать нечего.

## B1 (2026-08-13) — граф меню: `GameMenu` подключён, кнопка `load` бездействует

Разведка: `docs/audit/recon-menu-graph.md` (коды кнопок и `MenuMgr::SetActiveForm`,
`sub_476B40` / `sub_4769C0` / `sub_47A5E0` / `sub_47A1F0` / `sub_47B240` / `sub_479E10`),
`docs/audit/recon-ingame-menu.md` (`OptionsScreen` и его режимы).

* ⚠️ **Кнопка `load` формы `GameMenu` в порте не делает ничего.** В оригинале код 2 ведёт в форму
  `LoadingMenu`; таблицы `LoadingMenu.txt` в поставке нет — форма собирается кодом и, **[ВЫВ]**,
  переиспользует конструктор `OptionsScreen` `sub_47CCC0` (из `sub_475660`,
  `recon-menu-graph.md` §1.3). **Каким режимом и какой вкладкой она показывает список сохранений
  — UNRESOLVED:** ветку `sub_47A4F0` не разбирали вовсе (`recon-menu-graph.md` §3), а режим 2
  `OptionsScreen` ставится **[ДИЗ]** только из `sub_54FBC0` при `param != 0`, единственный вызов
  которого — `sub_6332F0`, второй вход С УРОВНЯ (`recon-ingame-menu.md` §3.3), то есть к
  `LoadingMenu` отношения не имеет. Причина бездействия кнопки в порте от этого не зависит:
  сохранений нет вообще, поэтому `Transition::None` — открывать пустой экран было бы
  изобретением. Снимается вместе с сохранениями.
* ✅ **Не расхождение, хотя выглядит как оно:** `multiplayer` и `training` тоже ничего не делают —
  так в ОРИГИНАЛЕ (`sub_47A1F0`, `sub eax,3 / jne` уводит коды 3 и 4 в пустой возврат). Обе
  остаются полноценными кнопками, а не превращаются в статические картинки.
* ⚠️ **Звука у кнопок меню в порте нет ни у одной** — это относится и к двум предыдущим пунктам,
  где иначе читалось бы «кнопка живая, с подсветкой и звуком». В оригинале так и есть; в порте
  подсветка (`normal`/`selected`/`pushed`) работает, а `make_hotspot` в `shell/scenes.rs` ставит
  `HotspotSounds::default()`, то есть `mouse_over`/`mouse_click` всегда `None` и ветки
  проигрывания в `MenuScene::on_event` не срабатывают никогда — хотя таблицы дают имена
  (`mainmenu_button_normal/selected/pushed`). Предсуществующий долг M1, не B1.
* ✅ **ЗАКРЫТО 2026-08-14 разведкой: «любая клавиша = back» была изобретением порта и снята.**
  Живой прогон владельца: «при нажатии любой клавиши — cmd, shift, итд — окно настроек
  закрывается». Так и было — гард `self.active != "MainMenu"` гнал `Back` на ЛЮБОЕ нажатие.
  Что оказалось в оригинале:
  * **[ДИЗ]** слот 37 (покадровый тик формы) у `MainMenu` (`0x687804`), `GameMenu` (`0x6878B4`),
    `VideoMenu` (`0x687964`), `OptionsMenu` (`0x687AC4`), `LoadingMenu` (`0x687B74`) и
    `OptionsScreen` (`0x688344`) — унаследованный `Dialog::sub_630B80`, тело которого целиком
    `mov al,1 / ret`. ⇒ **клавиатура в оболочечном меню не делает НИЧЕГО**, включая `Esc`.
  * **[ДИЗ]** единственное исключение — `CreditsMenu` (`0x687A14` слот 37 = `sub_477230`):
    `0x477242..0x47727D` сравнивает мышь (`dword_70DA58`), NUMPAD ENTER (`0x70DC24`),
    RETURN (`0x70DBA4`), ESCAPE (`0x70DB89`) и SPACE (`0x70DBC1`); любое из пяти уходит на
    `0x477352` = `this->слот7()->слот12(this)` — «форма закончила», а `sub_479E10` безусловно
    возвращает `CreditsMenu` в `MainMenu`. Это и объясняет замер «`CreditsMenu` хотспотов 0»:
    из титров и не должно быть выхода мышью, у них четыре клавиши.
  * **[ДИЗ]** сканирования «нажата хоть какая-то клавиша» в движке нет вообще: все читатели
    массива `byte_70DB88` индексируют ИМЕНОВАННЫЙ DIK-код (исчерпывающий перебор по корпусу).
  * ⇒ **каскада «Esc закрывает сначала диалог, потом форму» в оригинале НЕТ** — ни диалог
    `OptionsScreen`, ни форма `OptionsMenu` клавиатуру не читают. Реализовано ровно так.
  Тесты: `the_four_credits_keys_return_to_the_main_menu`, `no_key_at_all_closes_the_settings_form`,
  `modifiers_leave_the_open_settings_dialog_alone`, `auto_repeat_never_fires_a_second_time`,
  `a_key_on_the_root_form_changes_nothing`, `the_shipped_credits_screen_has_no_buttons_at_all`.
  ⚠️ У `OptionsMenu` хотспотов было 1 до задачи B2b и стало **0**: его пять `widget`-строк —
  декорация (арт у них вообще от другого меню), а выход дают `ok`/`cancel` дочернего диалога.

## F5 (2026-08-14) — активный предмет и клавиша `B`

Разведка: `docs/audit/recon-keyboard-bindings.md` §3 (`0x56A59D`, `sub_516C40`/`sub_51FC00`,
`sub_516A10`, `sub_56B780`, `sub_572D00`, `sub_56DE20`, `sub_56EFF0`).

* ✅ **Исправлено расхождение:** до F5 клавиша `B` и кнопка HUD 13 открывали `InventoryScreen`.
  В оригинале ни та, ни другая не открывают ничего: обе исполняют `sub_56B780` — переключение
  поля `+72` объекта инвентаря выделенного бойца (`sub_538050` → `sub_516C40` →
  `sub_51FC00(!v)`), которое выбирает ИСТОЧНИК активного предмета (`sub_516A10`: руки ⇄ курсор
  быстрого доступа по группе 8). Инвентарь открывает только `I` (DIK 0x17, `sub_56B270` →
  `sub_550850`); кнопки инвентаря на панели нет вовсе.
* ✅ **Исправлено расхождение:** стрелки `up_arrow`/`down_arrow` (виджеты 1 и 2) в порте
  включались по «есть ли оружие в руках». `sub_572D00` включает их только при `storage+72 == 1`,
  а `sub_56DE20` под тем же условием отказывается исполнять обе ветки.
* ⚠️ **Остаётся расхождением (выводы порта, доказательств нет):** заворот курсора быстрого
  доступа по кругу; «пустой слот под курсором = активного предмета нет»; вход пустого курсора в
  кольцо с конца, соответствующего нажатой клавише; порядок обхода = возрастание индекса слота.
* ✅ **Расхождение закрыто 2026-08-14: активный предмет ПОДКЛЮЧЁН к боевому пути.** Разведка
  `docs/audit/recon-active-item-consumers.md` назвала потребителей `sub_516A10` (49 вызывающих), и
  порт перевёл своих: `GameScene::body_weapon` ≙ `sub_5AE2E0` (`push 1`), перезарядка ≙
  `sub_566AD0` (`push 1`), иконка/патрон/кнопки режима огня ≙ `WeaponSelector::visit` (`push
  0x7FF`). Активный предмет не оружие — выстрела нет вовсе (ранний `nullptr`), а не «стреляем тем,
  что в руках».
* ✅ **Исправлено расхождение: у `sub_516A10` ДВА аргумента**, второй — маска классов
  (`0x516A94 call 0x4FB390` / `0x516A99 test [ebp+8], eax`). Порт спрашивал активный предмет без
  фильтра; теперь `GameScene::active_item_slot(body, mask)` и одиннадцать бит в
  `logic::carried::class`.
* ✅ **Исправлено расхождение (жалоба владельца): в переборе быстрого доступа были ПАТРОНЫ.**
  Отсекает их не маска (она `2047` и пропускает всё), а третье условие шага курсора `sub_5830C0` —
  `sub_527F80(2, боец, вещь, 3, 0, 0)` → `sub_52D0E0(вещь, 3)`, белый список
  `{1, 4, 32, 256, 512, 1024}`. Вместе с патронами из перебора ушли импланты, броня, деньги и
  ключи.
* ✅ **Исправлено расхождение: пустой курсор при поднятом флаге отдаёт РУКИ**, а не «ничего»
  [ДИЗ `0x516A51 je 0x516A81`]. Порт до 2026-08-14 читал поднятый флаг как «смотрим только в
  рюкзак» и отвечал `None`.
* ✅ **Исправлено расхождение 2026-08-14 (жалоба владельца, раунд 3): в кольце быстрого доступа
  был ПРЕДМЕТ ИЗ РУК.** «При выборе `B` рюкзака мы не должны видеть предметы в руках (ствол), а
  должны перебирать предметы из основного рюкзака и карманов.» Разведка
  `docs/audit/recon-fastaccess-hands.md`: нижняя граница группы 8 действительно `1`, слот 3 в
  диапазон ВХОДИТ [ДИЗ `0x520636`/`0x52063B`] — гипотеза «граница = 4» опровергнута байтом. Слот
  выбрасывает ЧЕТВЁРТОЕ условие шага курсора: `sub_5830C0` строит второй итератор по группе 3 и
  сравнивает `item+4` кандидата с `item+4` предмета в руках (`0x583195 push 3`, `0x5831D2 cmp
  eax,[ecx+4]`, `jne 0x583223`) [ДИЗ]; `sub_582F50` (шаг назад) содержит то же (`push 3` @
  `0x583045`) [ДИЗ]. Порт исключает СЛОТ группы `Hands` — эквивалентно, потому что предмет живёт
  ровно в одном слоте одного `Inventory`; станут слоты делить экземпляр — надо будет вернуться к
  сравнению id. `GameScene::fast_access_ring`.
* ✅ **Исправлено расхождение 2026-08-14 (та же жалоба, вторая половина): курсор садится на первый
  предмет ВНЕ рук в момент поднятия флага.** До этого `fast_access_slot` оставался `None`, и
  `sub_516A10` откатывался в руки ⇒ сразу после `B` активным оставался пистолет — это и есть «всё
  равно виден пистолет в руках». Конструктор стратегии `sub_57F180` делает полный шаг курсора сам
  (`call 0x5830C0` внутри ctor) — **[ВЫВ] по псевдокоду Hex-Rays**, дизассемблером доказаны только
  адреса `0x57F180`/`0x5830C0` и вызов между ними. `GameScene::seat_fast_access_cursor`, зовётся из
  `toggle_fast_access` ⇒ покрывает и клавишу `B`, и кнопку HUD 13.
  ⛔ Откат в руки при ПУСТОМ кольце не тронут: `0x516A4F test eax,eax / je 0x516A81` [ДИЗ] — «в
  рюкзаке нечего перебирать, активным остаётся то, что в руках».
  ⚠️ [ВЫВОД ПОРТА] уже посаженный курсор при повторном `B` не сбрасывается: стратегия оригинала
  живёт в `inv+0x11C`, `sub_51FC00` её не сносит, а разрушителя разведка не нашла
  (`recon-fastaccess-hands.md`, `UNRESOLVED-5`).
* ✅ **Исправлено расхождение 2026-08-14 (та же жалоба, третья половина — та, что ВИДНО): модель в
  руке следует за активным предметом.** Порт брал модель из слота `hands`, запечённую на загрузке,
  поэтому пистолет оставался нарисованным на теле даже когда активной становилась аптечка.
  `GraphHuman` слот 9 (`sub_548020`) читает `sub_516A10(инвентарь, 0x305)` — АКТИВНЫЙ предмет — и
  отдаёт имя модели в `Person::sub_449850` [ДИЗ `0x548098`/`0x54809F`/`0x548105`,
  `docs/audit/recon-fastaccess-hands.md` §4]; слот 3 в `sub_548020` не читается вообще.
  Проводка: `GameScene::active_prop_kind` + `take_held_kind_changes` (кадровый дифф) →
  `GpuLevel::set_character_held_kind_override` → `SkinPass::set_held_kind`.
  ⚠️ **Маска `0x305` НЕ воспроизведена побитно.** Смыслы битов не разобраны (`UNRESOLVED-3`); порт
  спрашивает активный предмет маской «любой класс» и отсеивает его по
  `carried::fits_in_hands` — шесть классов из белого списка `sub_52D0E0`. На модели предметов порта
  два ответа совпадают. [ВЫВОД ПОРТА]
  ⛔ **Класс держания (`0x40` против `1`, ветвление `sub_548020` по `ThingInfo+0x14`) не тронут** —
  это `UNRESOLVED-4` разведки. Меняется только ИСТОЧНИК модели; анимационная колонка тела
  остаётся загрузочной (`PopulationPlacement::weapon_class`).
* ✅ **Исправлено расхождение 2026-08-20: торговец теперь РИСУЕТСЯ** (замер владельца: «Сам-Ли не
  оказалось в доме» на `china_town`). Тело размещалось и логика его знала, но фигуры на карте не
  было ни у одного из трёх торговцев: расстановка пропускала всю секцию `traders` с обоснованием
  «никакая таблица скинов и видов не стоит за личностью торговца». Обоснование было ложным —
  [ДАН] `Scripts/Logic/traders.txt` несёт строки `skin` и `animations` на каждую из пятнадцати
  колонок (`samlee` → скин `samlee`, виды `scripts/species/dwarf.txt`), и порт их уже разбирал:
  `TraderInfo::skin` / `TraderInfo::animations` лежали разобранными и не читались никем.
  ⚠️ Побочное следствие, записанное честно: на `china_town` число размещений и число рисуемых тел
  теперь СОВПАДАЮТ. Перевод «размещение → рисуемое» от этого не стал лишним (нумерации расходятся
  на любом пропуске), но тест, сторожащий его через неравенство чисел, переписан на свойство.
* ✅ **Добавлено 2026-08-20: реплики о составе отряда** (замер владельца: «когда персонаж вступает
  в отряд, он говорит своё, а остальные откликаются» — у порта не звучало ничего). Это озвучка
  строки `teammate` таблицы `Scripts/species/sounds.txt`, а не диалог: `sub_5287F0` шлёт новичку
  событие `46` (`come:`), затем обходит отряд и шлёт `47` (`new:`) каждому, кроме него; уход —
  зеркально, `dismiss:` и `leave:`. Кубик бросает каждый сам (`sub_445AD0`), реплики выстраиваются
  в единственную последовательную очередь звука (`sub_444510` / `sub_44A6A0`), группа плоская
  (`character2d`, байт `+0x45` статической записи). Текста нет вовсе — на экран идёт только
  `aiu_join` / `aiu_leave`.
  ⚠️ **Кубик — CRT `rand()` MSVC, не `Lehmer`** (`crate::logic::rng::CrtRand`): `srand` в импортах
  нет, значит зерно `1`. Поток отдельный от кубика сцены, чтобы звук не сдвигал арифметику боя.
  ⚠️ Соответствие `46 → come` / `47 → new` снято разведкой с таблицы переходов Hex-Rays, а не
  побайтово: при ошибке новичок скажет приветствие вместо «я в деле».
* ✅ **Исправлено расхождение 2026-08-20 (замер владельца: «оружие не рисуется в руке после того,
  как предмет переложили»).** Карта моделей была ключована СЛОТОМ и построена по телу на загрузке
  (`PopulationPlacement::prop_kinds`), поэтому предмет, переехавший в другой слот, из неё выпадал:
  у Джоба дробовик, переложенный в руку, не рисовался, а у хакера оружие работало только потому,
  что лежало в руке с самой загрузки. Оригинал таблицы не держит вовсе — `sub_548020` каждый раз
  перечитывает запись самого предмета и отдаёт имя модели в `Person::sub_449850` [ДИЗ `0x548105`].
  Теперь у порта карта одна на уровень и ключуется ИМЕНЕМ МОДЕЛИ (`GameScene::prop_kinds`), а имя
  берётся из предмета в момент отрисовки (`GameScene::prop_kind_of`). Заодно ожил и перенос
  предмета между телами.
  ⚠️ **Остаётся расхождением:** карта заполняется на ЗАГРУЗКЕ, потому что после сборки
  `PreparedLevel` новый character kind добавить некуда. Модель, которую не принесло на карту ни
  одно тело, в руке не появится.
* ⚠️ **Из четырёх условий шага курсора `sub_5830C0` воспроизведены три.** Не воспроизведены:
  `sub_52D0B0` (вес/совместимость — «хватает ли силы» `sub_52CC20` и «совместим ли костюм с
  оружием», строка `incompatible_suit_and_weapon`) и `sub_583CD0` (склейка одинаковых `Info`: два
  одинаковых стимулятора дают в оригинале ОДНУ позицию перебора, у порта — две). ⇒ порт даёт
  задержаться на предмете, который оригинал бы пропустил по весу, и проходит по дублям дважды.
  Дедуп `sub_583CD0` доказан только [ВЫВ] по псевдокоду и сознательно отложен.
* ⚠️ **Ключ ищется вручную, автоматического прохода `sub_566F50` у порта нет.** В оригинале дверь
  сама перебирает `sub_520630(боец, it, 8, 128)` и печатает `gf_need_key` / `gf_key_used`; ключ в
  руки не берётся и в быстром доступе не участвует — здесь порт совпал (ключ отсеян белым
  списком), но своего прохода по ключам не завёл. Отдельная задача.
* ✅ **Расхождение закрыто 2026-08-14: бросок берёт АКТИВНЫЙ предмет с маской `772`.**
  `GameScene::throw_between` и ветка броска в `fire_between` спрашивают
  `GameScene::throw_item_slot_of` ≙ `sub_516A10(inv, 772)` — тот же вызов, с которого начинает
  `ThingThrowManager` (`sub_5AE600`) и вторая ступень `AttackCursorMgr` (`sub_571250`/
  `sub_568EB0`). Было `carried::grenade_slot`, слот 3. ⇒ граната под курсором быстрого доступа
  теперь бросается ИМЕННО она, а при активном оружии броска нет вовсе (ранний `nullptr`, как у
  выстрела с маской `1`) — оригинал в этом состоянии стреляет. Маска — все три бита `4|256|512`:
  камера и щит проходят её наравне с гранатой.
  ⚠️ **Остаётся:** арифметика броска у порта есть только для гранаты (`grenades.txt`), поэтому
  камера и щит доходят до поиска строки гранаты и там отказываются. Это пробел арифметики, а не
  источника предмета; разделения смыслов битов `4`/`256`/`512` у разведки тоже нет
  (`recon-active-item-consumers.md`, `UNRESOLVED-4`). Полёт, отскок и цепь взрывов по-прежнему не
  моделируются (задача E1 очереди) — граната детонирует в точке приземления.
* ⚠️ **Две карты классов в порте не совпадают по ключу.** `logic::carried::class_bit` — точная
  таблица одиннадцати бит; `logic::slots::kind_of` (M8, блок слотов) до сих пор складывает
  `{32, 256, 512, 1024}` в один `Kind::Handheld = 256` и относит туда же КЛЮЧ и запись
  энциклопедии. Для `group_accepts_kind` четвёрка неразличима и ответ верен, а вот ключ
  `slots::kind_of` пустил бы в руки. Живого потребителя у этого расхождения нет (перебор и
  активный предмет ходят через `class_bit`), но `slots::can_take` для ключа в руки отвечает
  неверно — долг блока слотов, не этой задачи.
* ⚠️ **Подпись `ammo_desc` у не-оружия пуста.** В оригинале ветки `sub_56F750` (аптечка) и
  `sub_56F640` (граната/камера/щит/сканер) тоже что-то пишут (`sub_55EE80` / `sub_55ED90`), и что
  именно — не разобрано. Порт пишет пустую строку: выдумывать формат нечем.
* ⚠️ **Уведомление `0x1F`** (`sub_51FC00` поднимает его для обновления панели) объектом не
  воспроизводится: HUD порта пересобирается из `hud_state()` каждый кадр.
* ⚠️ **Сознательно не портировано из раскладки оригинала:** `F5`/`F9` (нет системы сохранений);
  Numpad `−`/`+` (у порта нет понятия этажа — `FloorVisibility` двоичная); `Ctrl`+цифра /
  `Alt`+цифра (`sub_56B830`/`sub_56B990` не разобраны); `Tab` (какой из двух оверлеев
  `sub_547CC0(0/1)` соответствует портовскому `L` — не доказано); `C` (`sub_56AE20`, смысл не
  разобран).
* ✅ **Добавки порта, которые НЕ занимают чужого места:** `P`, `V`, `Z`, `K`, `F`, `T`, `G`, `H`.
  Игровая форма оригинала не обрабатывает ни одной клавиши из `A D F G H K O P Q U V X Y Z`
  [ДИЗ, перебор всех 56 байт состояния клавиш в корпусе]. Прежняя запись очереди «`M`, `C`, `T` в
  порте занимают чужие места» **отозвана**: `M` в порте ведёт в игровое меню (то же, что в
  оригинале), `C` не привязана вовсе, `T` живёт под отладочным флагом `-freelook`.

## B2b/B3 (2026-08-14) — экран настроек и внутриигровое меню

Разведка: `docs/audit/recon-ingame-menu.md` (три режима `sub_4807E0`, пауза `FormMgr::pump`,
кнопки `back`/`exit`), `docs/audit/recon-options-screen-apply.md` (`ok`/`cancel`, пять немедленных),
`docs/audit/recon-options-tabs-widgets.md` (виджеты, формулы). ⚠️ Не путать с секцией `## M8/B3`
выше — та про инвентарь и торговлю, это другой блок с тем же именем.

* ✅ **«Экран пересоздаётся при каждом открытии» — ЗАКРЫТО 2026-08-14.** Диалог строится один раз и
  ПАРКУЕТСЯ при закрытии, на обоих путях: внутриигровом (`GameScene::parked_options` ≙ `sub_465160`
  «создать, если надо» + `back` = `controller->slot1()` = только `active := false`, §5.1) и в меню
  (`MenuScene::parked_options` ≙ `sub_47B240`, который ищет форму по имени через `sub_48A730`
  «найти, построить только если нет», и ничего не разрушает). «Подвигал гамму → `back` → снова `M`»
  показывает ползунок там, куда его двигали, и следующий `ok` применяет ту старую правку; вместе с
  ней переживают закрытие открытая вкладка и выбранный совет дня.
  ⚠️ Расхождение формы, не поведения: у оригинала это ОДИН объект с флагом `active`, у порта два
  поля (`options` = поднят, `parked_options` = отложен). Так сделано потому, что `options.is_some()`
  для дюжины читателей означает «меню открыто» — включая паузу тика; флаг вместо этого дал бы каждому
  из них возможность ошибиться.
* ✅ **«Настройки, изменённые внутриигровым меню, не доезжают до ИДУЩЕГО уровня» — ЗАКРЫТО
  2026-08-14.** `GameScene::refresh_live_settings` сверяет пять значений раз за кадр и пишет поле
  сцены только тогда, когда значение в реестре СДВИНУЛОСЬ (иначе тик затирал бы то, что пиннят
  захват и тесты). Гейт — `tests/level_live_settings.rs`.
  ⚠️ Осталось расхождение помельче, и оно записано здесь честно: оригинал читает ключ по месту
  потребления (у каждого `Person` свой ctor), порт сверяет реестр раз за кадр. Наблюдаемо это одно
  и то же везде, кроме `anispeed`: порт МЕРЯЕТ скорости корневого движения на загрузке, поэтому при
  смене ключа он их перемасштабирует (`rescale_walk_speeds`) — величина точная (скорость строго
  пропорциональна `anispeed`), но тело, уже идущее по маршруту, сохраняет старый темп. Последнее —
  тоже поведение оригинала: `endTime` фиксируется в момент НАЧАЛА ходьбы (`0x456734 divss`).
* ⚠️ **Движковая половина воспроизведена только у ГАММЫ** (`logic::options::poke_engine`).
  `set_engine_gamma` ≙ `sub_4ACDA0`: отдельная процессная ячейка ≙ `dword_6F3640`, которую читает
  проход вывода кадра, — именно отдельная, потому что сеттер ползунка (`sub_480740`) реестр НЕ
  пишет, и гамма, проведённая через реестр, не светлела бы при таскании и не возвращалась бы по
  `cancel`. Остальные четыре ⚡ записи не проведены и **заблокированы чужой работой**: три громкости
  (`sub_40CD30`/`sub_40CD60`/`sub_40CF50`) ждут громкости у ГРУППЫ в `muffle` (там только мастер, и
  отображение категорий на каналы противоречит замеру), чувствительность (`sub_4AD680`) — ждёт
  множителя чувствительности мыши, которого у порта нет вовсе.
* ⚠️ **Звука у кнопок диалога нет** — `HotspotSounds::default()`, хотя `button_sound_pushed` есть
  в таблице у всех десяти кнопок (`options_top_button`, `options_button_ok`, …). Тот же
  предсуществующий долг M1, что и у кнопок меню.
* ✅ ~~**Режим 2 (`LoadOnly`) конструируется только в тестах**~~ — KDR-71 провёл вход в рантайм:
  окно конца игры (`loosegame` → `end_game(false)`) строит диалог в режиме 2. Панель `SaveLoad`
  по-прежнему не рисуется, а «ok» режима 2 уходит в главное меню — см. отдельную запись
  «Окно режима 2» ниже. Кнопки `save`/`load` в режиме 1 **видимы и инертны** — прятать их было
  бы вторым расхождением, оригинал их показывает.
* ⚠️ **`Options` не входит в `IN_GAME_SCREENS`** — структурное решение порта: в оригинале это
  дочерний экран `GameScreen` (`Screens::show(7)`), в порте — отдельный оверлей, потому что
  табличный рендерер экранов нарисовал бы поверх собственного виджета.
* ⚠️ **Камера под открытым меню продолжает слушать ввод.** В оригинале её ведёт тот же
  `sub_569F30`, который пауза и отключает, значит она замирает вместе с уровнем. Порт камеру не
  глушит сознательно (разведка §4.3 доказывает лишь, что камерного ГЕЙТА `sub_522510(0)` в этом
  пути нет, — это не то же самое, что «камера жива»).
* ⚠️ **Вопрос да/нет — состояние, а не вложенный модальный цикл.** `sub_47A9C0` в оригинале
  блокирует и возвращает `int`; на `winit` так нельзя, поэтому порт держит его как поле и
  прокачивает событиями.

## Раунд 7 (2026-08-15) — камера, гейт выстрела, кольцо выделения

### ✅ Что перестало быть расхождением

* **Множитель чувствительности мыши.** Запись «у порта нет множителя чувствительности вовсе»
  (секция A3, «ключи, у которых потребителя в ПОРТЕ нет») **снята**: `system.input.sensitivity`
  теперь живёт в `GameScene::mouse_sensitivity`, копится в дельту ввода ровно там, где оригинал
  держит его в устройстве ([ДИЗ] `0x4AD1AA`), и следует реестру живьём (⚡ запись, `sub_4AD680`).
* **Порог доворота перед выстрелом.** Запись «поле, которое читает слот 23, UNRESOLVED» **снята**:
  поля нет, это литерал `0x6849E0` = π/60 = 3°, потерянный Hex-Rays вместе с операндом `movsd`.

### Расхождения, которые эта работа ЗНАЕТ и оставляет

* ⚠️ ~~**Курсор при орбите замораживается «по-портовски».**~~ **ОТОЗВАНО тем же днём**
  (`d739170`): заморозка сломала ходьбу целиком. Порт следует за движением и во время орбиты;
  актуальное состояние — секция «Раунд 9» ниже.
* ⚠️ ~~**`cursor_screen` держится в ОС-пикселях.**~~ **СНЯТО 2026-08-15**: `cursor_screen` больше
  не ОС-позиция вовсе, а собственный курсор порта на счётчиках устройства и с чувствительностью
  оригинала — секция «Раунд 9» ниже.
* ⛔ **Кольцо выделения — данные оригинала, вызывающий ПОРТА.** `small_selection` (`3DEffects.txt`):
  два слоя `SelectionEffect`, `selection_1` 12 точек по 0.007 и `selection` 6 точек по 0.012, оба
  радиусом 0.5, `AngVel=0.6` — всё это [ДАН], и движение точки снято с класса ([ДИЗ], vtable
  `0x68B898`: угол `fmod((sin(phase)·0.37 + t)·AngVel, 2π)`, яркость `sin·55+200` в три канала).
  **Неизвестно КТО в оригинале просит эту систему.** Единственный потребитель строки — слот 24
  `RealEntity::SetEffect`, у которого ноль прямых вызывающих, ни одного косвенного с литералом `3`
  и замкнутая на себя охрана флага; цепочка выделения (`Selector` → `SetActive` → событие `11`)
  слота 24 не трогает. По корпусу подсистема недостижима, что опровергается скриншотом владельца.
  ⇒ **порт зовёт кольцо от собственного выделения.** Разбор и следующий лид (Frida-хук на
  `sub_49EA10`) — `docs/audit/recon-selection-marker.md`.
* ⚠️ **Раскладка точек по кругу — [ВЫВ], а не [ДИЗ].** Шаг взят `4π/N` с доворотом каждой нечётной
  точки на `AngDelta`, то есть `N/2` ПАР. Это единственное прочтение, при котором `AngDelta` вообще
  что-то значит, и оно подходит обеим шипнутым строкам (12 и 6 чётны). Захват оригинала с
  равномерными точками опроверг бы его — место правки одно,
  `level::particles::SelectionSystem::sprites`.
* ⚠️ **Качество эффектов кольцо не прореживает.** Все остальные классы множат `MaxPartNum` на
  глобал качества; здесь `PartNum` точный, потому что это маркер интерфейса, а не декорация.
  В оригинале не проверено.

## Раунд 9 (2026-08-15) — у порта появился СВОЙ курсор

Жалоба живого прогона: «доводишь курсор до края экрана — камера почти никогда не начинает тянуть
уровень; в оригинале курсор у края прилипает». Разведка — `docs/audit/recon-edge-scroll.md`,
арифметика доказана исполнением (`oracle/gold/cursor_*.tsv`, `tools/gen_gold_cursor.py`).

### ✅ Что перестало быть расхождением

* **«У порта нет собственного курсора».** `GameScene::cursor_screen` теперь ≙ `CMouse+0x10`/`+0x14`:
  копится из относительных счётчиков устройства с чувствительностью ([ДИЗ] `0x4AD1B7`, `0x4AD1F3`)
  и зажимается в `[-1, W] × [-1, H]` ([ДИЗ] `0x46AE56`: `sub_4AD600(-1, -1, width, height)`).
  Модуль — `logic::cursor`, вход — `GameScene::advance_own_cursor`/`place_own_cursor`.
* **Краевой скролл «почти не ловится».** Пороги не менялись ни на единицу; чинился ИСТОЧНИК
  позиции. Обе точки насыщения (`-1` и `W`) лежат внутри полосы (`x < 2.0`, `x > W - 3`), поэтому
  промахнуться мимо неё нельзя. Второй половиной дефекта была подстановка центра экрана при
  неизвестной позиции в `drive_camera_input` — её больше нет.
* **Стартовая позиция курсора.** Была «неизвестна, порт брал центр как разумный дефолт» — теперь
  это [ДИЗ]: `sub_46AE20` зовёт `sub_4AD640(width >> 1, height >> 1)` (`0x46AE61..0x46AE79`).
* **Картинка курсора гасла у левой/верхней кромки.** `cursor_blit` отказывался рисовать при
  отрицательной координате; оригинал берёт `max(mouseX, 0)` и рисует. С курсором, который стоит на
  `-1` штатно, это перестало быть теоретическим случаем.

### Расхождения, которые эта работа ЗНАЕТ и оставляет

* ⛔ **`SetCursorPos` (`sub_48DE70`) НЕ воспроизведён — решение порта, и оно осознанное.**
  Оригинал в оконном режиме каждый кадр возвращает системный указатель на край окна, потому что
  запереть его было нечем: ни `ClipCursor`, ни `SetCapture`, ни `ShowCursor` в импортах образа нет
  ([ДИЗ], полный обход директории импорта PE). Порт берёт настоящий замок:
  `CursorMode::Captured` -> `winit CursorGrabMode::Locked`, на macOS это
  `CGAssociateMouseAndMouseCursorPosition(false)` — указатель не едет вовсе, а относительные
  счётчики идут. Это строго сильнее варпа: варп срабатывает только когда свой курсор УЖЕ упёрся, а
  ОС-указатель к тому моменту мог выйти за окно, после чего macOS перестаёт слать
  `NSEventType::MouseMoved` в приложение (`winit 0.30.13`, `platform_impl/macos/app.rs:107`) и
  относительное движение умирает посреди штриха. Наблюдаемое отличие от оригинала одно: пока
  уровень открыт и окно в фокусе, системный указатель заперт в окне.
* ⛔ ~~**Указатель ставится в центр окна ОДИН раз, на переходе в захват.**~~ **СНЯТО тем же днём,
  по второму живому прогону.** Варпа больше нет: захват теперь начинается с нажатия кнопки В НАШЕМ
  окне, переставлять нечего, а вред был бы прямой — `Locked` морозит указатель там, где застал, и
  сцена морозит свой курсор там же; варп в центр развёл бы эти две точки.
* ⛔⛔ **Замок держится ТОЛЬКО пока зажата кнопка камеры — правка по живому прогону 2026-08-15.**
  Первая редакция запирала указатель на всё время уровня, и владелец получил намертво стоящий
  курсор: «свободного курсора теперь нет, он приклеен к центру экрана». Причина платформенная и
  опровергает довод, которым выбор был обоснован: на macOS `CGAssociateMouseAndMouseCursorPosition
  (false)` оставляет приложению `*MouseDragged`, но **свободное `MouseMoved` до окна не доходит**.
  Отсюда наблюдавшаяся пара — камера правой кнопкой крутилась, а курсор не двигался вовсе.
  ⇒ замок и заморозка позиции включаются и гаснут вместе с жестом камеры; вне жеста указатель
  свободен, позицию кладёт ОС (`UiEvent::CursorPosition`), системная стрелка спрятана
  (`CursorMode::Hidden`), картинку рисует порт.
* ⚠️ **Насыщения курсора на `-1`/`W` вне жеста камеры НЕТ.** У оригинала мышь, уехавшая за край,
  давит в границу вечно; у порта ОС останавливает указатель на `0` / `width - 1`, то есть на пиксель
  раньше. Полоса краевого скролла от этого не пропадает (`0 < 2.0` слева, `W - 1 > W - 3` справа),
  но становится на пиксель уже. Арифметика самого зажима воспроизведена точно и доказана золотыми
  таблицами (44 625 точек, `tests/oracle_cursor.rs`); расходится не она, а диапазон, который до неё
  доезжает.
* ✅ ~~**Заморозки курсора при орбите по-прежнему нет.**~~ **СНЯТО В ТОМ ЖЕ РАУНДЕ** (`fd574ed`):
  заморозка заведена сразу после фундамента и расхождением больше не является. ≙ `CMouse+0x64`
  ([ДИЗ] `0x402E4A` пишет байт из «правая или средняя зажата», `0x4AD1D8 jne` тогда перескакивает
  блок зажима позиции), при этом накопитель камеры (`CMouse+0x18`, `0x4AD1BF`) пишется ДО того
  `jne` и копится по-прежнему — иначе орбита не вращалась бы вовсе.
  ⭐ **Почему на этот раз не сломалась ходьба.** Первая попытка (`c9f6571`, отозвана `d739170`)
  морозила КОПИЮ позиции ОС-указателя, который продолжал ехать, и пик расходился с картинкой. Сейчас
  позиция у порта своя, указатель заперт, курсор рисует порт, а `place_own_cursor` — единственный
  писатель: замороженная позиция и нарисованный курсор физически одно число. Сторожат два теста —
  `the_cursor_stands_still_while_a_camera_button_is_held_but_the_camera_still_turns` (позиция стоит,
  накопитель растёт) и `a_click_after_an_orbit_walks_to_the_hex_under_the_cursor_now` (гейт ходьбы).
* ⚠️ **`UiEvent::CursorPosition` остаётся резервным входом позиции.** Под замком таких событий нет
  вовсе; обработчик живёт ради платформ/настроек, где `set_cursor_grab` не удался, и там курсор
  порта следует за системным. Оригинал абсолютной позиции от ОС не получает никогда.
* ⚠️ **Гейт краевого скролла по виджетам не полон.** В оригинале весь блок стоит под
  `sub_46AC90` -> `sub_479AF0` (hit-test виджета игрового экрана, исключение — `weapon_icon`), то
  есть у нижней кромки, закрытой HUD, скролл не работает. Порт этого гейта в `camera_input` не
  имеет; `GameScene::cursor_over_ui` существует, но в путь краевого скролла не заведён.
* ⛔⛔ **Ширина полосы краевого скролла МАСШТАБИРУЕТСЯ по кадру — решение ПОРТА, принято владельцем
  2026-08-16** (`docs/bugs/2026-08-15-edge-scroll-margin-width.md`, вариант 1 из трёх).
  Оригинал свои `3.0` пикселя не масштабировал ни подо что: `sub_46BCE0` навязывает `800×600` на
  весь экран, другого разрешения у краевого скролла не бывает. Окно порта `1600×1200` даёт ту же
  константу **вдвое уже по доле кадра** (`3/1600` против `3/800`), а на Retina физический пиксель
  ещё и вдвое мельче логической точки, которой двигается указатель — итого прицеливаться в
  ~1.5 логической точки. Это и есть жалоба второго живого прогона раунда 9: «курсор у края экрана
  всё ещё надо ловить».
  ⇒ `camera_input::edge_scroll_margin_scale(width) = width / 800`, и обе полосы едут за ним:
  ближняя `3·k − 1`, дальняя `3·k`. Единица ближней полосы — нижняя граница курсора
  (`CURSOR_MIN = -1`, [ДИЗ] `0x46AE56`), свойство ДИАПАЗОНА, а не кадра, и масштабу не подлежит:
  поэтому обе полосы остаются ровно `3·k` пикселя шириной, как у оригинала при `k = 1`.
  ⭐ **Множитель взят не с потолка** — это отношение нынешнего кадра к родному кадру оригинала;
  на `800` он равен единице и все три числа вырождаются в буквальные `2.0` и `3.0`. Сторожит это
  отдельный тест (`at_the_originals_own_frame_the_margins_are_the_originals_asymmetric_literals`),
  чтобы масштаб порта не сдвинул поведение там, где оно измерено.
  ⚠️ Константы `EDGE_SCROLL_NEAR_MARGIN`/`EDGE_SCROLL_FAR_MARGIN` оставлены мерой ОРИГИНАЛА и в
  игровом пути больше не участвуют — на них стоят золотые таблицы курсора.

## Экран загрузки уровня, раунд 10 (`shell/loading_screen.rs`)

### ⛔ Заглушка `[PLEASE STAND BY]`: картинка та же, ПРИЧИНА другая

`stand_by_frame` рисует `pictures/interface/hourglass.tga` (340×430) по центру чёрного кадра
800×600 перед стартом загрузки — ровно ту картинку и ровно на том шве, где её видит игрок
оригинала. **Механизм при этом не воспроизведён, и подменять одно другим нельзя.**

* В ОРИГИНАЛЕ картинку кладёт `sub_492DF0` как **побочный эффект пересоздания устройства**:
  `sub_48E250` (единственный вызывающий) меняет видеорежим с жёстких меню'шных 800×600 на игровые
  `system.video.width/height`, и сразу за пересозданием блитит `hourglass.tga` `[ДИЗ]`. Отдельного
  «экрана ожидания» в движке нет вовсе — это заплатка на время, пока устройства фактически нет.
  На пути «новая игра» режим меняется дважды-трижды (вход/выход плеера роликов + `sub_4797D0(1)`
  в ctor `Internal`), поэтому вспышек тоже несколько
  (`docs/audit/recon-new-game-call-tree.md` §5).
* В ПОРТЕ устройство одно, окно одно, видеорежим не переключается и пересоздавать нечего. Кадр с
  песочными часами рисуется **по решению порта** — потому что владелец захотел видеть на этом шве
  то же, что видел в оригинале, а не потому, что порт повторил механизм.

⇒ Следующая сессия, которая найдёт этот кадр в коде, обязана прочитать его как ВЫДУМКУ ПОРТА С
СОГЛАСИЯ ВЛАДЕЛЬЦА (2026-08-15), а не как перенос. Если у порта когда-нибудь появится настоящая
смена видеорежима, эту заглушку надо будет привязать к ней — или убрать.

### Прочее по этому экрану

* ~~**Розыгрыш картинки — генератор ПОРТА.**~~ **Закрыто 2026-08-21.** Число даёт тот же
  `rand()`, что и оригинал (`logic::rng::crt_rand`): импорта `srand` в образе нет, поток стартует
  с единицы и общий на всю игру. Родной баг `rand() % (n − 1)` (последний файл списка не выпадает
  никогда: `loading_09.tga` и `progress_04.tga`) воспроизведён по-прежнему. Сам `n − 1` снят с
  ПСЕВДОКОДА `sub_473FE0`; дизассемблер блока не снимался — это и остаётся оговоркой
  (UNRESOLVED-4 отчёта `docs/audit/recon-loading-screen.md`), как и то, зовётся ли `rand()` на
  ветке с одним файлом.
* ⚠️ **Порядок перечисления каталога — лексикографический, и это вывод порта.** Оригинал берёт
  порядок `FindFirstFile`; у порта каталог — оверлейный индекс, и `Assets::list_directory`
  сортирует. От порядка зависит, КАКОЙ файл станет последним и потому недостижимым.
* ⚠️ **Выравнивание строки статуса — `hcenter|vcenter` по решению порта.** UNRESOLVED-2 разбора:
  что кладёт слот `+188` текстового виджета (аргумент `12`) и есть ли обрезка/перенос по ширине,
  дизассемблер не снимал.
* ⚠️ **`0xFFDD77` прочитан как RGB.** UNRESOLVED-3 разбора: RGB это или BGR, не проверено. Порт
  выбрал RGB, потому что так цвет и есть «тёплый жёлтый», как его называет отчёт; как BGR он был
  бы голубоватым. Проверяется скриншотом оригинала, а не рассуждением.
* ⚠️ **`Scripts/Interface/LoadingScreen.txt` порт не читает.** Таблица объявляет ровно один виджет
  `background 0,0,800,600` с картинкой по умолчанию, которую конструктор оригинала тут же
  перезаписывает случайной; полосу, заливку и строку статуса создаёт код. Утверждение держится
  тестом на шипнутых данных
  (`the_shipped_sheet_carries_nothing_but_the_background_widget`), а не на слово.
* ⚠️ **UNRESOLVED-5 спеки остаётся открытым:** после входа в игру корень интерфейса оригинала
  встаёт в реальное разрешение (`sub_4BA8C0(0, 0, sub_493130(), sub_493140())`), а полоса при этом
  берёт абсолютные 800×600-числа из `Scripts/progress.txt`. Порт рисует экран на холсте 800×600 и
  масштабирует его ЦЕЛЫМ множителем (`skin_ui::window::letterbox`); совпадает ли это с тем, что
  видно в оригинале на не-800×600 режиме, проверяется только глазами.

## Экран загрузки, задача C (2026-08-15) — порядок восьми фаз

Восемь фаз `ld_loadlevel*` больше не выстреливают пустым циклом в конце загрузчика: каждая
объявляется ровно перед своим шагом (`level/scene.rs`,
`load_from_bytes_with_trace_and_phase_and_incoming`). Из этого следует ровно одно расхождение, и
оно записано здесь, а не спрятано перестановкой загрузки.

### ⚠️ Порядок эмиссий у порта ДРУГОЙ, и переставлять его нельзя

| | порядок |
|---|---|
| оригинал, `sub_41EF70` (`level::trace::LEVEL_LOAD_STAGES`) | `level → geom → pass → obj → lght → eff → sound → end` |
| порт, `level/scene.rs` | `level → geom → obj → lght → end → eff → pass → sound` |

Разъехались две фазы:

* **`ld_loadlevelpass` (проходимость)** — у оригинала третья, у порта седьмая. `.grid` порт читает
  в самом низу тела загрузчика (`load_grid`), потому что от него зависит вся расстановка
  населения, а она у порта идёт последней.
* **`ld_loadlevelend` («кэширование...»)** — у оригинала последняя, у порта пятая. Это
  `assemble_static_level`: сведение кусков, материалов и текстур в один `PreparedLevel`, и оно
  обязано случиться до эффектов, которые в этот же `PreparedLevel` дописывают ореолы и партиклы.

⛔ **Двигать шаги загрузчика ради совпадения порядка запрещено.** Порядок работы — это поведение;
порядок отчёта о работе — это отчёт. Перестановка настоящей загрузки ради красивой строки в трассе
меняет первое ради второго. Фазы посажены ПО СМЫСЛУ шага (геометрия, объекты, освещение,
кэширование, эффекты, проходимость, звуки), а расхождение зафиксировано тестом:
`tests/oracle_level_trace.rs::PORT_LOAD_STAGE_ORDER`.

**Что при этом НЕ расходится:** набор фаз (все восемь, ни одной лишней), их условность
(`ld_loadlevellght` не эмитится при `system.video.lightmaps 0`, как и у оригинала) и арифметика
позиции полосы вместе с shipped-багом «эффекты берут диапазон кэша» — она живёт в
`level/load_progress.rs` и доказана исполнением байтов оригинала.

### ⚠️ Проверка «оригинал — подпоследовательность порта» СНЯТА

`tests/oracle_level_trace.rs` до этого дня требовал, чтобы захваченный с оригинала порядок был
подпоследовательностью портового. Проверка была зелёной **именно потому, что порт эмитил шесть
фаз пустым циклом в правильном порядке уже после загрузки** — она сторожила порядок цикла, а не
порядок работы. Теперь сверяется НАБОР фаз, а порядок порта прибит отдельной константой.

### ✅ СНЯТО 2026-08-16 — «Полоса молчит на переходе между картами»

Запись держалась ровно один день. `GameScene::go_through_exit` теперь получает ручной презентер из
`SceneCtx::present` и заворачивает `load_arriving` в
`shell::loading_screen::with_loading_screen`: переход между картами показывает ТОТ ЖЕ экран, что и
запуск игры. Причина, по которой полоса молчала («у тика нет ни рисовалки, ни present'а»), устранена
задачей D — драйвер `skin_ui` отдаёт поверхность в `tick`/`on_event` через
`skin_ui::scene::Presenter`.

## Экран загрузки, задача D (2026-08-16) — ОТКУДА берётся present

⭐ **Расхождение по МЕХАНИЗМУ, не по картинке.** У оригинала present во время загрузки — прыжок
через глобальный указатель (`sub_4931C0` = `jmp dword_70D994`), и загрузка крутит кадры сама, не
возвращая управление никому: цикла сообщений внутри неё нет вовсе (спека §1.9). Порт устроен
иначе — сцена отдаёт `Canvas`, презентует драйвер, — и чтобы блокирующая загрузка могла показывать
кадры, драйвер `skin_ui::window` отдаёт сцене `&mut dyn Presenter` в `SceneCtx` на время `tick` и
`on_event`.

**Что при этом НЕ расходится:** загрузка осталась ОДНИМ блокирующим вызовом. Её не режут на кадры,
очередь событий во время неё не крутится, окно на время загрузки не отвечает — ровно как у
оригинала.

⚠️ **Расходится момент СТАРТА загрузки на двух путях из трёх.** У оригинала загрузку начинает та же
функция, что нажала кнопку; у порта на путях «кнопка Новая» и «флаг `-level`» между ними встаёт
сцена-держатель `shell::loading_screen::LoadingScene`, которая переносит старт на ближайший тик.
Причина — у порта в обоих этих местах поверхности ещё нет: `route_scene` вызывается ДО создания
окна, а `MenuScene::act` — из обработчика события. Игроку это видно как один лишний кадр заглушки
`[PLEASE STAND BY]` перед экраном загрузки. Третий путь (переход между картами) держателя не
использует: там живая сцена уже есть, и презентер идёт прямо в `go_through_exit`.

⚠️ **Держатель пропускает свой ПЕРВЫЙ тик** (`LoadingPhase::Warmup`). Драйвер зовёт `tick` из
`about_to_wait`, то есть раньше первого `RedrawRequested`, а окно к этому моменту создано, но не
обязательно выведено на экран (`makeKeyAndOrderFront` отрабатывает на следующем проходе цикла).
Заблокировать процесс загрузкой прямо там значило бы отправить все Present'ы в невидимое окно —
и «экран не увиден» при полностью зелёном гейте. Мера ПОРТА, не перенос: у оригинала этой
проблемы нет, потому что у него нет и цикла сообщений в загрузке. Цена — один кадр.

## Ролики: маска `game.movies` растёт, но `episode1` играть нечем (2026-08-16, раунд 13)

**Что теперь совпадает.** Бит маски `game.movies` взводит ЛЮБОЕ проигрывание ролика, а не только
меню «Ролики»: у оригинала пометка сидит в самом проигрывателе `sub_46BCE0`, который первым делом
прогоняет `sub_40C880` по всему полученному плейлисту (`[ДИЗ 0x46BD9E..0x46BDE0]`) — до настройки
видеорежима и до открытия файлов. Порт держит её там же: [`crate::logic::movies::mark_watched`],
и зовут её все три места проигрывания — стартовые заставки (`shell::app::run` ≙ `sub_46B020`),
`episode1` при входе в новую игру (`MenuScene::entry_film` ≙ `sub_477A90`) и `ok` меню роликов
(`MenuScene::play_film` ≙ `sub_46AF10`).

Из устройства оригинала следуют две вещи, которые легко принять за баги порта:

* **ролик помечается просмотренным по ЗАПРОСУ, а не по успеху.** Цикл стоит раньше любого
  открытия файла, так что отсутствующий на диске ролик всё равно попадает в маску;
* **на диск при этом ничего не пишется.** `sub_48FC80` меняет только реестр `dword_70D90C`;
  `system.cfg` дампит `sub_48F120`, а её зовут ровно двое — `sub_4811A0` (кнопка `ok` настроек) и
  `sub_4AE740` (`Shell::~Shell`, выход из игры). У порта это `on_shutdown` в `shell::app::run`.
  ⇒ маска, набранная за сессию, переживает её только через штатный выход из игры.

⚠️ **Дефект ДАННЫХ, не кода: `Video/episode1.h264` не существует.** `[ДАН: ls Video/]` — шипнуты
восемь `.bik`, а офлайн перекодированы только три стартовые заставки (`intro`, `mist_logo`,
`pub_logo`). Поэтому:

* ролик `episode1` при входе в новую игру НЕ играет — `MenuScene::entry_film` печатает строку в
  stderr и уходит прямо на загрузку. Условие входа при этом уже перенесено буквально
  (`stricmp(запрошенный уровень, startlevel)`, `[ДИЗ 0x477B4C..0x477BB8]`), и появление файла
  включит ролик без единой правки кода;
* пять из восьми строк меню «Ролики» по нажатию `ok` ничего не показывают по той же причине.

Подставлять на место недостающего ролика другой — запрещено: это скрыло бы дыру в конвейере
данных под видом работающей фичи. Задача «перекодировать оставшиеся пять `.bik`» — не портовая,
а конвейерная.

## Переход между картами по КОНЦУ ХОДА (2026-08-16)

**Дефект, найденный живым прогоном владельца:** «когда бойца переводишь на точки перехода между
уровнями и отдаёшь ход, вместо перевода его на другую карту продолжается ход AI». Замер: боец
доходил до гекса стыка (h_house, гекс `783`, `Joint:0x1`), `resolve_exit(h_house, 1)` давал
`Arrives{china_town}` — то есть условие выполнялось ПОЛНОСТЬЮ, — а `GameScene::go_through_exit` за
весь прогон не вызывался ни разу: его единственным вызывающим был `Shift`+цифра, приём самого
порта. Конец хода уходил прямо в кольцо ходов.

### Что теперь воспроизведено буквально

* **Триггер — конец хода.** `[ДИЗ 0x56A4A9..0x56A4C4]`: `sub_56A420` по `byte_70DBA4`/`byte_70DC24`
  (DIK `0x1C`/`0x9C`) не завершает ход, а пишет `*(GameForm + 24) = 6`. Решает `sub_569F30`.
* **Условие — И (AND) масок `Joint` всего отряда.** `[ДИЗ]` `sub_566740`: `0x566824 or edi,-1`,
  затем дважды `and edi, [prop + 0xc]` (`0x5668a9`, `0x566965`), и отказ на `edi == 0`
  (`0x566977`) и на `edi == -1` (`0x56697b`). Смещения адресной арифметики пиннят и раскладку:
  ячейка 56 байт, поле `+16` — индекс свойства; запись свойства 48 байт, поле `+12` — `Joint`
  (тот же 48-байтный шаг, которым `sub_532750` разбирает `RegionName:`/`Joint:`/`DynHeight:`).
  ⇒ **уйти может только ВЕСЬ отряд с ОДНОГО стыка**, и пустой отряд не может уйти никогда.
* **Подтверждение обязательно.** `[ДАН]` `str_res.txt:105` `gf_can_exit_level` = «Вы действительно
  хотите выйти на уровень %s?»; `[ДИЗ]` строка `0x69425C` имеет ровно один xref — `sub_569F30`,
  которая форматирует её `LevelName`ом назначения и отдаёт в `sub_550A90` → `sub_46B260` →
  `sub_47A9C0`, тот самый `QuestionBox`. Это не украшение: отряд приземляется на ту же площадку,
  которая на 70 переходах из 87 ведёт обратно, так что без вопроса первый же конец хода после
  прибытия отбрасывал бы отряд назад.
* **Порядок «ход vs выход».** `sub_569F30` в состоянии `6` сначала пишет `this[6] = 4` (передать
  ход) и лишь при подтверждении перезаписывает на `2` (уйти). ⇒ «нет» ход всё равно передаёт,
  «да» — заменяет передачу хода загрузкой карты. Порт делает ровно это.

### Расхождения, которые эта работа ЗНАЕТ и оставляет

* ⚠️ **Выключенных выходов у порта нет.** Оригинал спрашивает у менеджера уровней
  (`dword_70FD74`, слот `9` = `[vtbl+0x24]`; второй его вызыватель — `sub_526E50`, строитель
  подсветки стыков, опрашивающий по ОДНОМУ биту восемь раз), а тот несёт состояние
  `enable_level`/`disable_level` из актов. Сценарного рантайма в порте нет ⇒ **открыт каждый
  выход, объявленный в `levels.txt`**. Подсветка стыков по той же причине показывает все площадки,
  а не только включённые.
* ⚠️ **Кто считается «отрядом» — решение порта.** Оригинал обходит три отфильтрованных множества
  (`sub_566740`: виды `0x700`, `0x100`, `0x200` с фильтрами `0x3b0000`/`0x20000`/`0x10000`), и что
  означают эти маски — **UNRESOLVED**. Порт берёт `team == "player"`, `Section::People`, не технику
  и не труп. Отдельно не расшифрован предикат третьего множества (`sub_517340`: `*(this+52) == 0`)
  — поэтому техника игрока в счёт не идёт вовсе.
* ⚠️ **Первая проверка `sub_566740` не воспроизведена.** До накопителя функция обходит множество
  `0x700` и требует, чтобы у каждого объекта `obj->vt20()->[24]->[280]` байт `+8` был равен `4`,
  иначе отказ. Что это за поле — не прочитано; порт этой проверки не делает.
* **`GameScene::debug_end_turn` намеренно НЕ проходит проверку выхода** — иначе захват-харнесс мог
  бы уронить карту из-под себя, припарковав отряд на стыке. Живой путь только через `Enter` и
  кнопку панели.

## Боевой режим — К1/К2/К3 (2026-08-16)

Разбор целиком — `docs/audit/recon-combat-mode-k1-k3.md`. Золотые таблицы —
`oracle/gold/combat_hostile_faction.tsv`, `combat_hostile_placements.tsv`,
`combat_mode_at_load.tsv`; тест — `tests/oracle_combat_mode.rs`.

### Закрыто

* **К1. Предикат враждебности больше не выдуман.** Было `turn::side_of_team(team) == Enemy`
  (колонка `team`), стало `alignment.is_enemy("player", subteam)` ≙ `sub_576A80`. Расходились на
  **101 расстановке из 3983**; на `command`, `factory` и `suburbia` порт включал бой там, где
  оригинал не включил бы его ни разу.
* **К1. Видимость из предиката убрана.** Она была решением порта, а не оригинала, и была
  единственным источником симптома «комбат мод включается и выключается посреди врагов».
* **К2. Тихий ресинк `sub_5C3AC0` заведён** (`GameScene::resync_combat_mode_silently`) и стоит
  ровно там, где его зовёт оригинал, — перед сборкой уровня, до громкого пересчёта.

### Расхождения, которые эта работа ЗНАЕТ и оставляет

* ⚠️ **Личные счёты `EnemyDetector+0x44` не перенесены.** Оригинал держит вторую карту —
  «id фракции → id СУЩНОСТЕЙ», и техника/робот без «мозга» проверяется по ней
  ([ДИЗ] `0x576C00..0x576C41`). На свежем уровне она пуста, поэтому исход тот же; наполняет её
  обработчик агрессии `sub_575330`, а его в порте нет.
* ⚠️ **Отношения в порте статичны.** `sub_575330` меняет карты врагов/друзей в рантайме
  (выстрелил в мирного — его фракция становится враждебной) и шлёт событие `9`. Порт читает
  `alignment.txt` один раз на загрузке и больше не трогает ⇒ мирный, ставший враждебным, боевой
  режим не включит.
* ⛔ **К3 закрыта ОТРИЦАТЕЛЬНО: событий порт не шлёт и слать пока нечему.** Оригинал шлёт `0x18`
  при входе в бой и `0x17` при выходе, оба под гейтом `[+0x11]`, а гейт этот — **«мы не в середине
  загрузки сейва»** (единственный писатель `sub_5C3830` зовётся из сериализатора чанка
  `game_logic`, `sub_50E9C0`). Ни подписчика на `0x17`/`0x18` в образе не найдено (интерфейс
  опрашивает режим сам, [ДИЗ] `0x467B40..0x467B71`), ни сейвов у порта нет. Заводить и то и другое
  сейчас = писать код, который никто не вызовет, — ровно дефект аудита 2026-08-08.
* ⛔ **Байт `+0x12` («сценарий держит пошаговый движок») не перенесён**: его пишут только акты
  `PoL` ([ДИЗ] `0x630BCB`, `0x63331C`), интерпретатора актов в порте нет.
* ⚠️ **Чем именно труп выпадает из предиката — UNRESOLVED.** Порт хранит своё правило «мёртвый
  никому не враг»; у оригинала кандидат — бит `0x100000` в `entity+8`, но маска обхода `0x3B0000`
  его не отсеивает, значит отсев живёт в «мозге» (`entity+0x14`) либо где-то ещё.
* ⚠️ **Момент пересчёта — надмножество.** Оригинал подписан на четыре сигнала (`7`, `9`, `14`,
  `15`), порт пересчитывает чаще. Пока предикат не зависит ни от чего, что меняется между
  сигналами, разницы это не даёт.

## Сигналы смерти и хода скриптового слоя (2026-08-18)

Задача A5 подключила `.act`-скрипты к игре и в двух местах приняла решение там, где разведка
писала «не установлено». Разведка закрыла оба вопроса дизассемблером
(`docs/audit/recon-script-08-death-and-turn-signals.md`); в этом файле они раньше не значились —
оба жили доккомментариями в `crates/kdgame/src/logic/pol/runtime.rs`. Записаны здесь как история
и как разбор двух исходов, которые из зелёного гейта не видны.

### ✅ СНЯТО — «на любую смерть шлём оба сигнала»

Было: `PolRuntime::body_died` слал `on_kill` и `on_dead` подряд, потому что «чем они отличаются —
UNRESOLVED-4, а молчащий `on_dead` тише ломает кампанию, чем лишний `on_kill`».

Стало ([ДИЗ] `sub_5D0020`): `on_dead` (kind 1) шлётся безусловно (`0x5d01bb`), `on_kill` (kind 0) —
только когда убийца существует и его байт стороны равен 4 (`0x5d0197 call 0x516670`,
`0x5d019c cmp eax, 4`, `0x5d019f jne`). Ключ ОБЕИХ эмиссий — `sys_id` жертвы. Порт вычисляет
предикат в `GameScene::retire_dead_body` через `turn::side_of_team` и передаёт булевым.

Цена ошибки была не теоретической: у `lor` в кампании есть и `on_dead(lor)` (проваливает квест),
и `on_kill(lor)` (ссорит с охраной бара), а `kill_moru = on_kill(moru) : exp(-500) &
alignment(samlee,player,enemy)` снимал бы у игрока 500 опыта за мору, застреленную синдикатом.

### ✅ ПОДТВЕРЖДЕНО ВЕРНЫМ — «`on_start_turn` = ход ИГРОКА»

Домысел A5 совпал с оригиналом, но обоснование было выведено из данных, а не из образа, и потому
считалось расхождением. Теперь оно снято [ДИЗ]: наблюдатель `sub_556210` на сообщении `2`
открывается `0x5563ca cmp dword ptr [eax], 4` / `0x5563cd jne` — стороны `2` (враг) и `8`
(нейтралы) до скриптов не доходят вообще. Вне боя пара `{4,1}`/`{4,0}` уходит на шину как обычно
(`0x557224 je 0x557386` — кольцо не проворачивается), поэтому `nturns` растёт и на мирных картах.

⚠️ Совпавшее поведение при выведенном обосновании — это удача, а не проверка: тот же приём в
`registry.rs` («id — хеш имени») совпал случайно и разошёлся бы на следующем случае.

### Заодно заведено

`on_end_turn` (`ONETURN_SIGNAL`, токен 123, kind 5, эмиттер `sub_5CFBE0`) шлётся из
`GameScene::pump_turn_ring` на конце хода стороны игрока. ⚠️ **В шипнутой кампании 0 подписчиков**
(все 53 файла, включая 35 закомментированных наследников Power of Law) — сигнал заведён ради
полноты рантайма: движок его действительно отправляет, а парсер порта ключевое слово уже принимал.
Проверяется тестом с СОБСТВЕННОЙ кампанией (`tests/logic_pol_wiring.rs`), потому что на шипнутых
данных наблюдать нечего.

## Сущности, двери и отряд — сессия C, задача C2 (2026-08-19)

Разведка: `docs/audit/recon-script-09-spawn-phase-and-scripted-spawn.md` §4/§5,
`docs/audit/recon-script-04-acts.md` §Q6, `docs/audit/recon-script-06-campaign.md` §Вопрос 6.
Контракт шва — `docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md`.

### ✅ `disappear(X)` помечал тело, а не удалял — ЗАКРЫТО задачей `R4a2` (2026-08-23)

Оригинал (`PoL::DisappearAct`, `sub_633460`) в цикле зовёт `sub_5C6960` и **вычёркивает сущность
из реестра уровня целиком**. Порт ставил флаг `PopulationPlacement::vanished` и оставлял элемент
в векторе.

Причина была структурной: `GameScene::population_placements` адресовался ИНДЕКСОМ из десятка мест,
и удаление элемента молча перенумеровало бы их все. Решение принял координатор (§5 спеки шва).

**Чем закрыто.** `R4a1` перевёл адресацию тела на НОМЕР СУЩНОСТИ (слот реестра, дырка соседей не
двигает), а `R4a2` переселил тело ВНУТРЬ записи (`Registry<Body>`). Второго хранилища не осталось,
и `disappear` теперь снимает запись вместе с телом — ровно как `sub_51F590`, где обнуление слота
(`[ДИЗ 0x51F5C2]`) и удаляющий деструктор (`[ДИЗ 0x51F5CD: call [eax]]`) стоят рядом. Поле
`vanished` снято: его единственным писателем был этот глагол. Держат перенос
`logic_registry_wiring::a_disappeared_body_is_unreachable_and_its_number_is_handed_out_again` и
`level::scene::tests::a_disappeared_body_is_really_gone_and_was_never_dead`.

⚠️ **Смерть по-прежнему только помечает** — её разбирают `R4b` и `R4c`.

Что из наблюдаемой разницы осталось верным:

* для всей ЛОГИКИ тело исчезло: `GameScene::is_gone` закрывает выделение, стрельбу с обеих сторон,
  выдачу очков хода, реестры ИИ, занятость клеток, счёт тел на начало хода и подсчёт отряда
  (с `R4a2` он отвечает «выбыло» и по номеру, за которым тела больше нет);
* ~~исчезнувшее тело остаётся НАРИСОВАННЫМ~~ — **закрыто задачей C4.** `GameScene::undraw_bodies`
  вынимает фигуру из `PreparedLevel::characters`, пересчитывает перевод «тело → нарисованная
  фигура» (`GameScene::drawn_body`) и сбрасывает собранный уровень, так что следующий кадр рисует
  карту уже без неё — без фигуры нет ни модели, ни предмета в руке, ни тени. Цена — пересборка
  уровня на том кадре, где сработал `disappear` или `spawnz`, не чаще одного раза за кадр, сколько
  бы глаголов ни отработало.

  ⚠️ **Почему именно удаление, а не флаг «не рисовать».** Задача C5 того же дня написала второй
  механизм — липкий флаг видимости на фигуре (`SkinPass::set_character_hidden`, канал
  `GpuLevel::set_character_visibility_override`, отправитель `GameScene::take_visibility_changes`).
  При слиянии выяснилось, что после `undraw_bodies` он **молча выключается**: заявка переводится
  через `drawn_body`, а тот для снятого тела уже `None`. Два механизма на одну задачу, из них один
  мёртвый, — ровно дефект №1 реестра `docs/REGLAMENT.md` §6, поэтому механизм C5 снят целиком.

  Выбор в пользу удаления, а не флага, сделан по трём причинам: (1) `spawnz` обязан ДОБАВЛЯТЬ
  фигуру, а флагом видимости добавить нельзя — пересборка нужна в любом случае, и в живых данных
  `disappear` и `spawnz` стоят в одной цепочке; (2) `[ДИЗ]` `PoL::DisappearAct` `0x633460` крутит
  `while (e = sub_5C6A50(X)) sub_5C6960(e);` — сущность уходит из реестра уровня ЦЕЛИКОМ вместе с
  мешем, то есть удаление ближе к оригиналу, чем скрытие; (3) один механизм — одна правда.
* ⚠️ **долг трупов этим НЕ закрыт**: разорванный взрывом труп по-прежнему остаётся стоять
  (`PopulationPlacement::corpse`, «RemovedFromScene записывается, но не рисуется»). `undraw_bodies`
  его закрыть может — но `corpse` её не зовёт, и это отдельная задача, а не побочный эффект;
* смертью это не является ни в одном смысле: ни сигнала `on_dead`/`on_kill`, ни трупа, ни записи
  в списках убитых — ровно как в оригинале (§5 отчёта 09).

### ✅ ЗАКРЫТО 2026-09-05 (KDR-90) — `open(X)` / `close(X)` длятся ноль секунд

`[ДИЗ]` `PoL::DoorAct::start` `0x62FFA0` берёт длительность у самой двери:
`t = sub_4367F0(obj, {now, flag ? 1.0f : 0.0f})`, остаток = `t − now`, дальше `update` `0x630040`
отсчитывает его как `wait`. Дверь не найдена ⇒ остаток `0.0` ⇒ акт готов на первом же `update`.

Величина снята пятым проходом (`docs/audit/recon-door-animation.md` + прибавка KDR-90):
`sub_4367F0` — слот 4 `DoorProperty::SetOpen` (`sub_426670`), возврат = `max(длительность_детали
× |Δфазы|) + t + 0.2` ([ДИЗ 0x426740..0x4267E8], константа [ДАН 0x6833C0]); длительность детали —
время последнего ключа её дорожки, а дорожки лежат прямо в записи объекта `.mllev`
([ДАН]: `u32 nTrans; nTrans×{t,xyz}; u32 nAngles; nAngles×{t,quat}`; `Door_02` = 3.3333 с).

Порт теперь: парсит длительность при загрузке (`ObjectPlacement::anim_seconds`), ведёт окно
движения (`Doors::set_open`/`toggle` с `moving_until`), и `ScriptWorld::door` возвращает
`клип + 0.2` (уже-в-состоянии — хвостовые `0.2`, ненайденная — `0.0`). Остаточные расхождения,
все записанные у `logic::doors::LIMITS`: фаза детали не ведётся (Δ всегда 1 — верхняя оценка
перезаезда), створка в кадре не движется (рендер-пайплайн), на КЛИКе актёра никто не держит
(`UseActivity` — M8).

### ⚠️ `destruct(X)` — заглушка с диагностикой

`[ДИЗ]` `PoL::DestructAct` `0x630D10`: `dword_70BDF4->vtbl[6](X, 10000.0f)` (константа
`1176256512` = `0x461C4000`). Разрушаемых объектов у порта нет вовсе:
`logic/objects.rs::is_destructible` — предикат без единого потребителя. Константа заведена
(`logic/pol/act_entity.rs::DESTRUCT_DAMAGE`), урон никому не наносится. `[ДАН]` в живых `.act`
файлах глагол не встречается ни разу, поэтому цена расхождения сегодня нулевая.

### ✅ ЗАКРЫТО 2026-08-20 — «ростер допущенных пуст, источник не установлен»

Обе записи ниже были **дефектом чтения, а не расхождением**, и сняты правкой того же дня.

Стояло: «`force_add_hero` вносит имя в ростер, `add_hero` — нет; чем ростер наполнен на старте,
не установлено; следствие — ни один из живых `add_hero` не сработает». И отдельно:
«`force_remove_hero` в языке нет, значит ростер никогда не уменьшается».

`[ДИЗ]` `PoL::HeroAct` `0x5D11E0` — запись в ростер открывает поле **`+9`**, а приставка `force_`
выбирает поле **`+8`** («спрашивать игрока»). `+9` равно `1` в обеих фабриках класса:
`0x62A2F5 push 1` (`sub_62A2B0`) и `0x5D1183 mov dword ptr [esi+8], 0x101` (`sub_62A4F0`).
⇒ ростер пишут **все три глагола**, включая `remove_hero` (ветка «убрать», `0x5D1234`, тот же
гейт `+9` → `0x5CA730`). **Засева нет и не требуется**: `add_hero` наполняет ростер сам.

Цена ошибки, пока она стояла: ни один из двенадцати вербуемых героев кампании не мог вступить в
отряд никогда. Владелец увидел это на Джобе (`china_town`, `quest job_join`).

Заодно уточнено устройство: ростер — **счётчик** (`QuestServer + 0x8C`), а не множество.
`[ДИЗ]` `sub_5CA0A0`: `0x5CA0B5 cmp dword ptr [eax + 0x10], 0` / `0x5CA0B9 jle` — допущен тот, у
кого счётчик строго положителен.

Отчёт — `docs/audit/recon-hero-recruit-and-npc-talk.md` §1.2–1.3, разбор —
`docs/history/2026-08-20-seven-priorities-recon.md`.

### ⚠️ Вербовка не спрашивает игрока, не считает отряд и не смотрит на звание

Остаток той же задачи, ещё не сделанный. `[ПСК]` `sub_5C62E0` до вступления проверяет четыре вещи:
ростер (**есть**), «уже свой» (**есть**), размер отряда `sub_5C64B0` (**нет**) и звание
`sub_5C6800` (**нет**); а затем при `+8 = 1` показывает окно `gqs_add_hero` «Взять %s в команду?»
(**нет**). Пределов два: 8 сущностей в команде игрока и 5 на категорию байта `+108` — **второй
перенести нельзя**, что такое `+108`, разведкой не установлено (§UNRESOLVED 1 отчёта).

## Сессия C, задача C4 — проводка скриптов в уровень

### ⚠️ `give(item)` кладёт предмет в РЮКЗАК — карман оригинала не установлен

`[ПСК]` `PoL::GiveItemsAct` `0x6331D0` → `sub_5C6E70`: имя разрешается через `sub_537C60`,
содержимое уходит в `sub_53C890`. **`sub_53C890` разведкой не разбиралась ни разу**,
то есть какой карман она наполняет — неизвестно.

**KDR-103, 2026-09-06 ([ДИЗ] 0x537C60 + чтение PE по `off_7040DC`): резолвер вопроса закрыт.**
Таблица, которую открывает `sub_537C60` на живых данных, — `scripts/logic/item_sets.txt`:
указатель `off_7040DC` читается из PE и целиком указывает на эту строку; сравнение ПЕРВОЙ
колонки точное, копируется ВТОРАЯ. (В функции есть ещё один указатель файла — SEH-catch
`0x537E09` → `scripts/spawn/item_sets.txt`: аварийный фолбэк на файл, которого в шипнутых
данных нет, на поведение живой игры не влияет.) Пять таблиц предметов в тракте `give` не
открываются нигде. Промах — строка
«parseThingScript: нет набора предметов <…> в item_set.xls» и ничего. Порт теперь делает то же
(`GameScene::give` резолвит имя ТОЛЬКО по `ItemSets`, вещи — через `inventory::instantiate`,
`money(N)` набора — в кошелёк отряда, KDR-77 §5). Ранее порт резолвил имя наоборот — только по
пяти таблицам, из-за чего награды `give(database_00)`/`give(mac15c_normal)`/`give(add_04_normal)`
не выдавались (живой лог владельца `nnn.log:480,518,520`).

**И про «кристалл» specifically ([ДИЗ 0x53C890 case 11 → 0x53D3F0; таблица переходов
`0x53D664`; лексер 0x5385D0; слот 0x632830; сверено ревью 2026-09-06 по дизассемблеру, не по
псевдокоду):** `info(...)`-вызовы в тракте выдачи НЕ создают инвентарного предмета —
ключевое слово `info` (токен 11) уводит разбор в `sub_53D3F0` с `v9 = nullptr`, слот приёмщика
вещей не зовётся. Но «пустышкой» info НЕ является: второй токен — ВИД (`organization`=15,
`human`/`trader`/`vehicle`=12..14, вещи 0..10; 1 и 11 бросают ParseError), и для
`info(organization, X)` case 15 (`0x53D61D`) зовёт Acceptor-слот 2 = `sub_632830`, который при
цели-бойце (`sub_516670(цель)==4`) пишет `{X, флаг=1}` в ГЛОБАЛЬНЫЙ реестр знаний
`dword_70F5C4` (читатели — `sub_590DB0`, `sub_594510` — флаг снимают). То есть у оригинала
`give(database_00)` (квест Тролля, `__sys.act:234`) инвентарь не меняет, но пять записей об
организациях в реестре помечает. **Снято 2026-09-07 (полный журнал):** порт моделирует реестр
знаний — `logic::handbook` (три архива `0x70F5C4/C8/CC`, маски по таблице переходов
`0x53D664`), `GameScene::give` пишет info-записи в него (цель-боец = гейт `sub_516670==4`,
дубль = no-op), вкладка `database` журнала показывает собранное. Инвентарные проверки KDR-103
остаются верными: инвентарного предмета info по-прежнему не создаёт ни одна из сторон. В ленту наград (KDR-91) info не попадает и у оригинала:
счётчики `sub_624500`/`sub_624520` сидят в фабричных слотах, мимо которых info проходит, —
видимая награда квеста Тролля остаётся `exp(100)`.

Порт кладёт вещь в `death::Group::Backpack` — единственный неограниченный карман. Это выбор порта,
названный выбором, а не вычитанный факт. Видимая цена: выданный предмет не оказывается в руках, и
скрипт, который выдаёт оружие и сразу ждёт выстрела, в порте выстрела не получит. `[ДАН]` 191 вызов
`give(...)` в шипнутых файлах, из них двухаргументный ровно один (`give(mutant_key,player)`).

Там же не воспроизведён средний из трёх способов найти цель: оригинал ищет имя, затем **текущего
собеседника** (`sub_6349C0`), затем игрока. Разговоров у порта нет (это сессия E), поэтому пустой
второй аргумент означает игрока.

### ⚠️ Боец, вступивший в отряд по скрипту, приезжает на следующую карту без снаряжения

`squad::SquadMember::items` — это колонки таблицы расстановки, по которым тело собирается ЗАНОВО на
каждой следующей карте (тела порт не переносит, он их пересоздаёт). У тела, которое уже стоит на
карте, этих колонок больше нет: его снаряжение живёт в `PopulationPlacement::inventory`. Поэтому
`add_hero(X)`/`force_add_hero(X)` даёт новому бойцу пустой список: **на текущем уровне он сохраняет
всё, что несёт, а на следующем экипируется по `people.txt`**.

Это следствие структуры порта, а не разведки: в оригинале сущность переезжает целиком.

### ⚠️ `remove_hero(X)` оставляет тело без команды

`[ПСК]` `sub_5C71A0(e)` = `sub_5287F0(player_of(e), 8)` — отцепить сущность от объекта-игрока. У
порта объекта-игрока нет, есть строка команды на теле. Выход из отряда поэтому обнуляет команду
(`team = ""`), и тело перестаёт ходить (`turn::side_of_team("")` = `None`) и перестаёт быть кому-то
врагом (пустая фракция). **На какой стороне оригинал оставляет вышедшего — не установлено**;
выбирать сторону было бы запретом 2. `[ДАН]` глагол в живых файлах есть, но ростер он не трогает.

### ⛔ `movie(X)` не показывает ничего

`[ПСК]` `sub_46AF10` получает имя ролика без пути и расширения и строит из него плейлист.
Шипнутые ролики — `.bik` (Bink), которого порт не декодирует вовсе; он играет только
перекодированные `.h264` рядом с оригиналами (`shell/scenes.rs::play_film`). Отдельно: прервать
тактический уровень ради ролика порт не умеет — киносцена сегодня подменяет собой сцену МЕНЮ.

`[ДАН]` четыре вызова в кампании: `movie(episode2,lift)`, `movie(episode3,hall)`,
`movie(episode4,dock)` и `movie(add_final)`. **Смена уровня за тремя первыми при этом происходит** —
это отдельный вызов (`ScriptWorld::request_level`).

### ✅ ~~`wingame` / `loosegame` — заглушки: экранов конца игры у порта нет~~ — доиграно KDR-71 (2026-09-04)

`[ПСК]` победа уходит на экран `off_6F28AC` (= `CreditsMenu`, recon-menu-graph), поражение
прячет виджет главного экрана (`off_6F27E4`) и поднимает модальное окно; обе ветки ставят флаг
`*(sub_5C3960() + 18) = 1`. Теперь перенесено: флаг — `GameScene::game_ended`
(`debug_game_ended`), ветку флага главного цикла (`sub_46B900`, `[ДИЗ 0x46bb21]`) исполняет
[`GpuScene::tick`]; `wingame` откладывает смену сцены на `CreditsMenu` (contract §6),
`loosegame` открывает окно опций режима 2 и прячет HUD. Кольцо ходов стоит при непустой
очереди актов (`sub_510260`) и под флагом — ровно как у оригинала.
Осталось расхождением (ниже): панель `SaveLoad` не рисуется, «ok» режима 2 уходит в главное
меню вместо загрузки сейва. `[ДАН]` `wingame` срабатывает в кампании один раз
(`__sys.act:792`), `loosegame` — ни разу.

### ⛔ Окно режима 2: панель `SaveLoad` не рисуется, «ok» — не загрузка сейва (KDR-71)

Окно конца игры (`OptionsMode::LoadOnly`) у порта показывает рамку и `ok`/`cancel`; панель
`SaveLoad` (`sub_47D1A0`) не рисуется — ей нужны сохранения, которых в порту нет (сейвовой
системы нет вовсе). Поэтому «ok» режима 2 у порта значит «уход в главное меню» (тот же снос
уровня, что у `Esc` и у «да» в вопросе выхода), а не «загрузить выбранный сейв»
(`recon-ingame-menu` §4). Настройки при этом не применяются и файл конфигурации не пишется —
на панели режима 2 настроек нет. `cancel` ≙ оригинал: окно закрывается, флаг конца игры
остаётся, уровень замораживается дальше (ветка флага `sub_46B900` не зависит от окна).

### ⚠️ Гейт хода `sub_510260`: sentinel-кадр загрузки его не проходит (KDR-71)

Тик уровня держит кольцо ходов при непустой очереди актов (`sub_510260`), но sentinel-кадр
загрузки (`GameScene::load`) зовёт `pump_turn_ring` НАПРЯМУЮ — это собственный шов загрузки
порта (его док описывает разницу с оригиналом: у оригинала первый кадр после входа идёт через
тот же `sub_510260` и с непустой очередью вступительных актов кольцо не тикает вовсе). Проверка
механики кольца с живой кампанией меряла бы катсцену вступления, поэтому механические тесты
ставят потоку безтриггерную кампанию (`runtime::install`, шов интеграционных проверок); живая
связка «гейт + настоящая кампания» накрыта отдельным тестом и сценарием `kdr71_hero_death`.

### ~~⚠️ Посев `spawnz` выведен, а не взят из генератора сцены~~ — ЗАКРЫТО 2026-08-21

Своего посева у скриптовой расстановки больше нет: `spawnz` тянет числа из `GameScene::rng`, то
есть из ТОГО ЖЕ потока, что и всё остальное. Так устроен движок — генератор один на процесс, два
слова в `.data` (`crate::logic::rng`). Прежняя запись («посев уровня + число уже стоящих тел»)
была выдумкой порта, заведённой, пока считалось, что поток обязан быть воспроизводимым.

---

## Сессия D, задача D1 — `walk` / `run` / `crawl` (+`z`)

### ⚠️ У порта ОДИН ходок на всю сцену, у оригинала — по одному на тело

`GameScene::active_movement` — единственная активность движения (её собственный doc). Оригинал
создаёт `MoveActivity` на каждое тело, и `PoL::MovePersonAct` держит свою в поле `+64`.

⇒ **`|`-группа, которая ведёт двоих разом, у порта ведёт их по очереди.** `[ДАН]` `__sys.act:458`:
`(run(specops_2,27,31) | run(specops_3,24,31) | camfollow(specops_3))` — в оригинале двое бегут
одновременно, здесь второй `start` заменяет ходока первого, и первый застывает там, куда успел
дойти. Группа при этом всё равно кончается по последнему, потому что первый акт увидит
`script_move_running == false` и завершится.

Это расхождение МОДЕЛИ АКТИВНОСТЕЙ порта, а не глагола; чинится оно очередью ходоков, которой у
порта нет с вехи M5.

### ⚠️ Два лимитера очков хода сложены в один

`[ДИЗ]` `sub_5AD870` навешивает `StepLimitDrv` (бит `0x8`, причина отказа `6`, гейта боя нет) и
`MPLimitDrv` (бит `0x4`, причина `7`, гейт боя есть) — РАЗНЫЕ классы, и в масках они не совпадают:
у игрока (`0x8FBB`) только первый, у ИИ (`0x3A7`/`0x227`) только второй.

Порт с вехи M5 проверяет одно и то же (`movepoints::hex_budget`) в обоих случаях. D1 этого не
пересматривала: разведки, которая разделила бы «хватает ли на весь маршрут» (`sub_5BF980`) и
«хватает ли на следующую клетку» (`sub_581A90`), не было, и придумывать разницу — запрет 1.
Что D1 установила и чем пользуется: **в скриптовой маске `0x80020` нет НИ ОДНОГО из двух**, поэтому
для скриптовой ходьбы объединённая проверка просто выключается
(`activity::DRV_MOVE_POINT_LIMITERS`).

### ⚠️ Третий столбец таблицы походок не воспроизводится

`[ДАН]` таблица по VA `0x70AAD8` (36 байт, три строки по три dword'а) даёт `walk = (2, 2, 2)`,
`run = (2, 1, 2)`, `crawl = (1, 2, 2)`. Третий столбец (`dword_70AAE0` → `sub_5460C0` →
`GraphHuman+52`, «подрежим стойки») везде `2`, и это же значение пишет конструктор `sub_545720`.
⭐ **`R7`, 2026-08-26: поле `+52` у порта появилось** (`PopulationPlacement::alert`), но вывод не
изменился — третий столбец таблицы походок везде `2`, то есть смена походки подрежим НЕ трогает.
Пишет его другой узел, пересчёт боевой стойки на загрузке.
### ⚠️ `camfocus(X)` не отдаёт ТРУП первым способом резолва — это ВЫВОД, а не замер

`[ПСК]` `sub_5C6A50` обходит реестр сущностей итератором `sub_5205F0(reg, it, 0x700, 0xFF, …)`.
Отдаёт ли этот обход мёртвую сущность, разведкой **не установлено**. Порт считает, что не отдаёт,
и вот почему: эмиттер смерти `sub_5D0020` кладёт позицию убитого в карту `TaskDatabase + 0x3C`
(`[ДИЗ]` `0x5D0143`/`0x5D0146`), а читает её ВТОРОЙ способ `camfocus`, который срабатывает только
при промахе первого. Реестр, отдающий мёртвых, сделал бы эту запись оригинала недостижимой.
Вывод от устройства оригинала, не от данных; при появлении замера — проверить.

### ⚠️ `camfollow(X)` наводит камеру каждый ЛОГИЧЕСКИЙ КАДР, и наблюдателя у порта нет

`[ПСК]` `PoL::CamFollowAct::start` `0x631E70` подписывает акт наблюдателем сущности
(`sub_514900`), чтобы бросить указатель, когда тело умрёт (`0x631E30` чистит поле `+16`). У порта
указателя нет — есть имя и ответ «нашли ли в момент `start`», и имя, переставшее разрешаться,
само перестаёт наводить. Наблюдаемо то же; объекта-подписки нет.

`update` (`0x631EA0`) в оригинале тоже кадровый — таймера в нём нет вовсе, в отличие от
`AIUtilsDetail::EntityTake` (0.2 с). Порт воспроизводит буквально: полёт всегда ключуется от
ТЕКУЩЕЙ позы (`Camera::fly_to`), поэтому сколько бы раз его ни переиздали, камера не ускоряется.

### ⛔ Кто главнее, скрипт или игрок, когда оба хотят камеру — не решено

`sub_494300` — лист: чистит дорожку ключей и кладёт новую. Ни активность камерамена, ни ввод он не
трогает, и порт делает ровно столько же: скриптовый полёт — обычный `Camera::fly_to`, любой ручной
ввод его отменяет (`Camera::cancel_flight`). Что делает мышь ВО ВРЕМЯ скриптового наведения, в
оригинале не разобрано; катсцена запирает ввод другим механизмом (`ScriptSceneScreen`).
Вопрос открыт и назван координатору задачей D2.

## D3 (2026-08-19) — режим катсцены `sscene(...)`

Разбор и адреса — в док-комментарии `crates/kdgame/src/logic/script_scene.rs`.

### ⛔ Четыре поправки к разведке `docs/audit/recon-script-04-acts.md` §Q7

§Q7 написан по псевдокоду и читает четыре дескриптора виджетов как безымянные «менеджеры».
Имена прочитаны из образа (`.rdata`) и всё меняют:

| в §Q7 | на самом деле | доказательство |
|---|---|---|
| «корневой менеджер виджетов» `sub_481B90` | виджет **`GameScreen`** | `off_6F20F4 -> 0x685774 -> "GameScreen"` |
| «особый виджет» `sub_481960` | **`DialogScreen`** — туда пишет `say` | `off_6F1F84 -> 0x685050` |
| «второй менеджер» `sub_482490`, «ввод игрока заблокирован» | **`HiddenMovementScreen`**; ввод не при чём | `off_6F27E4 -> 0x687394` |
| ворота ждут, «пока освободится экран» | ждут именно **`LoadingScreen`** | `off_6F27E0 -> 0x687384` |

Плюс: §Q7 пишет, что вход «глушит звуковые группы 3, 5, 2». Наоборот — `0x635080`/`0x635087`
это `push 1; call sub_522560` и `push 1; call sub_522520`, то есть мир рисуется и звук слышен.
И «анимация выезда штор» — тоже неверно: `sub_474E50` ставит прямоугольник один раз, ни таймера,
ни интерполяции в ней нет.

### Расхождения, которые эта работа ЗНАЕТ и оставляет

* ⚠️ **У оригинала гасятся ДЕТИ `GameScreen` списком, у порта — строки листа плюс охрана
  отрисовки.** Мониторы бойцов, окно сообщений и оба ряда иконок в оригинале лежат в том же
  списке детей; в порте они живут рядом с листом, поэтому во время сцены их не рисует явная
  проверка в `interface_overlay`. Наблюдаемо то же, структурно — два места вместо одного.
* ⚠️ **Экраны у порта — одно текущее состояние, у оригинала — список детей.** «Погасить всех,
  кроме `DialogScreen`» превращается в «опустить текущий экран, если это не `DialogScreen`».
* ⛔ **`sub_47B860(0)`/`(1)` не воспроизведён.** Конструктор и деструктор `ScriptSceneScreen`
  дёргают тот же флаг, что `Screens::show` для `HiddenMovement`/`Panic` против `None`. Что он
  гейтит — не установлено, поэтому порт его не пишет.
* ⛔ **`sub_547740(2)` / `sub_5464C0(2)` не воспроизведены** — бит 2 в `dword_7049F8` и пометка
  `|= 0x40` у всех объектов уровня (перерисовка). У порта такого учёта нет.
* ⛔ **Катсцену нельзя пропустить, и это НЕ упущение.** `ScriptSceneScreen` переопределяет 2 из
  43 слотов `Dialog`, обработчика клавиш у него нет, входа «прервать» у акта нет.
* ⚠️ **Ворота у порта всегда открыты.** `sub_6341B0` ждёт исчезновения `LoadingScreen`; у порта
  экран загрузки — отдельная сцена `skin_ui`, и уровень не тикает, пока она на экране, так что
  ворота открыты структурно. Появится оверлей загрузки поверх уровня — отвечать будет
  `ScriptSceneMode::gate_open`.

---

## Сессия E — реплики, разговор, торговля, болтовня (2026-08-19)

Разведка: `docs/audit/recon-script-10-say-and-modality.md`,
`docs/audit/recon-script-05-dialogs.md`. Контракт:
`docs/superpowers/specs/2026-08-19-script-engine-session-e-say.md`.

### Расхождения, которые работа ЗНАЕТ и оставляет

* ⛔ **Вложенный игровой цикл не перенесён.** У оригинала `PoL::SayAct::update` не возвращается,
  пока открыто окно: внутри крутится второй полный кадр игры (`[ДИЗ]` `0x45DB17 call 0x4AEB40`).
  В Rust это отказ по заимствованиям. Эквивалент: акт получает состояние, а планировщик
  ЗАМОРАЖИВАЕТСЯ (`ActQueue::is_held`) и копит время показа для `dt` следующего акта. Наблюдаемо
  то же самое, включая съеденный `wait(3)`; структурно — состояние вместо рекурсии.
* ⚠️ **Мастер-громкость возвращается в `1.0`, а не в «сколько было».** `sub_550FB0` берёт текущее
  значение геттером `ISound::vt[48](0)`; у `muffle` порта геттера нет, а мастер не выставляет
  никто (три громкости `Options` до микшера не доходят). Переделать, когда дойдут.
* ⚠️ **Третий аргумент `sub_48CAC0(wav, "COMMON", 2.0f)` не перенесён.** Что это — громкость,
  приоритет или затухание, — данными не различить (единственный вызывающий всегда даёт `2.0f`),
  и `recon-script-05-dialogs.md` UNRESOLVED-4 прямо запрещает подставлять константу вслепую.
  Порт играет реплику с обычной громкостью.
* ⛔ **Предложения вступить в отряд после разговора нет.** `sub_5C6BF0` + `QuestionBox`
  `gqs_add_hero` — кто именно вербуется, разведка не установила; выдумывать запрещено. Первое из
  трёх условий болтовни поэтому у порта вырождено в «истина».
* ⛔ **Множества «кто говорил в этом событии» (`sub_5CECF0` → `QuestServer+152`) нет.** У
  оригинала реплики уходят в ОЧЕРЕДЬ актов и играются кадрами позже, а множество опрашивается
  внутри `sub_5D04B0`, то есть до того, как хоть одна показалась; работу делает третье условие —
  «очередь актов не пуста». Зеркало, в которое никто не успевает заглянуть, заводить не стали.
* ⚠️ **Подход к обычному NPC кончается на СОСЕДНЕЙ клетке, к торговцу — на его собственной.**
  Разница не выдумана: `occupancy_by_hex` порта пропускает `Section::Traders` целиком, а клетка
  живого NPC занята им самим, и волна её не размечает. Что делает `sub_5683A0`, когда клетка
  цели занята, дизассемблером не прочитано.
* ⚠️ **Очков хода подход не стоит.** В бою оригинал требует `movepoints_for_use = 3` плюс длину
  пути (`sub_561280`) и без них не показывает курсор; порт этой проверки ещё не ставит — долг
  строкой в `PLAN.md`.
* ~~**Свой генератор у болтовни.**~~ **Закрыто 2026-08-21.** Болтовня тянет число из общего
  `rand()` ([ДИЗ] `sub_5CF490`: `v9 = (конец − начало) / 12; v10 = rand() % v9`), и жребий
  тратится даже при одном варианте — деление стоит ПОСЛЕ вызова.
* ⚠️ **Раскладка `phases`/`phrases` в `random_phrases.txt` — `[ВЫВ]`.** Тело `sub_5CD4C0` не
  читалось; шипнутые данные (один ключ на строку, `phases` всегда `0.1.2.3.4.5`) двух возможных
  чтений не различают.

## Живой прогон 2026-08-19, строки L1–L8 `PLAN.md`

* ✅ **Курсор `_` больше НЕ часть строки** (раунд 6): рисуется на месте пера, как виджет `caret`
  оригинала. Остаток расхождения — курсор не является отдельным виджетом с собственной вложенностью,
  но позиция и мигание совпадают с `sub_4885F0`.
* ⚠️ **Скорость набора чуть НИЖЕ двадцати знаков в секунду и зависит от частоты кадров** — это
  арифметика оригинала, а не погрешность порта: `sub_4885F0` переставляет секундомер в `now`,
  теряя дробный остаток сверх целого числа знаков. Восстанавливать остаток запрещено.
* ⚠️ **Зона хода во время ходьбы стоит на месте, кольцо выделения — едет.** Разное поведение
  сознательное: кольцо рисуется от «где тело сейчас» (L4), а перестройка зоны мид-ходьбой
  закреплена отдельным тестом `the_move_range_zone_is_not_rebuilt_while_the_body_is_still_walking`.
* ⚠️ **Затухания у обрыва голоса реплики нет.** В коде оригинала его нет (`sub_48D110` — прямой
  `Stop` без длительности); короткий спад, который слышно, даёт микшер (`DECLICK_SECONDS`), чтобы
  не щёлкнуло.

## Живой прогон 2026-08-19, раунды 6–7

* ✅ **Тело, из глаз которого смотрят, не рисуется** (`sub_445B70` + шаг отрисовки `sub_443EA0`) —
  2026-08-20 индекс наконец переводится в номер РИСУЕМОГО тела; до этого в рендер уходил номер
  размещения, и на карте, где номера разошлись, пряталась не та фигура
  (`docs/bugs/2026-08-20-eye-view-shows-your-own-head.md`).
* ⚠️ **Ось взгляда режима «из глаз» стоит на ЗАМЕРЕ, а не на чтении оригинала.** `sub_4B84E0` берёт
  `M·(0,0,−1)`, но его `M` собирается из мировой матрицы сущности, положения кости и углов мыши, а
  не из матрицы кости; порт берёт `+Y` кости, потому что именно она на замере смотрит по курсу тела.
  Разбор композиции — строка L8 в `PLAN.md`.
* ✅ **Просвет для камеры мерится как в оригинале** (2026-08-20, строка L7-в закрыта): маской `4`
  (снимает только крышку крыши, но НЕ стекло и не `nonsolid` — своя геометрия
  `gpu::camera_clearance_geometry`), лучом без ограничения (`camera_focus::TRACE_LIMIT` = `1.0e10`,
  а `150.0` — только когда не попало ни во что) и **из точки тела плюс метр**
  (`GameScene::center_camera_on_body`, `sub_530660`). Прежняя запись здесь утверждала, что у
  оригинала два замера и второй — «шагающий `sub_433960`»; это неверно, разбор в
  `docs/audit/recon-l7-scene-start-camera-side.md` §5в.
  ⚠️ Остаток расхождения: **второй мир у оригинала всё-таки есть** — список объектов уровня
  (`sub_433960`), и попадания берутся минимумом с попаданием в геометрию. Размещённые объекты порта
  уже лежат в тех же треугольниках, так что не хватает ровно одного — попадания в ПЕРСОНАЖА.
* ✅ **Камера переезжает между картами, как в оригинале** (2026-08-20, строка L7-б закрыта по
  решению владельца: «камеру между картами держать общей»). У оригинала камера — объект
  `GraphPipe+60`, собираемый один раз в конструкторе `Shell`; стартовую позу (`sub_4B0FD0`: глаз
  `(0,0,0)`, взгляд `+X` и 45° вниз) она получает там же и переживает смену карты, а на второй
  карте сторону первого наведения решает именно она. Порт по-прежнему создаёт на каждую карту свою
  `GameScene`, но поза едет вместе с отрядом (`Incoming::camera_pose`), и стартовая поза движка
  достаётся только ПЕРВОЙ карте за запуск.
  Заодно убран `GameScene::aim_camera_at_entry` с пути перехода — рамка по точкам входа была
  приёмом порта, у оригинала такого шага нет вовсе (заход всегда идёт через состояние `0` игровой
  формы: выделить бойца и навести на него). Как отладочный флаг `-entry N` приём остался.
  ⚠️ Остаток расхождения: у оригинала камера — ОДИН объект на процесс, у порта — поле сцены, чью
  позу переносит переход. Наблюдаемо это одно и то же ровно до тех пор, пока переход остаётся
  единственным способом сменить карту.
* ✅ **ПОЗА (присед) и предмет в руке ПЕРЕЖИВАЮТ пересборку уровня** (2026-08-19, строка L15
  закрыта). Было: боец присел, сдал ход; после хода ИИ иконка HUD показывает «сидит» (логика цела),
  а фигура стоит и идёт стоячей анимацией. Причина — состояние тела живёт дважды: логически в
  `PopulationPlacement` и в инстансах рендера, построенных из `PreparedLevel::characters` (слепок
  ЗАГРУЗКИ); разовые пуши пересборка теряла. Теперь после пересборки переустанавливаются места
  (`all_body_transforms`), строка матрицы клипов (`all_body_stance_pools`), предмет в руке
  (`all_body_held_kinds`) и подсветка клеток.
  ⭐ **`R4d`, 2026-08-24: ТЕКУЩЕЕ ДВИЖЕНИЕ тоже переустанавливается — остаток строки `L15` снят.**
  Прежняя запись здесь гласила «восстанавливать нечего: порт не хранит „какой клип играет сейчас“».
  Теперь хранит, и хранит там, где это лежит у оригинала: `[ДИЗ 0x448B4E: mov eax, [edi+0x158]]`,
  `[ДИЗ 0x448C8F: mov [edi+0x158], ebx]` — движение есть ПОЛЕ САМОЙ СУЩНОСТИ (`+0x158`, маска,
  номер строки = номер бита `[ДИЗ 0x44A035: bsf]`), писатель один — `sub_448B40`. Рядом на
  сущности `+0x150` строка стойки, `+0x154` набор, `+0x15C` проигрыватель (`[ДИЗ 0x44A11C:
  push 0x18; call 0x63FA60]`), `+0x160` выбранный клип. У порта это `Body::playing`
  (`level::scene::PlayingAction`): пишется там же, где делается разовый пуш, с тем же ранним
  выходом `[ДИЗ 0x448BA3]` (`logic::idle::should_restart`), читается пересборкой
  (`GameScene::all_body_actions` — четвёртый сборщик рядом с тремя прежними). Признак «зациклено»
  полем НЕ заведён: у сущности такого поля нет, ответ выводится из маски (`sub_443880`, группы
  `0x1E07`/`0x118` — `logic::idle::dispatch_group`).
  ⭐ **ЗАКРЫТО KDR-34, 2026-09-04: вариант ЗАКАЗАННОГО клипа переезжает на запись.** У оригинала
  он лежит на сущности (`+0x160`) и пишется тем же заходом, что заказал движение (`sub_448B40` →
  слот 29 `sub_44A000`, `[ДИЗ 0x44A107: mov edi, [ebx + eax*4 + 0x2b8]]`,
  `[ДИЗ 0x44A1FA: mov dword ptr [ebx + 0x160], edi]`, жребий `аргумент % счёт` подаёт `rand()`
  вызывающего). У порта теперь то же: `PlayingAction::clip`, пишет [`GameScene::note_action_played`]
  жребием сцены (`rng.next_below(счёт)` по `StancePools::cell` текущей стойки) СРАЗУ после гейта
  `should_restart` — заказ того же действия жребий не крутит, в полном согласии с ранним выходом
  `sub_448B40`. Пустая ячейка — `None`: `sub_44A000` на ней выходит, не играя ничего, у порта это
  место занимает собственный жребий инстанса. Пуш кадра и пересборка едут ОДНИМ номером
  (`set_character_action_clip_override` / `all_body_actions`). ⚠️ Сузилось, а не исчезло: жребий
  заказанных клипов теперь крутит поток СЦЕНЫ, поток инстанса остался у первого клипа свежесобранного
  инстанса и у самопереходов (остаток ниже); у оригинала поток один (`rand()`).
  ⚠️ **Остаток (KDR-34 п. 3): сам механизм смены клипов (`sub_443880`/`sub_44AF50`/`sub_44A000`) у
  оригинала — код СУЩНОСТИ, у порта — код рендера** (`skin_pass::Instance::update`). Поэтому запись
  знает про движения, которые ЗАКАЗАЛА сцена (теперь и про их варианты), и не знает про те, на
  которые тело перешло само, доиграв клип (`Stay` → `Lazy` → `Stay`). Для пересборки это
  безразлично — восстанавливается заказанное, а доигравшее тело и так стоит на `Stay`. Точный план
  переноса — `docs/superpowers/specs/2026-09-04-kdr34-corpse-hand-and-clip-variant.md` §2.3.
  <s>⚠️ **Расхождение, найденное переписью пушей `R4d` и не относящееся к клипам: живое изменение
  СКОРОСТИ АНИМАЦИИ не доезжает до рендера до следующей пересборки уровня.** Ползунок пишет поле
  сцены (`GameScene::set_anispeed`), а единственный вызывающий `GpuLevel::set_anispeed` стоит в
  ветке СБОРКИ уровня. Логика при этом пересчитывается сразу (`rescale_walk_speeds`), то есть тело
  начинает шагать с новой скоростью, а ноги перебирают со старой.</s>
  ⭐ **ЗАКРЫТО `R4e`, 2026-08-24.** `GpuLevel::set_anispeed` вызывается теперь КАЖДЫЙ кадр, а не
  только в ветке сборки. Это и ближе к оригиналу: у него `anispeed` не состояние прохода, а два
  глобала (`dword_70C378`, `dword_6F1EAC`), перечитываемых каждым `Person`/`Vehicle` (`0x441FE4`,
  `0x4423B0`) и каждой выборкой клипа (`0x455933 mulss xmm0, [0x6f1eac]`).
  ⭐ **`R4d`, вторая половина: труп получает строку `Death`, и она переживает пересборку.**
  `[ДИЗ 0x5823B0..0x5823B9]` стратегия гибели последним делом перед ответом `1` играет движение №3
  (`logic::shoot_activity::ANIM_DEATH`). До этого порт не заказывал её вовсе, и **тело, погибшее НА
  ХОДУ, продолжало перебирать ногами**: единственный пуш, который его останавливал
  (`Action::Stay` от `take_stopped_movement_action`), терялся — запись к тому моменту снята, и
  перевод номера в рисуемое тело отвечал `None`. Дефект найден проверкой `R4c`, в расхождениях
  назван не был.
  ⭐ **ЗАКРЫТО KDR-41, 2026-09-02: клипы строки `Death` резолвятся и играются.** `[ДИЗ]`
  токенайзер ячейки `sub_446FC0` идёт 17 строк действий ПОЗИЦИОННО, `Death` — строка с индексом 7
  (бит `0x80`); в шипнутых данных ячейки непусты (`army.txt`: по 8 клипов `new_death_01..08` на
  колонку; у `prostitute.txt`/`big_rat.txt` наборы по колонкам даже различаются). Восьмой пул
  добавлен в `StancePools` и в `skin_pass::Instance::pool_for` — труп играет СВОЮ death-ячейку
  (колонку даёт класс оружия в руках убитого, `sub_547A50`/`0x449850`), а не запасную `Stay`.
  Выбранный вариант клипа (`+0x160` оригинала, `[ДИЗ 0x44A107..0x44A10E]`) выбирается ОДИН РАЗ при
  смерти (`rand() % счёт`, `sub_44A000`) и едет в доме показа (`CorpseDisplay::death_clip`): поза
  смерти переживает ЛЮБОЕ число пересборок — на `china_town` труп больше не меняет позу при каждом
  переезде автобуса. Остаток «вариант клипа перевыбирается при пересборке» (выше) теперь касается
  ТОЛЬКО живых тел.
  ⛔ **Записанная деградация (порт, не оригинал): пустая death-ячейка → `Stay` и застыть.** У
  оригинала `sub_44A000` на ячейке со счётом 0 выходит, НЕ ИГРАЯ НИЧЕГО, — поза застывает на той,
  где тело было застигнуто. У порта пустой пул (блока `Suit`, у техники — строки `Death` в
  `vehicle.txt` нет вовсе) отфолбэкает в `Stay` (`skin_pass::Instance::resolved_next_action`), и
  тело замирает в стоячем покое. На шипнутых людских видах все стоячие/боевые/приседные death-ячейки
  непусты, так что путь живёт только у техники и модовых данных.
  ⛔ **И третье, тот же класс, тоже правка `R4d` (дефект найден проверкой `R4c`): отбор трупов для
  всех сборщиков пересборки спрашивал «пуст ли слот с этим номером».** После `R4c` номер
  освобождается сразу и достаётся следующему созданному телу (`[ДИЗ 0x516EB7..0x516ECC]`), так что
  на первом же `spawnz` слот снова занят — и труп молча выпадал из ВСЕХ пушей, а пересборка ставила
  его фигуру туда, где тело стояло при ЗАГРУЗКЕ карты. На `china_town` `_bus_turn.act` делает
  `disappear` + `spawnz` каждый ход. Признак «осиротел» теперь лежит на самом трупе и ставится по
  ответу стратегии гибели. Проверки этого не видели, потому что читали дом трупа напрямую, мимо
  отбора; сторожит `GameScene::debug_rebuild_transforms`.
* ⚠️ **Курсор `_` в момент, когда реплика набралась целиком, остаётся на СТРОКЕ.** `[ДИЗ]`
  `sub_4BE3E0` в последнем кадре набора выходит из цикла по строкам, и `Y` успевает уехать на строку
  ниже; замер оригинала (`docs/bugs/img/2026-08-19-original-dialog-window.png`, ink курсора в тех же
  рядах `y = 138..147`, что и текст) показывает курсор на строке. Замер бьёт чтение (`REGLAMENT` §6.10).

### ⚠️ Курсор узнаёт объект по КЛЕТКЕ, а не лучом — и не отвечает `sub_5239C0`

У оригинала трасса различает попадание в геометрию (вид 2) и в ИМЕНОВАННЫЙ ОБЪЕКТ (вид 4), и
дальше `0x5735DF` решает `sub_5239C0(name) ? Move : Use`. Луч порта вида 4 не производит вовсе
(`logic/pick.rs`: «no named-object placement registry a ray could hit»), поэтому
`GameScene::cursor_target` идёт от гекса назад к имени объекта на нём —
`doors::Doors::object_on_cell`, тот же реестр и то же расхождение, что уже записано для КЛИКА,
теперь и для курсора.

⇒ `walkable` не вычисляется, а всегда `false`: `sub_5239C0` не разобрана (UNRESOLVED). Порт
отвечает не на её вопрос, а на «несёт ли эта клетка ЗАКРЫТЫЙ объект со свойством `use`» — предикат
спеки B2 `recon-doors-open.md`, где потребителем прямо назван курсор. Оба конъюнкта `sub_436BC0`
(`+32 & 4` и `IsClosed()`) спрашиваются здесь и только здесь: единственный читатель `sub_436BC0` —
`sub_522080`, единственный читатель того — строитель курсора `sub_567540`.

Цена: объект, который у оригинала оказался бы «проходимым именем» (`sub_5239C0` = true), у порта
даст курсор «использовать». На дверях поставки разницы нет — они непроходимы, пока закрыты.

### 2026-08-21 — реплика «взял оружие», имя под курсором, подсветка по `Tab`

Разведка целиком — `docs/audit/recon-voice-on-weapon-and-highlight.md`. Что перенесено буквально,
написано в докстрингах (`logic::sound::weapon_voice`, `logic::cursor_manager::CursorManager::
writes_target_name`, `level::banners`). Здесь только то, что осталось расхождением.

* ~~**У реплик тела нет ПРИОРИТЕТА.**~~ **Закрыто 2026-09-18 (KDR-147, волна 6).** Всякая
  реплика банка идёт через `SoundBridge::play_body_cue` — перенос общей ветки `sub_444510`
  (гейт «`текущая < новая`» ДО кубика: равный и нижний молчат и жребий не тратят; победитель
  гасит старый голос `sub_449F70` и встаёт в слот `*(this+7)`; насос `sub_44A820` освобождает
  банк, когда голос доиграл). Банк — один на СХЕМУ, как у оригинала (`sub_547660` берёт банк
  по номеру схемы). Приоритет — колонка `Priority` шипнутой таблицы
  (`SoundSchemes::priority`), больше не «разбирается и не читается». Арбитраж наблюдаем и на
  машине без звука: реплика без устройства «доигрывает мгновенно» (договор насоса очереди).
* ~~**Кубик у `play_cue` и у `play_flat_cue` РАЗНЫЙ.**~~ **Закрыто 2026-08-21.** Оба пути идут
  через `SoundBridge::roll_cue`, то есть через `sub_445AD0`: `rand()` MSVC, сперва «звучать ли»,
  потом «какой файл».
* ⚠️ **Строки 2–4 подсказки курсора пусты.** Оригинал кладёт в них числа: цену подхода, шанс
  попадания или взлома, стоимость действия (`sub_56F360`, `sub_562040` и соседи). Порт считает
  первую строку — имя цели — и только её; остальные три гасятся тем же правилом, каким оригинал
  гасит пустую строку (`sub_55F580` подменяет её на `nullptr`).
* ⚠️ **Гейт «менеджер ПРИНЯЛ» смоделирован только у `Select`.** Имя цели порт пишет, как только
  выбран один из семи менеджеров, которые его пишут, и под курсором есть тело. Оригинал у шести из
  семи может отказать и написать вместо имени КРАСНУЮ причину. Это продолжение уже записанного
  выше «отказная картинка не рисуется никогда», а не новое расхождение.
* ✅ **ИСПРАВЛЕНО 2026-08-21: у подписей по `Tab` НЕТ условия про зрение.** Первая редакция читала
  `entity+585` как «тело видимо игроку» и собирала объединение полей зрения отряда — это был
  домысел, и замер владельца его опроверг (в оригинале подписана фигура, стоящая ЗА трамваем).
  У байта ровно один сеттер `sub_548450`, и все одиннадцать его вызывающих — появление и
  исчезновение: конструктор `GraphEntity` ставит `1` каждой сущности, деспавн ставит `0`, три
  стратегии смерти снова `1`. Подписывается всё, что нарисовано в кадре; трупы отсекает отдельный
  гейт «строка матрицы клипов не равна `128`», то есть не `Death`. Разбор —
  `docs/audit/recon-voice-on-weapon-and-highlight.md` §3.6–3.7.
* ✅ **ИСПРАВЛЕНО 2026-09-18 (KDR-147/TD-H03): Клавиша `L` — белые КОНТУРЫ ОБЗОРА.**
  [ДИЗ] `sub_56A420`, пролог: флаг = (кнопка 9 `GameForm+40` бит 2 ИЛИ удержание L) →
  `sub_547CC0(0, …)` → `sub_401950` зовёт слот 22 (`sub_443FA0`): дугу поля зрения
  (`sinf/cosf`) материалом `purewhite`. До KDR-95 порт рисовал под L свою шестигранную
  сетку (hold, старт «выключен», KDR-89) — склейка ДВУХ разных подсистем оригинала: слои
  тактических меток («сетка хексов» — клавиши и выключателя не имеют, рисуются всегда,
  [ДИЗ] `docs/audit/recon-tactical-markers.md` §3, §6) и конусы. KDR-95 развязала:
  сетка видна всегда, L не рисует ничего, пока не перенесены честные конусы
  (`docs/audit/kdr95-grid-vs-visibility-zones.md`). Теперь перенесено: OR-гейт
  (`GameScene::visibility_zones_on`, hold-половина — `PressedKeys::l`, DIK 0x26,
  защёлкивается в прологе `on_event` как DirectInput-массив), геометрия —
  `level::visibility_cone::cone_contour` (36 вершин `sub_443FA0`: дуга ЗРЕНИЯ через
  полный FOV + замыкающая дуга внутреннего радиуса — «замочная скважина»; заметка
  `recon-voice-on-weapon-and-highlight.md` §3.4 читала поля наоборот — псевдокод
  опроверг: +40 это ПОЛНЫЙ FOV в радианах, +32/+36 радиусы), адресат — КАЖДОЕ
  нарисованное тело со зрением и не труп (гейты `sub_443FA0` §3.6–3.7; «в кадре» +584
  не моделируется — фрустум у GPU), рендер — пятый слот `purewhite` пасса меток
  (`grid_pass::ContourStroke`, тонкие квады шириной 0.1 — порт-выбор, примитив
  оригинала не восстановлен; `textures.sys/white.tga` — 64×64 uniform 252 — в
  частичной распаковке kdr_textures отсутствует, при промахе встроенная равномерная
  заливка тем же цветом + диагностика). Тесты: `tests/parity_visibility_cones.rs`
  (6), `gpu_smoke::the_visibility_contour_slot_uploads_and_renders_…`,
  `grid_pass`/`visibility_cone` юниты. Парная клавиша `Tab` (слот 21) перенесена
  буквально.
* ⚠️ **Очередь подписей у порта не падает.** `sub_45B010` на 129-й записи бросает
  `CasusImprovisus`; порт просто перестаёт добавлять (`level::banners::QUEUE_LIMIT`).

## U8 (2026-08-22) — источники звука карты: формула перенесена буквально, но она зависит от частоты кадров

Порт впервые читает узлы `general/floors/*/sound/*` (`sub_41FED0`) и играет их: зацикленные
заводит активация уровня (`sub_420A50`), случайные — покадровый тик (`sub_4210E0`).
Разбор — `docs/audit/2026-08-22-level-sounds.md`.

* ⛔ **Срабатывание случайных источников привязано к КАДРУ, а не к времени, и это расхождение
  порта, хотя формула перенесена буква в букву.** `[ДИЗ 0x421163…0x421180]`: каждый кадр на
  каждый случайный источник берётся `r = rand()/32767`, и звук идёт, если
  `(часы − срок) > sqrt(r) × период`. То есть это не «раз в период», а «первый кадр, на котором
  выпало достаточно малое `r`». **Число попыток в секунду равно частоте кадров**, а она у порта
  своя — оригинал под `wine` и порт на wgpu не совпадают ни на одной машине.
  Отсюда два следствия, и второе тяжелее первого:
  1. **Карта шумит чаще или реже, чем у оригинала.** Чем выше частота кадров, тем больше попыток
     на ту же секунду и тем раньше в среднем срабатывает источник.
  2. **⚠️ Общий поток `rand()` крутится с другой скоростью.** У игры он ОДИН на всё
     (`crate::logic::rng`'s `CRT_STATE`), и звук карты тратит его каждый кадр:
     `[ДАН]` на `sewer` это 20 лишних бросков на кадр, на `redhot` — 25 (больше всех
     в поставке), на `factory` — 19.
     Всё, что тянет числа следом — реплики отряда, выбор образцов, картинка экрана загрузки, —
     пойдёт другой последовательностью, чем у оригинала на той же карте.
* **Почему не «починено».** Любая подгонка формулы (бросок раз в N секунд, накопитель времени,
  один бросок на период) была бы выдумкой: в оригинале жребий стоит внутри кадрового обхода без
  всякого шага логики. Честное исправление — фиксированный шаг логики для всего уровня, которого
  у порта нет. Так что формула оставлена буквальной, а расхождение названо здесь и в
  `level::sounds::LevelSounds::tick`.
* **Что расхождением НЕ является.** Разброс стартов при активации от частоты кадров не зависит
  (один бросок на источник, `[ДИЗ 0x420C84]`) и стоит в конце загрузки, ровно как шаг 4
  `sub_402990` — поэтому слепок расстановки он не двигает.
* ⚠️ **Запись без свойства `Type`** у оригинала роняет загрузку исключением `var_not_found`
  (`sub_429D60`); порт считает её непрочитанной и грузит карту дальше. `[ДАН]` на поставке `Type`
  есть у всех 233 записей, так что развилка живая только для модификаций.
* ⚠️ **Неразборчивое значение `Frequency`**: `sub_422090` оставляет в поле мусор со стека, порт
  берёт умолчание `1.0`. Тоже решение порта. `[ДАН]` в поставке все 200 значений разбираются.
* **Мёртвый код оригинала перенесён как мёртвый, а не выброшен.** Третья проверка типа сравнивает
  `random2d` повторно (`[ДИЗ 0x438B7C]` и `0x438BA1` толкают один литерал `0x683744`), поэтому
  код `4` — «зацикленный 3D» — не производится никогда, и вместе с ним мертвы пресет
  `lodinamiccycled` (3D) и ветка задания положения зацикленному голосу. Обе ветки написаны в
  `level::sounds` буквально; проверка `the_type_string_maps_to_two_three_and_five_and_never_to_four`
  стережёт, чтобы порт не начал выдавать `4` сам.
* **Ошибка резки имён по `##` перенесена вместе с ошибкой.** `sub_438CF0` вычитает позицию дважды
  и на последнем куске может обрезать имя. `[ДАН]` на девяти записях поставки с `##` (до 25 имён)
  это не срабатывает ни разу, но у модификации может.

## Общий список сущностей (веха `R`, задача `R3`)

`crates/kdgame/src/logic/registry.rs`. Устройство перенесено буквально и подтверждено
исполнением байтов (четыре таблицы `oracle/gold/registry_*.tsv`, дифф —
`crates/kdgame/tests/oracle_registry.rs`). Расходится с оригиналом вот что:

* ~~**Порт раздаёт три значения младшего байта из четырёх, `0x02` не ставит никто.**~~
  ⭐ **Снято задачей `R5b`, 2026-08-25.** Байт раздаётся там же, где у оригинала, — проходом
  расстановки (`logic::spawn_runtime::team_byte_for`, вызывается из `populate_with_rules`):
  `[ДИЗ]` слот 5 таблицы `EntityBuilder` зовёт `sub_51FDF0` из трёх мест (`0x54C8AD` люди,
  `0x54ECF3` техника, `0x54DAE6` торговцы), значение у первых двух даёт парсер колонки `team`
  файла `Scripts/Spawn/<уровень>.txt` (`sub_549160`: `player|p=4`, `enemy|e=2`, `civilian|c=8`,
  `none|n=1`), у третьего подаётся литеральная `8` (`[ДИЗ 0x54DAE1: push 8]`). Константа `0x08`
  переименована `TEAM_DISMISSED` → `TEAM_CIVILIAN` (имя было по значению, а не по смыслу),
  заведена `TEAM_ENEMY` `0x02`. Разбор — `docs/audit/2026-08-24-registry-05-ai-team-byte.md`.
* ~~**Второго пути к стороне `2` у порта нет: носитель не наследует сторону садящегося.**~~
  ⭐ **Снято задачей `N2`, 2026-08-25.** Наследование перенесено обеими половинами:
  `[ДИЗ 0x581ED9..0x581EF1]` ничейный носитель (сторона ровно `1`) при посадке снимает единицу и
  берёт сторону пассажира, `[ДИЗ 0x5814E1..0x5814FA]` последний вышедший возвращает ему единицу.
  Обе идут ПАРОЙ вызовов (`Registry::clear_word_bits` + `Registry::set_word_bits`), а не
  перезаписью байта.
* ⚠️ **Неизвестное значение колонки `team` порт не роняет, а читает как `1`.** Оригинал бросает
  исключение и пишет в `spawnerr.log`. `[ДАН]` на шипнутых данных ветка недостижима: во всех
  файлах расстановки колонка несёт только `enemy` (438), `civilian` (240), `none` (35) и `player`
  (8), а пусто ровно на 15 строках секции торговцев — там, где оригинал колонку и не читает.
* ⚠️ **Обход с маской `0x0A` («стороны 2 и 8») у порта выразим, но самих трёх узлов ещё нет.**
  До `R5b` он не нашёл бы даже правильных тел; теперь маска отбирает верно, а `sub_577A20`,
  `sub_5B4AC0` и `sub_5B5E50` вместе с объектом подкоманды (`сущность+20`) остаются за задачей
  `N3`.
* ⭐ **`R8` (2026-09-02): снято.** Реестр живёт в держателе весь запуск
  (`crates/kdgame/src/level/entities.rs`, ≙ ленивый статик `[ДИЗ 0x516550]`); сцена берёт его в
  аренду на время жизни, переход сдаёт держателю, смерть возвращает. Тела отряда при переходе не
  пересоздаются и номеров не меняют; сносы захода стоят в конструкторе сцены перед расстановкой
  (`level_enter_sweep` ≙ `[ДИЗ 0x54E267]` событие 1 до расстановки `[ДИЗ 0x54E294]`).
* ~~**`Registry::erase_matching` (групповой снос по трём маскам) написана, но игрой ещё не
  зовётся.**~~ ⭐ **Снято `R8` (2026-09-02).** Её живой вызывающий — те самые сносы захода:
  `erase_matching(0x700, 0xFFFFFFFB, 0x3B0000)` и `erase_matching(0xFFFFFEFF, 0xFF, 0x3B0000)`
  в `level_enter_sweep`.

Записи, заведённые `R8` вместо снятых:

* ⚠️ **Карта без сетки при живом отряде получает ПОЛНУЮ стёрку реестра.** У оригинала слот 8
  «сесть на точку входа» при не найденной клетке бросает исключение (`[ДИЗ 0x510AE0 int3]`) —
  игра падает. Порт такую карту терпит и никого на ней не сажает; чтобы тела отряда не остались
  жить в реестре с местом ПРОШЛОЙ карты, заход на беспрогрузочную карту стирает всех. На
  шипнутых данных обе ветки недостижимы (у всех 32 карт сетки читаются).
* ⚠️ **Высадка отряда при заходе не рассылает оповещение `7`.** Состояние отцепления — та же
  функция, что у живой высадки (`unboard_state` ≙ слот 5 `sub_5814D0`), но рассылки по шине
  сущности у захода нет: её подписчики-озвучки код `7` молча пропускают
  (`GameScene::human_sound_strategy`, `_ => return`), подписка на коды 27/31 валидатора — долг
  `N1f`, а журнал рассылок — поле сцены, которой на заходе ещё нет. То же основание, по которому
  оповещение `2` узлов сцены не шлётся (долг `N2`, третья шина).

## Тело адресуется НОМЕРОМ СУЩНОСТИ и ЖИВЁТ В ЗАПИСИ (веха `R`, задачи `R4a1`/`R4a2`)

`crates/kdgame/src/level/scene.rs`. До `R4a1` тело порта адресовалось позицией в списке
`GameScene::population_placements`, к номеру сущности отношения не имевшей. Теперь номер тела ЕСТЬ
номер слота реестра (`[ДИЗ 0x516F35: mov [ecx+4], eax]` — оригинал кладёт номер внутрь самой
сущности), доступ идёт одной дверью (`body`, `body_mut`, `try_body`, `try_body_mut`), а «пройти
всех» — обходом реестра `walk(0x700, 0xFF, 0x3B0000)` (`bodies`, `body_numbers`).

`R4a2` доделала вторую половину: **нагрузка записи есть тело целиком** (`Registry<Body>` — место,
номер рисуемого тела, наборы поз, товар). Четыре отдельных хранилища с ключом-номером сняты,
второго хозяина у тела нет. `[ДИЗ 0x516F38: mov [edx+eax*4], ecx]` — у оригинала в слоте лежит сам
объект-сущность, и всё известное о ней лежит в его полях.

Следствие для чтения старых записей: **номера тел сдвинулись на единицу.** Тело, которое на
загрузке было `0`, стало `1`; слот `0` добавление не занимает никогда (`[ДИЗ 0x516EB7: mov eax,
1]`).

### ✅ Помеченное `disappear` тело и реестр расходились — ЗАКРЫТО задачей `R4a2`

`R3` научила `disappear(X)` снимать запись из реестра по-настоящему (`sub_5C6960` → `sub_51F590`),
а тело в хранилище она только помечала, и после `R4a1` два источника стали видны как расходящиеся:
обход тело не выдавал, а `try_body` по его номеру — выдавал.

`R4a2` свела хранилища в одно: тело ЕСТЬ нагрузка записи (`Registry<Body>`), и расхождение «слот
занят, а тела нет» перестало быть выразимым по типу. Разбор — в разделе «Сущности, двери и отряд»
выше.

⇒ **считать «сколько тел на карте» числом слотов нельзя**: у реестра дыры, и слотов у него всегда
`registry::SLOTS`. Единственный правильный счёт — счёт обхода.

### ⚠️ «Первое совпадение» отвечает теперь по НОМЕРУ, а не по порядку расстановки

`GameScene::bodies` идёт обходом реестра, то есть **по возрастанию номера слота**, а до `R4a1`
шёл по списку расстановки. На чистой загрузке это одно и то же (номера выдаются подряд с
единицы), но как только `disappear` освободил номер и `spawnz` занял его заново, порядок
расходится: новое тело выдаётся на месте старого, а не в хвосте.

От этого сменился ответ у четырёх мест, которые берут ПЕРВОЕ совпадение:

| место | что берёт |
|---|---|
| `GameScene::body_by_sys_name` (≙ `sub_5C6A50`) | вход всех сущностных глаголов скрипта |
| `GameScene::squad_panel_order` | порядок панели бойцов и цифровых клавиш |
| `GameScene::debug_select_by_hex` | кого выделяет отладочный шов по гексу |
| `GameScene::debug_open_screen` | какой торговец подставляется снимку экрана торговли |

⛔ **Это шаг К оригиналу, а не от него, и поведение поэтому НЕ возвращается.** У движка реестр
обходится ровно так же — по слотам (`[ДИЗ 0x513AF0]`: шаг это `+1` слот с пропуском пустых), а
«порядок расстановки» был порт-сторонним артефактом списка, которого у оригинала нет вовсе.
Записано здесь потому, что снимки и замеры, снятые до `R4a1`, могут называть другое тело.

---

## Шина оповещений (`N1`, `N1f`) — одно отступление порта

### ⚠️ Кампания узнаёт о смерти РОВНО ОДИН РАЗ; у оригинала сторожа нет

`sub_518BC0` шлёт код `3` по шине менеджера сущностей **безусловно**
(`[ДИЗ 0x518BF9: push 3]` — ни проверки, ни ветки перед ним). Порт шлёт его под сторожем
«тело ещё не раздето» (`GameScene::retire_dead_body`).

**Почему сторож всё-таки стоит.** У оригинала второго замечания одной смерти не бывает: стратегия
гибели соглашается, запись снимается (`[ДИЗ 0x518C2A: test bl,bl]` → `sub_51F590`), и второй раз
зайти сюда некому. У порта тракт выстрела способен заметить одну смерть дважды, и тогда `strigger`
кампании (`dead(X)`, `on_kill`/`on_dead`) просыпается дважды на всякой такой карте — уже другой,
более заметный дефект.

⇒ **Снимать сторож надо не сам по себе, а вместе с причиной**: когда тракт выстрела перестанет
заходить в путь гибели повторно. До тех пор отступление осознанное. Проверка, которая держит
именно это, — `the_campaign_hears_one_death_per_body_however_many_times_the_port_notices`
(`crates/kdgame/tests/logic_observer_bus_wiring.rs`).

### ⚠️ Груз четвёртого аргумента по шине сущности порт не шлёт ниоткуда

Слот 1 наблюдателя принимает `(наблюдатель, отправитель, код, аргумент)`
(`[ДИЗ 0x50F6E7: push dword ptr [ebp + 0x10]]`), и `N1f` довела аргумент до обработчика. Но все
рассылки порта по шине СУЩНОСТИ идут с пустым грузом: единственный обработчик порта —
четыре реплики отряда, а груз у оригинала читает `case 38` (`sub_583800`, удачное попадание),
которого порт не шлёт. Расхождение не в устройстве, а в объёме перенесённого.


## Носитель и пассажиры (веха `R`, задача `N2`)

`crates/kdgame/src/logic/carrier.rs`, `crates/kdgame/src/level/scene.rs`. Стратегия экипажа,
пара битов места, посадка/высадка, гибель экипажа и четыре прохода выхода с уровня перенесены
буквально. Расходится вот что:

### ⛔ `disappear` носителя с экипажем: порт ПЕРЕНОСИТ пассажиров в новый корпус, оригинал бросает «в никуда»

`PoL::DisappearAct` (`sub_633460` → `sub_5C6960`) удаляет машину молча: поле «носитель»
пассажиров остаётся указателем на удалённую сущность, фигуры — скрытыми навсегда, `sub_598770`
в этой цепочке не встречается (разведка `docs/audit/2026-09-09-kdr144-crew-of-vanishing-carrier.md`
§1). Трамвай china_town «ездит» именно так — телепортом `_bus_turn.act` (`disappear`+`spawnz`
одним триггером), и владелец ждёт от «уехал» ЕЗДУ. Порт держит экипаж исчезнувшего корпуса
«в пути» (`GameScene::respawn_crew`): первый `spawnz` техники тем же скриптовым прогоном
сажает пассажиров в новый корпус (фигуры остаются запаркованными, выделение/HUD не меняются);
если корпуса не случилось (финал маршрута `china_train_01_move_3`) — остаток выбрасывается
видимо на клетки вокруг СТАРОГО места (`drop_stranded_respawn_crews`, путь гибели
`sub_5824F0` → `[ДИЗ 0x582666]`). Держат `a_respawned_carrier_picks_up_the_vanished_crew` и
`a_vanishing_carrier_drops_its_crew_visible_beside_it`.

### ⛔ Круг клеток высадки у выделенного сидящего — по просьбе владельца, в оригинале не разведано

Фронт подсветки выделенного СИДЯЩЕГО (`grid_overlay_layers`) — круг `carrier::drop_cells`
вокруг носителя, а не волна ходьбы от его устаревшей клетки. Владелец прямо попросил
«круг активных точек, куда он может высадиться» (прогон 09.09 вечер-4); что рисует оригинал 1.64
при выделенном сидящем — не разведано. Держит `a_seated_body_wave_front_is_the_carriers_landing_ring`.

### ⛔ Клетка пассажира при езде носителя: порт ПЕРЕНОСИТ её за носителем, у оригинала её нет

Сидящий снят с сетки при посадке (`sub_55D000`) и ни один писатель поля клетки при езде
носителя его не трогает (`docs/audit/2026-09-09-kdr144-crew-of-vanishing-carrier.md` §2) —
«где сидящий» у оригинала решается запросом носителя. У порта слепок `hex`/`position` есть, и
`GameScene::carry_riders_to` на финале ходьбы носителя переводит его пассажирам — иначе высадка
без курсора и диагностики мерились от ТОЧКИ ПОСАДКИ. Наблюдаемо расходится только внутренним
состоянием: наружу оригинал клетку сидящего не отдаёт. Держит `riders_arrive_with_their_carrier`.

### ⛔ Кольцо выделения сидящего: у оригинала триггер графа (`sub_548410`), у порта — от выделения

Цепочка оригинала (`byte [ctx+0x30]` → граф vft[1] case 11 → слот 9 `sub_548020`/`sub_548410` →
`sub_547D10(this,3,…)` → слот 24 `sub_449A90`) найдена разведкой 09.09
(`docs/audit/2026-09-09-kdr144-crew-of-vanishing-carrier.md` §3) — прежний UNRESOLVED снят.
Порт по-прежнему рисует кольцо из `GameScene::selection_ring_sprites` (центр — выделенное тело,
а для сидящего его НОСИТЕЛЬ, как активирует `Selector`-хвост `sub_572F80`), не строя графовую
цепочку; радиус берётся из `3DEffects.txt`, а не `max(0.5, 0.4·габарит)` сущности. Держит
`the_selection_ring_of_a_seated_body_is_drawn_around_the_carrier`.

### ⛔ Классификация камеры скрытого движения: сторона 2 запиншотена в класс «враг»

`sub_5284D0` берёт класс стороны 2 из конфига AI-групп (`sub_576130`, карты строк синглтона):
сторона 2 может дать и k=1 (враждебные), и k=2 (дружественные игроку). Порт пинит k=1 — источник
заполнения карт не найден (разведка `docs/audit/2026-09-09-kdr144-vehicle-stop-and-camera.md`
§2.3, отрицательный результат 6). Стороны 1/4/8 и деление стороны 8 по классу тела перенесены
точно. Держит `a_carrier_is_camera_classified_by_its_word_side`.

### ⛔ Sweep габарита техники: полоса — ПОСТФИЛЬТР пути, у оригинала — предикат волны

Полоса корпуса (геометрия `sub_55C860`/`sub_55C8F0`, таблицы `dword_703FB0`/`dword_704010`,
сняты с образа — `docs/audit/2026-09-09-kdr144-vehicle-sweep-and-ranover.md` §1) воспроизведена
точно: три фронтальные клетки первого кольца (small) / пять подряд позиций второго (large/huge).
Расхождение в МЕСТЕ применения: у оригинала полоса сидит в предикате ВОЛНЫ (`sub_55AD30`), у
порта — постфильтром готового пути (`GameScene::cut_path_at_swept_blockade`): волна о полосе не
знает и может НЕ объехать то, что оригинал объехал бы. Зато упрощение волнового предиката порта
не трогает `PassField::compute`'s API. Уклон у оригинала пер-направленный (`[cell+20+4*d] >= 80`,
6 значений на клетку) — порт проверяет одинарный `edge_passable`.

### ⛔ «Давить врагов» (`PassDrv sub_5BF570`): порт гонит проверку по вошедшим клеткам

Оригинал проверяет клетки стопы ПУТЕВОЙ ТОЧКИ внутри Driver-цепочки каждого шага; порт — на
каждой ВОШЕДШЕЙ клетке по всему габариту новой позиции (`GameScene::crush_enemies_under`).
Гибель гарантированная, без урона, убийца — машина (перенесено); техника-оккупант и роботы не
давятся (стоп/мимо), машина игрока давит только врагов — как у оригинала. Машины ИИ: у оригинала
формально давят любого, но план через тела им не строится; у порта `hostile_between` от ходока —
ИИ-машина задавит враждебного ей пешехода, если путь пройдёт сквозь него (недостижимо волной,
которая врагов не освобождает — хвост `sub_55C3F0` работает только на ходока-игрока; совпадает
наблюдаемо). События 6/5 задавленного (труп/вещи) в оригинале не вскрыты — порт кладёт обычный
труп через `retire_dead_body`.

### ⛔ Поле «носитель» у порта — НОМЕР, у оригинала УКАЗАТЕЛЬ

`[ДИЗ 0x515EE0: mov eax, [ecx + 0x118]; ret]` отдаёт указатель, и движок сравнивает носителей обоими
способами: `sub_5814D0`/`sub_598770` — прямо указателями (`[ДИЗ 0x58159F: cmp eax, ebx]`), а
`sub_5824F0`/`sub_56BB00` — номерами через `sub_59C750` с обеих сторон. Разойтись способы могут на
ПЕРЕИСПОЛЬЗОВАННОМ номере: слот погибшего носителя занял новый жилец, и по номеру пассажир «сидит»
уже в нём. Тот же класс расхождения, что у стрелка (`R4e`, пункт 1).

⇒ закрыто с другой стороны: `GameScene::forget_body_number` высаживает всех, кто ссылался на
уходящий номер, — то есть к моменту, когда номер выдаётся заново, ссылок на него не остаётся.
Держит это `a_freed_carrier_number_leaves_nobody_pointing_at_it`
(`crates/kdgame/tests/logic_carrier_wiring.rs`).

### ⛔ Навык вождения пассажира — НЕПРОЧИТАННОЕ, и порт за руль не сажает никого

`sub_5165A0` читает `+0x38` объекта `[[пассажир+0x18]+0x4C]`. Какой колонкой это поле заполняется,
разведка не установила: в `people.txt` колонки про вождение нет вовсе (измерено по шапке — 36
колонок), а порог у носителя в `tech.txt` называется `drive` и доходит до `800`.
`GameScene::driver_skill_of` отвечает «не знаю», и место водителя (`[стратегия+4]`) остаётся пустым
всегда. Само СРАВНЕНИЕ перенесено и проверено (`carrier::takes_the_wheel`, зеркальное псевдокоду
`порог <= навык`); недостаёт одного числа. Подобрать его значило бы нарушить запрет 1.

### ⛔ Активность перевозки (`ShipmentActivity`) не перенесена — но НЕ из-за «непрочитанного порога»

Единственный вызывающий посадки у оригинала — `sub_5BD230` → `sub_516E60` → слот 4, и срабатывает
он по `[ДИЗ 0x5BD246: movss xmm0, [0x70D960]; comiss xmm0, [esi+0x14]; jbe]`.

⚠️ **Прежняя запись здесь была ложной обоими своими утверждениями, и это ровно повторяющаяся
ошибка «источника нет — проверить самому».** `0x70D960` — **глобальные ЧАСЫ игры**, и писатели
находятся: `[ДИЗ 0x4920E8: mov dword ptr [0x70d960], 0]` (сброс при калибровке, там же делитель
`0x70D964`), `[ДИЗ 0x4921EE..0x492236]` кадровый шаг (`rdtsc`, разность делится на тот же
делитель), готовый геттер `[ДИЗ 0x5C6A00: fld dword ptr [0x70d960]; ret]`. ⇒ сравнение читается
как «сейчас <= срок», а «зеркальное» на выходе — как «срок > сейчас», то есть «активность ещё
идёт». Никакой инверсии и никакого подбора здесь нет.

**Остановка тем не менее оправдана, и вот настоящей причиной:** у `ShipmentActivity` не найдено ни
одного конструктора, и **кто пишет срок `[esi+0x14]`, не установлено**. ⇒ посадка у порта доступна
только швом `GameScene::debug_board_carrier`, ровно как скриптовое «убить по системному имени»
доступно только `debug_kill_body`.

### ⚠️ Сторона носителя правится СЛОВОМ, строка `team` остаётся прежней

У оригинала другого хозяина стороны нет вовсе (`sub_515A30`/`sub_518F80` правят слово и больше
ничего). У порта сторона лежит дважды — словом записи и строкой `PopulationPlacement::team`, — и
наследование правит только слово. Следствие: обходы по маске (`N2`, `R9`) видят у ничейного
носителя новую сторону сразу, а читатели строки (`AiWorld::side_bodies`) — нет.

### ⚠️ Оповещение `2` подписчикам узла сцены порт не шлёт

`[ДИЗ 0x581F66: push 2; call 0x5557c0]` — носитель заявляет о себе, когда в него сел ПЕРВЫЙ боец
игрока, и зеркально при выходе последнего. Подписчики сидят на ТРЕТЬЕЙ шине — шине узлов сцены
(`sub_554EF0()` + `sub_5557C0`), — а у порта заведены две (сущности и менеджера). Счётчик, ради
которого оповещение существует, ведётся (`Body::player_aboard`); самой рассылки нет, потому что
шина без единого подписчика была бы кодом, которого игра не зовёт.

### ⚠️ Пустой список клеток высадки: у оригинала отказ уровня, у порта — остановка

`[ДИЗ 0x59899C]` `sub_598770` бросает `CasusImprovisus` (строка `0x6954D0`), когда свободных клеток
не осталось. Порт прекращает высадку и отвечает `false`. Смягчение сознательное: ронять уровень
из-за того, что пассажиру негде встать, — верность, которой никто не просил.

### ✅ Ветка «нет водителя» перенесена целиком — прежняя запись здесь была неверной вдвойне

Она гласила, что `sub_56BB00` — обработчик щелчка по машине и что гейт `sub_516360` не разобран.
Оба утверждения ложны, и оба сняты:

* `sub_56BB00` — **наполнение `EntityMoveManager`**, а не щелчок: `[ДИЗ 0x569139: mov dword ptr
  [0x710d8c], 0x693ca0]`, `[ДИЗ 0x569166: mov ecx, 0x710d8c; call 0x56bb00]`, и первый аргумент —
  **выделенная** сущность (`[ДИЗ 0x569120: mov edi, [eax + 0x30]]`), а не цель курсора. Порт держит
  ветку на менеджере хода (`GameScene::warn_if_the_move_order_has_no_driver`).
* `sub_516360` — **слот 8 «кто за рулём»**, точная копия `sub_515EF0` со сдвигом на слот
  (`[ДИЗ 0x516362: mov ecx,[edx+0x48]]`, `[ДИЗ 0x51636E: call dword ptr [eax+0x20]]`, а `+0x20` у
  `UsualCrewStrategy` — `sub_5816E0`). Гейт перенесён: сообщение показывают, когда водителя НЕТ.

⚠️ Остаётся одно: ход эта ветка не отменяет ни у оригинала, ни у порта, но у порта за рулём не
сидит никто (навык вождения не прочитан), так что своя машина отряда будет говорить «нет водителя»
на каждый приказ идти. Это следствие названного выше долга, а не отдельное расхождение.


## KDR-144 (2026-09-09) — посадка и езда игроком: дверь соединена, что расходится

`crates/kdgame/src/level/scene.rs` (`board_at_cursor`/`start_shipment_approach`/
`finish_shipment_approach`/`alight_at_cursor`, второй проход `begin_side_turn`),
`crates/kdgame/src/logic/unit_inv.rs` (`movepoints_for_shipment`/`_landing`). Дверь курсора
`Shipment` была подсоединена ещё `N2.6` (`cursor_target` снимает `carrier` с прототипа), клик
был заглушкой — теперь идёт полный протокол `HumanShipmentManager`. Записи `«навык вождения —
НЕПРОЧИТАННОЕ»` и `«ShipmentActivity не перенесена»` из раздела выше сняты KDR-30 и этим
переносом. Расходится вот что:

### ⛔ Поле проходимости ТЕХНИКИ: детали `sub_55A3D0` не разобраны

У оригинала полем техники ведает отдельный визитор (`sub_55D4C0` → `sub_55A3D0`), которому
передаётся сама сущность, — «учёт габарита»; внутренности не разобраны
(`docs/audit/2026-09-09-kdr-vehicle-driving-and-mp.md` §3). Порт строит ОБЩЕЕ
[`crate::logic::path::PassField`], вычитая из занятости собственный габарит ходока
(`start_move_to_cursor`): иначе волна из центра габарита `large` не выходит вовсе и машине
недостижим любой гекс (машина M9 в живом прогоне не ездила ни разу именно поэтому). Общее поле
не знает «можно ли ездить по тротуару» — таких правил не разведано.

### ⛔ Выбор клетки ВЫСАДКИ: правило `Landing`-активности не установлено

`sub_569020` → `sub_5AD740(сущность, клетка, 0x8083)` и гейты `test` `sub_562B30` не разобраны:
откуда именно `Landing`-менеджер берёт клетку выхода и что отвечает на занятую клетку, неизвестно.
Порт: свободная клетка под курсором; если её нет — ближайшая к курсору из свободных клеток вокруг
габарита носителя ([`carrier::drop_cells`], тот же список, что у `sub_598770`); нет и её — боец
остаётся в машине. `gf_out_of_rng` для высадки не воспроизводится.

### ⚠️ Посадка у порта исполняется в кадр прибытия, у оригинала — после `TurnActivity`

У оригинала машина состояний `sub_56AE20` идёт «подойти (слот 1) → повернуться (слот 3,
`TurnActivity`) → сесть (слот 2, `ShipmentActivity`)». У порта `finish_shipment_approach`
заказывает поворот ([`Self::queue_rotation`]) и сажает ([`GameScene::board_carrier`]) в один
кадр — посадка не ждёт конца поворота. Наблюдаемая разница — только порядок анимаций; чистая
арифметика очков та же (поворот платит, посадка на шипнутых данных бесплатна).

### ⚠️ Refill очков хода без гарда `0x100000`

Сеттер пула машины `sub_51FD00` и refill-обходы уважают флаг `[entity+8] & 0x100000` — «не
трогать очки хода» (разведка KDR-36 §2.2). У порта ни писателя, ни поля для этого бита нет
(в `registry.rs` биты `0x80000/0x100000/0x200000` числились неразобранными; теперь известен
смысл `0x100000`, но заводить бит без его писателя — запрет 1), поэтому оба прохода
`begin_side_turn` пишут пул безусловно. Сущность с выставленным битом на шипнутых данных не
встречена, но и не искалась целенаправленно.

### ⚠️ `dexterity` цены шага — ПРОТОТИПА ТЕХНИКИ, не водителя (уточнение брифа)

Бриф шага 5 предполагал «`dexterity` водителя (у машины своей нет)». Диз говорит однозначно:
`VehicleMoveStrategy` ctor `sub_57F2C0` читает `sub_4714C0` = `VehicleInfo+0x64`, и карта
прототипа из KDR-36 (`docs/audit/2026-09-08-kdr25-kdr36-second-pass.md` §3.3) показывает:
`+0x64` — колонка `dexterity` **tech.txt**. То есть скорость — свойство МАШИНЫ
(`car_01` dex 60 → 2 шага за клетку... точнее 2 очков за клетку), водителя ловкость на неё не
влияет. `movepoints::vehicle_mp_per_hex` (M9) уже читал именно прототип — здесь ничего менять
не пришлось. (Попутно это доказывает пометку «REASONED reading, not proved» в доке
`vehicle_mp_per_hex`: колонка `+0x64` — действительно `dexterity`.)

## Прицел и трассировка (веха `R`, задача `R6`)

### ⚠️ `disappear` трамвая на `counter = 2` в headless-прогоне не доходит: очередь стоит на реплике

`_bus_turn.act` парсится, триггеры `on_start_turn` работают, `spawnz(city_bus_02)`/`_02_2`
исполняются (проверено `the_china_town_tram_act_spawns_the_buses_on_the_first_player_turn`).
Но исполнение очереди актов при загрузке china_town упирается во вступительную сцену: очередь
стоит на `say(job, job_join_call_start)` и за 24000 кадров не продвигается — реплика без окна и
ввода не завершается. Поэтому «переезд» трамвая (пара `disappear` + `spawnz` на `counter = 2`)
в headless-тесте недостижим; проверка обрезана до спавн-половины. Дефект принадлежит
исполнению `say`-очереди без ввода, чинится отдельно (сделано НЕ в этой задаче).



`crates/kdgame/src/level/scene.rs`, `crates/kdgame/src/logic/shot.rs`. Узкая маска обхода
`0x10000` у прицела и у пули, широкая `0x3B0000` у трёх мест, спрашивающих «кто на линии» до
выстрела, предикат «тело, из глаз которого смотрит камера» — перенесены. Расходится вот что:

### ⚠️ Три «предвыстрельные» двери порта соответствия в оригинале НЕ имеют

`GameScene::fire_between`, `GameScene::shoot_at_point`, `GameScene::ai_can_fire` спрашивают «дойдёт
ли пуля по этой линии» ДО того, как выстрел начат. У движка такого места нет: решение «стрелять ли»
принимает дерево поведения, а расчёт линии стоит уже ВНУТРИ начатого выстрела — `sub_5BA230` →
`sub_5BDCA0` → `sub_5BDB10` → `sub_5B9540`, и делается он один раз на очередь, перед первой пулей
(у `sub_5B9540` ровно один вызывающий, проверено дизассемблером).

⚠️ Задание `R6` сопоставляло эти три двери напрямую с `sub_5B9540`; сопоставление неверно и снято.
Широкая маска у них остаётся не «потому что там `sub_5B9540`», а потому что ближайший по смыслу шаг
движка ходит широким лучом `sub_51FFD0` (`0x3B0000`) и сидящих в носителе видит.

### ⛔ Переходника «номер объекта сцены → запись реестра» (`sub_5226B0`) у порта НЕТ, и он не нужен

`[ДИЗ 0x522702: call 0x5164E0; 0x522707: cmp [eax + 4], esi]` — функция идёт обходом реестра
(`0x700 / 0xFF / 0x3B0000`) и сравнивает с аргументом **номер объекта сцены**, лежащий на наглядном
двойнике записи; при совпадении отдаёт указатель на саму запись. Единственный её вызывающий —
`sub_522470`, слот 1 второй таблицы `` `anonymous namespace'::DamagerImp::DSBridge `` (таблица
`0x690B4C`), то есть переходник «графика ударила по объекту N» → «логика наносит урон записи».

⇒ **соответствия нет и завести его нечему.** У порта попадание приходит от ЛОГИКИ, а не от
геометрии: `GameScene::apply_bullet_arrival` получает номер сущности прямо из записи очереди
выстрела, а тела ищутся напрямую (`logic::pick`), так что шага «номер объекта сцены» в тракте нет
вовсе. Обратное отображение потребуется в тот день, когда попадание начнёт приходить от
столкновения — тогда же и заводить, вместе с его вызывающим.

⚠️ Это НЕ то же самое, что «написано и не вызывается»: кода здесь нет нарочно.

### ✅ `sub_523A40` («жива ли запись», сравнение УКАЗАТЕЛЯ) — расхождение закрыто задачей `R4e`

Проверялось при постановке `R6` заново. `[ДИЗ 0x5BA703: call 0x523a40]` очередь пуль каждый тик
спрашивает, в реестре ли ещё стрелок, и `[ДИЗ 0x523A90: cmp esi, [edx]]` ищет ИМЕННО ЭТОТ
указатель, так что переиспользованный слот честно отвечает «мёртв». Порт спрашивать по номеру
перестал: `GameScene::forget_body_number` гасит `active_shot` в тот момент, когда номер
освобождается, — наблюдаемо это то же самое. Держит
`a_number_freed_mid_burst_does_not_hand_the_shot_to_its_new_tenant`
(`crates/kdgame/tests/logic_registry_wiring.rs`), и она краснеет на прежнем поведении.

⚠️ Номером у оригинала держится ТОЛЬКО цель записи очереди вида 3 (`[ДИЗ 0x5BA71B]`) — это
дефект оригинала, и он перенесён нарочно.

### ⚠️ Луч выстрела идёт ВЫШЕ любого тела: ни одно тело на ровной земле пуле не мешает

**✅ СНЯТО KDR-107 (2026-09-06):** высота глаза была завышена на +2.0 чтением двух
взаимоисключающих веток `sub_581870` как суммы; после исправления (`z + 1.8` стоя,
[ДИЗ sub_581870]) луч выстрела идёт на уровне цилиндра наведения и прохожие на линии
находятся. История ниже оставлена как запись причины.

Найдено при написании проверок `R6`, к самой задаче отношения не имеет и ею не чинится.

Дуло строится на «уровне глаз» (`vision::eye_height` = `z + 3.8` стоя) во ВСЕХ ЧЕТЫРЁХ местах,
которые спрашивают «кто стоит на линии»: `GameScene::fire_between`, `GameScene::fire_one_bullet`,
`GameScene::shoot_at_point`, `GameScene::ai_can_fire`. Цилиндр наведения тела —
`pick::BODY_PICK_HEIGHT` = `1.9` от СТУПНЕЙ.

* у трёх из четырёх ОБА конца отрезка стоят на уровне глаз (тело → тело), значит луч идёт `3.8`
  над землёй на всём пути и с цилиндром `[z, z+1.9]` не пересекается никогда;
* четвёртое (`shoot_at_point`) целит в ТОЧКУ и потому снижается — но его единственный игровой
  вызывающий, `GameScene::bot_repair_shot`, стреляет роботу под ноги на расстояние `√3`, так что
  «кто на линии» не спрашивается и там.

⇒ `shot::line_of_fire` не находит пересечения ни с кем, пока земля ровная, и вся половина «кто
стоит на линии» у порта фактически молчит.

⛔ **Прямое следствие: сужение третьей маски у ПУЛИ, сделанное задачей `R6`, наблюдаемого
поведения игры сегодня не меняет** — дверь сузили верно, но входить в неё некому. Проверки `R6`
этого не ловят нарочно: помеха в них поднята на высоту луча руками, и там об этом сказано.

Обе величины порт-сторонние: `3.8` — стойка из `logic::vision`, `1.9` — «щедрая верхняя оценка
роста» (у оригинала на этом месте трассировка ПОЗЫ через `vis_mesh::traceRay`).

## KDR-76 (2026-09-04) — ЗАКРЫТО KDR-86 (2026-09-05): окно-хранилище перенесено

Было: весь набор контейнера высыпался на пол гекса (`WorldDrops`), `storage` потреблялся,
повторное вскрытие показать нечего. Стало: хвост успеха (`sub_5729A0` ≙ `apply_object_use`)
заводит полку окна-хранилища ([`GameScene::storebox`], полка `StoreBoxGround2` в листе
персонажа — тот же открыватель `sub_550850`, что у клавиши `I`); НЕДОБРАННОЕ живёт в ящике,
повторное вскрытие показывает окно с остатком, опыт не дублируется. Пол содержимое контейнеров
не получает. Приёмка — сценарий `kdr86_storebox.kdr` и юнит-тесты
`an_adjacent_container_opens_the_storebox_window_instead_of_dropping` и др.
Разведка: `docs/audit/2026-09-05-kdr85-kdr86-container-approach-storebox.md` §3.

⚠️ Остаток расхождения (не закрыто): полка порта не принимает вещи ОБРАТНО кликом
(положить в ящик) — клик по полке поднимает предмет на курсор, опускание в полку окна
не проведено; шов `debug_take_from_box` поднимает сразу в рюкзак. У оригинала полка —
настоящий скроллер с `StoreBoxAcceptor`-приёмником.

## KDR-81 (2026-09-05) — лента справа: молчит UI-звук записи в журнал, лента без прокрутки

`crates/kdgame/src/logic/pol/runtime.rs` (`journal_stamp`), `crates/kdgame/src/level/scene.rs`
(`poll_journal`). Оригинал на изменение дневника (`addrec`) в кадровой ветке `GameFormImp::Do`
(`sub_569F30`, опрос каждые 0.35 c) пишет в `GameScreen::MessageWindow` строку
`gf_journal_updated` и ИГРАЕТ UI-звук №27 (`SndPlayerImp`, `sub_558100` → `sub_558BF0(27)`,
таблица индекс→файл `dword_705DC8`). Порт печатает строку через `post_message`, но звук не
воспроизводит: таблица индексов `SndPlayerImp` не реконструирована, привязки к имени файла нет
(шов `SoundBridge::play_flat_cue` готов, ключа не хватает). Разведка:
`docs/audit/2026-09-05-kdr81-journal-message-pane.md` §2, §5.

Вторая половина — порт-сторона `messages` (с TD-L04, KDR-147 волна 5, модель хранит ВСЮ
накопленную ленту; видимое окно — `MESSAGE_WINDOW_LINES = 8`, прокрутки `message_scroll` в
порте нет): у оригинала textbox хранит всю ленту и листается стрелками (`mw_scroll_up/down`).
Записи `addrec` (заголовок/текст квеста) в ленту НЕ выводятся — как и в
оригинале; их читает экран журнала по `J` (KDR-82).

## KDR-100 (2026-09-06) — модели лежащих предметов: случайные значения и z посадки расходятся бросок в бросок

`crates/kdgame/src/level/scene.rs` (`scattered_item_frame`/`resolve_scattered_kind`),
`crates/kdgame/src/level/skin_pass.rs` (`set_scattered_items`/`build_scatter_kind`). Оригинал
держит модель лежащей вещи в `ScatteredItem` (`[ДИЗ 0x40F350..0x40F632]`): позиция, случайный
поворот `rand01()*100` (`[0x682AC4]`) и случайный масштаб `1.0+rand01()` (`[0x68210C]`).
Порт переносит формулы буквально, но четыре вещи расходятся с оригиналом заведомо:

1. **Поток случайных чисел другой.** У оригинала поворот/масштаб бросает `rand()` CRT
   (`sub_4FAB30` = `rand()/32768`), а разброс позиции — вещественный LCG `sub_510BE0`; у порта
   и то и другое бросает один Lehmer сцены. Значения угла/масштаба/смещения не совпадают
   бросок в бросок никогда; совпадает РАСПРЕДЕЛЕНИЕ и диапазоны (±`DROP_SCATTER` для позиции,
   `[0..100)` для угла, `[1..2)` для масштаба).
2. **Момент броска.** У оригинала угол/масштаб бросаются в конструкторе `ScatteredItem` (при
   дропе); у порта — при ПЕРВОМ рисовании записи (`scattered_item_frame` лениво заводит
   `ScatteredLook`). Для игрока неразличимо (дроп всегда в кадре в тот же тик), но порядок
   расхода ГПСЧ сцены отличается.
3. **Высота посадки.** Оригинал сажает предмет лучом в ландшафт в РАССЕЯННОЙ точке
   (`sub_40E580(x,y) + 0.1`); порт берёт z ГЕКСА из записи дропа (`GroundItem.position[2]`)
   + 0.1. На плоском гексе разницы нет; на склоне модель может сесть чуть иначе. В движке
   полы гексов плоские, расхождение не наблюдалось.
4. **Староформатные скины предметов не рисуются вовсе** (проверяющий, 2026-09-06;
   ✅ снято KDR-102, 2026-09-07: `Skin::parse` читает легаси-`SKIN\0` — те же шапка и pieces,
   скиннинг-записи транскодятся в SKN2-форму; спека
   `docs/superpowers/specs/2026-09-07-kdr102-legacy-skins.md`). Восемь
   скинов, на которые указывают `item_model` таблиц, лежат старым форматом `SKIN\0`
   (перечислением, по одному пути на элемент): `equipment/case`, `equipment/money`,
   `equipment/moneycase`, `equipment/notebook`, `equipment/old_key`,
   `equipment/old_weapon`, `equipment/sapper_armor`, `shells/reactor_small`. Оригинал
   читает их легаси-веткой загрузчика (`sub_456280`, шапка `model/skn2.rs`) и рисует меш;
   порт знает только `SKN2\0`. Fallback `What_is` ситуацию не спасает: его экземпляр в
   `kdr_animations` (старшем оверлее, `shell/assets.rs::overlay_roots`) — тоже `SKIN\0`,
   так что `resolve_scattered_kind` даёт `None`, и предмета в кадре нет вообще (кейс,
   бумажник, блокнот, старый ключ, старое оружие, сапёрская броня, батарея `high_energy`,
   деньги и записки). У оригинала все они стоят родными мешами. Долг — легаси-читатель
   `SKIN\0` или согласованное правило выбора оверлея: `docs/backlog.md`.

Решение о переносе «как есть» с этими тремя оговорками — потому что предмет порт рисует тем же
скиновым конвейером, что и тела (`sub_43BF40` у оригинала), а случайные поля ни на что, кроме
вида, не влияют. Разведка: `docs/audit/2026-09-06-kdr100-scattered-items-render.md`; там же
UNRESOLVED — рисующий КАДРОВЫЙ обход контейнера `ParadiseWorld+592` не найден (поведение
«есть в реестре — рисуется, изъят — не рисуется» доказано `sub_53DD60`/`sub_545B60`).

## KDR-107 (2026-09-06) — трасса видимости: свой фильтр граней и честная высота глаз

Симптом владельца (`nnn.log`, h_house): «Лорис стреляла из здания, когда персонажи уже были
на улице; хакер иногда видит врагов из-за здания». Застревание ИИ — KDR-108, не здесь.

**Разведка (закрывает вопрос «как в оригинале устроен LOS» целиком):**

- предикат: `sub_5800B0` (2D радиус/конус) → виртуальный слот 11 спектатора;
- луч: `sub_581D80`/`sub_581CA0` строят запрос `{kind=1, глаз, точка цели, игнор-строка ""}`;
  `sub_521180` ведёт сегмент «глаз → 0.99·цель» и спрашивает уровень слотом 14
  (`sub_420EA0`/`sub_420E10` → октодерево `sub_424530`), при чистом ответе — резервный обход
  объектов `sub_433BC0` (там открытая дверь с `property[+400] != 0` обходится, `sub_427D40`);
- фильтр грани: `[ДИЗ sub_425B50]` грань блокирует, когда `флаг==0 || (флаг & маска)==0`,
  маска = `kind` запроса = **1**; флаг грани ставит `[ДИЗ sub_41DB40]`: бит0 = шейдер[+1841]!=0,
  бит1 = (char)шейдер[+1848]<0, бит2 = грань[+12]>1 (этаж), бит3 = слово[шейдер+1848]&0x400;
- глаз: `[ДИЗ sub_581870]` — **z + 1.8 стоя / z + 1.2 сидя** (+2.0 — только ветка «прототипа
  нет»). Прежняя запись порта «z + 3.8 стоя» была чтением двух взаимоисключающих веток как
  суммы — это вторая половина дыры.

**Две причины дыры порта (обе измерены на h_house, `nnn.log`-пары):**

1. `gameplay_trace_geometry` применял правило масок ОРЕОЛА/КУРСОРА (23/103): исключал грани
   этажа > 1 и прозрачные/nonsolid. На h_house у дома над ~2 единицами граней в трейсе не
   оставалось вовсе — на высоте глаз лучи не находили ничего.
2. `eye_height` = z+3.8 — глаз был на 2.0 выше оригинального и смотрел поверх остатков стен.

**Исправление:** `vision_trace_geometry` (`TraceMask::VISION`, без исключений — всё, что
имеет форму уровня, блокирует) + поле `GameScene::vision_world_trace`; на него переведены
`visible_targets`, `walk_eye_sees`, `walk_eye_trace_sees`. Курсор и линия огня остаются на
`world_trace` (у них свои маски; курсорное исключение крыши подтверждено золотыми замерами
`tests/logic_pick.rs`). `eye_height` = z+1.8/1.2 по [ДИЗ sub_581870]; линия огня от этого
тоже поднялась честнее — см. снятую запись «Луч выстрела идёт ВЫШЕ любого тела» в разделе R6.

**Остаточные расхождения:**

1. **Бит 0 не смоделирован.** Какие директивы шейдера дают `+1841 != 0` — UNRESOLVED с
   2026-07-31 (писатель — `sub_4B2E00`, `+1841` = байт стадии 0). Порт блокирует видимость и
   на таких гранях. Если среди них окажется оконное стекло — оригинал увидит сквозь него,
   порт нет (консервативное направление жалобы «сквозь стены видят»).
2. ✅ **СНЯТО 2026-09-07 (двери в трейсе живые).** У оригинала двери — в списке объектов
   уровня; октодерево их вообще не содержит, резервный обход трассирует грани детали по
   ЖИВОЙ матрице объекта (`sub_427EE0` → `sub_4282E0` пишет `+595`/`+611` из фазы) и целиком
   пропускает объекты с байтом `владелец+400 != 0` — флагом принудительного открытия
   ([ДИЗ sub_427D40 @ 0x427D6A..0x427D7C]; пишут его только конструктор `sub_436100` нулём и
   `Entity::ForceOpen sub_4368E0` единицей — путь взрыва; `Toggle`/`SetOpen` пишут булево
   `+8` объекта `DoorProperty`, а не `+400`). Порт повторил обе половины: дверные дроу
   выброшены из статичного vision-трейса, живую половину несёт
   `GameScene::vision_occluded` (фаза из `Doors::phase_at` + выборка дорожек `level::keyanim`,
   forced-дверь пропускается) — `vision::body_visible_occluders` спрашивает её на каждую
   пробу. Нюанс оригинала воспроизведён: forced-дверь НЕ анимируется (`sub_43712D` до цикла),
   её спасает именно флаг, а toggle-открытая — сама поза. Порога «открытости» в оригинале
   нет — правило бинарное по флагу плюс геометрия живой позы.
3. **Результат запроса видимости = «любая проба видна»** — состав проб (две: земля + глаз)
   остаётся порт-сторонним (та же запись M5.6 выше), теперь к ним применяется настоящий
   фильтр граней.
4. Окна-проёмы: геометрический луч честно проходит через дыру в меше стены и там, и там;
   отдельных «стёкол»/правил для окон в оригинале не найдено (см. п.1).

## KDR-115 — память дверей между заходами (2026-09-07): сессия помнит скриптовые двери, levels.dat оригинала — нет

> ⭐ **Закрыто в KDR-132 (2026-09-20, аудит 2026-09-10-behavior-parity §9):** расхождение
> убрано — `GameScene::door` (скриптовый `open()`) больше не пишет в `logic::door_memory`;
> память наполняют только клик-мутации (`record_open`/`record_used` из `apply_object_use`),
> взрыв не писал и раньше. Поведение порта теперь равно оригиналу: катсценная дверь при
> повторном входе заперта до своего триггера (дверь бара), клик-открытая — помнится.
> Тест `a_map_reentered_with_a_squad_remembers_click_opened_doors_only`.

Оригинал помнит состояние дверей в `saves\levels.dat` (`sub_57A810`: байт фазы каждой двери
дерева 1; чтение `sub_524280` = SetOpen по имени), но НАПОЛНЯЕТ это дерево только клик-путь
(`sub_57A960`, единственный вызывающий `sub_56FE80`): скриптово открытые двери переигрываются
триггерами при входе, взорванные — снова заперты. Порт (`logic::door_memory`) пишет в сессионную
память ВСЕ три мутации (клик, скрипт, взрыв — см. LIMITS doors.rs: взрыв не пишет, как оригинал;
клик и скрипт пишут). Наблюдаемое отличие от оригинала: дверь, открытая актом `open(X)`,
остаётся открытой после перезахода даже если её триггер больше не сработает (у оригинала
закрылась бы). Дисковая половина (сам levels.dat) отсутствует вместе со всей сейв-системой.

## KDR-118 (2026-09-07) — журнал: индикаторы красятся каждый кадр, NewsSheet не показывается

1. **Индикаторы `*_update` красятся каждый кадр, а не раз в 0.3 с.** Оригинал: тик формы
   журнала (`sub_58CF40`, интервал `0.3f` на `this+28`) опрашивает три предиката «есть
   непрочитанное» и перекрашивает статики через `sub_470010` — только на смене состояния.
   Порт делает то же в кадровом `sync_in_game_screens`: `set_static_state` сам не пишет
   без смены, так что наблюдаемо равенство; отличий в моменте перекраски (до трети кадра)
   игрок не видит.
2. **NewsSheet при открытии J не показывается.** Оригинал: каждое открытие журнала
   (`sub_591A70`) вызывает `ctl->slot1(4)` — показ NewsSheet «как было» (без фона в
   `NewsSheet.txt`, пустой пул = пустой текст поверх видимого листа); клик по УЖЕ
   ГОРЯЩЕЙ вкладке ведёт туда же (`sub_4717E0` шлёт `slot1(4)`). В порту листа NewsSheet
   нет вовсе (не грузится, пула показа нет), поэтому оба входа — пустые ветки: J просто
   оставляет последний видимый лист, клик по горящей вкладке — no-op. Сам механизм
   «последняя просмотренная вкладка» воспроизведён (`screen_page` не сбрасывается,
   [`GameScene::database_activated`]). Спека §4, оценка — в ней же.
3. **`localmap` навигации без кликов по точкам.** Точки `Flags.txt` рисуются маркерами,
   но их обработчик клика у оригинала не дизассемблирован (куда идёт описание — на листе
   нет текстового поля); порт рисует, не кликает. Спека §4.

## KDR-123 (2026-09-07): обход шины сигналов — обратный порядок ВНУТРИ слоёв, слои не перемешаны

[ДИЗ] `sub_5CF650`+`sub_5CE9A0` (вставка с hint=lower_bound в Rb-дереве `sub_5CF9E0()+80`):
новый РАВНЫЙ ключ встаёт немедленно ПЕРЕД hint ⇒ обход `sub_5CF170` (lower_bound → вперёд
пока равно, группы по tag=0) идёт в ОБРАТНОМ порядке подписки: новейший подписчик (kind,
ключа) разбирается первым. Замер владельца: на первом разговоре с Мору реплика
`samlee___2a_start` («спасите сына») играет раньше вопроса `add_hero` квеста `add_moru`
(`__sys.act` разбирается раньше `_samlee.act`, подписан первым) — порт с прямым порядком
играл наоборот (td.log:3515–3548).

Порт (`logic/pol/signal.rs::walk_bus`) воспроизводит обратный порядок ВНУТРИ каждого слоя,
сохраняя послойную архитектуру A5 (условия → задачи). НЕ воспроизведено: перемешивание
условий и задач в одном списке. Цена на шипнутых данных не видна: условные подписчики
`on_talk` ставят только `qsend`-записи состояния (реплик нет); порядок ЗАДАЧ закрывает
замер владельца.

Следствие обратного порядка для bring-тракта: `end_task` (поле построено позже `task`)
обходится РАНЬШЕ bring'а — ещё выключенным. Сдача bring-квеста теперь ОТДЕЛЬНЫЙ разговор:
«да» на вопрос решает задачу (→ `TaskDone`), квест закрывается следующим разговором.
Тесты `tests/logic_pol_bring.rs` переписаны на измеренный порядок (N5/KDR-104/KDR-77);
вопрос выдачи ждёт только открытое окно реплики (`queue.is_held`), не очередь целиком —
акты хвоста обхода у оригинала играют после модального ответа.


## KDR-48, шаг 3 (2026-09-09): классы боевых эффектов, маршрутизация фабрик, декали, смерть техники

Перенесены 12 новых классов частиц (`level/particles.rs`): `SparkleEffect` (4), `BombSparkles` (3),
`GrenadeEffect` (2), `ExplosionSmokeEffect` (12), `ExplosionSmokeRing` (13), `WaveSpot` (6),
`WaveSpot2` (42), `One/TwoUpsizingSpot` (18/19), `FlashEffect` (29), `MultiTexFlashEffect` (32),
`DirectSparkles` (20), `ShootSmokeEffect` (26), `MeatEffect` (43), `LineEffect` (1),
`MarkEffect` (31) — бой перестал быть немым: взрывы, вспышки, искры, кровь, следы пуль и
трассеры рисуются. Маршрутизация по-оригинальному (`level/effects.rs::PlayRoute`): путь попадания
(`sub_49F010`, набор SHOT) порождает только линии/хвосты; «посадка на землю» (`sub_49CE60`,
набор GROUND) — взрывы, вспышки, искры, огонь; `fresh_meat` (`sub_49E780`) — свой путь без набора,
первый слой обязан быть id 43. Проведена вторая точка (`play(from, to)`): трассеры строятся по
двум точкам, `DirectSparkles`/`ShootSmokeEffect` получают нормализованную разность. Смерть
техники (`GameScene::retire_dead_body`): `death_effect` масштабом 1.8 в точке тела +
`death_damage` в `death_radius` (настоящий blast-механизм, соседям по площади), экипаж выбывает
как раньше. Декали `MarkEffect` рисуются плоским квадом на земле (новый
`SpriteOrientation::GroundFlat` в `ParticleSprite`, базис +X/+Y вместо камеры в
`particle_pass::sprite_vertices`); wgsl не менялся.

Что при этом ОСТАЛОСЬ расхождением:

* ⚠️ **Тела update'ов новых классов не прочитаны по байтам.** Разобраны ctor'ы (число частиц,
  слоты параметров, z-сдвиги, направления), но законы движения/цвета взяты из СТРУКТУРЫ данных и
  общей аналитики семейства, помечены [ВЫВ] в доках типов: векторный знаковый разлёт искр,
  серое затухание, шаг размера, форма кольца/волны (4 квада в центре), вспышка
  «SizeBegin до SwitchTime, затем SizeEnd», закон конуса `DirectSparkles`, SeqNum как полосы
  кадров. Если появится капчур оригинала — сверять в первую очередь их.
* ⛔ **`MeatEffect`: один источник вместо ПЯТНАДЦАТИ по костям тела.** У оригинала массив из 15
  источников по 64 байта привязан к костям раненого тела (`sub_4EFBC0`, аудиторский §5); у порта
  скелета в эффектах нет, вся кровь рождается одним источником в точке попадания. Константы
  ctor (разброс скорости 10.0, гравитация 6.0) и половинки `SizeBegin/SizeEnd` воспроизведены.
* ⛔ **Эффект ПО КОСТИ живой цели — пути нет.** Настоящая двухточечная перегрузка `sub_49BF30`
  (набор {6,18,19,20,26,28,31,42}, «по кости» через `sub_5BA440`) в порту вызовов не имеет:
  `EffectManager::play` зовёт только трассер (`sub_5BA690`-семантика), который в оригинале идёт
  через `sub_49F010` (набор SHOT). Набор TWO_POINT реализован (`PlayRoute::TwoPoint`) и покрыт
  тестом, но живого вызывающего у него нет.
* ⛔ **Декали `MarkEffect` — упрощённый закон.** Оригинал различает четыре подвида
  (`constmark` — декаль-рендерер без объекта, `splash` — объект `Splash`, `dmark`/`blood` —
  `DMark`-объекты с таймлайном); порт рисует все четыре одним статичным плоским квадом, `SwitchTime`
  не читает вовсе (UNRESOLVED, что он мигает), у много-кадровых материалов
  (`blackmark,blackmark1,...`) берёт ПЕРВЫЙ кадр вместо случайного. Персистентные декали
  (`dmark` без `LifeTime`) живут до вытеснения пулом `MAX_LIVE_EFFECTS`, а не вечно.
* ⛔ **Тайминг старта `play_at`/набор `sub_49EA10`.** Маршрут LongLived ({14,23,24,33,44})
  применён к `play_at`; `fresh_meat` переведён на свой маршрут, но `sub_49E780`-проверка «первый
  слой == 43» проверяется на КАЖДОМ слое порта (у порта слои с id≠43 молча режутся, а не система
  целиком). На шипнутых данных `fresh_meat` однослойный — поведение совпадает.
* ⛔ **`meat`-старт по первому тику.** `MeatSystem` фиксирует `started_at` первым тиком
  (слот 1, «одноразовый start» §5 п.1); спрайты до первого тика пустые. У оригинала `start`
  зовётся владельцем в момент спавна — расхождение в пределах одного кадра.
* ⚠️ **Пул `MAX_LIVE_EFFECTS` теперь ловит взрывы целиком.** Взрыв `hit_huge_g_explosion*`
  порождает до 12 живых слоёв (было 2) — вытеснение старейших эффектов наступает втрое быстрее;
  граница остаётся решением порта (см. Блок D выше).
* ⚠️ **Смерть техники: порядок «урон после экипажа и эффекта» — выбор порта.** Оригинал играет
  эффект после экипажа (`sub_5824F0`), урон (`sub_585100`, бит `0x20`) — отдельный путь; взаимный
  порядок урона и эффекта не установлен. Цепная детонация (смерть соседа-техники от
  `death_damage` запускает его собственный взрыв) — конечна по сторожу «раздевается ровно один
  раз» и в оригинале достижима тем же путём (`sub_430BD0` → `sub_518BC0`).
* ⚠️ **`death_effect` играет без масштаба 1.8.** Константа `1071225242 = 1.8f` из `sub_5824F0`
  записана (`effects::VEHICLE_DEATH_PLAY_ARG`), как и `1.7` наземной перегрузки
  (`effects::GROUND_PLAY_ARG`), но портом не используется — назначение числа не установлено.

## KDR-49 (2026-09-10): граната по параболе, отложенная детонация, анимация броска

Спека: `docs/audit/2026-09-09-kdr49-grenade-throw.md`. Константы физики дочитаны из
ленивого инициализатора `sub_40D840` (сегмент 0.25 / затухание 0.6 / порог 2.0 / время
0.125 / выталкивание 0.01), `g = 9.81` — литерал кода; коды клипов 12/13 = Shoot /
ShootRecoil доказаны jump-table'ом `sub_545CF0` (гипотеза спеки «reload/AimShoot»
опровергнута). Расхождения:

* ⛔ **Точка вылета = высота глаз порта** (`vision::eye_height`, как дуло выстрела). У
  оригинала трассер строится от `manager+16..24` (точка B), чей писатель не разведан
  (хвост §7 аудита). Старт с уровня ног кладёт начало дуги на 4e-5 НИЖЕ поверхности
  пола — односторонние треугольники `WorldTrace` оттуда не ловятся, и граната падала
  сквозь мир до потолка времени (10 с, z −492).
* ⛔ **Вырожденный бросок (дистанция 0).** У оригинала недостижим (`sub_5BE6C0` не
  пускает нулевую длину); порт роняет гранату вниз-лучом на пол, длительность = время
  свободного падения. Изобретение порта, оговорено здесь.
* ⛔ **Визуал полёта — спрайт-маркер по полилинии** (`GameScene::grenade_flight_sprites`),
  не модель `item_model`: летающий скин-инстанс ждёт отдельной работы (TracerParabolaModel
  id 39). Порог детонации = геометрическая длительность полилинии; у оригинала —
  длительность проигранного эффекта полёта (`this+52`), при несыгранном эффекте —
  детонация ближайшим тиком (порт: то же, duration 0).
* ⚠️ **Близнец `CameraShieldThrowManager` (маска 768: камеры/щиты/сканеры)** не
  моделируется отдельной активностью: маска порта 772 покрывает те же предметы, бросок
  идёт гранатным путём. Отличия близнеца (длительность в `this+16`, без снятия с
  удержания, без чтения исхода) не воспроизведены — вызывающих, различающих поведение,
  у порта нет.
* ⚠️ **Двери взрываются по 3D-дистанции** (`blow_doors_open`, `dz` в корне) — как у
  оригинала (`sub_4368E0` меряет до центра гекса); тестовая точка повторного взрыва
  берётся швом `debug_last_blast_point`, потому что посадка параболы не обязана совпадать
  с центром гекса по высоте.

## KDR-50 (2026-09-09): горящая земля — диск клиньев, пер-клеточное поле, урон проходящим

Спека: `docs/audit/2026-09-09-kdr50-fire-disc-and-damage.md`. Хвосты спеки дочитаны
декомпилом+дизасмом, оба закрыты. Закрытия и расхождения:

* ✅ **Хвост (а) — что пишется в RiskSiteImp при поджиге.** `sub_52E7A0` (дизасм
  `0x52E809..0x52E853`): RiskSiteImp+4 = **float amount** (`movss [esi+4], xmm0` из
  аргумента `[ebp+0xC]`); +8 = литерал 3 (ходы); +0x10/0x14/0x18 = три клетки
  (`cell+0x2C = сайт`). Источник amount — `sub_430BD0` (строка 199): для слота с
  `kind == 6` зовётся `strategy->vt[3](pos = a3[0..2], radius = *(a3+24), amount =
  a3+28+8i+4)` — **СЫРАЯ сумма flame-пары блока параметров, без затухания**. Читается
  слотом 1 `sub_516700` (`fld [ecx+4]`) и тратится `sub_584A50` как урон типа 6
  (flame, захардкожен). Для fiery_grenade это 10.0 (дополнительная пара), для
  army_grenade — 5.0.
* ⚠️ **Хвост (б) — прямой вызывающий слота 4 RiskSite (`sub_529760`, `--this[2] < 0`)
  НЕ НАЙДЕН** (rg по `529760`, греп `0x691344`, вызовы синглтона `sub_52BBF0`: только
  загрузка сейва `sub_50EC10` и выгрузка `sub_5C3AE0` → слот 1 = clear). Остаётся
  гипотеза «начала хода» (`sub_557510` → `sub_52C4C0`, соседний менеджер таймеров).
  Порт тикает существующим `EffectManager::turn_tick` на `TurnEvent::Ended` — семантика
  «3 хода → 0 → смерть» по задаче. ⚠️ У слота 4 условие именно `--count < 0` (умирание
  на 4-м декременте) — порт гасит по нулю, т.е. на один тик раньше возможного оригинала.
* ⛔ **Поле горящей земли живёт не на клетке.** Оригинал пишет `cell+0x2C` прямо в
  глобальную таблицу (`sub_55C340`); порт держит `EffectManager::fire_by_cell`
  (`BTreeMap<клетка → ключ эффекта сайта>`) рядом с сайтами — `SealedGrid`
  иммутабелен по построению. Читатель тот же: `fire_amount_at(cell)` ≙ чтение
  `cell+0x2C` в `sub_5BF2B0`.
* ⛔ **Бит 8 PassDrv («опасная зона»: сообщение `act_danger_zone` + ЗАПРЕТ шага) не
  перенесён.** Теперь, когда поле существует, ему место в `scorch_walker_on_fire`/гейте
  шага; раньше поля не было вовсе, так что ничего не сломано. Существующий стоп KDR-144
  (`crush_enemies_under`) на поле огня не завязан и продолжает работать как работал.
* ⛔ **Диск-предикат уточнён против спеки:** [ДИЗ `0x55C08B`] пороги `this[0] = 3.0f`
  (не 0, как писала разведка) и `this[1] = 1.5f` — огонь поднимается до 3 над семенем и
  1.5 за шаг, вниз стелется без ограничения. Кандидаты клина — соседи с `dist >=` (не
  только `==`): слот заполняется и в ветке пуша волны (`sub_528E70`, ветка `else`).
* ⚠️ **`fire_wedges` ставит клетку в очередь один раз** — оригинал пушит её с каждого
  предшественника и регенерирует те же клинья (дедуп выборки их съедает); множество
  клиньев совпадает, порядок — нет (выборка случайна, порядок не наблюдаем).
* ⚠️ **Гейт огня шаговый, отдельный от давки** (`ActiveMovement::fire_billed_hexes`):
  не-прерываемые слова (скриптовые, `0x80020`) не обновляют `gated_hexes`, и общий гейт
  с частотой кадров превратил бы «каждый 5-й ШАГ» в «каждый 5-й кадр». Урон не
  «стояния»: тело, стоящее в огне, не горит (ветки в `sub_5BF2B0` нет), последний гекс
  маршрута дооначётен гейтом на arrived-ветке.
* ⚠️ **Флаг разрешения урона** — бит 0x20 слова активности ([ДИЗ `0x5AD95D`]: mode 6 →
  бит 4 флаг-слова PassDrv) — `activity::DRV_ZONE_DAMAGE`; все ходовые слова несут бит,
  так что поведение не отличается от «всегда разрешено», но следует слову.
* ⚠️ **Писатель `person[+0xC4]` (periodic_damage) так и не найден** — урон огня идёт
  немедленным путём `sub_584A50` (EntityDamagerImp слот 2 → здоровье сейчас), как в
  дизасме `sub_5BF2B0`; turn-start-пул (шаг 2b `begin_side_turn`) остаётся с нулевым
  полем и в порте, и в оригинале (см. раздел «степ-2b» выше) — расхождения числа нет.

## Глазная доводка 10.09 (прогон владельца после волн 1–4)

* ✅ **Огонь от fiery-гранаты не зажигался вживую.** Причина: диск клиньев считался по
  СИЛЁНОМУ гриду, где клетка посадки бывает заперта целиком (мебель/закрытые двери — все
  рёбра 100): огонь взрывался «на столе» без расползания. Теперь диск — по СТАТИЧЕСКОМУ
  гриду (`scene.grid`), как геометрия `sub_55AB90`. Регресс-тест — настоящий бросок на
  h_house (`a_fiery_grenade_sets_real_ground_fire_on_h_house`). Какой грид у оригинала
  (живая таблица со стоящими дверями или статическая) — не разведано; расхождение здесь.
* ✅ **«Знак вопроса»/куски над трупом.** Кольца взрыва (`ExplosionSmokeRing`, `WaveSpot`,
  `UpsizingSpot`) рисовались: полным UV на весь 2×2 атлас (четыре тайла разом — мусорная
  картинка), без затухания, размером по СЕКУНДАМ жизни (SizeRange=10 × 6 с = полразмер
  60 юнитов — квад закрывал сцену). Теперь: один квадрант атласа, яркость 1−progress,
  рост по прогрессу жизни, данные кольца — мировые единицы (÷SPRITE_SCALE).
* ✅ **Чёрные ромбы декалей.** Декаль (GroundFlat) больше не умножается на камерный
  SPRITE_SCALE — `Radius` данных уже мировые единицы (blackmark Radius=1.0 ≈ гекс);
  прежде след взрыва раздувался до 4+ клеток.
* ✅ **Жёлтый шарик полёта гранаты.** Материал маркёра — первый слой системы `trace_effect`
  САМОЙ гранаты (grenades.txt: trace_parabola_gray → tracer_gray_rocket_smoke), с коротким
  затухающим хвостом из недавних точек дуги; прежде — материал кольца выделения (яркий
  жёлтый). Летящая МОДЕЛЬ (`fiery_granade.skel` + `shells/grenade.skin`, данные слоя
  TracerParabolaModel) — по-прежнему ждёт скин-инстанс.
* ⚠️ `MeatSystem` теперь удаляет просроченные капли в `update` — прежде эффект не
  иссякал никогда (висел в пуле, ничего не рисуя).

## Глазная доводка 10.09, раунд 2 (gr.log)

* ✅ **«Знак вопроса» над трупом = фолбэк `What_is.skin` у ДЕНЕГ.** У денег есть табличная
  запись (`equipment.txt: money`, item_model=`equipment/money` [ДАН]) — порт её не искал
  (`Carried::Money → None`), и каждый труп мирного с деньгами рисовал «?». Теперь деньги
  резолвятся настоящим скином. `What_is` остаётся только у записок (в таблицах их нет —
  фолбэк оригинала).
* ✅ **Гейт боя у трупа СНЯТ** (владелец 10.09: «в бою всё разрешено, половина игры в бою»).
  Прежний гейт печатал `gf_cant_trade` МГНЕННО по клику, без подхода — «труп разговаривает
  на расстоянии». Запись «в бою лут не взять» из KDR-117 отозвана владельцем. Строка
  `gf_cant_trade` остаётся только у визитора ЖИВОГО враждебного торговца (гейт 6
  `sub_5767A0`, `finish_use_approach`).

## Глазная доводка 10.09, раунд 3 (gr3.log)

* ✅ **Бросок в ЛЮБУЮ точку с Ctrl** (владелец: «в оригинале можно гранату в рандомное место
  кинуть»): Attack-курсор над голой землёй + метательный активный предмет = бросок В ТОЧКУ
  пика (`Pick::point`), прежде — отказ «no body under the cursor».
* ✅ **Дуга касается пола В ТОЧКЕ прицела**: логический z клетки бывает ниже виденного пола
  (china_town: 0.0999 против 0.11) — прицел поднимается до трассируемой поверхности
  (вниз-луч), прежде дуга «прокусывала» пол за ~0.15 до цели. Докат после отскока (~3 юнита
  на дальней дуге) — ФИЗИКА ОРИГИНАЛА (`scripts/grenade.txt`: затухание 0.6, порог 2.0,
  максимум отскоков 1; файл есть в поставке, значения порта совпадают; динамический
  загрузчик файла портом не построен — константы `grenade::SHIPPED`).
* ⚠️ **Сила зажигательной гранаты**: 10 strike + 10 flame по данным (`handy_grenade` — 30
  strike); на дистанции доката урон падает до нуля по формуле оригинала (плато r/3, потом
  1/(d−r/3+1)³ — снято исполнением оригинала, oracle/gold/explosion_body_falloff.tsv).
  Владельцу: кидать ближе/в ноги — взрыв рвётся в точке ОСТАНОВКИ гранаты.

## KDR-145 волна 1 (2026-09-10) + волна 2 / KDR-146 (2026-09-11): разрушение объектов — что отложено и чем отличается

Механика фаз 1/2 `sub_430BD0` перенесена (`LevelObjects::smash` + `GameScene::destroy_object` +
`smash_destructibles` + вход пули в `apply_bullet_arrival` + скриптовый `ScriptWorld::destruct`).
Волна 2 (KDR-146) довезла физику разлёта: осколки стекла = треугольники меша
(`sub_4D0430`/тик `sub_4D1570`), полёт обломков `ModelDestructEffect`
(`sub_4EE760`/`sub_4EF4A0`/`sub_4EF230`), blast-эффект, перехват пули мешем («исход 4»).
Остающиеся отличия и принятые толкования
(обновлено TD-E04a, KDR-147 волна 6 — масштаб/скорости/углы/граница жизни переведены
с толкований на дочитанный дизассемблер, старые [ВЫВ]-заметки отозваны):

* **Масштаб обломков — ФОРМУЛА ctor, ЗАКРЫТО 2026-09-18.** [ДИЗ] `0x4EEF04..0x4EEF5B`:
  `random(ScaleFactor)` → в DOUBLE `(draw·0.8 + ScaleFactor·0.2)·(dx·dy·dz)^¼`
  (`0x68B1F0` = 0.8, `0x682110` = 0.2), затем `cvtpd2ps`. Волна 1 ставила
  `1.0 + rand01()` «скины соразмерны» — отозвано владельцем контракта; порт считает
  формулу с теми же double-преобразованиями (ScaleFactor 6/3/1 у трёх слоёв).
* **Скорость обломков — ЗАКРЫТО 2026-09-18 дочиткой `0x4EEC90..0x4EED5B`.**
  `vel = dir·ExplVelFactor + разброс`, где X и Y — величина `min + random(max−min)` и
  ОТДЕЛЬНЫЙ бросок знака (`0x4FABA0` = `1 − rand/16384 ∈ (−1,1]`; минус — сменить знак;
  броски `0x4EECB8`/`0x4EED02`), Z — ТОЛЬКО положительная величина, знакового броска
  после `0x4EED33` нет (прошлое «знак z не читан, применён ко всем трём» — отозвано).
  Спин — `U[0..MaxAngleVel]` по оси без знака; старт-углы — `U[0..2π]`
  ([ДИЗ] `0x4EEE45/4EEE6C/4EEE7B` передают `0x40C90FDB` = 2π; волна 1 читала π —
  перепутан ниббл: π = `0x40490FDB`).
* **Граница жизни обломка — ЗАКРЫТО 2026-09-18:** [ДИЗ] `0x4EF265` `comiss age,
  lifetime` + `jb` — жив, пока `age < lifetime`; на равенстве заканчивается
  (`age >= lifetime` — смерть). Порт держал `<=` — исправлено. Странная физика тика
  `vel += a·dt; pos += vel_новый·dt + ½·a·dt²` подтверждена (`0x4EF297..`) — не «баг».
  Столкновений у обломков в оригинале нет — не добавлять.
* **Капы осколков/обломков.** У оригинала капа нет (`N = int(Density·объём^¼)+3` на слой,
  осколки — по треугольнику меша). Порт ограничивает: 512 осколков на объект
  (остаются ПЕРВЫЕ), 384 обломка на объект суммарно по трём слоям. Шипнутые меши до капа
  не доходят; защита от мод-данных.
* **Порядок осколков при нарезке** ([ВЫВ]): оригинал идёт по своим part-буферам
  (`sub_4D0C30`), порт — по дроу размещения в порядке сборки, глубина деления — стек.
  Значения осколков случайны и в оригинале, расхождение порядка не наблюдаемо.
* **Бит «разрушаемо взрывом» — ЗАКРЫТО.** Ранее записанное «порт флаг не парсит» снято:
  разведка уточнила, что `desc+72 & 0x100` означает «hitpoints заданы и ≠ 10000» (маркер
  настоящей прочности, не отдельное разрешение на взрыв). Порог прочности фазы 1 порта уже
  исключает взрывное разрушение при 10000 очков (доставленный урон корпуса до них не
  достаёт), а фаза 2 (скрипт/пуля) по этому биту не ветвится. Поведение совпадает — флаг
  не читается сознательно (см. доку `LevelObject::is_destructible`).
* **Флаг `obj+96 == 1` (хвост разрушения)** — «дополнительно сыграть `hit_medium_g_explosion`
  в центре AABB» — воспроизведён для единственного корпусного случая: `blast`
  (switch материала `sub_4A03B0` → default = ТОЛЬКО этот эффект, без осколков/обломков/
  спрайтов/звука; волна 2). Если в мод-данных флаг встаёт на wood/metal/stone-части, порт
  его дополнительный эффект не сыграет — в корпусе таких нет.
* **`line_of_fire` не различает «исход 4»** (сам пулевой перехват мешем — воспроизведён,
  `GameScene::destructible_mesh_hit` + хуки в `fire_one_bullet`/`fire_one_bullet_at_point`):
  предвыстрельная проверка порта (и её «дверь» — порт-сторонний шаг, см. R6) считает линию
  чистой сквозь стекло, прицел сквозь окно разрешён. У оригинала та же проверка ходит
  ШИРОКИМ лучом `sub_51FFD0`, но что именно он делает с именованными объектами — не читано;
  расхождение зафиксировано только для ответа «дойдёт ли выстрел», перехват происходит у
  ЛЕТЯЩЕЙ пули, как в оригинале. Нюанс траектории: перехват порта ходит по сегменту
  дуло → ТОЧКА ПРИЦЕЛА одинаково для попаданий и промахов (бросок попадания разрешается
  до перехвата и на него не влияет); у промаха оригинала траектория отклоняется
  рассеиванием, и мог бы лететь мимо стекла — читано ли это в `sub_51FFD0`, неизвестно.
* **z-сдвиги кейсов 2/12 отнесены к «посадке на землю».** В `sub_49CE60` (Ground) слои
  GrenadeEffect/ExplosionSmokeEffect получают +0.2/+0.8 к z; что делает с теми же кейсами
  `sub_4A0790` (Destruct) — не читано. Порт применяет сдвиги ТОЛЬКО на маршруте Ground,
  разрушение получает центр AABB как есть.
* **Скрытие меша = опустошение дроу в слепке уровня** (`prepared.draws[i].indices.clear()`
  по индексам сборки) + пересборка `GpuLevel` (`gpu = None`, как у скриптового спавна).
  Осколки стекла живут СОБСТВЕННЫМИ дроу, добавленными в тот же слепок (`shard:{obj}:{i}`),
  матрица кадра — оверрайдом дверного канала (`set_draw_model_override`); истёкшие по
  LifeTime прячутся нулевой матрицей дроу. Трассы порта (камера/видимость) построены на
  загрузке и НЕ пересчитываются, но объектные меши в них и так не входили; пуля ходит по
  ленивым пер-объектным трейсам (`object_traces`), которые для разрушенных имён не строятся.
* **Пуля ловит меш только ЦЕЛОГО объекта.** После разрушения имя выбывает из перехвата
  (`is_destroyed`-гейт) — как у оригинала, где ви-узел снят. Дубликат имени (edoor×2)
  остаётся непробиваемым мешем целиком — у оригинала скрыта только найденная запись, а
  октодерево трассы общее; порт трассирует ПО РАЗМЕЩЕНИЯМ, скрытие per-record в кэше
  не отражается. В корпусе одноимённых destructible-пар с разными мешами нет (edoor —
  металл/дверь, не ловится стеклом в тестах).

## KDR-147 волна 6 / P7 (2026-09-18): хвосты сквозного выстрела — что не воспроизводится

* **Нереализованные полётные классы отвечают 0, а не `now + dist/velocity`.**
  `EffectManager::play_shot` (≙ `sub_49F010`, набор SHOT) умеет мерить скорость только у
  реализованного класса `LineEffect` (id 1, колонка 3 = `VelFactor`). Полётные id
  7/8/9/10/11/17/25/27/28/38/39 у порта не реализованы как классы — их вклад 0
  («мгновенный прилёт»), тогда как оригинал вернул бы своё `now + distance3d/velocity`.
  На шипнутых данных все трассерные системы, кроме `trace_lightning` (id 37 → в оригинале
  тоже 0), — однослойные `LineEffect`-овые, либо `ShineSpotEffect(7) + LineEffect(1)`
  (последний слой выигрывает и у оригинала, и у порта — значения совпадают), так что
  на корпусе расхождение не наблюдаемо. Перезапись ответа по слоям воспроизведена
  буквально: последний полётный слой выигрывает, это НЕ максимум; 36/37 перезаписывают нулём.
* **Таймер броска/выстрела при пустой ячейке** остался на прежней оценке `pool.first()`:
  если ячейка действия пуста, вариант выбирает сам инстанс (долг KDR-34 п. 2), и логика не
  может знать выпавший номер. Приоритет выбора варианты в заказе (`note_action_played`)
  и дедлайн по ИМЕННО ему — закрыты этой волной.
* **Точка прилёта записи при задетом соседе** по-прежнему несёт точку прицела исходной
  цели (KDR-145 «точка прилёта — прицел цели на момент спуска»); волне 6 досталась только
  ВИЗУАЛЬНАЯ половина: трассер идёт к фактическому концу трассы (задетый сосед / меш
  стекла / прицел). Куда в записи должна лежать точка прилёта при stray-исходе — не читано
  (оригинальный трейс пишет туда конец РАЗВЁРНУТОЙ трассы).

## KDR-147 волна 6 / TD-E01: каталог «разрешён по перегрузке, но не реализован» — долг, не штатное отсутствие

Два набора id проверены по jump-таблицам бинаря побайтово, расхождений НЕТ:
`SHOT` ≙ switch `sub_49F010` (таблица `0x4A020C`, индексы `0x4A0248`),
`GROUND` ≙ switch `sub_49CE60` (таблица `0x49E700`, индексы `0x49E750`).
Правило фабрик не смешивается: слой, ЗАПРЕЩЁННЫЙ набором вызванной перегрузки,
пропускается молча (штатно); слой, РАЗРЕШЁННЫЙ набором, но не реализованный как
класс порта — ДОЛГ, перечислен ниже по реальным системам шипнутого `3DEffects.txt`:

| система (реальные данные) | слои (id ∈ набор) | статус |
|---|---|---|
| `trace_lightning` | LightningEffect (37 ∈ SHOT) | не реализован; вклад полёта 0 и у оригинала (ветка 36/37 перезаписывает ответ нулём) |
| `trace_small_tail_*` (gray/black/cyan, large_*) | TailEffect (9), ShineSpotEffect (7), LensFlareEffect (17), LineDLightEffect (25), TracerLineModel (38) — все ∈ SHOT | не реализован НИ ОДИН слой; ctor 7 = `0x4DF5B0` двухточечный; 38/39 — модельные трассеры (нужен рендер модели вдоль сегмента, не спрайт) |
| `trace_parabola_*` | TailParabolaEffect (10) + TracerParabolaModel (39) ∈ SHOT | не реализованы |
| `trace_plasma_beam` | PlasmaBeamEffect (36) ∈ SHOT | не реализован; вклад полёта 0 у обеих сторон |
| `hit_shield` | FlashEffect (29) + ShieldEffect (40), оба ∉ SHOT | проигрыватель исходов порта (`play_hit_effect` ≙ SHOT/`sub_49F010`) не породит НИ ОДНОГО слоя; полный щит — долг вместе с вопросом, каким маршрутом оригинал играет исход 5 |
| `hit_medikit` | RotateSpotEffect2 (33 ∈ GROUND) | не реализован; его посадочная z + 1.7 ([`GROUND_PLAY_ARG`]) записана в `spawn_with_key`; MarkEffect (31) реализован, +0.1 воспроизведён |
| `model_destruct` | DirectSparkles (20 ∈ DESTRUCT/GROUND) | реализован; направление на маршруте Destruct (`sub_4A0790`) — не читано (см. KDR-145/146 выше) |

## KDR-147 J2 / TD-J06 (2026-09-20): печать в редакторе дневника — по EN-меткам клавиш

**[ЗАКРЫТО 2026-09-21, KDR-147-хвост]** — у `skin_ui::scene::UiEvent` появился вариант
`Text(String)`: winit-драйвер (`skin_ui/src/window.rs`) шлёт его из `KeyEvent::text`
(с учётом раскладки — ЙЦУКЕН печатает кириллицу) и `Ime::Commit`; одна физическая
клавиша доходит двумя событиями (`Key`, затем `Text`), как WM_KEYDOWN+WM_CHAR
оригинала. Редактор дневника печатает `Text` (управляющие `\r`/`\x7f`/`\x1b`
фильтруются — их семантика осталась за `Key`), EN-таблица `edit_key_char` удалена.
История вопроса ниже, приёмочные тесты — `logic_journal_screen.rs`
(`ime_text_types_cyrillic_and_ascii_into_the_theme_editor_and_accepts`).

* [БЫЛО] Русская печать в `theme_edit`/`content_edit` недостижима, пока `UiEvent` не несёт
  текстового события. У порта клавиатура — только `UiEvent::Key { code }`
  (физические коды winit), событий `Ime`/`ReceivedCharacter` нет. Оригинал получает
  символы через layout-таблицу DirectInput (`ToAscii` поверх DIK-сканкодов), поэтому на
  ЙЦУКЕН печатает кириллицу. Порт собирает текст по EN-меткам ([`GameScene
  ::edit_key_char`]) — раскладка ОС в сцену не доходит. Правильное решение — протянуть
  текстовое событие через `skin_ui::scene::UiEvent` (сцены меню/загрузки тоже получат),
  а не заводить раскладку-эмуляцию в редакторе. Приёмка TD-J06 «русские символы» ждёт
  именно этого.
* **Скролл-смещение текстбоксов не моделируется порт-wide** — колесо над `content`
  модального окна флага (TD-J07, `sub_45F7E0` хвост) съедается, но текст не прокручивает:
  `TextBox` порта рисует всю строку, смещения прокрутки нет ни в одном текстбоксе.

## KDR-147 J2 / P2-K2: строчки `*_update` — контракт слота 2 для не-новостных листов не дочитан

`[ДИЗ 4717E0]` шлёт клику строчки «слот 2 контроллера с индексом 0/1/2» при погашенном
байте включённости (байт взводит `sub_470010` ПО НЕПРОЧИТАННОСТИ — мёртвая строчка =
есть непрочитанное). Для NewsSheet слот 2 = `58EAF0` — навигация каналами/записями,
перенесено. Для JournalSheet/DatabaseSheet/NavigationSheet чья функция стоит за «слотом
2» — вопрос того же мультинаследования JF_*, что и K-4 (vtable `0x694F70` называет
`58ED90` — операции редактора, что для строки «Посмотреть последнее обновление в
Дневнике» бессмысленно; ABI дочитан не до конца) — порт отвечает только на новостях,
остальные листы молчат.

## 2026-09-21: трассер `LineEffect` — вытянутые сегменты вместо квадратных билбордов

Баг живой игры «трассеры летают поперёк выстрела»: координаты from/to были верны
(зелёные тесты `the_tracer_visual_follows_the_actually_hit_bystander`,
`a_line_effect_spans_exactly_between_its_two_points`,
`a_tracer_played_between_two_points_spans_them`), дефект был в ГЕОМЕТРИИ квада —
`LineSystem::sprites` выпускал маленькие КВАДРАТНЫЕ билборды (camera right/up) каждые
`Length` метров; на изометричной камере и окологоризонтальной трассе штрихи читались
поперёк выстрела, плюс фаза 50 м/с с шагом 1.0 м давала алиасинг/мерцание.

* Порт теперь рисует сегменты, вытянутые ВДОЛЬ линии: новый вариант
  `SpriteOrientation::Segment { axis, length }` (`level/particles.rs`), `axis` =
  нормированный `to − from`, `length` = колонка `Length`; `LineSystem::sprites` несёт
  его в каждом спрайте, ширина по-прежнему интерполируется `WidthFirst → WidthSecond`
  по всей линии (от дула к цели), бегущая фаза сохранена.
* `particle_pass::sprite_vertices` строит «цилиндрический билборд»: длинная сторона
  `axis * length/2`, поперечная `normalize(cross(axis, view_dir)) * width/2`,
  `view_dir` выводится из камерного базиса (`cross(right, up) ≙ ±camera.forward()`);
  вырождение `axis ∥ view_dir` — фолбэк поперечной оси на камерный right, NaN нет.
* ⛔ **Тело рендера оригинала по-прежнему НЕ прочитано** (слот 2 vtable `0x68B41C`,
  «[ВЫВ]» в `particles.rs`). Вытянутый сегмент — вывод из СМЫСЛА колонок
  `Length WidthFirst WidthSecond` (`sub_4DCBD0`): «длина вдоль линии + ширины на
  концах». Не подтверждено по бинарю: форма квада (цилиндрический vs. плоский
  билборд), применение камерного `SPRITE_SCALE` к ширине (порт пока НЕ применяет —
  ширина в мировых единицах, как у декалей), точное поведение бегущей фазы.
  **Сверить с оригиналом при дочитке слота 2.** `SpriteOrientation` лишился derive
  `Eq` (у варианта поля f32) — структурных потребителей `Eq` не было.

## KDR-147-хвост (2026-09-21): разведдок 2026-09-19 §5/§7, пункты 3–4 (J-2/J-3) — ОПРОВЕРГНУТЫ живым прогоном

Волна J1 (KDR-147, коммит `e5625eed`) перенесла в порт два чтения из
`docs/audit/2026-09-19-journal-full-recon.md`:

* **§5/J-2 — «своп текстов»** (§7, пункт 3): «`sub_593180` кладёт текст ЗАПИСИ в
  `theme_name`, `sub_591CE0` кладёт заголовок ТЕМЫ в `content`» — порт поменял
  местами `theme_name`/`content` и счётчики `theme_number`/`entry_number`.
* **§5/J-3 — «оси стрелок»** (§7, пункт 4): «коды 0/1 (up/down) роутятся в
  `sub_593180` = выводчик ЗАПИСИ, 2/3 (left/right) — в `sub_591CE0` = выводчик
  ТЕМЫ» — порт перевернул оси навигации дневника и database.

Оба чтения держались на одном байтовом выводе — «`sub_593180` = выводчик записи» —
и оба опровергнуты живым прогоном владельца (2026-09-21, оригинальное поведение по
видимым симптомам):

* ТЕЛО записи квеста игрок видит в **широком окне `content`**, в узкой полосе
  `theme_name` (293px) — короткий **заголовок** темы. Своп давал обратное:
  «в квестах остались только заголовки, текст пропал».
* Оси стрелок — по виду стрелок (KDR-82): **up/down = темы**, **left/right =
  записи** (вкладка database — так же: up/down темы, left/right записи).

Откат: `scene.rs` — присваивания `set_widget_text` в `sync_in_game_screens`
и маппинг `up`/`down`/`left`/`right` в диспетчере клика. Приёмочные тесты:
`the_quest_entry_body_shows_in_the_content_window` и
`journal_arrows_follow_the_original_numeric_codes` (`tests/logic_journal_screen.rs`).

**Байтовое прочтение 593180/591CE0 (выводчик `sub_4724D0(node, text, code)`, адреса
`0x593320` push 0 / `0x591EA6` push 3) требует переразбора** — либо неверна
привязка «какая из двух функций что показывает», либо у вызовов другой порядок
аргументов; текущее чтение противоречит наблюдаемому поведению оригинала. До
переразбора раскладка KDR-82 (заголовок → `theme_name`, тело → `content`,
счётчик тем → `theme_number`, счётчик записей → `entry_number`; up/down темы,
left/right записи) — эталон порта.

Половина J1, оставшаяся в силе: скрытие редакторных виджетов `theme_edit`/
`content_edit`/`ok`/`cancel` (§7, пункт 2, K-1) и вход J на лист новостей
(§7, пункт 7, J-1) — живым прогоном не опровергнуты.

Той же волной-хвостом закрыт попутный симптом того же прогона: **«текст новости
справа-внизу поверх игры»** — `layout_in_game_screens` центрировал `NewsSheet` в
окне устройства, хотя он четвёртый ребёнок журнала (как вкладки, пропущенные
раньше через `JOURNAL_TABS`). Теперь пропуск общий — `JOURNAL_SHEETS` (4 листа);
клик-тракт правки не требовал (он вычитает те же углы).

## KDR-131 волна F (2026-09-21): исполнение ИИ-дерева — пять отступлений контракта корня

Корень исполнения перестроен по `sub_596870`/`sub_5969D0`/`sub_557040`/`sub_5B8750`
(`AiSide`: `order`/`cursor`/`completed_weight` ≙ `this+1`/`this+2`/`this+12`; service-проход
≈ `sub_5969D0`). Что воспроизвести в точности нельзя или связка не собрана:

1. **Плоский список вместо подкоманд.** Дети стороны — по листу на тело; `SubteamNode`
   (вставка листьев data-driven из `ai.txt`, `subteam`) не воспроизводим: точная связка
   «контекст → узел дерева» в корпусе не собрана. Архитектура order/cursor/completed_weight
   готова к рекурсивному обобщению — знаменатель прогресса тогда станет суммой весов
   (`sub_596930`), не числом детей.
2. **Порядок детей = порядок первого появления тела в `side_bodies`** (≙ спавн), не порядок
   номеров и не порядок конструктора движка. При переиспользовании номеров (`_bus_turn.act`
   на `china_town` — каждый ход) порядок сторон может отличаться от движкового.
3. **`tick(NULL)` сужен до сброса фазы** (`Leaf/Assault/Patrol::tick_null` — фаза → `Clear`,
   `sub_5B8750(this, NULL)`; мирные/боты — no-op по чтению их диспетчеров). События
   неактивных узлов в порту доставляются ОПРОСОМ в service-проходе/курсорном тике
   (`take_walk_interrupt`, `take_move_points_interrupt`, `take_civilian_hit`,
   `body_gone`), а не пушем по шине активностей — наблюдаемый результат совпадает,
   механика доставки другая. Писатели кодов 4/5 (реакция) по-прежнему отсутствуют (волна D).
4. **Сброс курсора на новый ход**: механизм у движка НЕ найден (вероятно, observer
   `{side, 0}` — «ход стороны начался», подписка корня); порт сбрасывает `cursor`/`completed_weight`
   в `begin_turn` ([`AiSide::begin_turn`]).
5. **Обслуживание чужих сторон** (`5969D0` тикается и на НЕтекущей стороне кольца) —
   опционально и пока не делается: `ComputerPlayer::tick(None)` выходит сразу. Если
   behavior-пробы поймают раннюю доставку событий (код 5/7 на чужом ходу) — вернуться
   к этому отступлению.

## Сцена спасения Томаса (2026-09-22): параллельные `runz` в `moru_win_act` идут по очереди

`__sys.act:135` — `(runz(moru,moru_leave) | camfollow(moru) | runz(tomas,moru_leave))`:
у оригинала `MovePersonAct` держит указатель ходока В САМОМ акте (`act+68`), и двое
бегут ОДНОВРЕМЕННО — Мору и Томас уходят к `moru_leave` вместе, камера следует за Мору.

У порта один движок активного движения на всю сцену ([`GameScene::active_movement`],
та же модель, что у второго клика): второй `runz` СБРАСЫВАЕТ походку первого, и
«бегут вместе» вырождается в «бегут по очереди» — свойство модели активностей
порта, уже записанное в доке `GameScene::script_move`. На сцене Мору это видно
игроку: пара уже не убегает синхронно, и беглец может быть снят `disappear`
посреди своей (очередной, а не совместной) походки. Починка — per-body movement
(движок активностей на каждое тело), отдельная задача. Второй шипнутый случай
того же класса — `[ДАН] __sys.act:458`
(`run(specops_2,…) | run(specops_3,…) | camfollow(specops_3)`).

Сопутствующее наблюдение того же прогона (2026-09-22, `parity_moru_rescue_scene`):
`disappear(moru)` на freezone снимает 0 тел — и это НЕ дефект: тела Мору в
`Scripts/Spawn/freezone.txt` нет вовсе, потому что в игре он приезжает на карту
В ОТРЯДЕ (перенос партии), а отдельная загрузка сцены отряд не возит.

## Волна 3 (сток ВЗ, 2026-09-22): индексы кусков u32 вместо пер-дро vertex-base

Стоковая карта ВЗ:ПИ `pd_5floor.mllev` несёт 74272 вершины `general/basis`
(probe `docs/audit/probes/2026-09-22-mllev-10-vs-11.py`), больше `u16::MAX` —
прежний u16-гвард проекции (`BasisTooManyVertices`) отвергал карту целиком.

Выбор порта: u32-индексы в `RenderPiece`/`PreparedDraw` и `IndexFormat::Uint32`
в рендере. Это СОЗНАТЕЛЬНО не-faithful по разбиению draw: оригинал держит
пер-дро vertex-base в ОБЩЕЙ таблице вершин (`sub_4B4020` рисует из одного
потока без ремапа), порт же ремапит индексы по группам (материал, этаж) и
раздувает каждую группу до собственной таблицы вершин. Наблюдаемая картинка
эквивалентна (те же треугольники, те же текстуры), но память вершин растёт на
число групп, а номер draw в нативном рендере не совпадает с портом. Faithful
вариант — пер-дро vertex-base над общей таблицей — отдельная веха; до неё
гварды на 65535 вершин сняты, и стоковые карты ВЗ грузятся целиком.
