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
   by `kdgame.exe` and converted to `MASCEV04` before `vis_mesh` sees them; that conversion lives in
   the kdgame port (`SkinMesh::to_vis_mesh`) and feeds this crate's `Mesh::to_masce` writer
   (`src/masce.rs`). The `SKN2` format note is in `recon/SKN2-FORMAT.md` (header-annotated as
   kdgame's). **Coverage correction, M4:** the claim "no `.masce` ships to gate on" was wrong —
   **3162 real `MASCEV04` repositories ship**, embedded in the 32 `.mllev` maps at
   `root/general/shared/mesh/<n>` (`oracle/DEFERRED-ORACLE.md` §1). `tests/masce_corpus.rs` now
   round-trips all 3162 through the reader and the writer, and the differential oracle traces them
   against the original DLL.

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

9. **Differential-vs-original oracle: LIVE, and it converges 104/104.** (This item used to say
   the oracle was deferred for lack of a `MASCEV04` mesh; see item 5 — 3162 of them ship.) The oracle
   runs the original `vis_mesh.dll` under wine via `LoadLibrary` direct-call
   (`oracle/harness/direct_call/trace_oracle.c` + `run_oracle.sh`) and diffs `traceRay` distances
   against our port on the same bytes and the same rays. Measured on `h_house.mllev`, 104 meshes ×
   200 rays × 2 byte variants (shipped and our writer's): **208/208 pairs identical**, 0 mismatches,
   `max |Δdistance| = 2.27e-5` over the whole corpus, against `DIST_EPS = 1e-4`. The tolerance's
   sources are as predicted (MSVCR110 vs Rust libm in the quaternion→matrix / compose path, f32
   accumulation order in the 4×4 products); it is set at ~4× the measured worst case, not at a round
   number — the earlier `1e-3` was ~32× it and cost real sensitivity (a "scale ×1.001" sabotage
   caught only 28–90 of 122–146 hits per mesh, the rest fitting inside the tolerance).
   Sabotage-checked: a 0.5-unit perturbation makes the diff fail on every mesh. **A run that diffs
   zero meshes now fails**, and every extract/rewrite/trace step is fatal — the runner used to `||
   continue` past each of them and printed `ORACLE OK`, exit 0, for a map path that did not exist.
   Still un-exercised by shipped data: the hit poly-group (0 `[Vis.PolyGroup]` objects ship inside a
   mesh) and the `TraceType` gate (item 11). **Never fabricate a `.masce` golden** (canonical-flow
   rule) — both sides are driven from the same shipped bytes.

10. **Coplanar rays on a zero-thickness piece — RESOLVED; it was our bug, not an ambiguity.**
    Found BY the oracle. 6 of `h_house`'s 104 meshes are a 2-triangle, 6-vertex zero-thickness quad
    (a decal/sprite) whose `z` spans ~`2.17e-7`. For 13 rays lying inside that band travelling along
    `+X` — i.e. *in* the quad's plane — we returned a hit at 1.8–3.3 units (travel *along* the
    plane) where the original returns `-1`.

    This entry used to call the case an ill-conditioned tie in which "neither answer is correct".
    **That was wrong on both counts.** The original answers `miss` deterministically on **67 of 67**
    such rays, and for a ray lying in a triangle's plane `miss` is the geometrically correct answer —
    the intersection is a segment, and a tracer that reports the entry point of a surface it never
    crosses is simply wrong. The real defect was in our guard's **type, not its value**: the
    Möller–Trumbore determinant `det = -d·(e1 × e2)` carries the units of `|d|·|e1|·|e2|`, and we
    compared it against an ABSOLUTE `EPS = 1e-7`. On these rays `|det| ≈ 2.14e-7` — 2.1× above the
    absolute threshold, so the guard never fired — while `|det| / (|d|·|e1|·|e2|) = 5.24e-8`, i.e.
    coplanar to within f32's noise floor. `ray_vs_triangle` now compares against `EPS·|d|·|e1|·|e2|`
    with the same `1e-7` constant. This is a dimensional correction, not a fit: it does **not**
    require the original's own epsilon out of the octree traversal
    (`sub_1000F2E0`/`sub_1000E420`, RECON open question 6), which is still unread, and the same fix
    is what stops a millimetre-scale mesh from being untraceable (unit-tested in `geometry.rs`).
    After it the whole corpus converges 104/104.

    Related, same commit: `ray_vs_triangle`'s **intermediates are computed in f64** and the result
    narrowed to f32. The original is a 32-bit x86 build whose x87 intermediates are 80-bit, so f32-
    only intermediates are a port artifact, not fidelity. Measured: on a ray meeting a triangle at
    ~0.004° the f32 form computed `u+v ≤ 1` and reported a hit on a triangle that is genuinely
    outside (`u+v = 1.000317` in f64, matching the original's miss). Widening removed 8 of the 11
    divergent meshes an incidence-rich ray set had exposed.

11. **The `TraceType` gate reads the MATERIAL's options; shipped data puts them on the SHAPE.**
    RECON §4d decompiled `Piece::getMaterial()->getOptions()`, and `MeshPiece::is_opaque_to`
    reproduces that. The shipped data disagrees with the premise: across all 32 maps, **all 7324
    `[Vis.Material]`s carry an EMPTY `OptionSet`**, while **all 7324 `[Vis.Shape]`s carry a 4-entry
    one** — `physicsopaque` / `visibilityopaque` / `cursoropaque` / `material_type`, as *strings*
    (`"true"` / `"wood"`), not booleans. Consequence for the port today: the gate can never fire on
    shipped data, so every piece is opaque to every ray kind — which is also what the original does,
    since every shipped value is `"true"`. So there is **no observable divergence on shipped data**,
    and the oracle cannot arbitrate it. It matters the moment converted character meshes or modded
    data set one of those options false, and it is the reason `Mesh`/`RawPiece` not modelling the
    shape's `OptionSet` (so `to_masce` cannot round-trip it) is worth revisiting. Recorded rather than
    "fixed" on a guess.

    **Latent consequence, recorded now so it is not rediscovered as a bug later.** The shipped values
    are *strings*, and `MeshPiece::is_opaque_to` collapses **any** non-scalar `OptionValue` to
    `true` (its `Some(_) => true` arm, "present == set"). So the moment this question is decided in
    favour of the SHAPE, `physicsopaque = "false"` will be read as **opaque** — the exact opposite of
    what the data says. There is no counterexample in shipped data (all 7324 are the string
    `"true"`, so the wrong rule and the right one agree), which is precisely why the oracle cannot
    arbitrate it and why it is written down instead. Whoever wires the shape's `OptionSet` through
    must decide the string→bool rule at the same time; reading it as a boolean is not optional
    follow-up work.

    Side observation from the same census, pointing the same way: `material_type` is the string
    `"wood"` on **all 7324** shipped shapes, including glass, metal and concrete ones. A value that
    constant across a whole corpus reads as an exporter default that nothing ever set, not as data —
    another reason not to treat this `OptionSet` as authoritative until something is known to read it.
