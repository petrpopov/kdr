# Roofs and per-floor visibility — original-engine recon (kdgame.exe)

Scope: `kdgame.exe` only (x86-32, `/tmp/kdgame_roofrecon.exe` = copy of the shipped
`ParadiseCrackedRemaster/kdgame.exe`). Method: idalib headless decompiles
(`tools/ida_dump.py`, `DUMP_STRINGS`/`DUMP_EAS`) cross-checked against direct byte-level
parsing of all 32 shipped `.mllev` files (throwaway probes, not committed). All VAs are
absolute (image base `0x400000`).

## Executive summary

The `general/basis` face record's byte-offset-`+12` field, previously catalogued in
`LEVEL-FORMAT.md` as "a small enum, observed range 0..=2", **is the face's floor index**.
Every one of the 32 shipped maps carries exactly two named children under
`root/general/floors`: **`floor1` and `floor2`** — and every `general/basis` face's `+12`
value is either `1` or `2` (never `0`), and geometrically clusters at the height you'd
expect for that floor (evidence in Q2). The load-time function `sub_41DB40` reads this
field directly and sets a per-face flag bit when it is `>1`. Roofs are not a separate
mesh or a separate archive section: they are the subset of `general/basis` faces tagged
`floor2` (walls + ceiling/floor-slab of the upper story), and the in-game "roof" HUD
toggle is a widget on `GameScreen` (confirmed) whose effect is, with very high confidence,
to gate drawing of that `+12==2` subset — but the exact draw-time test/branch was not
pinned down inside this session's budget (see Q4, UNRESOLVED).

---

## Q1 — The roof toggle (UI binding)

**Confirmed: it is a HUD widget, not a config key.**

- `Scripts/interface/GameScreen.txt:9` defines a widget literally named `roof`
  (`roof	static	124,417,146,439	left_bottom		gs_tip_roof				3		pictures/interface/GameScreen/roof_s.tga			game_action_click`),
  sitting between sibling toggle-looking widgets `visibility` (line 8) and `eyes`
  (line 10, first-person view toggle). All three share the generic `game_action_click`
  event name — this is a shared UI-framework click event, not itself the command.
- `GameScreen::GameScreen` constructor, **VA `0x461C70`**, calls the generic
  "get widget by name" helper **`sub_48A730(this, "roof")`** twice and stores the
  returned widget pointers at `this[51]` and `this[52]` (DWORD-indexed, i.e. byte
  offsets `0xCC`/`0xD0`). The same pattern is used for every other clickable icon in the
  same constructor (`"eyes"`, `"visibility"`, `"aimshot"`, `"journal"`, …), each looked
  up twice and cached.
- The literal `"roof"` did **not** show up via idalib's `DUMP_STRINGS` xref search
  (`'roof' -> (no ref)`), unlike `"visibility"` (`0x461C70`) and `"floors"`/`"floor"`.
  Direct byte search of the exe explains why: `"roof"` sits in a run of individually
  NUL-terminated literals in `.rdata` at file offset `0x284520`
  (`...use_hot\0eyes\0\0\0\0roof\0\0\0\0journal\0endturn\0...`) that exactly matches the
  call order in the constructor (`run, run_hot, sit, sit_hot, special, special_hot,
  use, use_hot, eyes, roof, journal, endturn, ...`). idalib's string-xref pass apparently
  missed this particular literal's xref (short string, tool artifact) — the decompiled
  call sites at `0x461C70` are the ground truth.
- **No config key exists.** `DUMP_STRINGS` for `roof`, `krysha`, `etazh`,
  `system.video.roof`, `system.game.roof`, `system.roof` all returned no hits, unlike the
  precedent `system.video.lightmaps` (confirmed live and gating `sub_41E040` in
  `sub_41EF70` at call site `0x41FA7A`). This rules out a persisted/config-driven roof
  toggle analogous to lightmaps; the roof state looks like pure UI/session state.

**UNRESOLVED**: which `GameScreen` method reads the cached `roof` widget's clicked/toggled
state and what it flips (a bool on `GameScreen`? on the `PoLGameLevel` object itself?) was
not located. `sub_48A730` ("get widget by name") is called from ~70 different functions
across the whole HUD-construction code (all of `GameScreen`'s many sub-icon
constructors), so a blind xref search on it does not narrow to the click handler. RTTI
gives class names only (`GameScreen`, `GameScreen::EnemyIconMgr`, etc. —
`crates/kdgame/recon/raw/rtti_classes.txt:437`), no method names, so the update/click
method can't be found by name either. A global byte `byte_70C048` was checked as a
candidate (read at `sub_41EF70:0x41FD57`-area and in `sub_41BE60`/`sub_41E3E0`/
`sub_420940`/`0x420A40`/`0x420F30`) but `sub_420940` shows it being serialized into a
save-game section tagged `"LVLSPOTS"` — that is a **per-level save-game flag**, not the
roof toggle; ruled out. Next step for whoever picks this up: locate `GameScreen`'s
vtable and decompile its `Update`/`onAction` slot, or trace what consumes
`this[51]`/`this[52]` (byte offsets `0xCC`/`0xD0` of the `GameScreen` object).

## Q2 — Where roof geometry lives, and the `+12` enum

**Confirmed: roof geometry is NOT a separate section. It lives inside `general/basis`,
tagged by the `+12` field, which is the face's floor index (1 or 2).**

Byte-level evidence (direct parse of all 32 shipped `.mllev`, no engine code needed):
every map's `root/general/floors` container has exactly two named children, `floor1` and
`floor2` (verified across all 32 files, e.g. `bar.mllev`, `h_house.mllev`,
`cityhall.mllev`, … all identical: `['floor1', 'floor2']`). Cross-referencing this
against the `general/basis` face records' `+12` field on the same 32 files:

- `+12` is **never 0** in any shipped map (previously only the max, `2`, had been
  pinned; the min is `1`, not `0`).
- Faces with `+12 == 1` cluster at low Z (ground floor); faces with `+12 == 2` cluster
  at a strictly higher Z band matching the story above. Sample (avg triangle Z, all
  three vertices averaged):

  | map | enum=1 avgZ (min..max) | enum=2 avgZ (min..max) |
  |---|---|---|
  | `h_house` | 2.458 (-1.19..9.22) | 9.704 (4.00..15.63) |
  | `bar` | 1.496 (-1.67..6.74) | 9.724 (3.32..20.90) |
  | `cityhall` | 2.147 (-2.02..7.90) | 8.951 (4.80..16.00) |
  | `factory` | 12.081 (-1.50..28.55) | 26.004 (16.58..37.10) |
  | `sewer` | 2.019 (-1.25..5.90) | 3.433 (2.41..5.92) |

  (Pattern holds on all 32 maps — enum=2's band always sits at or above enum=1's band,
  by a story height.) This matches "floor1"/"floor2" as literal 1-indexed floor numbers,
  not an unrelated flag.
- The load-time function **`sub_41DB40`** (VA `0x41DB40`, called from `sub_41EF70` at
  call site `0x41FD32`, stage `ld_loadlevelend`) walks the `general/basis` face vector
  (`this[22]`/`this[23]` = begin/end, byte offsets `0x58`/`0x5C` of the `PoLGameLevel`
  object — this is the same vector `sub_418890` fills at relative offset `a2+60/64`
  where `a2 = this+28`) and, per face, builds a 1-byte flags array (`this[582]` begin
  pointer, byte offset `0x918`). The exact decompiled test is:

  ```c
  if ( *(int *)(v41 + *(this + 22) + 12) > 1 )
      *(_BYTE *)(*v6 + v9) |= 4u;   // bit 0x4 set iff face[+12] == 2
  ```

  The other three bits in the same byte (`0x1`, `0x2`, `0x8`) come from the face's
  *resolved material* record (`sub_496EC0` on the name-table index at `+16`), reading
  material property bytes at offsets `+1841`/`+1844`/`+1848` of the material object —
  unrelated to `+12`. Only bit `0x4` derives from the face's own floor-index field, and
  it isolates exactly the `2` case.

**Conclusion**: there is no dedicated "roof" archive section. "Roof" is simply the
`floor2` subset of the single shared `general/basis` mesh, identified per-face by
`+12==2`, and the engine precomputes a per-face bit for that subset at level-load time
in `sub_41DB40`.

## Q3 — Per-floor visibility: the data model

**Confirmed structure** (via decompiled `general/floors` readers + direct archive
parsing of `h_house.mllev` as a worked example):

- `root/general/floors` is a named container with exactly two children, `floor1` and
  `floor2` (one per story, matching Q2). Each floor entry is itself a named container
  holding up to three typed sub-containers:
  - **`object`** — placed props/items for that floor. `h_house`: `floor1/object` has
    103 children, `floor1/effect` has 47, `floor1/sound` has 6; `floor2` is empty in
    this particular map (no floor-2 props/lights/sounds placed, even though floor-2
    *geometry* exists in `general/basis`).
  - **`effect`** — ambient point-light emitters. Read by **`sub_41E660`**
    (VA `0x41E660`, LEVEL-FORMAT.md row 15, `ld_loadleveleff`). Iterates floor children
    with the generic archive-iteration idiom (`sub_4116F0`/`sub_410CD0` outer,
    `sub_410CF0` inner), opens each floor's nested `effect` entry, reads 64-byte
    records, and for records whose kind string is `"light"` reads `light_power` /
    `light_dist` fields (istringstream-parsed floats) and builds a light object
    (`sub_451090`).
  - **`sound`** — ambient sound emitters. Read by **`sub_41FED0`** (VA `0x41FED0`,
    LEVEL-FORMAT.md row 16, `ld_loadlevelsound`) with the identical iteration idiom;
    per-floor records are appended to a 72-byte-stride array at `this+2272`
    (`v58+2272`/`v79 = v58+2272` in the decompile) that includes a name string and a
    12-byte-triple range vector.
  - **`object`** is read by **`sub_431620`** (VA `0x431620`, 1138-line decompile,
    already named in `LEVEL-FORMAT.md` row 13 as following the indirect
    `unknown_41F8A2` object consumer — confirmed: `sub_41EF70` calls the vtable slot
    `[this_vtbl+0x18]` directly followed by `sub_431620(nullptr, 1)` at the source
    level). It does two passes over `general/floors/*/object`: pass 1 just counts
    objects per floor (`v222` accumulator) to size storage; pass 2 re-walks the same
    tree, and for each floor builds a **228-byte-stride per-floor descriptor array**
    (`v208 = v204 + 228 * floor_index`) into which that floor's `Vis::MeshMgr::embedMesh`
    calls and object records are placed. This is the concrete mechanism by which a
    *placed object* (not a basis face) is bound to a specific floor: it is loaded from
    that floor's own `object` subtree and stored in that floor's slot of the array.
- Separately, **`root/transient/floors/floor1/basis`** and
  **`root/transient/floors/floor2/basis`** each contain exactly **one** child — a
  `MASCEV04` mesh repository (verified on `h_house.mllev`: `floor1/basis -> 1 child`,
  `floor2/basis -> 1 child`). This is the "transient" per-floor mesh repository already
  flagged as unexplored in `LEVEL-FORMAT.md` ("not the `transient/floors/*/basis/mesh`
  MASCEV04 repositories" — confirmed to exist, one per floor, alongside the shared
  `general/basis`). **UNRESOLVED**: what these per-floor `MASCEV04` meshes are used for
  (candidates: a per-floor collision mesh, a minimap/AI-pathing proxy, or a duplicate
  split of `general/basis` for some other subsystem) was not determined this session —
  no consumer of this subtree was traced.

**What decides which floor(s) are drawn — UNRESOLVED.** No runtime state (camera height,
player's current floor, or an explicit floor-select variable) was found in this session
driving `general/floors` object visibility. Given that every shipped map only ever uses
two floors and the background note says the toggle "showed the ground floor with
interiors visible from above" (singular ground floor, not floor-cycling), the simplest
consistent hypothesis is that there is **no dynamic floor-following** at all — the
engine only ever has a binary roof-on/roof-off state (equivalent to "show floor2 or
not"), not a general N-floor visibility system. This is plausible but not verified against
code; flagged UNRESOLVED rather than asserted.

## Q4 — The draw-time filter

**Partially resolved.** What was found is the *load-time flag precomputation*, not the
draw-time predicate itself:

- `sub_41DB40` (see Q2) is called once, at level-load end (`ld_loadlevelend` stage,
  call site `0x41FD32`), and tags every `general/basis` face with a 1-byte flags value
  where bit `0x4` == `(face[+12] > 1)`, i.e. "this face belongs to floor 2". Bits
  `0x1`/`0x2`/`0x8` are unrelated material-derived flags (translucency/double-sided/etc.,
  mirrored in a nearly-identical bit-building loop in `sub_418000`, which does the same
  four-bit computation over a different 16-byte-stride array — likely a per-object or
  per-shape variant of the same material-flags scheme, not itself the basis-face table).
- **UNRESOLVED**: the actual per-frame render loop that reads this flags array
  (`this[582]`/byte offset `0x918`) and tests bit `0x4` — presumably skipping the face
  when the roof toggle is off — was not located. Finding it requires either (a)
  identifying `PoLGameLevel`'s draw/render method (no RTTI method names are available,
  and a blind decompile sweep of the ~10k-function binary was out of this session's
  budget), or (b) a live oracle: toggle the roof HUD button under Frida/wine and diff
  which basis faces stop being submitted to the renderer. The **concrete next step**:
  set a Frida hook on `sub_41DB40`'s output buffer (`this+2328`) and on whatever function
  calls into the `vis`/rendering submission path per-face, then correlate with the
  `roof` widget's clicked state (`this[51]`/`this[52]` of `GameScreen`, `0x461C70`).

---

## Corpus-wide cross-check (throwaway, not committed)

A standalone python probe (outer-archive parser identical in structure to
`/tmp/kdr_mllev_outer_probe.py`, extended to decode `general/basis` faces/vertices and
`general/floors`/`transient/floors` child names) was run over all 32 shipped
`.mllev` files in `/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps/`.
Results, for every map without exception:
- `general/floors` children == `['floor1', 'floor2']` (exactly 2, same names, every map).
- `transient/floors` children == `['floor1', 'floor2']`, each with exactly one `basis`
  child holding one `MASCEV04` repo.
- `general/basis` face `+12` values are drawn from `{1, 2}` only (never `0`); the `2`
  subset's average/min triangle Z always sits at or above the `1` subset's, by
  roughly one story height (see table in Q2).

## Open items for follow-up

1. **UNRESOLVED (Q1)**: the `GameScreen` method that reads the cached `roof` widget
   (`this[51]`/`this[52]`, VA `0x461C70` for the cache-fill site) and what state it
   flips.
2. **UNRESOLVED (Q3)**: purpose of the per-floor `transient/floors/floorN/basis`
   `MASCEV04` mesh (one per floor, confirmed to exist, consumer not traced).
3. **UNRESOLVED (Q3)**: whether there is any dynamic (camera-height/player-floor-driven)
   floor selection at all, versus a static binary roof toggle. Current evidence leans
   toward "no floor-following, just a binary switch," but this is inference, not proof.
4. **UNRESOLVED (Q4)**: the draw-time consumer of the `sub_41DB40` per-face flag byte
   (bit `0x4`) — the actual skip/cull test. `sub_41DB40`/`sub_418000` are the load-time
   producers; the render-time reader was not found.

---

## Follow-up round 2

### A. Chasing the `sub_41DB40` bit-4 consumer and the `GameScreen` roof widget

**Method used**: located each class's real vtable by finding its MSVC RTTI "complete
object locator" (COL) symbol (`??_R4<Class>@@6B@`), then searching the whole image for a
raw 4-byte pointer to that COL address — by the standard MSVC layout that pointer sits at
`vtable[-1]`, so `hit_address + 4` is the vtable's first virtual-function slot. This
avoided guessing: it is the same technique the compiler itself relies on for RTTI.

- **`PoLGameLevel`/`GameLevel` vtable found at VA `0x68306C`** (COL `??_R4PoLGameLevel@@6B@`
  at `0x69CCD8`, confirmed via a literal 4-byte match at `0x683068`). It has **28 slots**
  (`0x41DA00 … 0x41E350`). Two slots resolve concretely:
  - **slot 6 (byte offset `0x18`) = `0x537B60`** — this is `unknown_41F8A2`'s indirect
    target. Decompiled body: `char *__thiscall sub_537B60(char *this) { return this + 232; }`
    — a **trivial one-line accessor**, not the object-loading logic itself. The real
    per-floor `object` reading (`sub_431620`) is a *separate, non-virtual* call performed
    by `sub_41EF70` itself right after this vtable call, using the pointer this accessor
    returns (`this+232`, matching the loader's `v79` out-parameter). This refines
    `LEVEL-FORMAT.md`'s "indirect object consumer" description: the *virtual* part is
    just a field fetch; the consumption is inlined in the loader, not polymorphic, for
    this class.
  - **slot 11 (byte offset `0x2C`) = `0x520370` = `nullsub_2`** — `unknown_41F5B0`'s
    indirect target is a **no-op** for `PoLGameLevel`/`GameLevel`. The "pass" stage does
    nothing at this class level; if it does anything at all, it's in a more-derived class
    not investigated here.
  - **All 28 slots were decompiled and searched for `this + 582` / `0x918` / `> 1` bit-4
    patterns; none reference the `sub_41DB40` flags array.** This rules out the level's
    own *virtual interface* as the bit-4 consumer.
  - `sub_41DB40`'s tail was traced one level further: it does
    `sub_412440(new_obj, this+7, *(this+588))` — decompiling `sub_412440` and its callees
    (`sub_4085D0`, `sub_418C80`, `sub_4130C0`, `sub_412FD0`) shows `sub_418C80` is a
    classic **8-child recursive octree-node counter**
    (`for (i = 8; i != 0; --i) if (*v5 != 0) { … recurse … }`), i.e. this chain builds/
    counts an **octree** (matching the `load_helper` trailer noted in `LEVEL-FORMAT.md`),
    not a render batch, and does not test the flags byte. **Dead end**, reported rather
    than pursued further.

- **`GameScreen` vtable found at VA `0x6857A4`** (COL `??_R4GameScreen@@6B@` at
  `0x69DBE0`, confirmed the same way). It has **43 slots**
  (`0x464230 … 0x4657B0`). All 43 were checked for reads of `this+51`/`this+52`
  (byte offsets `0xCC`/`0xD0`, where the ctor at `0x461C70` cached the `"roof"` widget
  pointers):
  - 40 of 43 decompiled cleanly; **none reference offset `0xCC`/`0xD0`**.
  - 3 slots (`0x4657B0`, `0x465EC0`, `0x467360` — the three largest, 1012/712/502 bytes)
    failed Hex-Rays decompilation (`hexrays_failure_t.desc() == "call analysis failed"`,
    `errea` pointing at an `operator new` call site in each). Rather than leave these
    unchecked, they were dumped as **raw disassembly** and grepped for the `0CCh`/`0D0h`
    immediate-displacement patterns instead of decompiled C — **no hits** there either.
  - **Conclusion: no method on `GameScreen`'s own 43-slot vtable reads the cached `roof`
    widget pointers.** Combined with the RTTI list showing a separate
    **`GameScreenController@@`** class (`crates/kdgame/recon/raw/rtti_classes.txt:438`,
    not investigated this session), the most likely explanation is that click routing and
    the resulting show/hide state live on that controller class, not on `GameScreen`
    itself. **UNRESOLVED**: `GameScreenController`'s vtable was not located or examined.

**Net result for Q4/Q1**: both draw-time consumers (the per-face roof flag, and the
`GameScreen` roof widget's click effect) remain **UNRESOLVED** after this pass. What
changed is the search space: both classes' own virtual interfaces are now confirmed
*not* to hold the answer, and two concrete new leads are named for a future session —
`GameScreenController` (RTTI-confirmed to exist) for the click side, and whatever
non-virtual function actually reads `general/basis`'s per-face flags array at draw time
for the render side (the array's producer and one dead-end consumer chain are now fully
mapped; the real consumer is a plain, non-virtual function still unidentified among the
~10k in the binary).

### B. Why the port shows no roofs — data-only investigation

**B1. Face/material counts, `h_house` and `china_town`** (direct parse of
`general/basis`, same method as the corpus table above):

| map | flags=1 faces | flags=1 materials | flags=2 faces | flags=2 materials |
|---|---|---|---|---|
| `h_house` | 10591 | 59 | 3939 | 18 |
| `china_town` | 15955 | 56 | 7081 | 38 |

Top 15 `flags==2` (upper-storey / roof) materials by face count:

- **`h_house`**: `hhblmetaloldshad` 1380, `hhb2wall_3shad` 536, `hhblconstructionshad` 488,
  `hhblfloorshad` 466, `hhb2blackshad` 238, `msbeton_1shad` 199, `hhb2dwayshad` 132,
  `mscolomnsshad` 128, `hhb2wall_4shad` 128, `msblackshad` 71, `hhb2window_1shad` 36,
  `ms_twallshad` 33, `hhb2black_2shad` 32, `hhmdepwall_1shad` 28, `ms_black_2shad` 14.
- **`china_town`**: `cb1blackshad` 1088, `machtmetal_2shad` 898, `cb2blackshad` 546,
  `machtmetal_1shad` 447, **`cb1roof_1shad`** 403, **`cb2roofshad`** 372, `cb1beton_1shad`
  366, `cb1wood_1shad` 339, `cb3colomnsshad` 228, `cb2wood_1shad` 214, **`cb3roofshad`**
  213, `gatewood_2shad` 200, `cb3metalshad` 180, `cb1metal_1shad` 161, `cb1wall_1shad` 155.
  (Three of these are literally named `*roofshad` — independent confirmation, from the
  material names themselves, that `flags==2` is the roof/upper-storey story.)

**B2. Shader resolution — all checked names resolve, with ordinary bodies.** Every
`flags==2` material name above was looked up (ASCII-case-insensitively, matching the
port's own `ShaderDef::name.eq_ignore_ascii_case`) in the matching per-level `.shader`
file under `/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_textures/Shaders/`
(`h_house.shader`, `china_town.shader`, CRLF/CP1251 text). **All were found**, e.g.:

```
HHBLMetalOldShad          (h_house.shader, line 1365)
{
    {
        map  textures/surface/rustymet_1.tga
        blendFunc  ONE ZERO
    }
    {
        map  $lightmap
        blendFunc  DST_COLOR SRC_COLOR
    }
}

CB1Roof_1Shad             (china_town.shader, line 470)
{
    {
        map  textures/brick/roof_1.tga
        tcMod  scale  1.000  1.000
        blendFunc  ONE ZERO
    }
    {
        map  $lightmap
        blendFunc  DST_COLOR SRC_COLOR
    }
}

CB1BlackShad              (china_town.shader, line 394)
{
    cull  back
    surfaceParam  nolightmap
    {
        map  textures/surface/groundfon.tga
        tcMod  scale  50.000  50.000
        blendFunc  ONE ZERO
    }
}
```

Every one of these is an ordinary base-texture stage (`map <path>` + `blendFunc ONE ZERO`)
followed by the standard `map $lightmap` stage, or (for the two `*BlackShad`/`*Black_...`
materials) a single opaque stage plus a `cull back` / `surfaceParam nolightmap`
declaration. None carry `nodraw`, `sky`, `portal`, zero-alpha, or any other directive that
would make `ShaderDef::base_material()` (`crates/kdgame/src/level/shader.rs:127`) return
`None` — every `flags==2` material in both maps resolves to a real, loadable base texture
under `crates/kdgame/src/level/scene.rs`'s `assemble_static_level`, not the checkerboard
fallback.

**B3. Facts established that narrow the hypothesis space, then the hypothesis itself.**

- `BasisFace::flags` (`crates/kdgame/src/level/basis.rs:44`) is parsed but **`grep -rn
  "\.flags\b" crates/kdgame/src/` returns zero hits outside its own definition** — nothing
  in the crate reads it. `project_basis_geometry`
  (`crates/kdgame/src/level/scene.rs:369`) groups faces **only by `face.material`**; there
  is no floor/roof filter anywhere in the geometry-projection path.
  Both floors' faces are pushed into `pieces` and, per B2, get real (non-checkerboard)
  textures.
- `crates/kdgame/src/level/gpu.rs:1160` sets **`cull_mode: None`** on the render pipeline
  — backface culling is off entirely, so a triangle-winding mismatch between
  `general/basis` and whatever convention the pipeline assumes cannot make a face
  invisible; this candidate explanation is **ruled out**.
  (Note in passing: the shader files' own `cull back` directives, e.g. `HHBLBlackShad`/
  `CB1BlackShad` above, are not read by the port at all — the pipeline's cull mode is a
  single global `None`, not selected per material. Not itself shown to cause the roof
  symptom, but a real, separate divergence from the original worth flagging.)
- `Camera::from_bounds` (`crates/kdgame/src/level/camera.rs:56`) frames the camera from
  the **union of all bounds**, computed by `basis_bounds` over `bounds_min`/`bounds_max`,
  which `sub_418890`/the port's parser derive by AABB-expanding **every face's vertices
  regardless of `flags`** — so the initial camera distance/pitch is sized to include the
  `flags==2` band (avgZ ≈ 9.7 for `h_house`, well inside a bounds-fitted frustum whose
  `far_plane` is `max(bounds_radius*4, 600)`). Nothing here obviously excludes the roof
  band either, though this was reasoned from source, not confirmed by an actual render.

None of the three checkable, common "geometry present but invisible" causes (bad
material resolution, backface culling, camera framing too tight) explain the symptom.
**Falsifiable hypothesis**: the play-test's "no roofs" observation is not caused by any
logic in `scene.rs`/`shader.rs`/`gpu.rs`'s material or culling paths (those were checked
and are clean for both sample maps); the geometry is being submitted to the GPU exactly
as `flags==1` geometry is. The leading remaining candidate is that **the observation was
made without the camera ever being aimed at the upper-storey band** (a viewing-angle gap
during the manual play-test, not a rendering bug), with a secondary candidate that **some
other run-time condition silently steered the loader onto the `transient/floors` fallback
path** (`crates/kdgame/src/level/scene.rs:187`'s `None` arm, which renders only
`document.static_meshes` and has not itself been checked here for whether it carries both
floors).

**Concrete test**: run the existing loader (`GameScene::load_from_bytes_with_trace` /
whatever CLI/test harness already exercises it) against `h_house.mllev` and read its own
diagnostic line (`crates/kdgame/src/level/scene.rs:255`, `"...pieces={} triangles={}
materials={} textures={} fallback={}"`). If `geometry_source` prints `general/basis` and
`triangles=14530` (this map's true total, from B1: `10591+3939`), the full geometry
including the roof band is confirmed in the draw list, and the bug is purely a
camera/viewing matter — reproduce by positioning the camera at
`Camera::from_pose` with a position/pitch aimed at world Z≈9–10 (the `flags==2` band's
average height for `h_house`) and confirm the roof becomes visible in a screenshot. If
`triangles` is short of 14530, or `geometry_source` prints `transient/floors`, the loader
silently took the fallback path for this map and that is the real bug — the fallback path
(`project_static_and_placed_meshes`) would then need the same floor-completeness check
this session gave `general/basis`.
