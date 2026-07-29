# Shader corpus census (M2.5/M2.6 input) — measured with the port's own parser

**Correction rule this document exists to enforce**: a prior census of the shipped `.shader`
corpus was done with a shell/grep script and was wrong in almost every row — grep does not
understand `/* ... */` block comments and does not know which stage a material actually
selects. Every count below was produced by feeding the real shipped bytes through
`kdgame::level::shader::ShaderFile::parse_bytes` (the same parser
`crates/kdgame/tests/shader_corpus.rs` exercises), via a throwaway
`crates/kdgame/examples/shader_census.rs` binary that has since been **deleted**. No number
here was obtained by grepping shader text. Where a cross-reference to `Scripts/levels.txt` is
used (§10), that is explicitly called out as coming from a different file, not from the shader
parser.

## Corpus scope

Reused the exact file-discovery logic of `every_effective_shipped_shader_parses_with_explicit_first_definition_policy`
/ `extracts_material_state_for_every_definition_in_all_45_shipped_shader_files`
(`crates/kdgame/tests/shader_corpus.rs`): the same 8 `OVERLAY_ROOTS`, the same canonical-path
de-duplication.

- **Physically distinct `.shader` files: 45** (33 under `kdr_textures/Shaders/`, 12 under
  `kdr_textures/Shaders.sys/` — including its `environment/` and `environment_new/`
  subdirectories). This matches the pinned count in `shader_corpus.rs`.
- **Total material definitions across all 45 files: 3603** (matches the pinned
  `assert_eq!(definitions, 3603, ...)` in `shader_corpus.rs`).
- All 45 files parse with zero fatal errors.

---

## 1. Stage-count distribution (per material definition)

| stages | definitions |
|---|---|
| 0 | 118 |
| 1 | 548 |
| 2 | 2063 |
| 3 | 826 |
| 4 | 48 |
| **total** | **3603** |

No definition in the shipped corpus has 5 or more stages; the "4+" bucket is exactly 48,
all of which have exactly 4 stages.

---

## 2. `map $lightmap` stage

- **Definitions containing at least one `map $lightmap` stage: 2769** (of 3603).
- **Total `$lightmap` stage occurrences: 2776** — 7 more than the definition count, i.e. 7
  definitions contain **two** `$lightmap` stages each (not investigated further; out of scope
  for this census).
- **Stage index at which it appears**:

  | stage index | occurrences |
  |---|---|
  | 0 | 2 |
  | 1 | 1982 |
  | 2 | 759 |
  | 3 | 33 |

  So the lightmap stage is overwhelmingly the *last* stage of a 2-stage material (1982 of
  2776), and is essentially never stage 0 (only 2 occurrences total).
- **`blendfunc` carried by the `$lightmap` stage**: **100% of all 2776 occurrences** use
  `blendfunc DST_COLOR SRC_COLOR`. No other blend pairing ever appears on a `$lightmap` stage
  in the shipped corpus.

---

## 3. Multi-stage (≥2 stages) ordered stage-sequence patterns

- **Multi-stage definitions: 2937** (of 3603).
- **Distinct stage-sequence patterns** (tuple of `(blendfunc, has-map, is-$lightmap, tcgen)`
  per stage, in source order): **84**.
- Top 20 by frequency (sum of these 20 = 2775 of 2937 definitions; the remaining 64 patterns
  cover the other 162):

```
#1  freq=1878  (blendfunc ONE ZERO, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc DST_COLOR SRC_COLOR, has_map=true, is_lightmap=true, tcgen=none)

#2  freq=381   (blendfunc ONE ZERO, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc SRC_ALPHA INV_SRC_ALPHA, has_map=true, is_lightmap=false, tcgen=reflection)
             -> (blendfunc DST_COLOR SRC_COLOR, has_map=true, is_lightmap=true, tcgen=none)

#3  freq=123   (blendfunc ONE ZERO, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc DST_COLOR INV_SRC_COLOR, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc DST_COLOR SRC_COLOR, has_map=true, is_lightmap=true, tcgen=none)

#4  freq=58    (blendfunc SRC_ALPHA INV_SRC_ALPHA, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc DST_COLOR SRC_COLOR, has_map=true, is_lightmap=true, tcgen=none)

#5  freq=56    (blendfunc ONE ZERO, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc DST_COLOR ONE, has_map=true, is_lightmap=false, tcgen=reflection)
             -> (blendfunc DST_COLOR SRC_COLOR, has_map=true, is_lightmap=true, tcgen=none)

#6  freq=53    (blendfunc ONE ZERO, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc DST_COLOR SRC_COLOR, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc DST_COLOR SRC_COLOR, has_map=true, is_lightmap=true, tcgen=none)

#7  freq=38    (blendfunc SRC_ALPHA INV_SRC_ALPHA, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc SRC_ALPHA INV_SRC_ALPHA, has_map=true, is_lightmap=false, tcgen=reflection)
             -> (blendfunc DST_COLOR SRC_COLOR, has_map=true, is_lightmap=true, tcgen=none)

#8  freq=24    (blendfunc ONE ZERO, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc DST_COLOR ZERO, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc DST_COLOR SRC_COLOR, has_map=true, is_lightmap=true, tcgen=none)

#9  freq=21    (blendfunc blend, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc DST_COLOR SRC_COLOR, has_map=true, is_lightmap=true, tcgen=none)

#10 freq=19    (blendfunc ONE ZERO, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc DST_COLOR ONE, has_map=true, is_lightmap=false, tcgen=none)

#11 freq=19    (blendfunc ONE ZERO, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc DST_COLOR ONE, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc one one, has_map=true, is_lightmap=false, tcgen=none)

#12 freq=19    (blendfunc ONE ZERO, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc ONE ONE, has_map=true, is_lightmap=false, tcgen=none)

#13 freq=16    (blendfunc ONE ZERO, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc DST_COLOR SRC_COLOR, has_map=true, is_lightmap=false, tcgen=reflection)
             -> (blendfunc DST_COLOR SRC_COLOR, has_map=true, is_lightmap=true, tcgen=none)

#14 freq=12    (blendfunc ONE ZERO, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc DST_COLOR ZERO, has_map=true, is_lightmap=false, tcgen=reflection)
             -> (blendfunc DST_COLOR SRC_COLOR, has_map=true, is_lightmap=true, tcgen=none)

#15 freq=11    (blendfunc ONE ZERO, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc DST_COLOR ONE, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc DST_COLOR ONE, has_map=true, is_lightmap=false, tcgen=none)

#16 freq=10    (blendfunc DST_COLOR ZERO, has_map=true, is_lightmap=false, tcgen=reflection)
             -> (blendfunc SRC_ALPHA INV_SRC_ALPHA, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc DST_COLOR SRC_COLOR, has_map=true, is_lightmap=true, tcgen=none)

#17 freq=10    (blendfunc SRC_ALPHA INV_SRC_ALPHA, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc SRC_ALPHA INV_SRC_ALPHA, has_map=true, is_lightmap=false, tcgen=reflection)

#18 freq=9     (blendfunc ONE ZERO, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc DST_COLOR INV_SRC_COLOR, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc SRC_ALPHA INV_SRC_ALPHA, has_map=true, is_lightmap=false, tcgen=reflection)
             -> (blendfunc DST_COLOR SRC_COLOR, has_map=true, is_lightmap=true, tcgen=none)

#19 freq=9     (blendfunc ONE ZERO, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc ONE ONE, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc DST_COLOR SRC_COLOR, has_map=true, is_lightmap=true, tcgen=none)

#20 freq=9     (blendfunc SRC_ALPHA INV_SRC_ALPHA, has_map=true, is_lightmap=false, tcgen=none) [x3 more identical stages]
             -> (blendfunc SRC_ALPHA INV_SRC_ALPHA, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc SRC_ALPHA INV_SRC_ALPHA, has_map=true, is_lightmap=false, tcgen=none)
             -> (blendfunc SRC_ALPHA INV_SRC_ALPHA, has_map=true, is_lightmap=false, tcgen=none)
```

**Takeaway for the M2.5 multipass renderer**: the dominant shape by far (#1, 64% of all
multi-stage materials) is exactly two stages: an opaque base (`one zero`) followed by a
`dst_color src_color`-modulated lightmap. #2 (13%) inserts one `tcgen reflection` stage
between base and lightmap. Together #1+#2+#3 already cover 2382/2937 = 81% of multi-stage
definitions.

---

## 4. `clampmap`

- **`clampmap` stage occurrences: 203.**
- **Definitions using `clampmap` at least once: 197** (so 6 definitions use it twice).
- **`clampmap` stages that also carry `tcgen reflection` in the same stage: 0.** They never
  co-occur in this corpus — every `tcgen reflection` stage in the corpus uses `map`, not
  `clampmap`, for its texture.

---

## 5. `tcgen` argument spellings

- **`reflection` → 589** occurrences. This is the **only** spelling of `tcgen`'s argument that
  appears anywhere in the shipped corpus. Zero occurrences of a bare `tcgen` with no argument,
  and zero occurrences of any other spelling (the grammar per `recon/SHADER-RENDER-STATE.md`
  also has `T_ENVIROMENT` [sic] and `T_LIGHTSPOT`/`T_SPHERE` tokens for `tcgen`, but none of
  those are ever used in shipped data).

---

## 6. Base-texture-selection divergence from "just take stage 0"

Comparing `ShaderDef::base_material()`'s selected texture against the literal texture named by
whatever `map`/`clampmap` directive stage 0 itself carries (if any):

| | count |
|---|---|
| definitions with no selectable base material at all (`base_material() == None`) | 120 |
| definitions where stage 0 has no `map`/`clampmap` directive at all | 0 |
| definitions where the selection equals stage 0's literal texture | 3464 |
| definitions where the selection differs from stage 0's literal texture | **19** |

So **19 of 3603 definitions (0.53%)** would render with a different texture than naively
"just take stage 0" — all 19 are 2- or 3-stage materials where stage 0 is a **reflection
placeholder texture** (`textures/f_x/reflection_1.tga`, `textures/surface/gryaz5.tga`,
`textures.sys/plasm_spot*.tga`, `textures/power_of_law/f_x/croad_ref_alpha.tga`) and the real
selected stage is a later opaque (`one zero`) glass/door/plasma-mark texture. Full list (all 19):

```
redhot.shader :: BSGlassShad                     stage0=textures/f_x/reflection_1.tga         selected=textures/windows/glassbp.tga
bar.shader    :: CCafe_DoorShad                  stage0=textures/power_of_law/f_x/croad_ref_alpha.tga  selected=textures/door/d_glass_01.tga
bar.shader    :: Bar_DoorShad                    stage0=textures/power_of_law/f_x/croad_ref_alpha.tga  selected=textures/door/d_glass_01.tga
bar.shader    :: Bar_Door_2Shad                  stage0=textures/power_of_law/f_x/croad_ref_alpha.tga  selected=textures/door/door_slider_7.tga
bar.shader    :: BSGlassShad                     stage0=textures/surface/gryaz5.tga            selected=textures/windows/glasswr_01.tga
china_town.shader :: CB1Wind_4Shad               stage0=textures/f_x/reflection_1.tga           selected=textures/windows/window_2.tga
china_town.shader :: CB2Wind_2Shad               stage0=textures/f_x/reflection_1.tga           selected=textures/windows/glassbp.tga
china_town.shader :: CB3Wind_2Shad               stage0=textures/f_x/reflection_1.tga           selected=textures/windows/glassbp.tga
cityhall.shader   :: BSGlassShad                 stage0=textures/surface/gryaz5.tga             selected=textures/windows/glassbp.tga
gigamarket.shader :: BSGlassShad                 stage0=textures/surface/gryaz5.tga             selected=textures/windows/glasswr_01.tga
h_house.shader    :: HHB1Window_1Shad            stage0=textures/f_x/reflection_1.tga           selected=textures/windows/glassbp.tga
h_house.shader    :: MSWindowShad                stage0=textures/f_x/reflection_1.tga           selected=textures/windows/glassbp.tga
police_dept.shader :: BSGlassShad                stage0=textures/surface/gryaz5.tga             selected=textures/windows/glasswr_01.tga
Shaders.sys/effects.shader :: plasmmark          stage0=textures.sys/plasm_spot.tga             selected=textures/power_of_law/f_x/blue_refl.tga
Shaders.sys/effects.shader :: plasmmark1         stage0=textures.sys/plasm_spot_1.tga           selected=textures/power_of_law/f_x/blue_refl.tga
Shaders.sys/effects.shader :: plasmmark2         stage0=textures.sys/plasm_spot_2.tga           selected=textures/power_of_law/f_x/blue_refl.tga
Shaders.sys/units.shader   :: bodyguard_my_glass_shad         stage0=textures/f_x/reflection_1.tga selected=textures/units/bodyguard_new/glass.tga
Shaders.sys/units.shader   :: black_bodyguard_glass_shad      stage0=textures/f_x/reflection_1.tga selected=textures/units/bodyguard_black_new/glass.tga
Shaders.sys/units.shader   :: traveller_new_glass2_shad       stage0=textures/f_x/reflection_1.tga selected=textures/units/traveller_new/glass2.tga
```

---

## 7. `tcmod` sub-commands

| sub-command | occurrences | argument shape (after the sub-command word) |
|---|---|---|
| `scale` | 2010 | always exactly 2 numeric args |
| `scroll` | 289 | always exactly 2 numeric args |
| `rotate` | 49 | always exactly 1 numeric arg |
| *(no sub-command argument at all)* | 0 | — |

**No other `tcmod` sub-command appears anywhere in the shipped corpus** — the grammar also
defines `T_EMBOSS`, `T_STRETCH`, and a "transform" family (per `recon/SHADER-RENDER-STATE.md`
§1's token table), but none of them have a single occurrence in the 45 shipped files.

---

## 8. `rgbgen` / `alphagen`

### `rgbgen` (267 total occurrences)

| argument form | count |
|---|---|
| `wave` | 221 |
| `vertex` | 46 |

Wave function names (all 221 `wave` occurrences had exactly 4 trailing numeric parameters):

| function | count |
|---|---|
| `triangle` | 136 |
| `square` | 73 |
| `invsawtooth` | 12 |

Parameter ranges observed across all 221 `wave` occurrences (assuming the shipped argument
order is `wave <func> <base> <amp> <phase> <freq>`):

| param | min | max |
|---|---|---|
| base | -3 | 1 |
| amp | 0.01 | 9 |
| phase | 0 | 21 |
| freq | 0.01 | 115 |

No `identity`, `entity`, `lightingDiffuse`, or `const` form of `rgbgen` appears anywhere in the
corpus, despite the grammar defining tokens for several of them (`T_IDENTITY`,
`T_LIGHTINGDIFFUSE` per `recon/SHADER-RENDER-STATE.md`).

### `alphagen` (84 total occurrences)

| argument form | count |
|---|---|
| `vertex` | 84 |

**Every single `alphagen` in the shipped corpus is `alphagen vertex`.** Zero `wave` forms —
the wave-function/parameter-range table the task asked for is empty for `alphagen` because
there is nothing to measure: this is a genuine "not present" result, not an omission.

---

## 9. Complete directive-name inventory (what the port still ignores)

Full histogram of every directive name the parser tokenized, split into material-level
(outside any stage) and stage-level (inside a `{ }` block):

**Material-level** (2 distinct names, both already read by `MaterialState`):
```
cull          -> 1352
surfaceparam  -> 543
```

**Stage-level** (13 distinct names):
```
alphafunc     -> 183
alphagen      -> 84
blendfunc     -> 7280
clampmap      -> 203
depthfunc     -> 4
depthwrite    -> 158
map           -> 7141
nomipmap      -> 40
nopicmip      -> 39
rgbgen        -> 267
tcgen         -> 589
tcmod         -> 2348
zbias         -> 38
```

Of these, **`blendfunc`, `cull`, `alphafunc`, `depthfunc`, `depthwrite`, `surfaceparam`** are
read by `ShaderDef::material_state()`/`MaterialState`, and **`map`, `clampmap`, `tcgen`,
`tcmod` (`scale` only)** feed `base_material()`'s texture/UV-scale selection. That leaves
**3 directives the port currently parses, keeps, but does nothing with** — the complete
inventory the task asked for:

| directive | occurrences | notes |
|---|---|---|
| `nomipmap` | 40 | no mip-bias/filtering model exists yet |
| `nopicmip` | 39 | no texture-quality-scaling model exists yet |
| `zbias` | 38 | no polygon-offset/depth-bias model exists yet |
| `rgbgen` | 267 | parsed, values measured in §8, not yet wired into any render-state model |
| `alphagen` | 84 | parsed, values measured in §8, not yet wired into any render-state model |

Cross-checking against the full ANTLR token table already reconstructed in
`recon/SHADER-RENDER-STATE.md` §1 (`T_FILLMODE`, `T_ANIMMAP`, `T_DEFORMVERTS`,
`T_AUTOSPRITE`/`T_AUTOSPRITE2`, `T_PLAYERCLIP`, `T_FLAMMABLE`, `T_FOG`, `T_NODLIGHT`,
`T_NODRAW`, `T_ALPHASHADOW`, `T_FLESH`, `T_POLYGONOFFSET`, `T_EMBOSS`, `T_STRETCH`,
`T_SAWTOOTH`/`T_SIN`, `T_IDENTITY`, `T_LIGHTINGDIFFUSE`, `T_ENVIROMENT`, `T_LIGHTSPOT`/
`T_SPHERE`): **none of these grammar-level keywords occur even once in the 45 shipped
files.** The engine's `.shader` grammar supports considerably more than the shipped Vlast
Zakona / KDR data actually uses.

---

## 10. Materials matching `sky` / `fon` / `env` / `back` / `cloud`

**157 definitions** (of 3603) have a name containing one of these five substrings
(case-insensitive, substring match on `ShaderDef::name`). Zero contain `cloud`.

Level attribution uses two different, independently verifiable mechanisms:

1. **Per-level shader files** (`Shaders/<name>.shader`): `Assets::level_shader_bytes`
   (`crates/kdgame/src/level/assets.rs`) loads a level's material file by an **exact
   case-insensitive filename match** to the level name — e.g. level `redhot` only ever loads
   `Shaders/redhot.shader`. All matches under `kdr_textures/Shaders/*.shader` (as opposed to
   `Shaders.sys/*`) are attributable to the one level sharing that file's name, confirmed
   against the 32 `.mllev` files under `Data_unpacked/kdr_maps/Maps/`. Examples: `redhot.shader`
   contributes 13 `*Fon*`-named materials, all used only by level `redhot`; `club_out.shader`
   contributes 9 `Sky*`/`*Back*` materials used only by level `club_out`.
2. **`Shaders.sys/environment*` files** are cross-referenced through `Scripts/levels.txt`
   (not the shader parser — this is a distinct game-data file, read directly for this one
   piece of context), which has one explicit skybox-file field per level row, e.g.:
   ```
   crossroad -> shaders.sys/environment_new/Sky_high
   dock      -> shaders.sys/environment_new/deep_space
   hall      -> shaders.sys/environment_new/Sky_med
   ```
   Each of these files defines exactly the same 6 materials (`env/front`, `env/left`,
   `env/back`, `env/right`, `env/up`, `env/down`) forming a skybox cube. **Noteworthy finding
   while cross-referencing**: `Scripts/levels.txt` also references `shaders.sys/environment/
   high_city`, `low_city`, `low_city_blue`, `low_city_brown`, `sky_city`, `mountains`, and
   `deep_space` for a further ~30 level rows (`academy`, `plaza`, `mutant_city`, `pd_5floor`,
   `c_road44`, `to_mars01`, …) — **none of those levels have a shipped `.mllev`** in
   `Data_unpacked/kdr_maps/Maps/`, and **none of those `environment/*` shader files exist**
   under `Shaders.sys/environment/` (only `black.shader` is physically present there). This
   looks like cut/unshipped content still referenced by the level-graph script; not
   investigated further, out of scope for this census.
3. **`Shaders.sys/units.shader`** contributes 12 matches (`husky_*`, `sky_people*`,
   `spacemarine_back_shad`, `GriffonShad`, `SkyBus01*`) — these are unit/skin materials, not
   level-geometry materials, and are not reachable through `Assets::level_shader_bytes` at all
   (that function only ever probes `Shaders/<level>.shader`, never `Shaders.sys/`); their
   actual consumption path is unresolved by this census.

Up to 10 representative full bodies (reconstructed from the parsed `Directive`/`ShaderStage`
structure — **not** a byte-for-byte copy of the source file: `ShaderFile` does not retain
original byte spans, and comments are discarded by the tokenizer before parsing, which is
exactly the point of this whole exercise; every directive name and argument, in original
spelling and source order, is preserved):

```
--- shaders/freezone.shader :: FreeLightFonShad ---
FreeLightFonShad {
    cull back
    surfaceParam nolightmap
    {
        map textures/misc/metpart22.tga
        blendFunc ONE ZERO
    }
}

--- shaders/freezone.shader :: BilyardFonShad ---
BilyardFonShad {
    {
        map textures/furniture/table_2.tga
        blendFunc ONE ZERO
    }
    {
        map $lightmap
        blendFunc DST_COLOR SRC_COLOR
    }
}

--- shaders/redhot.shader :: fon ---
fon {
    {
        map textures/brick/plyta2.tga
        blendFunc ONE ZERO
    }
    {
        map $lightmap
        blendFunc DST_COLOR SRC_COLOR
    }
}

--- shaders/redhot.shader :: BarChairFonShad ---
BarChairFonShad {
    {
        map textures/misc/metpart22.tga
        blendFunc ONE ZERO
    }
    {
        map $lightmap
        blendFunc DST_COLOR SRC_COLOR
    }
}

--- shaders/redhot.shader :: Table14FonShad ---
Table14FonShad {
    {
        map textures/misc/metpart22.tga
        blendFunc ONE ZERO
    }
    {
        map $lightmap
        blendFunc DST_COLOR SRC_COLOR
    }
}

--- shaders/redhot.shader :: BilyardFonShad ---
BilyardFonShad {
    {
        map textures/furniture/table.tga
        blendFunc ONE ZERO
    }
    {
        map $lightmap
        blendFunc DST_COLOR SRC_COLOR
    }
}

--- shaders/redhot.shader :: Chair5WFonShad ---
Chair5WFonShad {
    {
        map textures/misc/metpart22.tga
        blendFunc ONE ZERO
    }
    {
        map $lightmap
        blendFunc DST_COLOR SRC_COLOR
    }
}

--- shaders/redhot.shader :: Bed_1FonShad ---
Bed_1FonShad {
    {
        map textures/furniture/bedleg.tga
        blendFunc SRC_ALPHA INV_SRC_ALPHA
    }
    {
        map $lightmap
        blendFunc DST_COLOR SRC_COLOR
    }
}

--- shaders/redhot.shader :: Sofa1FonShad ---
Sofa1FonShad {
    {
        map textures/furniture/table_2.tga
        blendFunc ONE ZERO
    }
    {
        map $lightmap
        blendFunc DST_COLOR SRC_COLOR
    }
}

--- shaders/redhot.shader :: Chair4FonShad ---
Chair4FonShad {
    {
        map textures/misc/metpart22.tga
        blendFunc ONE ZERO
    }
    {
        map $lightmap
        blendFunc DST_COLOR SRC_COLOR
    }
}
```

(These 10 happen to all come from `freezone.shader`/`redhot.shader` because the census walks
files in canonical-path order and takes the first 10 matches encountered; the remaining 147
matches, including all `Shaders.sys/environment*`/`units.shader` ones and the `NBSky_*`/
`Sky_Leyer_*`/`SkyBus01*` families from `club_out.shader`/`crossroad.shader`/etc., are counted
in the 157 total but not reproduced in full here per the "up to 10" instruction.)

---

## 11. `groundfon` material

**Zero definitions named `groundfon` (case-insensitive) exist anywhere in the 45-file shipped
corpus.** This is a measured negative result, not a failure to search: the corpus does contain
15 definitions whose name contains the substring `ground` (`BaseGround_1Shad`/`_2Shad` in
`china_town.shader`, `CMGroundShad` in `cybercenter.shader`, `TestGroundShad` in
`h_house.shader`, `LiftGround1Shad`/`LiftGround2Shad`/`LiftGround1_2Shad`/`LiftGround1_3Shad`/
`LiftGround1_4Shad` in both `lift.shader` and `lift_temp.shader`, and `RP_GroundShad` in
`radar.shader`), but none of them is spelled `groundfon` nor any close variant of it. If a
`groundfon` material is expected to exist, it is not present in this game build's shipped data
under `/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked`.

---

## Cleanup

The measurement tool (`crates/kdgame/examples/shader_census.rs`) was deleted after producing
these numbers, per the task's measurement-only rule. No crate source was modified; no commits
were made.
