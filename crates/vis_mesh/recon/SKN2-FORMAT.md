> ## ⚠️ THIS DOCUMENTS **`kdgame.exe`**'s SKN2 SKIN FORMAT — NOT `vis_mesh.dll`'s
>
> **`vis_mesh.dll` does NOT parse `SKN2`.** It loads meshes as **`MASCEV04` `Storage::Repository`s of
> `[Vis.*]` objects** (its `Mesh(name, istream&)` ctor @ `0x100090d0` calls `Storage::Repository::restore`
> with tag `"MASCEV04"`, then `buildTree`/`initGroups`/`initPieces` — see `RECON.md` §3). That is the SAME
> format `crates/storage` + `crates/vis` already read/write, so the faithful `vis_mesh` mesh loader is
> **pure reuse** of those crates (`crates/vis_mesh/src/mesh.rs::Mesh::from_masce`), NOT a `SKN2` parser.
>
> The shipped `.SKIN` (magic `SKN2`) + `.SKEL` files are **kdgame's** raw formats (0 `.masce` ship; 614
> `.SKIN`; `vis_mesh.dll` has no `SKN2`/`.skin` string; `kdgame.exe` owns `SKN2`/`SKEL`/`.skin`/`.skel`).
> kdgame parses them and converts to `MASCEV04` before feeding `vis_mesh` via `MeshMgr::embedMesh`.
>
> **This note is PRESERVED here** — produced during `vis_mesh` recon — **for the `kdgame` port**,
> where the `.SKIN`/`.SKEL` → `MASCEV04` converter (and the `SKN2`/`SKEL` parsers) live. **Do not
> delete it.** It is deliberately out of scope for the `vis_mesh` crate itself.
>
> **Status, M4 (2026-08-01): the converter now exists.** `kdgame::model::skn2` reads this format,
> `kdgame::model::skin_mesh::SkinMesh::to_vis_mesh` converts a POSED skin into `vis_mesh`'s model, and
> `vis_mesh::mesh::Mesh::to_masce` (`crates/vis_mesh/src/masce.rs`) serializes it. The result is
> accepted by the ORIGINAL `vis_mesh.dll` and traces identically to our port
> (`crates/vis_mesh/oracle/DEFERRED-ORACLE.md` §5). All **540** `SKN2`-magic files convert
> (1 107 pieces, 1 122 778 vertices, 1 679 229 triangles — `crates/kdgame/tests/model_skn2_masce.rs`).
> **Re-measuring the layout below against the whole corpus during that work found NO discrepancy**
> with this document: an independent byte-follower using exactly these offsets consumed all 540
> `SKN2` files and reproduced the vertex total to the unit.
>
> One thing this document does NOT say, and that the conversion had to decide: a `MASCEV04` mesh
> binds each `[Vis.Shape]` to exactly ONE `[Vis.Node]`, but **26.4% of `SKN2` vertices are influenced
> by more than one bone** (245 827 by two, 37 200 by three, 9 452 by four, 3 857 by five, out of
> 1 122 778; 263 of the 540 files contain at least one). A skinned `.SKIN` therefore cannot be
> converted into a `MASCEV04` skeleton at all — the conversion bakes one concrete pose. See
> `SkinMesh::to_vis_mesh`'s doc.

# `SKN2` `.SKIN` on-disk format — PINNED (idalib + byte-validated)

_Pinned from the decompiled reader in **`kdgame.exe`** (image base `0x400000`) and **validated
byte-for-byte**: a Python follower that mirrors the reader consumes **202 / 203** shipped `.SKIN`
files to the **exact EOF** (0 trailing bytes). Every field/offset below is quoted from the
decompile and confirmed against real bytes (`bik14.SKIN`). Nothing here is guessed._

> **⚠️ Deviation from the plan / RECON.md — READ THIS.** The plan assumed `SKN2` is parsed by
> `vis_mesh.dll`'s `Mesh(name, AppFront*, MlObjHandle)` ctor @ `0x10009260`. **It is not.** That ctor
> (and the istream ctor @ `0x100090d0`) build a `Storage::Repository` with magic **`"MASCEV04"`** and
> load **`/meshes/<name>.masce`** — a format that **is not shipped** (`Data_unpacked` has **0**
> `.masce` files, **614** `.SKIN` files). `vis_mesh.dll` contains **no** `SKN2`/`.skin` string at all.
> The `SKN2` magic + the 18 `.skin` path strings live in **`kdgame.exe`**, which owns the real skin
> loader. So `SKN2` is a **kdgame-side** format; `vis_mesh`'s MASCEV04 path is effectively dead code in
> this build. kdgame parses `.SKIN` into its own object and (presumably) feeds `vis_mesh` via
> `MeshMgr::embedMesh`. **The parser is therefore pinned from `kdgame.exe`, not `vis_mesh.dll`.**

## Where it is (kdgame.exe)

The `SKN2` magic is a **4-byte dword constant** at `.rdata` `0x6837D4` (loaded and `strcmp`'d, not
referenced as an IDA string — `DUMP_STRINGS='SKN2'` finds nothing; binary-search `53 4B 4E 32`).

Reader call tree (all `sub_*` are kdgame VAs, image base `0x400000`):

```
sub_43BFEA         dispatcher: strcmp(magic,"SKN2") / strcmp(magic,"SKIN"); new(0x83C) object
  └ sub_455D00     reads u32 version; if (version == 0x8001) { sub_4B2140; sub_455950 } sub_4562D0
      ├ sub_4B2140   reads u32 pieceCount, then loops sub_4B1E80 per piece
      │   └ sub_4B1E80   ★ per-piece geometry: name + vertices(pos/normal/uv) + u16 indices
      ├ sub_455950   ★ skinning: vertex bone-influence buckets + per-vertex bone-name records
      └ sub_4562D0   post-process (builds runtime tables from the loaded data; reads nothing)
```

`sub_4B1E80` is THE geometry reader (`Position3` + `Index16`, exactly what the tracer needs, RECON §3).
`sub_455950` reads the skin weights + the bone-name table (the "node" set). There is a **legacy `"SKIN"`
branch** (`sub_456280`, older format) that `sub_43BFEA` transcodes to `SKN2`; only one shipped file
(`Vehicles/chmo.SKIN`, magic `"Skin "`) uses it — not covered here.

## Byte layout (little-endian throughout)

All multi-byte integers/floats are raw LE (x86). Strings are **`u32 length` + `length` bytes, no NUL**.

```
offset  size            field
------  --------------  ------------------------------------------------------------------
0x00    5               magic = "SKN2\0"  (NUL-terminated; sub_43BFEA fwrites 5 bytes)
0x05    4  u32          payloadSize = fileSize - 9   (bytes after this field; validated)
0x09    4  u32          version     = 0x8001 (=32769). sub_455D00 gates geometry on this.
0x0D    4  u32          pieceCount  (sub_4B2140; 1 for bik14, commonly 2)

--- pieceCount × PIECE (sub_4B1E80), each: --------------------------------------------------
        4  u32          nameLen
        nameLen bytes   name (material/skin name, e.g. "bigratskinn_shad"; no NUL)
        4  u32          vertexCount
        vertexCount × VERTEX (32 bytes each):
             12  f32[3]   position                (Position3 channel → tracer vertices)
             12  f32[3]   normal                  (engine normalizes at load via fsqrt; stored raw)
              8  f32[2]   uv / texcoord           (TexCoord channel; renderer-only)
        4  u32          indexCount
        indexCount × u16 index    (triangle list; indexCount % 3 == 0; every idx < vertexCount)

--- SKINNING section (sub_455950), once, after all pieces: ----------------------------------
       20  u32[5]        bucketCounts   (# verts with 1,2,3,4,5 bone influences; Σ = total verts)
       20  u32[5]        blockB         (aux offset/stride table; not needed to parse)
        4  u32           aux            (sub_455950 v50; not needed to parse)
        for k in 0..5:                  (influence count = k+1)
            bucketCounts[k] × ( 5*(k+1) f32 )   skin-weight block  (5 floats per bone influence)
        4  u32           bindCount      (= total vertex count)
        bindCount × BONE-RECORD (per vertex):
            5 × STRING  boneSlot[5]     (u32 len + bytes; empty string = unused slot)
            4  u32       pad0
            4  u32       pad1
--- EOF (cursor == fileSize exactly) --------------------------------------------------------
```

### Bone / node set
Bone names are 3ds Max **Biped** identifiers: `"Bip01 Head"`, `"Bip01 Spine"`, `"Bip01 L Forearm"`,
… (space-separated, no digits in most). They appear only in the per-vertex `BONE-RECORD` slots. **The
`.SKIN` carries no bone transforms and no explicit parent hierarchy** — those live in a companion
skeleton file (`kdgame` string `"*.skin;*.skel"`). The runtime "nodes" pinned here are therefore the
**distinct bone names** (parent unknown / `None` from the `.SKIN` alone).

### What the file does NOT contain (vs. the plan's assumed layout)
The plan's `skn2.rs` skeleton assumed: `materials[]` → `nodes[]` with `Quaternion`/`Vector3`/`Matrix3`
transforms → `pieces[]` (node_index/material_index) → `poly_groups[]`. The **real** `SKN2` has none of
that shape. Concretely it has **no** node transform block, **no** poly-groups, and **no** separate
material list (each piece's `name` is its material). The Rust types are adapted to the pinned layout:
`RawPiece { name, vertices: Vec<Point3>, normals, uvs, indices: Vec<u16> }` + a distinct `bone_names`
list. See `src/skn2.rs`.

## Validation (proof the format is pinned, not guessed)

`bik14.SKIN` (85 551 bytes): magic `SKN2\0`, payloadSize 85 542 (= size − 9 ✓), version `0x8001`,
**1 piece** `"bigratskinn_shad"`, **820 vertices**, **2610 indices → 870 triangles**, max index
`819 < 820` (in range), bucketCounts `[688,132,0,0,0]` (Σ = 820 ✓), bindCount `820`, **37 distinct
bones**; the follower ends at cursor `0x14E2F` == fileSize (0 trailing).

Across every shipped `.SKIN` (`datavz/…/Skins/{Characters,items,Vehicles}`): **202 / 203 parse to
exact EOF**. The one exception, `Vehicles/chmo.SKIN`, uses the legacy `"Skin "` magic (older format).
`Vehicles/drone.SKIN` has some empty (0-vertex) pieces — valid data; the parser allows empty pieces.
The `Characters` dir (the real-file test's default `KDR_SKINS`) is **30 / 30 clean SKN2**.

> **Corpus correction, M4 (2026-08-01).** The census above covers ONE subtree. Over the whole of
> `Data_unpacked` there are **614** `.SKIN` files and **three** magics, counted twice
> independently (a standalone census and the port's own gate, `tests/model_skn2.rs`):
>
> | magic | files | where |
> |---|---|---|
> | `SKN2\0` | **540** | `datavz` 205, `kdr_animations` 335 |
> | `SKIN\0` | **72** | `kdr_animations/Animations/Skins/**` only |
> | `"Skin "` (legacy text) | **2** | `datavz/…/Vehicles/chmo.SKIN`, `kdr_animations/…/items/reactor_small.SKIN` |
>
> Two things this changes. There are **two** legacy-magic files, not one — `reactor_small.SKIN` is
> outside the subtree the original census walked. And `SKIN\0` is a **distinct third format**, not
> a spelling of `SKN2`: its piece section is byte-identical, but the skinning section diverges, so
> a reader that only checks the first four bytes will parse one into plausible, wrong data. The
> port's reader therefore compares all five magic bytes and rejects both foreign formats through
> one explicit outcome rather than guessing.

_Method: `TARGET=/tmp/kdgame.exe .venv-ida/bin/python tools/ida_dump.py` (Hex-Rays x86 via idalib
9.4) decompiled `sub_43BFEA`/`sub_455D00`/`sub_4B2140`/`sub_4B1E80`/`sub_455950`; a Python byte-follower
mirroring those reads confirmed the layout against all shipped files. Decompiles were scratch
(`/tmp/kdr_skn2_recon/`, not committed); this note is the durable artifact._
