# `.mllev` level document — M2 loader contract

**Scope.** This is the outer document consumed by `PoLGameLevel::load` at
`kdgame.exe:0x41EF70` (`RVA 0x1EF70`). It is not the `Storage::Repository`
wire format: the document is a generic, named archive tree whose `mesh`
**subtree/container** contains a counted set of self-delimiting `MASCEV04`
repositories. The `mesh` container's own payload is zero bytes; each repository
lives in the payload of one concrete child `mesh/<n>`.
All offsets below are absolute byte offsets and every size is little-endian.

## Proven framing

`sub_411C80` / `sub_411B70` recover the actual recursive archive grammar.  The
first three words belong to the archive itself; every following named entry has
a type, an arbitrary byte payload, and an exact child count:

```text
archive := u32 major, u32 minor, u32 root_count, entry[root_count]
entry   := cstr name, u32 kind, u32 payload_size, u8 payload[payload_size],
           u32 child_count, entry[child_count]
```

`sub_410AA0` is the C-string reader; `sub_411B70` first reads `payload_size`,
reads exactly that many bytes, then reads `child_count` and recursively handles
each `cstr name, u32 kind` child. Thus the tree itself, not a magic-byte search,
determines every payload boundary.

The fixed leading path in every shipped map is:

```text
archive Version{1,0}, root_count=1
  root    {kind=1, payload=0, children=2}
    general {kind=1, payload=0, children=6}
      shared  {kind=1, payload=0, children=1}
        mesh  {kind=1, payload=0, children=N}
          "0"…"N-1" {kind=0, payload=Storage repository, children=0}
```

The `mesh` entry is only a container (`payload_size=0`). A concrete child
`mesh/<n>` has `kind=0`, `children=0`, and its nonzero payload begins with
`"MASCEV04\\0"`; that payload is exactly the child's `payload_size` bytes. The
repository is self-delimiting (`tag, Version{0,2}, type-table, object-count,
RLE class runs, [blob-size,blob]*`), and its parsed length must equal that
**child** payload size.

For `h_house.mllev`, the archive begins at `0x0`; the `mesh` entry begins at
`0x44`, its first child entry `"0"` begins at `0x55`, and repository 0 begins
at `0x5f`. `N=102`. The byte immediately after repository 101 is `0x42709` and
begins the next archive entry named `floors`. The temporary read-only probe
recursively consumes all named entries and reports `unconsumed=0` for all 32
maps; it validates every `mesh/<n>` child name/index, payload length, Storage
block, and child count.

### Corpus report (read-only evidence)

`/tmp/kdr_mllev_outer_probe.py` is deliberately outside the checkout. It emits
one `MAP` line and then **one `SECTION` line for every archive entry** with its
full slash path, entry start/end, payload `[start,end)`, `children` count, and
`unconsumed=0x0`; it also emits a `MESH` line with the declared child count and
the validated Storage-payload range. The exact 32-map run is saved at
`/tmp/kdr_mllev_outer_probe.report`. Its final structural evidence is:

```text
STRUCTURAL-VARIATIONS archive_headers=[((1, 0), 1)] root_shapes=[('root', 1, 0, 2)] entry_kinds=[0, 1] container_child_counts=[1, 2, 3, 4, 5, 6, 7, 9, 10, 11, 12, 14, 15, 16, 17, 18, 19, 20, 21, 24, 25, 28, 29, 30, 31, 33, 34, 36, 39, 40, 44, 46, 47, 49, 50, 51, 52, 54, 55, 58, 59, 61, 63, 66, 68, 69, 70, 72, 73, 76, 79, 81, 82, 84, 85, 87, 91, 92, 98, 100, 102, 103, 104, 107, 108, 110, 111, 114, 117, 128, 131, 133, 135, 148, 151, 158, 159, 160, 168, 179, 187, 193, 198, 211, 213, 216, 218, 222, 225, 238, 265, 273, 274] mesh_child_counts=[3, 28, 34, 40, 47, 52, 55, 58, 66, 68, 70, 81, 82, 102, 110, 111, 131, 133, 158, 159, 193, 216, 218, 225, 265] archive_node_counts=[109, 141, 170, 183, 218, 242, 245, 247, 260, 270, 281, 302, 304, 328, 349, 361, 365, 379, 393, 409, 413, 466, 473, 609, 615, 629, 640, 743, 788]
SUMMARY maps=32 repo_count_min=3 repo_count_max=265 full-archive-unconsumed=0
```

`sub_41EF70` constructs one fresh `istream` over offset zero and calls
`sub_4108D0(v60)` without a preceding stream read. `sub_4108D0` delegates to
`sub_4105F0` → `sub_411C80`, which reads archive `{1,0,1}` at offset `0x0`
before the first name (`root`). Therefore an implementation must initialize the
named-archive reader at the beginning of the document, and use the declared
`mesh/<n>` child-payload boundaries only to enter/leave Storage—never treat
the bytes after the `mesh` subtree as a separate archive beginning.

## Loader stream operations, exact execution order

The following order is the literal call order in `raw/sub_41EF70.c`; callsite
VAs are included so the M2 oracle must not infer a different progress order.
`ld_loadlevelpass` is deliberately reported **after** its pass consumer and
**before** the `.grid` load; `ld_loadlevelobj` is reported before its object
consumer.

| order | callsite(s) / loader operation | stage key (progress callsite) | bounds / M2 action |
|---|---|---|---|
| 1 | open `maps/<level>.mllev` (`sub_4AAE60`), construct bounded `PoL::VFileBuf` + `istream` | `ld_loadlevel` (`0x41F143`) | VFile non-null/nonzero; retain source bytes |
| 2 | load `shaders.sys/effects.shader` | — | shader-loader-owned text stream; M2 base texture only |
| 3 | load `shaders.sys/units.shader` | — | shader-loader-owned text stream; M2 base texture only |
| 4 | resolve the configured level shader with `sub_421F30` (`0x41F2DF`) and pass it to the resource loader (`0x41F2F3`) | — | happens before archive creation |
| 5 | report geometry stage | `ld_loadlevelgeom` (`0x41F364`) | progress only |
| 6 | initialize named archive from stream byte `0x0`: `sub_4108D0` (`0x41F3DE`) | — | header `{1,0,1}`; `mesh` is a zero-payload container and Storage is only in declared `mesh/<n>` child payloads |
| 7 | select `general/basis` (`0x41F43F`, `0x41F458`) and consume it with `sub_418890` (`0x41F4E2`) | — | archive selectors enforce declared tree bounds |
| 8 | build/load `shaders/<level>.shader` (`0x41F523`–`0x41F575`) | — | exact second per-level shader load after basis consumption |
| 9 | `unknown_41F5B0`: indirect level pass consumer (`call [esi+0x2c]`) | — | dynamic slot `+0x2c`; no static callee EA |
| 10 | report pass stage | `ld_loadlevelpass` (`0x41F608`) | occurs after row 9 and before `.grid` |
| 11 | load `models/<level>.grid` through `sub_40E520` (`0x41F6DB`) | — | VFile/extension selection; inactive in M2 |
| 12 | report object stage | `ld_loadlevelobj` (`0x41F829`) | occurs before row 13 |
| 13 | `unknown_41F8A2`: indirect object consumer (`call [eax+0x18]`), then `sub_431620`, `sub_41E3F0` (`0x41F8AE`) | — | dynamic slot `+0x18`; generic archive data remains inactive |
| 14 | report lightmap stage; if `system.video.lightmaps`, select `general/lightmap` and call `sub_41E040` (`0x41FA7A`) | `ld_loadlevellght` (`0x41F916`) | conditional/deferred |
| 15 | report effect stage, then `sub_41E660` (`0x41FB6C`) selects `general/floors/*/effect` and reads 64-byte records | `ld_loadleveleff` (`0x41FAF6`) | iterator bounds (`sub_410CD0` / `sub_410CF0`); deferred |
| 16 | report sound stage, then `sub_41FED0` (`0x41FC38`) selects `general/floors/*/sound` and reads 64-byte records | `ld_loadlevelsound` (`0x41FBC2`) | iterator bounds; deferred |
| 17 | report end stage, then `sub_416DE0` (`0x41FD10`), `sub_418000` (`0x41FD2B`), `sub_41DB40` (`0x41FD32`), `sub_419CE0` (`0x41FD57`) | `ld_loadlevelend` (`0x41FC8E`) | final runtime construction |

### Generic archive sections

The archive is addressed by names, not by inferred English schemas. Confirmed
selector paths in code are `general/basis`, `general/floors`, and
`general/lightmap`. `sub_41E660` additionally requests nested `effect`;
`sub_41FED0` requests nested `sound`. The loader's virtual pass/object
consumers are `unknown_41F5B0` (indirect `+0x2c` slot) and
`unknown_41F8A2` (indirect `+0x18` slot) until their dynamic implementations
are recovered; M2 must preserve their section bytes and validate the archive
framing before leaving them inactive. The `floors` bytes immediately after the
last `mesh/<n>` child prove why a mesh-only reader must return its cursor to
this same archive owner rather than magic-scan for a later archive header.

## `general/basis` — the primary level render geometry (M2.1)

Step 7 of the load order consumes `general/basis` with `sub_418890`. This, not
the `transient/floors/*/basis/mesh` `MASCEV04` repositories, is the stream the
original renders the world from, and it is the **only** place a second (lightmap)
UV set exists. Raw dumps: [`raw/sub_418890.c`](raw/sub_418890.c),
[`raw/sub_40EF70.c`](raw/sub_40EF70.c), [`raw/sub_418330.c`](raw/sub_418330.c),
[`raw/sub_4182C0.c`](raw/sub_4182C0.c), [`raw/sub_419C30.c`](raw/sub_419C30.c),
[`raw/sub_40C280.c`](raw/sub_40C280.c), [`raw/sub_40CBF0.c`](raw/sub_40CBF0.c).

Payload layout of the `root/general/basis/dat` leaf, in `sub_418890`'s read order:

| # | bytes | field |
|---|---|---|
| 1 | 4 | `i32 v`. If `v == -1`, then `u32 major`, `u32 minor`, `u32 name_count` follow; otherwise `name_count = v` and `major = 0`. All 32 shipped maps take the second branch. |
| 2 | var | `name_count` NUL-terminated material/shader names (`sub_418330` fills a pre-sized vector of 12-byte `basic_string`s that `sub_40C280` resized to `name_count`). |
| 3 | 4 | `u32 face_count` (passed to `sub_419C30`, which resizes a vector of **24-byte** elements). |
| 4 | `20 * face_count` | face records. `sub_4182C0` reads **5 dwords (20 bytes)** per face and sets the sixth in-memory dword (`+20`) to `-1`, so the on-disk stride is 20, not 24. |
| 5 | 4 | `u32 vertex_count`. |
| 6 | `44 * vertex_count` | vertices, read by `sub_40EF70` as `12 + 12 + 4 + 8 + 8`. |
| 7 | var | trailer: the `load_helper` structure built at `sub_418890`'s `operator new(0x50)` and its 8 child slots (an octree; `sub_419CF0` per non-null child). Not needed for rendering. |

If `major > 1` the loader reads two explicit 12-byte AABB corners instead of
deriving bounds; otherwise it walks every face's three vertices through
`sub_40CBF0` (an AABB-expand) to compute the level bounds. Since every shipped
map has `major == 0`, the port derives bounds the same way.

### Vertex record (44 bytes)

| offset | size | field |
|---|---|---|
| +0 | 12 | position (3x f32) |
| +12 | 12 | normal (3x f32) |
| +24 | 4 | packed color / scalar (u32) |
| +28 | 8 | **UV0** (2x f32) — base texture UV |
| +36 | 8 | **UV1** (2x f32) — lightmap UV |

### Face record (20 bytes on disk)

| offset | size | field |
|---|---|---|
| +0 | 12 | three `u32` vertex indices |
| +12 | 4 | `u32` small enum, observed range 0..2 across the whole corpus |
| +16 | 4 | `u32` **index into the name table** of field 2 (the face's material/shader) |

### Corpus evidence (all 32 maps, read-only probe)

Decoding every shipped map with the layout above consumes the name/face/vertex
region exactly and leaves only the octree trailer:

* Every face index is inside the vertex table (`bad_idx == 0`), and every
  position is finite, on all 32 maps.
* `max(face[+16]) == name_count - 1` on **every** map — pinning field `+16` as
  the name-table index.
* `max(face[+12]) == 2` on every map.
* **UV1 lies in `[0, 0.998]`** on 31 of 32 maps (`gigamarket` reaches `-1.0`),
  while UV0 ranges far outside `[0,1]` (e.g. `[-740.9, 735.2]` in `hall`,
  `[-425.5, 874.6]` in `suburbia`). Bounded-vs-tiling is the base/lightmap
  signature: **UV1 is the lightmap UV**, UV0 is the tiling base UV.
* Scale, e.g. `h_house`: 66 names, 14530 faces, 20867 vertices, 365904-byte
  trailer; `china_town`: 78 / 23036 / 33500.

### Why the port cannot get the lightmap UV from its current geometry

The M2 renderer builds geometry from `MASCEV04` `[Vis.Shape]` repositories. A
per-shape channel census over the whole corpus (not just totals) shows
**7324 shapes, every one owning exactly one `TexCoord2`** — the channel set is
invariably `Index16 + Position3 + Normal3 + TexCoord2`, one of each. No shape
anywhere carries a second UV set, so `crates/vis_mesh/src/mesh.rs`'s
"last `TexCoord2` wins" collection never discards anything. The lightmap UV
exists only in the 44-byte `general/basis` stream above.

## `general/lightmap` — the baked atlas (M2.1)

`sub_41E040` (call site `0x41FA7A`, stage `ld_loadlevellght`) loads the
`root/general/lightmap/dat` leaf into a level-keyed singleton texture, gated by
`system.video.lightmaps` (default `1`, `sub_4908A0`). Layout is a 16-byte header
`u32 width, u32 height, u32 bpp, u32 size` followed by `size = width*height*bpp/8`
raw bytes. Every shipped map carries one 1024x1024x24bpp RGB atlas: the
`root/general/lightmap/dat` entry measures 3145760 bytes, i.e. 16 header bytes +
`1024*1024*3` payload bytes plus the archive entry's own framing. No lightmap
files exist on disk.

### `gigamarket`'s corrupt `size` field — a heap overflow in the stock engine

31 of the 32 shipped maps carry a fully consistent header
(`1024, 1024, 24, 3145728`, payload `3145744` bytes = 16 + `1024*1024*3`).
**`gigamarket` declares `size = 389021696` (`0x17300000`) where `0x00300000` is
correct** — a single corrupted high byte. Its payload is nevertheless exactly the
right length, and its `width`/`height`/`bpp` are correct.

That matters because of how `sub_41E040` uses the two: it sizes the destination
image from `width`/`height`/`bpp` via `sub_4B4EC0`, then issues
`istream::read(stream, buffer, size)` using the **declared** `size`. On
`gigamarket` the stock engine therefore reads toward 389 MB into a 3 MB
allocation — an unbounded heap overflow, and a concrete candidate for the
project's "crashes without obvious cause".

The port derives the byte count from the dimensions instead and records the bogus
field in `LightmapAtlas::declared_size_mismatch`, so all 32 maps load.

### Remaster authors' source lightmaps (`R4.13/Grid.zip` → `LM.7z`) — not the shipped atlas

The remaster team's archive (`<архив ремастера R4.13>/Grid.zip`, `Grid/LM.7z`, files dated
2019-10) holds 960 BMPs under `LM/<level>/<level>N.bmp` for 29 levels (+ an empty `done`),
plus `<level>.zi` — a plain ZIP of the same BMPs. They are **per-object chart sheets**
(16²..256², 24-bit, unused texels filled pure green `(51,255,51)`), not 1024² atlas pages.

Compared against the port's decoded atlas of every shipped map (2026-10-07,
`examples/dump_lightmap_atlas.rs` + masked template search, 16 variants = 8 rotations/flips
× RGB/BGR, ~20 structured charts per level): **no chart of any level is found in its own
atlas** — masked NCC against the level's own atlas is no higher than against a foreign
level's atlas (`h_house` median 0.88 vs 0.91 for `china_town`'s, `prison` 0.91 vs 0.93,
`science` 0.81 vs 0.85, `china_town` 0.96 vs 0.95), and the masked RGB search finds zero
exact non-flat matches. Chart shapes, packing and lighting differ (e.g. `h_house` sheets
have a grey `(51,49,49)` ambient, the shipped atlas a blue-night `(21,24,40)` one with
coloured lamp pools): the shipped atlases were re-baked later (shipped `.mllev` are
2021–2022). The sheets therefore cannot validate atlas orientation or texel placement, and
no golden test was built from them.

One weak, consistent datum: on `redhot` the sheets' dominant ambient `(61,40,47)` equals
the dominant colour of the port-decoded atlas exactly, in the port's channel order (an
asymmetric colour — a wrong BGR/RGB choice would give `(47,40,61)`). This agrees with the
channel order set by the wine measurement above; nothing in the port was changed.

Blend math comes from the per-level `.shader` (`sub_4B2E00` = the `VShader`
ctor): the lightmap stage is stage type 3 and is dropped when
`system.video.lightmaps == 0`. Across the shipped shader corpus the pattern is
invariant — the base stage is `blendFunc ONE ZERO`, the `map $lightmap` stage is
`blendFunc DST_COLOR SRC_COLOR`. That resolves to
`base*light + light*base = 2*(base*light)`, a **2x overbright multiply**, not
Quake's plain `GL_DST_COLOR GL_ZERO`. No `tcMod`/`tcGen` appears on the lightmap
stage.

## Progress hook ABI

All eight `ld_loadlevel*` keys are constructed in `sub_41EF70` and passed to
the shared `sub_40F1D0` wrapper. Its x86 code loads `[ebp+8]` and `[ebp+12]`,
calls `basic_string::c_str` for both, formats them into a 1024-byte local
buffer, then calls the UI progress receiver `sub_46B880`.

* VA `0x40F1D0`, RVA `0xF1D0`, `__cdecl`.
* arg0: pointer/reference to the stage-key STL string (`ld_loadlevel*`).
* arg1: pointer/reference to the level-name STL string.

`crates/kdgame/oracle/map/LevelLoad.json` is the hook ABI source of truth.

## Coordinate and texture conversion (pinned before GPU work)

`vis_mesh`'s recovered helpers use row-major storage and row vectors; this is
pinned by [`crates/vis_mesh/recon/RECON.md` §6a](../../vis_mesh/recon/RECON.md#6a--matrix-convention--pinned-idalib-dump_matrix_seedstxt--dump_transform_helperstxt):
`p_engine' = [x,y,z,1] * M_engine`; translation is `M[12..14]`. The world is
right-handed, `+Z` up and `+Y` forward (`+X × +Y = +Z`). `h_house` repo 0
provides a numeric check: its horizontal face has positions
`(-0.03072, 5.46027, 1.5)`, `(0.03082, 5.46027, 1.5)`,
`(-0.03057,-0.68962, 1.5)` and normal `(0,0,1)`; its 1.45-unit Z range is the
vertical extent.

For glam's column-vector `Mat4`, use the transpose with **no axis mirror**:
`M_glam = transpose(M_engine)`. Example, engine row matrix
`T(10,20,30)` has last row `[10,20,30,1]`; its glam columns are
`[1,0,0,10] [0,1,0,20] [0,0,1,30] [0,0,0,1]` and it maps
`vec4(1,2,3,1)` to `(11,22,33,1)`, exactly as the engine row form does.
For a normal/direction use w=0 (or inverse-transpose for non-uniform scale):
engine `(0,0,1,0)` under identity becomes the same glam `(0,0,1,0)`.

[`crates/skin_ui/src/tga.rs`](../../skin_ui/src/tga.rs) `decode` tests TGA
descriptor bit 5 and maps `src_row` into top-left canvas rows; the fullscreen
blit in [`crates/skin_ui/src/window.rs`](../../skin_ui/src/window.rs) constant
`SHADER` samples `(0,0)` at top-left (`(1.0 - xy.y) * 0.5`).

**Mesh UVs use a TOP-left V origin — upload `uv_gpu = (u, v_file)` unchanged.**
Neither the CPU packet build nor any shader may flip V.

> ⚠️ Corrected 2026-07-28. This section previously claimed a bottom-left origin
> and prescribed `uv_gpu=(u,1-v_file)`. That was wrong, and it went unnoticed
> through M2 because the port simultaneously rendered the world mirrored on Y
> and Z (the rest-rotation quaternion component-order bug, see above). The two
> errors cancelled on screen. Fixing the world orientation left the V flip
> uncompensated and turned every sign and billboard upside down.

Measured on the shipped corpus, over near-vertical faces (a Z spread above 0.25
world units), counting whether the vertex higher in the world carries the higher
or lower file V:

| map | `general/basis` UV0 | `general/basis` UV1 | MASCEV04 floors | shared props |
|---|---|---|---|---|
| `h_house` | 80 higher / **5135 lower** | 1430 / **4537** | 80 / **5135** | 172 / **1585** |
| `china_town` | 997 / **7068** | 2855 / **5914** | 997 / **7068** | 205 / **3856** |
| `cityhall` | 134 / **4362** | 1297 / **3530** | 134 / **4362** | 332 / **2350** |

Higher in the world consistently means a SMALLER V, i.e. V increases downward,
which is the top-left origin. Every container agrees — level geometry, both of
its UV sets, and the placed props — so a single pass-through rule covers all of
them. `general/basis` UV0 and the MASCEV04 floor `TexCoord2` produce identical
counts, confirming the two containers hold the same UVs as well as the same
geometry.

## Corrections and additions from the 2026-07-30 lighting pass

- **`root/general/lightmap/dat`'s payload is in the engine's native image layout: rows BOTTOM-UP,
  channels BGR** — TGA's own conventions. The section has no header beyond `width/height/bpp/size`,
  so nothing in the pipeline corrects either, unlike ordinary `.tga` textures which go through a
  decoder that does. Evidence in `crates/kdgame/src/level/lightmap.rs`'s module doc: row order from
  a 32-map cross-edge continuity measurement, channel order from the original's rendered highlights
  under wine.
- **The atlas is registered under the fixed name `":lm"`, not the level name** (literal at
  `0x68327C`; both loaders assign it before calling `sub_41E040`, and the multipass renderer
  resolves `$lightmap` by looking that name up — references at `0x4b3619`, `0x4b3beb`). Earlier text
  in this file describing a level-keyed singleton was wrong on the key.
- **`sub_41E040` has two callers**, `sub_41EF70` (level load, `0x41FA7A`) and `sub_420670` (a reload
  of the same section, same `system.video.lightmaps` gate) — both read `general/lightmap`. There is
  no second lightmap payload anywhere: the literal `lightmap` occurs exactly once in the binary, and
  a full recursive walk of all 32 `.mllev` files finds no per-floor or interior variant.
- **`root/transient/real_light` exists and the engine never reads it.** 100-250 records per map
  (`Omni01`, `ambient-street-lamp-02`, ...), each carrying colour, near/far radius, floor, type,
  shadow flag and a 4x3 matrix — the editor's light sources, from which the atlas was baked offline.
  The strings `real_light`, `transient`, `grass_seeds` and `Global Conditions` occur zero times in
  `kdgame.exe` and zero times in all 13 DLLs. Do not implement these as runtime lights.
- **`general/floors/*/object/*` placements share one prefix regardless of record length**: `u32`
  shared-mesh index followed by a 4x4 row-vector world matrix, then a tail of runtime state the port
  ignores. Verified across the corpus: all 3420 placements parse, every index in range, all 3420
  matrices carry an exact `(0, 0, 0, 1)` last column. Trailing-record sizes seen: 112 (the static
  form), then 1732 (290 records), 2128 (54), 3712 (30), 4128 (20) and a long tail.
- **`general/floors/*/effect/*` is a VISIBLE effect placement, not just the blob-shadow light list.**
  Properties are `Effect=<name>`, `floor=<n>`, `name=<id>`, `object=effect`, followed by a 64-byte
  world matrix. `<name>` indexes `Scripts/Effects/3DEffects.txt`, a tab-separated table mapping it to
  an effect class and parameters, e.g.
  `halo_middle -> HaloEffect halo SmallSize=0.13 LargeSize=0.7 NearDist=4.0 FarDist=10.0
  NearColorFactor=1.0 FarColorFactor=0.5`. Classes observed: `HaloEffect`, `SimpleHaloEffect`,
  `BlinkingHaloEffect`. Counts: `h_house` 22 `halo_middle` + `halo_top` + `redlamp` + `small_flame`
  + 2 `firefly`; `china_town` 15 `halo_middle`; `suburbia` 12. The `light(power,dist)` entries in the
  same section are the blob-shadow sources already documented in `LIGHTING-AND-GAMMA.md`.
