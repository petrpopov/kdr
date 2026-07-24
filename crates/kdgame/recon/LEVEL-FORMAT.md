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
`SHADER` samples `(0,0)` at top-left (`(1.0 - xy.y) * 0.5`). Mesh UVs are
authored in the engine's bottom-left convention, therefore upload
`uv_gpu=(u,1-v_file)` once, before wrapping. Example from h_house repo 0: file
`(1.99899995,1.01960456)` becomes `(1.99899995,-0.01960456)`; no later shader
flip is allowed.
