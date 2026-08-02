# vis_mesh — runtime mesh + ray/OBB tracing (Rust port of `vis_mesh.dll`)

Port of the KDR/ВЗ:ПИ 1.64 engine's `vis_mesh.dll`: the **runtime mesh + geometry-tracing layer** that
consumes the serialized `[Vis.*]` objects (`crates/vis/`) and turns them into a **posable,
ray-traceable** runtime model — `Mesh`/`MeshPiece`/`MeshState`/`MeshStateAnim` + the `MeshMgr`/`AnimMgr`
caches. **NOT a renderer** (the original imports no DDRAW/D3D/GDI): pure math + data. Built on
`crates/vis/` (object model + `mll::algebra` POD types) and `crates/storage/`. Pure safe Rust
(`#![forbid(unsafe_code)]`).

- Recon: `recon/RECON.md` (trace pipeline, matrix/pose pipeline, geometry layouts). `recon/SKN2-FORMAT.md`
  documents **kdgame's** SKN2 skin format (NOT vis_mesh's — vis_mesh loads MASCEV04); kdgame's
  `SkinMesh::to_vis_mesh` converts it into this crate's model, and `masce.rs` serializes that back to
  `MASCEV04`.
- Ledger: `oracle/portmap.json` (114 exports → 8 classes); divergences: `oracle/KNOWN_DIVERGENCES.md`;
  the **live** differential oracle: `oracle/DEFERRED-ORACLE.md` (filename kept; the deferral was
  retired in M4).

## Layout
`geometry.rs` Ray3/Obb3 + ray-vs-OBB slab + ray-vs-triangle + 4×4 matrix ops (reuses
`vis::algebra`) · `mesh.rs` the **MASCEV04 mesh loader** (`storage::Repository::restore` via
`vis::register_all`, then buildTree/initGroups/initPieces over the typed `[Vis.*]` objects) → `Mesh`
(nodes/pieces/poly-groups/materials) · `masce.rs` the **MASCEV04 writer** (`Mesh::to_masce`, the inverse of the loader; what the
`SKN2 → MASCEV04` conversion and the oracle emit) · `piece.rs` `MeshPiece` (triangles + local OBB +
material-gated trace) · `state.rs` `MeshState` (per-bone world-matrix tree +
`trace_ray`/`trace_ray_typed`/`trace_ray_with_group`) · `anim.rs` `MeshAnim` (a MASCEV04 repo of
`[Vis.AnimTrack]`) + `MeshStateAnim` playback · `mgr.rs` the caches.

## Tests & oracle
`cargo test -p vis_mesh` — unit tests (geometry/mesh/piece/state/anim/mgr + synthetic-`MASCEV04`
load/pose/trace round-trips built in-memory with the `vis` crate) plus `tests/masce_corpus.rs`, a
**real-data** gate: **3162 shipped `MASCEV04` mesh repositories** (embedded in the 32 `.mllev` maps at
`root/general/shared/mesh/<n>` — they do not ship as `.masce` files, which is why an earlier note
believed none shipped) round-trip through the reader and the writer. It skips cleanly without
`KDR_GAME_DIR`.

The differential-vs-original oracle is **live**: `oracle/harness/direct_call/run_oracle.sh` drives the
ORIGINAL `vis_mesh.dll` under wine (`LoadLibrary` direct-call, no Frida) and diffs `traceRay` against
this port on the same bytes and the same rays. **All 104 of `h_house`'s meshes match exactly**, on
the shipped bytes and on the bytes our writer produces — 208/208 diffed pairs, 0 mismatches,
`max |Δ| = 2.27e-5` against `DIST_EPS = 1e-4`, with no allow-list. The 6 meshes that used to differ
were a real port defect (an absolute epsilon on a dimensional quantity), fixed —
`KNOWN_DIVERGENCES.md` item 10. Details, ABI notes and the `MlResourceMgr` transport gotcha:
`oracle/DEFERRED-ORACLE.md`.

Checker: `python3 tools/check_exports.py <vis_mesh.dll> crates/vis_mesh/oracle/portmap.json`
