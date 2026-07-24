# vis_mesh — known divergences vs the original (documented, intentional)

Functional-reimpl policy: `traceRay`/`traceRayWithGroup` OUTPUTS are reproduced; internal
data-structures and platform artifacts are not. Each entry says what differs, why, and how it is
verified.

1. **Broad-phase OBBs are axis-aligned, not oriented.** The original's whole-mesh + per-piece reject
   boxes are oriented (`base_obb3` with 3 axes); we build axis-aligned enclosing boxes. A looser
   reject box never falsely rejects, and the authoritative stage is ray-vs-triangle in each bone's
   local frame, so the final nearest-hit distance + hit group are **identical** to the original's
   (proven by the correctness argument in the plan's Grounded fact 3a: a ray both boxes accept →
   same per-triangle result; a ray the original rejects → ours accepts but the per-triangle stage then
   finds no hit → same `-1`). The deferred differential oracle will re-confirm it once a `MASCEV04`
   mesh exists. We keep the `emptyFlag`/slab semantics for parity.

2. **Octree replaced by brute-force nearest-hit.** The original lazily builds a `HashTree<Triangle>`
   octree (`MeshPiece::makeOctTree`); we iterate all triangles and keep the nearest hit. The octree is
   a performance accel, not a different result — the nearest hit is the same. A near-exact distance
   TIE between two triangles could in principle resolve to a different poly id under a different
   traversal order; no such tie was observed, and the oracle's group comparison would surface it
   (documented here as the only theoretical tie-break divergence).

3. **Cross-object `Ref`s resolve by restore ordinal.** A `[Vis.*]` object's `Ref` (a
   `Storage::PtrJunction` id — a node's parent, a shape's node/material) is resolved to the referenced
   object's **ordinal in the repository's restore order** (`Mesh::from_repository`). For a real
   `MASCEV04` stream the junction id equals the object's stream position, which our insertion-order
   `Repository` preserves through `store`/`restore` (the scheme `crates/storage`'s KNOWN_DIVERGENCES §3
   anticipates for the vis/vis_mesh schemas). This is an **assumption** about the id↔ordinal identity;
   it is exercised by the synthetic-`MASCEV04` round-trips (which build refs the same way) and will be
   **confirmed on real data by the deferred oracle** (item 9). A null ref (`0xFFFFFFFF`) → no
   parent/material.

4. **Matrix element order + `getTransformationPure` composition are recon-pinned.** The `base_matrix3`
   layout (row- vs column-major) and the bone-compose product order come from idalib decompiles
   (RECON §6 / §6b, Task 3 / Task 9). The reference implementation uses the **row-vector** convention.
   The idalib-pinned bone compose is
   `local = pre_rotate · R(rot) · pre_translate · T(trans) · post_transform` — note the binary applies
   `pre_translate` BEFORE the runtime translation `T`; that **swap** (vs the plan's initially-assumed
   `… · R · T · pre_translate · post_transform`) is the one recon correction, and all five matrices
   participate. A discriminating unit test (`state.rs`, non-commuting `pre_translate` with a
   rotation/scale block) locks this order in so a future regression of the swap is caught. The oracle
   is the end-to-end arbiter (a wrong convention shows as a pose-wide distance divergence).

5. **Mesh/anim loaders are `MASCEV04` reuse, not a byte parser.** `vis_mesh.dll` loads meshes and
   animations as `MASCEV04` `Storage::Repository`s of `[Vis.*]` objects (RECON §3) — the SAME format
   `crates/storage` + `crates/vis` already read/write byte-exact. So the loaders are
   `storage::Repository::restore` + a typed-object walk (`Mesh::from_masce` / `MeshAnim::from_masce`),
   not a bespoke parser. The shipped `.SKIN` (`SKN2`) and `.SKEL` are **kdgame's** raw formats, parsed
   by `kdgame.exe` and converted to `MASCEV04` before `vis_mesh` sees them; **that conversion + the
   `SKN2`/`SKEL` parsers are deferred to the kdgame port**. The `SKN2` format note is preserved in
   `recon/SKN2-FORMAT.md` (header-annotated as kdgame's). Coverage: a synthetic-but-real-format
   `MASCEV04` repo built in-memory with the `vis` crate (no `.masce` ships to gate on).

6. **Renderer seams deferred.** `PieceBuffer` (`MeshPiece::getBuffer`) and `AppFront` are GPU/vertex-
   buffer handles produced for the renderer; they are not part of the tracing contract and are **not**
   in the export table. Out of scope for this port (the `Mesh`/`MeshPiece`/`MeshMgr` ctors that take an
   `AppFront*` in the original become plain constructors here).

7. **`MeshStateAnim::update` leaves the world OBB stale (faithful).** After an anim tick we recompose
   bone matrices (`init_matrices`) but do NOT call `calc_obb` — matching the original (RECON §5d,
   reproduced not fixed). The cached world OBB reflects the last `set_world`/ctor pose. Because our
   world OBB is a permissive superset (item 1) and the per-triangle stage is authoritative, this does
   not change trace outputs for a moving pose. A unit test asserts the bone moves while the OBB stays.

8. **Managers are owned values, not process singletons.** `MeshMgr`/`AnimMgr` are plain owned caches
   (like `storage::Registry` / `mll_fs::system`), with the file-locating behind a `MeshSource` trait
   (wired to `mll_fs::system` in the game). No global state — the original's `MeshMgr::instance()`
   singleton becomes a value you own.

9. **Differential-vs-original oracle DEFERRED to the kdgame port; float tolerance for it.** Tracing the
   original `vis_mesh.dll` needs a `MASCEV04` mesh, and none ship (the shipped `.SKIN` is kdgame's —
   Grounded fact 5). The oracle runs once kdgame's `SKN2→MASCEV04` converter produces a mesh to feed
   BOTH the original DLL and our port (`oracle/DEFERRED-ORACLE.md`; the non-verifying wine load-spike
   in `oracle/harness/direct_call/` already proved the LoadLibrary transport). When it runs it will
   compare distances within a documented `DIST_EPS` (~`1e-3`), sabotage-checked (a 0.5-unit
   perturbation must fail); sources of the tolerance are MSVCR110 `sinf`/`acosf` vs Rust libm in the
   quaternion→matrix / anim compose and f32 accumulation order in the 4×4 products. Hit poly-groups are
   compared exactly. Until then, verification rests on the hermetic unit + synthetic-`MASCEV04`
   load/pose/trace tests (which use tighter tolerances against hand-computed values). **Never fabricate
   a `.masce` golden** (canonical-flow rule).
