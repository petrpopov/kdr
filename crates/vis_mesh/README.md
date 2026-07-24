# vis_mesh — runtime mesh + ray/OBB tracing (Rust port of `vis_mesh.dll`)

Port of the KDR/ВЗ:ПИ 1.64 engine's `vis_mesh.dll`: the **runtime mesh + geometry-tracing layer** that
consumes the serialized `[Vis.*]` objects (`crates/vis/`) and turns them into a **posable,
ray-traceable** runtime model — `Mesh`/`MeshPiece`/`MeshState`/`MeshStateAnim` + the `MeshMgr`/`AnimMgr`
caches. **NOT a renderer** (the original imports no DDRAW/D3D/GDI): pure math + data. Built on
`crates/vis/` (object model + `mll::algebra` POD types) and `crates/storage/`. Pure safe Rust
(`#![forbid(unsafe_code)]`).

- Recon: `recon/RECON.md` (trace pipeline, matrix/pose pipeline, geometry layouts). `recon/SKN2-FORMAT.md`
  documents **kdgame's** SKN2 skin format (NOT vis_mesh's — vis_mesh loads MASCEV04), preserved for the
  future kdgame port.
- Ledger: `oracle/portmap.json` (114 exports → 8 classes); divergences: `oracle/KNOWN_DIVERGENCES.md`;
  deferred differential oracle: `oracle/DEFERRED-ORACLE.md`.

## Layout
`geometry.rs` Ray3/Obb3 + ray-vs-OBB slab + ray-vs-triangle + 4×4 matrix ops (reuses
`vis::algebra`) · `mesh.rs` the **MASCEV04 mesh loader** (`storage::Repository::restore` via
`vis::register_all`, then buildTree/initGroups/initPieces over the typed `[Vis.*]` objects) → `Mesh`
(nodes/pieces/poly-groups/materials) · `piece.rs` `MeshPiece` (triangles + local OBB + material-gated
trace) · `state.rs` `MeshState` (per-bone world-matrix tree +
`trace_ray`/`trace_ray_typed`/`trace_ray_with_group`) · `anim.rs` `MeshAnim` (a MASCEV04 repo of
`[Vis.AnimTrack]`) + `MeshStateAnim` playback · `mgr.rs` the caches.

## Tests & oracle
`cargo test -p vis_mesh` — **fully hermetic** (geometry/mesh/piece/state/anim/mgr unit tests +
synthetic-`MASCEV04` load/pose/trace round-trips built in-memory with the `vis` crate). No env-gated
real-file tests: no `.masce` ships (the shipped `.SKIN`/`.SKEL` are kdgame's). The differential-vs-
original oracle is **deferred to the kdgame port** (`oracle/DEFERRED-ORACLE.md`) — it needs a
`MASCEV04` mesh from kdgame's `SKN2→MASCEV04` converter to feed both the original DLL and our port. An
optional, non-verifying wine load-spike (`oracle/harness/direct_call/`) has already proved the original
DLL + its deps `LoadLibrary` under wine (de-risking that future transport).

Checker: `python3 tools/check_exports.py <vis_mesh.dll> crates/vis_mesh/oracle/portmap.json`
