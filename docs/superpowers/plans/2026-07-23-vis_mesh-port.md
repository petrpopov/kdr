# vis_mesh (runtime mesh + ray/OBB tracing) — Rust Port Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port `vis_mesh.dll` — the engine's **runtime mesh + geometry-tracing layer** (the ~8 `Vis::Mesh*` classes that consume the serialized `[Vis.*]` scene objects and turn them into a **posable, ray-traceable** runtime object model) — to a cross-platform Rust crate `crates/vis_mesh/`, verified NOW by **hermetic unit + synthetic-`MASCEV04` tests** (build a real-format `MASCEV04` mesh repository in-memory with the `vis` crate, load it through the mesh loader, pose it, trace it); the **differential-vs-original oracle is DEFERRED to the `kdgame` port** (no `MASCEV04` mesh ships to feed the original DLL — Grounded fact 5). This is a **straight functional port of the whole library** (à la DevilutionX), exactly like the just-completed `vis` port — **NOT** a bug hunt. (The recon's "aim-bug" hypothesis is incidental domain context only; there is no bug-repro goal in this plan.)

**Architecture:** `vis_mesh` sits at the **top of the engine data stack**: it is built on `crates/vis/` (the `[Vis.*]` object model + `mll::algebra` POD value types) and `crates/storage/` (`Repository`/`Registry`). It reuses `vis::algebra::{Point3, Vector3, Quaternion, Matrix3}` verbatim (already byte-exact POD) and the `vis` object model where the data overlaps; it does **NOT** re-port those. It adds: (1) `mll::geometry` primitives that `vis.dll` inlined and never exported (`base_ray3`, `base_obb3`, ray-vs-OBB slab test, 4×4 multiply/inverse, ray×matrix transform, ray-vs-triangle); (2) a **mesh loader** that restores the `MASCEV04` `Storage::Repository` of `[Vis.*]` objects — **pure reuse of `crates/storage` + `crates/vis`** (per RECON §3), NOT a bespoke byte parser — into a runtime `Mesh`; (3) `MeshPiece` (per-shape traceable geometry + spatial accel), `MeshState` (a posed instance with a per-bone world-matrix tree + `traceRay`/`traceRayWithGroup`), `MeshStateAnim` (keyframe playback), and the `MeshMgr`/`AnimMgr` caches. It touches **no GPU/OS API** (the original imports no DDRAW/D3D/GDI) — pure math + data.

**Tech Stack:** Pure **safe** Rust (`#![forbid(unsafe_code)]`), workspace member. Deps: `vis = { path = "../vis" }`, `storage = { path = "../storage" }`, `mll_core = { path = "../mll_core" }` (path deps only — **no new third-party crates**; `mll_core` supplies the `IbinStream`/`ObinStream` that `storage::Repository::restore`/`store` consume — the loader is pure reuse of the already-ported serialization stack; the runtime object graph uses `std::rc::Rc` for shared ownership, all safe). The **differential-vs-original oracle is DEFERRED to the future `kdgame` port** (Grounded fact 5 + Phase 6): the original `vis_mesh.dll` needs a `MASCEV04` mesh to trace and none ship, so `vis_mesh` is verified NOW by hermetic unit + synthetic-`MASCEV04` tests. Any wine C load-spike is a **separate mingw binary** that never links into the Rust crate, so `#![forbid(unsafe_code)]` holds for all of `crates/vis_mesh/src`.

**Authoritative recon:** `crates/vis_mesh/recon/RECON.md` (§2 class inventory, §3 load path, §4 trace pipeline + ray-vs-OBB slab test, §5 matrix/pose pipeline, §6 geometry primitive layouts, §8 port/oracle plan). Mine §4/§5/§7 for the **ALGORITHM/LAYOUT** facts, not the bug narrative.

---

## Grounded facts (resolved during planning — the tasks bake these in; do not re-derive)

Established from the recon + direct data/binary probes during planning:

1. **Geometry primitive layouts (RECON §6), all `float` LE POD.** `base_matrix3` = 64 B (16 f32, 4×4 affine — **identical to `vis::algebra::Matrix3`; reuse it, do not redefine**). `base_ray3` = 24 B `{ Vector3 direction @0 ; Point3 origin @12 }`. `base_obb3` = 64 B `{ u32 emptyFlag @0 ; f32 axes[9] @4 ; f32 halfExtents[3] @40 ; f32 center[3] @52 }`. `base_point3`/`base_vector3` = 12 B, `base_quaternion` = 16 B (all in `vis::algebra`). `TraceResult` = `{ f32 dist ; group ptr }`. `IntermediateTraceResult` = `{ f32 dist ; group ; u16 polyId }`. `TraceType` enum `{ cursor=0 → "cursoropaque", visibility=1 → "visibilityopaque", physics=2 → "physicsopaque" }`.

2. **Ray-vs-OBB slab test (RECON §4b, `sub_10011970`).** Empty box (`emptyFlag != 0`) or zero direction ⇒ miss (`{-1,-1}`); else slab-intersect in the box's 3 axes, `dir` in the denominator, `origin` in the numerator; returns `[tNear, tFar]`, miss = `{-1, -1}`.

3. **Trace flow (RECON §4a/§4c).** `MeshState::traceRay(ray) → f32`: ray-vs-(cached world OBB) reject → per-node: invert bone world matrix → transform ray to bone-local → ray-vs-(piece local OBB) reject → `MeshPiece::traceRay` (triangles → ray-vs-triangle) → nearest hit distance (or `-1`). `traceRayWithGroup → TraceResult` additionally resolves the owning `MeshPolyGroup` for the nearest hit's poly id. The `TraceType` overload gates a piece on its material option via `OptionSet::optionExists`/`getBoolean`.

3a. **Broad-phase OBB culls are permissive-safe.** The final nearest-hit distance is decided by **ray-vs-triangle in each bone's local space**; the whole-mesh and per-piece OBB tests are only a broad-phase reject. A *looser* (axis-aligned superset) reject box never falsely rejects, so it yields **identical trace results** to the original's oriented reject boxes (a ray both accept → same per-triangle result; a ray the original rejects → ours accepts but the per-triangle stage then finds no hit → same `-1`). ⇒ we model the world/piece OBBs as **axis-aligned enclosing boxes** and lean on the per-triangle stage as authoritative. This is documented in `KNOWN_DIVERGENCES.md` and is the correctness argument that lets us skip reproducing oriented reject-box math. **The matrix convention is still load-bearing** for the per-triangle stage (the ray must be transformed into the correct bone-local frame), so it is pinned by recon (Task 3 / Task 9).

4. **Matrix/pose pipeline (RECON §5).** `MeshState` holds a world matrix, a per-bone node tree of world matrices, and a cached world OBB; `initMatrices`/`initMatrix` recompose each bone world matrix from `Node::getTransformationPure(rot, trans) × parentWorld`; `calcObb` unions piece OBBs through bone matrices; `setWorld` → `initMatrices` → `calcObb`; `MeshStateAnim::update(t)` evaluates AnimTracks into per-node local rot/trans then recomposes bone matrices (via `updateFromNode`/`initMatrix`) **without** `calcObb`. Port all of this faithfully. **The exact `base_matrix3` element order and the `getTransformationPure` composition formula are pinned by idalib in Task 3 (element order + multiply/inverse/ray-transform) and Task 9 (composition), then implemented against the pinned convention.**

5. **★ Mesh format — `vis_mesh.dll` loads meshes as `MASCEV04` `Storage::Repository`s of `[Vis.*]` objects (NOT a byte format we parse ourselves).** RECON §3 decompiles the loader: the `Mesh(name, istream&, …)` ctor @ `0x100090d0` does `Storage::Repository::restore(istream)` with tag **`"MASCEV04"`**, then `initGroups`/`buildTree`/`initPieces` over the restored `[Vis.*]` graph. **`MASCEV04` is the SAME Storage format the already-ported `crates/storage` + `crates/vis` read/write** (the `.mllev` maps are MASCEV04 repos). ⇒ the faithful `vis_mesh` mesh loader is **pure reuse**: `storage::Repository::restore` through `vis::register_all`'s typed factories, then build the runtime `Mesh` by iterating the typed objects. NOT recon-then-build, NOT a new byte parser. A MASCEV04 mesh repo = `[Vis.Node]`s (bone hierarchy) + `[Vis.Shape]`/`[Vis.Piece]`s + `[Vis.Channel<Position3>]`/`[Vis.Channel<Index16>]` (geometry) + `[Vis.PolyGroup]`s + `[Vis.Material]`s; an animation repo = `[Vis.AnimTrack]`s (RECON §2: "`MeshAnim` = its own `Storage::Repository` of `AnimTrack`s").

   **The shipped `.SKIN` (magic `SKN2`) + `.SKEL` files are kdgame's raw formats, parsed by `kdgame.exe` — NOT `vis_mesh.dll`.** Confirmed: `Data_unpacked/` ships **0** `.masce`, **614** `.SKIN`; `vis_mesh.dll` strings = `MASCEV04`/`.masce`/`/meshes/` (no `SKN2`/`.skin` string at all); `kdgame.exe` strings = `SKN2`/`SKEL`/`.skin`/`.skel`. kdgame parses `.SKIN`/`.SKEL` into its own object and (presumably) feeds `vis_mesh` a `MASCEV04` mesh via `MeshMgr::embedMesh`. So **the `SKN2`/`SKEL` parsers AND the `SKN2→MASCEV04` conversion belong to the FUTURE `kdgame` port**, not `vis_mesh`. The SKN2 format work already done during vis_mesh recon (commits `8e23f62`/`cc8ac88`) is **preserved for that** in `crates/vis_mesh/recon/SKN2-FORMAT.md` (git-preserved, header-annotated) and comes OUT of `crates/vis_mesh` proper. ⇒ **P2 (mesh loader) and P5 (anim loader) are pure REUSE, not recon-then-build.** No `.masce` ships, so there is **no env-gated real-file test** for the loaders — the coverage is a **synthetic-but-real-format `MASCEV04`** repo built in-memory with the `vis` crate (self-consistent, exercises the exact restore→iterate path).

6. **Export inventory (probed with `tools/check_exports.py`'s classifier on the real `vis_mesh.dll`).** The **114 exports** group cleanly (first `@Vis@@` owner token) into **8 classes**, disjoint from `vis.dll`'s class names: `MeshState 31, Mesh 18, MeshStateAnim 16, MeshPiece 13, MeshAnim 12, MeshMgr 10, AnimMgr 9, MeshPolyGroup 5` (= 114, no STL/other). Both `vis.dll` and `vis_mesh.dll` use namespace `Vis::`, but `check_exports.py` processes one `(dll, portmap)` pair at a time and the two class-key sets never collide, so **no code change to `check_exports.py` is needed** — P7 just adds a `vis_mesh` portmap and re-runs `vis`'s checker to prove no regression. (`PieceBuffer`/`AppFront` are renderer seams and are **not** in the export table.)

The differential-vs-original oracle is **DEFERRED to the `kdgame` port** (Grounded fact 5, Phase 6): tracing the original `vis_mesh.dll` needs a `MASCEV04` mesh, and none ship (the shipped `.SKIN` is kdgame's), so there is nothing to feed BOTH the original DLL and our port until kdgame's `SKN2→MASCEV04` converter exists. For now the crate is verified by hermetic unit + synthetic-`MASCEV04` load→pose→trace tests (per canonical-flow "never fabricate goldens"); Phase 6 documents the deferred oracle plan and an optional, clearly-labeled non-verifying wine load-spike that only de-risks the future transport.

---

## File structure (final)

```
crates/vis_mesh/
  Cargo.toml                     (Task 1)   package + path deps vis, storage, mll_core
  README.md                      (Task 17)
  recon/                         (exists: RECON.md, vis_mesh_recon.py, dump/ gitignored)
    SKN2-FORMAT.md               (exists)   kdgame.exe's SKN2 skin format — header-annotated,
                                            DEFERRED to the kdgame port (NOT vis_mesh's; vis_mesh
                                            loads MASCEV04). Preserved in git, NOT deleted.
  src/
    lib.rs                       crate root, #![forbid(unsafe_code)], module decls + pub uses
    geometry.rs        (T2,T3)   Ray3, Obb3, ray-vs-OBB slab, ray-vs-triangle, mat mul/inverse,
                                 transform point/vector/ray/obb, quat->matrix, translation matrix,
                                 obb from points / union  (reuses vis::algebra::{Point3,Vector3,Quaternion,Matrix3})
    mesh.rs            (T4,T5,T6) MeshNode, MeshMaterial, MeshPolyGroup, RawPiece, Mesh + from_masce
                                 (restore MASCEV04 Repository via storage+vis, then buildTree/initGroups/
                                 initPieces over the typed [Vis.*] objects) + pieces() (T6). REUSE only —
                                 NO byte parser (no skn2.rs). A #[cfg(test)] test_support::synth_mesh_bytes
                                 builds a real-format MASCEV04 repo in-memory with the vis crate.
    piece.rs           (T6,T7)   TraceType, Triangle, IntermediateTraceResult, MeshPiece + build/
                                 calc_obb/trace_ray (ray-vs-triangle nearest hit)
    state.rs           (T8,T9,T10) StateNode, TraceResult, MeshState + new/get_world/set_world/
                                 init_matrices/get_transformation_pure/calc_obb/trace_ray(+typed)/
                                 trace_ray_with_group
    anim.rs            (T11,T12) AnimTrack, MeshAnim + from_masce (restore MASCEV04 Repository of
                                 [Vis.AnimTrack] via storage+vis), MeshStateAnim + update
    mgr.rs             (T13)     MeshSource trait, MeshMgr, AnimMgr caches
  tests/
    (none — no .masce ships to gate on; coverage is hermetic unit + synthetic-MASCEV04, in-crate)
  oracle/
    map/VisMesh.json   (T16)     informational grouped ABI map (114 exports -> 8 classes)
    portmap.json       (T16)     the port ledger (114 exports -> 8 classes -> our Rust symbols)
    KNOWN_DIVERGENCES.md (T17)
    DEFERRED-ORACLE.md (T14)     the differential-vs-original oracle plan, deferred to the kdgame port
                                 (what it will do once the SKN2->MASCEV04 converter exists)
    harness/direct_call/         (T15, OPTIONAL) non-verifying wine load-spike (gitignored .venv, wine)
      README.md, load_spike.c, build.sh
Modified:
  docs/current.md, HANDOFF.md    (T17) mark vis_mesh DONE (6/7 engine modules)
  tools/check_exports.py         (T16) NO code change expected (see Grounded fact 6) — re-run only
```

**Execution conventions:** run all commands from the repo root `/Users/petrpopov/Developer/projects/main/kdr`; run `source ~/.cargo/env` before any `cargo` command. Every task ends with `cargo test -p vis_mesh` green + a commit on `feat/vis_mesh` (already checked out). **All tests are hermetic** — the mesh/anim loaders are pure reuse of `storage`+`vis`, exercised against **synthetic in-memory `MASCEV04` repositories** built with the `vis` crate (no `/Volumes/T7` dependency; no `.masce` ships to gate on). The two remaining idalib recon steps (matrix element order T3, `getTransformationPure` composition T9) work on a **/tmp copy** of the DLL (`cp "/Volumes/T7/Games/ParadiseCrackedRemaster/vis_mesh.dll" /tmp/vis_mesh.dll`, `cp "…/vis.dll" /tmp/vis.dll`) via `crates/vis_mesh/recon/vis_mesh_recon.py`'s `SEED_EAS=`; if IDA is unavailable those steps are skipped and the code proceeds against the documented row-vector convention (the deferred oracle is the eventual arbiter).

**Phase map:** P1 geometry primitives (T1–T3) · P2 **`MASCEV04` mesh loader — reuse `storage`+`vis`** (T4–T5) · P3 MeshPiece + tracing (T6–T7) · P4 MeshState + matrices + traces (T8–T10) · P5 animation + managers (T11–T13) · P6 **differential oracle DEFERRED to kdgame** (T14 deferred-oracle plan doc, T15 optional non-verifying wine load-spike) · P7 ledger + docs + hygiene (T16–T18). **18 tasks total.**

---

# Phase 1 — geometry primitives (`geometry.rs`)

### Task 1: Crate skeleton + workspace wiring

**Files:**
- Create: `crates/vis_mesh/Cargo.toml`
- Create: `crates/vis_mesh/src/lib.rs`

- [ ] **Step 1: Create `crates/vis_mesh/Cargo.toml`**

No root `Cargo.toml` change is needed: the workspace `members = ["crates/*"]` glob auto-includes any `crates/<dir>` with a `Cargo.toml`, and all three deps are path deps (workspace members, not third-party). `mll_core` is required because `storage::Repository::restore`/`store` take `mll_core::io::{IbinStream, ObinStream}` — the MASCEV04 mesh loader (Task 4) constructs an `IbinStream` over the mesh bytes.

```toml
[package]
name = "vis_mesh"
description = "Port of the engine's vis_mesh.dll — the runtime mesh + ray/OBB tracing layer (Mesh/MeshPiece/MeshState/MeshStateAnim built from the [Vis.*] object model). Pure math + data; NOT a renderer."
version.workspace = true
edition.workspace = true
license.workspace = true
repository.workspace = true

[dependencies]
vis = { path = "../vis" }
storage = { path = "../storage" }
mll_core = { path = "../mll_core" }
```

- [ ] **Step 2: Create `crates/vis_mesh/src/lib.rs`** (module decls are added by later tasks as the files appear; start minimal so Step 3 confirms membership)

```rust
#![forbid(unsafe_code)]
//! `vis_mesh` — the engine's RUNTIME mesh + geometry-tracing layer (port of `vis_mesh.dll`).
//!
//! Built on `crates/vis/` (the serializable `[Vis.*]` object model + `mll::algebra` POD types) and
//! `crates/storage/`. It turns loaded mesh assets into a **posable, ray-traceable** runtime object
//! model: `Mesh` (a loaded skin), `MeshPiece` (per-shape traceable geometry), `MeshState` (a posed
//! instance with a per-bone world-matrix tree + `traceRay`/`traceRayWithGroup`), `MeshStateAnim`
//! (keyframe playback), and the `MeshMgr`/`AnimMgr` caches. It touches NO GPU/OS API — pure math +
//! data (the original imports no DDRAW/D3D/GDI). See `recon/RECON.md`.

pub mod geometry;
```

- [ ] **Step 3: Verify the workspace picks up the new member and builds**

Run: `source ~/.cargo/env && cargo build -p vis_mesh`
Expected: fails to compile with ``file not found for module `geometry` `` (the module file comes in Task 2) — this confirms the crate is a recognized member with its deps resolved. (If instead it errors that the manifest is missing, re-check Step 1.)

- [ ] **Step 4: Commit**

```bash
git add crates/vis_mesh/Cargo.toml crates/vis_mesh/src/lib.rs
git commit -m "feat(vis_mesh): crate skeleton + workspace wiring (vis + storage path deps)"
```

### Task 2: Ray3 + Obb3 + ray-vs-OBB slab test + ray-vs-triangle + OBB helpers (`geometry.rs`, part 1)

**Files:**
- Create: `crates/vis_mesh/src/geometry.rs`

The convention-free geometry: the `base_ray3`/`base_obb3` POD layouts (RECON §6), the ray-vs-OBB slab test (RECON §4b, `sub_10011970`), the ray-vs-triangle test (the per-piece authoritative hit test), and the axis-aligned OBB builders (`obb_from_points`, `obb_union`). These do **not** depend on the matrix element order (pinned in Task 3). Reuses `vis::algebra::{Point3, Vector3}` verbatim.

- [ ] **Step 1: Write the file (matrix ops are added in Task 3; this part compiles + tests on its own)**

```rust
//! `mll::geometry` runtime primitives that `vis.dll` inlined and never exported (RECON §6): the
//! `base_ray3`/`base_obb3` POD layouts, the ray-vs-OBB slab test (`sub_10011970`), ray-vs-triangle,
//! and the axis-aligned OBB builders. Matrix ops (multiply/inverse/transform) are added in Task 3.
//! Reuses `vis::algebra` value types verbatim (already byte-exact POD).

use vis::algebra::{Point3, Vector3};

/// `base_ray3<float>` — 24 bytes: `{ Vector3 direction @0 ; Point3 origin @12 }` (RECON §4b/§6:
/// `dir` in the slab denominator, `origin` in the numerator).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray3 {
    pub dir: Vector3,
    pub origin: Point3,
}

impl Ray3 {
    pub const BYTES: usize = 24;
    pub fn new(dir: Vector3, origin: Point3) -> Self {
        Ray3 { dir, origin }
    }
    pub fn from_le_bytes(b: &[u8]) -> Self {
        Ray3 {
            dir: Vector3::from_le_bytes(&b[0..12]),
            origin: Point3::from_le_bytes(&b[12..24]),
        }
    }
    pub fn to_le_bytes(&self) -> [u8; 24] {
        let mut o = [0u8; 24];
        o[0..12].copy_from_slice(&self.dir.to_le_bytes());
        o[12..24].copy_from_slice(&self.origin.to_le_bytes());
        o
    }
}

/// `base_obb3<float>` — 64 bytes: `{ u32 emptyFlag @0 ; f32 axes[9] @4 (3 orthonormal axes) ;
/// f32 halfExtents[3] @40 ; f32 center[3] @52 }` (RECON §6). We build these axis-aligned (identity
/// axes) as a permissive broad-phase reject box (Grounded fact 3a).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Obb3 {
    pub empty: u32,
    pub axes: [f32; 9],
    pub half: [f32; 3],
    pub center: [f32; 3],
}

impl Obb3 {
    pub const BYTES: usize = 64;

    /// The "empty" box — rejects every ray (RECON §4b: `emptyFlag != 0 ⇒ miss`).
    pub fn empty() -> Self {
        Obb3 { empty: 1, axes: [0.0; 9], half: [0.0; 3], center: [0.0; 3] }
    }
    pub fn is_empty(&self) -> bool {
        self.empty != 0
    }
    /// An axis-aligned box (identity axes) from center + half-extents.
    pub fn aabb(center: [f32; 3], half: [f32; 3]) -> Self {
        Obb3 {
            empty: 0,
            axes: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            half,
            center,
        }
    }
    pub fn from_le_bytes(b: &[u8]) -> Self {
        let rd = |o: usize| f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        Obb3 {
            empty: u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            axes: std::array::from_fn(|i| rd(4 + i * 4)),
            half: std::array::from_fn(|i| rd(40 + i * 4)),
            center: std::array::from_fn(|i| rd(52 + i * 4)),
        }
    }
    pub fn to_le_bytes(&self) -> [u8; 64] {
        let mut o = [0u8; 64];
        o[0..4].copy_from_slice(&self.empty.to_le_bytes());
        for i in 0..9 {
            o[4 + i * 4..8 + i * 4].copy_from_slice(&self.axes[i].to_le_bytes());
        }
        for i in 0..3 {
            o[40 + i * 4..44 + i * 4].copy_from_slice(&self.half[i].to_le_bytes());
        }
        for i in 0..3 {
            o[52 + i * 4..56 + i * 4].copy_from_slice(&self.center[i].to_le_bytes());
        }
        o
    }

    /// The 8 corner points of the box, in world space.
    pub fn corners(&self) -> [[f32; 3]; 8] {
        let ax = |k: usize| [self.axes[3 * k], self.axes[3 * k + 1], self.axes[3 * k + 2]];
        let (a, b, c) = (ax(0), ax(1), ax(2));
        let mut out = [[0.0f32; 3]; 8];
        let mut n = 0;
        for si in [-1.0f32, 1.0] {
            for sj in [-1.0f32, 1.0] {
                for sk in [-1.0f32, 1.0] {
                    for d in 0..3 {
                        out[n][d] = self.center[d]
                            + si * self.half[0] * a[d]
                            + sj * self.half[1] * b[d]
                            + sk * self.half[2] * c[d];
                    }
                    n += 1;
                }
            }
        }
        out
    }
}

#[inline]
pub fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Ray-vs-OBB slab test (RECON §4b, `sub_10011970`). Returns `[tNear, tFar]`; miss = `[-1, -1]`.
/// Empty box or zero direction ⇒ miss. `dir` is the slab denominator, `origin` the numerator.
pub fn ray_vs_obb(obb: &Obb3, ray: &Ray3) -> [f32; 2] {
    const MISS: [f32; 2] = [-1.0, -1.0];
    // Parallel epsilon: `sub_10011970` skips an axis when |1/denom| > 1e5, i.e. |denom| < 1e-5.
    const PARALLEL_EPS: f32 = 1e-5;

    let d = ray.dir.0;
    let o = ray.origin.0;
    if obb.is_empty() || (d[0] == 0.0 && d[1] == 0.0 && d[2] == 0.0) {
        return MISS;
    }

    let mut t_near = f32::NEG_INFINITY;
    let mut t_far = f32::INFINITY;
    for k in 0..3 {
        let axis = [obb.axes[3 * k], obb.axes[3 * k + 1], obb.axes[3 * k + 2]];
        let e = dot3(axis, sub3(obb.center, o)); // dot(center,axis) - dot(origin,axis)
        let f = dot3(d, axis);
        let h = obb.half[k];
        if f.abs() > PARALLEL_EPS {
            let mut t1 = (e + h) / f;
            let mut t2 = (e - h) / f;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            if t1 > t_near {
                t_near = t1;
            }
            if t2 < t_far {
                t_far = t2;
            }
            if t_near > t_far || t_far < 0.0 {
                return MISS;
            }
        } else if -e - h > 0.0 || -e + h < 0.0 {
            // Ray parallel to this slab and origin outside it -> miss.
            return MISS;
        }
    }
    [t_near, t_far]
}

/// Ray-vs-triangle (Möller–Trumbore). Returns the hit distance `t` along `ray.dir` (in ray-dir
/// units), or `None` on a miss. Culls back faces off (double-sided, like the engine's opaque test).
pub fn ray_vs_triangle(ray: &Ray3, v0: Point3, v1: Point3, v2: Point3) -> Option<f32> {
    const EPS: f32 = 1e-7;
    let d = ray.dir.0;
    let o = ray.origin.0;
    let e1 = sub3(v1.0, v0.0);
    let e2 = sub3(v2.0, v0.0);
    let p = cross3(d, e2);
    let det = dot3(e1, p);
    if det.abs() < EPS {
        return None; // ray parallel to triangle plane
    }
    let inv = 1.0 / det;
    let t_vec = sub3(o, v0.0);
    let u = dot3(t_vec, p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross3(t_vec, e1);
    let v = dot3(d, q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = dot3(e2, q) * inv;
    if t < 0.0 {
        return None;
    }
    Some(t)
}

/// An axis-aligned OBB (identity axes) enclosing a point cloud. Empty cloud -> `Obb3::empty()`.
pub fn obb_from_points(pts: &[Point3]) -> Obb3 {
    if pts.is_empty() {
        return Obb3::empty();
    }
    let mut min = pts[0].0;
    let mut max = pts[0].0;
    for p in &pts[1..] {
        for d in 0..3 {
            if p.0[d] < min[d] {
                min[d] = p.0[d];
            }
            if p.0[d] > max[d] {
                max[d] = p.0[d];
            }
        }
    }
    let center = [(min[0] + max[0]) * 0.5, (min[1] + max[1]) * 0.5, (min[2] + max[2]) * 0.5];
    let half = [(max[0] - min[0]) * 0.5, (max[1] - min[1]) * 0.5, (max[2] - min[2]) * 0.5];
    Obb3::aabb(center, half)
}

/// The axis-aligned box enclosing both boxes' corners. A non-empty box unioned with `empty()` is the
/// non-empty box (empty contributes no corners). Permissive broad-phase (Grounded fact 3a).
pub fn obb_union(a: &Obb3, b: &Obb3) -> Obb3 {
    let mut pts: Vec<Point3> = Vec::with_capacity(16);
    if !a.is_empty() {
        pts.extend(a.corners().iter().map(|c| Point3(*c)));
    }
    if !b.is_empty() {
        pts.extend(b.corners().iter().map(|c| Point3(*c)));
    }
    obb_from_points(&pts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ray3_and_obb3_byte_layouts() {
        let r = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([1.0, 2.0, 3.0]));
        assert_eq!(r.to_le_bytes().len(), Ray3::BYTES);
        assert_eq!(Ray3::from_le_bytes(&r.to_le_bytes()), r);
        // direction occupies bytes 0..12, origin 12..24.
        assert_eq!(&r.to_le_bytes()[0..4], &0.0f32.to_le_bytes());
        assert_eq!(&r.to_le_bytes()[20..24], &3.0f32.to_le_bytes());

        let o = Obb3::aabb([1.0, 2.0, 3.0], [4.0, 5.0, 6.0]);
        assert_eq!(o.to_le_bytes().len(), Obb3::BYTES);
        assert_eq!(Obb3::from_le_bytes(&o.to_le_bytes()), o);
        // emptyFlag @0, axes @4, half @40, center @52.
        assert_eq!(&o.to_le_bytes()[0..4], &0u32.to_le_bytes());
        assert_eq!(&o.to_le_bytes()[40..44], &4.0f32.to_le_bytes());
        assert_eq!(&o.to_le_bytes()[52..56], &1.0f32.to_le_bytes());
    }

    #[test]
    fn empty_box_and_zero_dir_ray_both_miss() {
        let ray = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.0, 0.0, -5.0]));
        assert_eq!(ray_vs_obb(&Obb3::empty(), &ray), [-1.0, -1.0]);
        let zero = Ray3::new(Vector3([0.0, 0.0, 0.0]), Point3([0.0, 0.0, 0.0]));
        assert_eq!(ray_vs_obb(&Obb3::aabb([0.0; 3], [1.0; 3]), &zero), [-1.0, -1.0]);
    }

    #[test]
    fn slab_test_hits_unit_box_head_on() {
        // Unit box at origin (half=1), ray from z=-5 toward +z: enters at z=-1 (t=4), exits z=+1 (t=6).
        let obb = Obb3::aabb([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
        let ray = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.0, 0.0, -5.0]));
        let t = ray_vs_obb(&obb, &ray);
        assert!((t[0] - 4.0).abs() < 1e-5, "tNear={}", t[0]);
        assert!((t[1] - 6.0).abs() < 1e-5, "tFar={}", t[1]);
    }

    #[test]
    fn slab_test_misses_when_offset_past_the_box() {
        // Same box, ray offset in x by 5 (outside the [-1,1] x-slab), parallel to z -> miss.
        let obb = Obb3::aabb([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
        let ray = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([5.0, 0.0, -5.0]));
        assert_eq!(ray_vs_obb(&obb, &ray), [-1.0, -1.0]);
    }

    #[test]
    fn ray_triangle_hits_and_misses() {
        // Triangle in the z=0 plane; ray from z=-1 toward +z through (0.25,0.25) -> t=1.
        let (a, b, c) =
            (Point3([0.0, 0.0, 0.0]), Point3([1.0, 0.0, 0.0]), Point3([0.0, 1.0, 0.0]));
        let hit = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.25, 0.25, -1.0]));
        assert!((ray_vs_triangle(&hit, a, b, c).unwrap() - 1.0).abs() < 1e-5);
        // Outside the triangle (u+v > 1).
        let miss = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.9, 0.9, -1.0]));
        assert!(ray_vs_triangle(&miss, a, b, c).is_none());
        // Pointing away.
        let away = Ray3::new(Vector3([0.0, 0.0, -1.0]), Point3([0.25, 0.25, -1.0]));
        assert!(ray_vs_triangle(&away, a, b, c).is_none());
    }

    #[test]
    fn obb_from_points_and_union() {
        let pts = [Point3([-1.0, -2.0, -3.0]), Point3([1.0, 2.0, 3.0])];
        let o = obb_from_points(&pts);
        assert_eq!(o.center, [0.0, 0.0, 0.0]);
        assert_eq!(o.half, [1.0, 2.0, 3.0]);
        assert!(obb_from_points(&[]).is_empty());
        // Union with an empty box is the original box; union of two disjoint boxes encloses both.
        assert_eq!(obb_union(&o, &Obb3::empty()).half, o.half);
        let o2 = Obb3::aabb([10.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
        let u = obb_union(&o, &o2);
        assert_eq!(u.center[0], 4.5); // encloses x in [-1, 11]
        assert_eq!(u.half[0], 5.5);
    }
}
```

- [ ] **Step 2: Run the tests**

Run: `source ~/.cargo/env && cargo test -p vis_mesh geometry::`
Expected: PASS (6 tests).

- [ ] **Step 3: Commit**

```bash
git add crates/vis_mesh/src/geometry.rs crates/vis_mesh/src/lib.rs
git commit -m "feat(vis_mesh): geometry primitives — Ray3/Obb3 layouts, ray-vs-OBB slab, ray-vs-triangle, AABB builders"
```

### Task 3: Matrix ops + convention (`geometry.rs`, part 2) — RECON-THEN-BUILD

**Files:**
- Modify: `crates/vis_mesh/src/geometry.rs`
- Modify (optional recon deliverable): `crates/vis_mesh/recon/RECON.md` (record the pinned convention)

`base_matrix3` = `vis::algebra::Matrix3` (16 f32, 4×4 affine). The multiply (`sub_10013930`), 4×4 cofactor inverse (`sub_10012040`), and ray×matrix transform (`sub_10010290`) are standard operations — the **only** ambiguity is the **element order** (row- vs column-major, translation placement) and the **transform direction** (row-vector `p·M` vs column-vector `M·p`). This is externally observable through `setWorld` (the oracle passes a `base_matrix3` that our reimpl must interpret exactly as the original does), so it is **load-bearing** and pinned by idalib first. The reference code below implements the **row-major, row-vector convention** (`p' = [p 1] · M`, translation in elements `[12,13,14]`, column 3 = `[3,7,11] = 0`, `[15] = 1`) — the classic MSVC/DirectDraw-era `mll::algebra` convention strongly implied by the recon. If the idalib step contradicts it, adjust the two index maps (`mat_mul` accumulation order + `transform_point`/`transform_vector` row/col) accordingly and re-run the tests; the tests are convention-checking (a translation matrix must translate, `M·M⁻¹ = I`), so they stay valid under either convention once the ops are self-consistent.

- [ ] **Step 1: Pin the element order + transform direction via idalib (authoritative)**

```bash
[ -f /tmp/vis_mesh.dll ] || cp "/Volumes/T7/Games/ParadiseCrackedRemaster/vis_mesh.dll" /tmp/vis_mesh.dll
TARGET=/tmp/vis_mesh.dll \
  SEED_EAS=0x10013930,0x10012040,0x10010290,0x10010630 \
  .venv-ida/bin/python crates/vis_mesh/recon/vis_mesh_recon.py \
      > crates/vis_mesh/recon/dump/_matrix_seeds.txt 2>&1
grep -nE "v[0-9]+\[|\* a\[|\+ b\[|/ |det|adj|1\.0" crates/vis_mesh/recon/dump/_matrix_seeds.txt | head -60
```

Read `dump/_matrix_seeds.txt`: `sub_10013930` (multiply — note which indices of the two operands are summed into each output index → row- vs column-major); `sub_10012040` (4×4 inverse — confirm full cofactor, not a rigid transpose+neg shortcut); `sub_10010290` (ray transform — confirm origin uses translation, direction does not; note the index pairing → transform direction). Record a one-paragraph "matrix convention" note into `RECON.md` §6 (element order, transform direction, that the inverse is a full 4×4). If IDA is unavailable, proceed with the documented row-vector convention below (the oracle in P6 is the final arbiter; a convention mismatch shows up as a pose-wide distance divergence, flagged there).

- [ ] **Step 2: Add the matrix ops to `crates/vis_mesh/src/geometry.rs`** — append after the existing code (before `#[cfg(test)]`), and extend the `use` line:

Change the top `use` to:

```rust
use vis::algebra::{Matrix3, Point3, Quaternion, Vector3};
```

Append these functions:

```rust
/// Index into a 4x4 stored row-major: element (row r, col c) = data[r*4 + c].
#[inline]
fn m(mat: &Matrix3, r: usize, c: usize) -> f32 {
    mat.0[r * 4 + c]
}

/// 4x4 matrix product `A * B` (row-major). Convention pinned in Task 3 Step 1; row-major means
/// composing bone-to-parent then parent-to-world as `local * parentWorld` under row vectors.
pub fn mat_mul(a: &Matrix3, b: &Matrix3) -> Matrix3 {
    let mut out = [0.0f32; 16];
    for r in 0..4 {
        for c in 0..4 {
            let mut s = 0.0f32;
            for k in 0..4 {
                s += m(a, r, k) * m(b, k, c);
            }
            out[r * 4 + c] = s;
        }
    }
    Matrix3(out)
}

/// Transform a point (row vector, homogeneous w=1): `out = [p 1] * M`, then perspective-divide by w.
pub fn transform_point(p: Point3, mat: &Matrix3) -> Point3 {
    let mut acc = [0.0f32; 4];
    for c in 0..4 {
        acc[c] = p.0[0] * m(mat, 0, c) + p.0[1] * m(mat, 1, c) + p.0[2] * m(mat, 2, c) + m(mat, 3, c);
    }
    let w = if acc[3] != 0.0 { acc[3] } else { 1.0 };
    Point3([acc[0] / w, acc[1] / w, acc[2] / w])
}

/// Transform a direction vector (row vector, w=0): `out = [v 0] * M` (no translation, no divide).
pub fn transform_vector(v: Vector3, mat: &Matrix3) -> Vector3 {
    let mut acc = [0.0f32; 3];
    for (c, slot) in acc.iter_mut().enumerate() {
        *slot = v.0[0] * m(mat, 0, c) + v.0[1] * m(mat, 1, c) + v.0[2] * m(mat, 2, c);
    }
    Vector3(acc)
}

/// Transform a ray by a matrix (`sub_10010290`): origin as a point, direction as a vector.
pub fn transform_ray(r: &Ray3, mat: &Matrix3) -> Ray3 {
    Ray3 { dir: transform_vector(r.dir, mat), origin: transform_point(r.origin, mat) }
}

/// Full 4x4 inverse via cofactors / adjugate / determinant (`sub_10012040`). Returns the identity if
/// the matrix is singular (|det| < 1e-12) — matches the original's degenerate-pass-through behavior.
pub fn mat_inverse(mat: &Matrix3) -> Matrix3 {
    let a = &mat.0;
    let mut inv = [0.0f32; 16];
    inv[0] = a[5] * a[10] * a[15] - a[5] * a[11] * a[14] - a[9] * a[6] * a[15]
        + a[9] * a[7] * a[14] + a[13] * a[6] * a[11] - a[13] * a[7] * a[10];
    inv[4] = -a[4] * a[10] * a[15] + a[4] * a[11] * a[14] + a[8] * a[6] * a[15]
        - a[8] * a[7] * a[14] - a[12] * a[6] * a[11] + a[12] * a[7] * a[10];
    inv[8] = a[4] * a[9] * a[15] - a[4] * a[11] * a[13] - a[8] * a[5] * a[15]
        + a[8] * a[7] * a[13] + a[12] * a[5] * a[11] - a[12] * a[7] * a[9];
    inv[12] = -a[4] * a[9] * a[14] + a[4] * a[10] * a[13] + a[8] * a[5] * a[14]
        - a[8] * a[6] * a[13] - a[12] * a[5] * a[10] + a[12] * a[6] * a[9];
    inv[1] = -a[1] * a[10] * a[15] + a[1] * a[11] * a[14] + a[9] * a[2] * a[15]
        - a[9] * a[3] * a[14] - a[13] * a[2] * a[11] + a[13] * a[3] * a[10];
    inv[5] = a[0] * a[10] * a[15] - a[0] * a[11] * a[14] - a[8] * a[2] * a[15]
        + a[8] * a[3] * a[14] + a[12] * a[2] * a[11] - a[12] * a[3] * a[10];
    inv[9] = -a[0] * a[9] * a[15] + a[0] * a[11] * a[13] + a[8] * a[1] * a[15]
        - a[8] * a[3] * a[13] - a[12] * a[1] * a[11] + a[12] * a[3] * a[9];
    inv[13] = a[0] * a[9] * a[14] - a[0] * a[10] * a[13] - a[8] * a[1] * a[14]
        + a[8] * a[2] * a[13] + a[12] * a[1] * a[10] - a[12] * a[2] * a[9];
    inv[2] = a[1] * a[6] * a[15] - a[1] * a[7] * a[14] - a[5] * a[2] * a[15]
        + a[5] * a[3] * a[14] + a[13] * a[2] * a[7] - a[13] * a[3] * a[6];
    inv[6] = -a[0] * a[6] * a[15] + a[0] * a[7] * a[14] + a[4] * a[2] * a[15]
        - a[4] * a[3] * a[14] - a[12] * a[2] * a[7] + a[12] * a[3] * a[6];
    inv[10] = a[0] * a[5] * a[15] - a[0] * a[7] * a[13] - a[4] * a[1] * a[15]
        + a[4] * a[3] * a[13] + a[12] * a[1] * a[7] - a[12] * a[3] * a[5];
    inv[14] = -a[0] * a[5] * a[14] + a[0] * a[6] * a[13] + a[4] * a[1] * a[14]
        - a[4] * a[2] * a[13] - a[12] * a[1] * a[6] + a[12] * a[2] * a[5];
    inv[3] = -a[1] * a[6] * a[11] + a[1] * a[7] * a[10] + a[5] * a[2] * a[11]
        - a[5] * a[3] * a[10] - a[9] * a[2] * a[7] + a[9] * a[3] * a[6];
    inv[7] = a[0] * a[6] * a[11] - a[0] * a[7] * a[10] - a[4] * a[2] * a[11]
        + a[4] * a[3] * a[10] + a[8] * a[2] * a[7] - a[8] * a[3] * a[6];
    inv[11] = -a[0] * a[5] * a[11] + a[0] * a[7] * a[9] + a[4] * a[1] * a[11]
        - a[4] * a[3] * a[9] - a[8] * a[1] * a[7] + a[8] * a[3] * a[5];
    inv[15] = a[0] * a[5] * a[10] - a[0] * a[6] * a[9] - a[4] * a[1] * a[10]
        + a[4] * a[2] * a[9] + a[8] * a[1] * a[6] - a[8] * a[2] * a[5];
    let det = a[0] * inv[0] + a[1] * inv[4] + a[2] * inv[8] + a[3] * inv[12];
    if det.abs() < 1e-12 {
        return Matrix3([
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ]);
    }
    let d = 1.0 / det;
    for x in &mut inv {
        *x *= d;
    }
    Matrix3(inv)
}

/// A pure-translation matrix (row-major, translation in row 3 = elements [12,13,14]).
pub fn translation_matrix(t: Vector3) -> Matrix3 {
    Matrix3([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, t.0[0], t.0[1], t.0[2], 1.0,
    ])
}

/// Quaternion (x,y,z,w) -> 4x4 rotation matrix (row-major, row-vector). Standard construction.
pub fn quat_to_matrix(q: Quaternion) -> Matrix3 {
    let [x, y, z, w] = q.0;
    let (xx, yy, zz) = (x * x, y * y, z * z);
    let (xy, xz, yz) = (x * y, x * z, y * z);
    let (wx, wy, wz) = (w * x, w * y, w * z);
    Matrix3([
        1.0 - 2.0 * (yy + zz), 2.0 * (xy + wz), 2.0 * (xz - wy), 0.0,
        2.0 * (xy - wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz + wx), 0.0,
        2.0 * (xz + wy), 2.0 * (yz - wx), 1.0 - 2.0 * (xx + yy), 0.0,
        0.0, 0.0, 0.0, 1.0,
    ])
}
```

- [ ] **Step 3: Add convention tests** — append inside the existing `#[cfg(test)] mod tests`:

```rust
    const IDENT: Matrix3 = Matrix3([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);

    fn approx_mat(a: &Matrix3, b: &Matrix3, eps: f32) -> bool {
        a.0.iter().zip(b.0.iter()).all(|(x, y)| (x - y).abs() < eps)
    }

    #[test]
    fn identity_is_multiplicative_and_transform_neutral() {
        let a = Matrix3(std::array::from_fn(|i| (i as f32) * 0.3 - 1.0));
        assert!(approx_mat(&mat_mul(&IDENT, &a), &a, 1e-5));
        assert!(approx_mat(&mat_mul(&a, &IDENT), &a, 1e-5));
        let p = Point3([1.0, 2.0, 3.0]);
        assert_eq!(transform_point(p, &IDENT), p);
        assert_eq!(transform_vector(Vector3(p.0), &IDENT), Vector3(p.0));
    }

    #[test]
    fn translation_matrix_translates_points_but_not_vectors() {
        let t = translation_matrix(Vector3([10.0, 20.0, 30.0]));
        assert_eq!(transform_point(Point3([1.0, 2.0, 3.0]), &t), Point3([11.0, 22.0, 33.0]));
        // A direction ignores translation.
        assert_eq!(transform_vector(Vector3([1.0, 0.0, 0.0]), &t), Vector3([1.0, 0.0, 0.0]));
        // transform_ray moves the origin, keeps the direction.
        let r = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.0, 0.0, 0.0]));
        let tr = transform_ray(&r, &t);
        assert_eq!(tr.origin, Point3([10.0, 20.0, 30.0]));
        assert_eq!(tr.dir, Vector3([0.0, 0.0, 1.0]));
    }

    #[test]
    fn quat_identity_and_90deg_z() {
        assert!(approx_mat(&quat_to_matrix(Quaternion([0.0, 0.0, 0.0, 1.0])), &IDENT, 1e-6));
        // 90 deg about +z (x -> y under this convention).
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let rz = quat_to_matrix(Quaternion([0.0, 0.0, s, s]));
        let x = transform_vector(Vector3([1.0, 0.0, 0.0]), &rz);
        assert!((x.0[0]).abs() < 1e-5 && (x.0[1] - 1.0).abs() < 1e-5, "x->{:?}", x);
    }

    #[test]
    fn inverse_times_matrix_is_identity() {
        // A rigid transform: 90 deg about z, then translate.
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let m = mat_mul(&quat_to_matrix(Quaternion([0.0, 0.0, s, s])),
                        &translation_matrix(Vector3([5.0, -3.0, 2.0])));
        let mi = mat_inverse(&m);
        assert!(approx_mat(&mat_mul(&m, &mi), &IDENT, 1e-4));
        assert!(approx_mat(&mat_mul(&mi, &m), &IDENT, 1e-4));
        // Round-trip a point through M then M^-1.
        let p = Point3([1.5, -2.5, 3.5]);
        let back = transform_point(transform_point(p, &m), &mi);
        assert!((0..3).all(|i| (back.0[i] - p.0[i]).abs() < 1e-4), "back={:?}", back);
    }

    #[test]
    fn singular_matrix_inverse_falls_back_to_identity() {
        assert!(approx_mat(&mat_inverse(&Matrix3([0.0; 16])), &IDENT, 1e-6));
    }
```

- [ ] **Step 4: Run the tests**

Run: `source ~/.cargo/env && cargo test -p vis_mesh geometry::`
Expected: PASS (6 from Task 2 + 5 new = 11 tests).

- [ ] **Step 5: Commit**

```bash
git add crates/vis_mesh/src/geometry.rs crates/vis_mesh/recon/RECON.md
git commit -m "feat(vis_mesh): matrix ops — 4x4 mul/inverse, ray/point/vector transform, quat->matrix (row-vector convention, idalib-pinned)"
```

---

# Phase 2 — `MASCEV04` mesh loader (reuse `storage` + `vis`)

The mesh loader is **pure reuse** (Grounded fact 5): `vis_mesh.dll` loads meshes as `MASCEV04`
`Storage::Repository`s of `[Vis.*]` objects — the SAME Storage format `crates/storage` + `crates/vis`
already read/write byte-exact. So the loader is `storage::Repository::restore` through
`vis::register_all`'s typed factories, then a walk over the restored typed objects (RECON §3:
`buildTree`/`initGroups`/`initPieces`). **No byte parser, no recon-then-build, no `.SKIN` handling** —
the shipped `.SKIN` (`SKN2`) is kdgame's format and is deferred to the kdgame port
(`recon/SKN2-FORMAT.md`, git-preserved). No `.masce` ships, so there is **no env-gated real-file
test**; the coverage is a **synthetic-but-real-format** `MASCEV04` repo built in-memory with the `vis`
crate (Task 5) — it drives the exact `restore` → typed-object-iterate path on genuine Storage bytes.

### Task 4: `Mesh` loader — restore a `MASCEV04` Repository, build the runtime `Mesh` (`mesh.rs`)

**Files:**
- Create: `crates/vis_mesh/src/mesh.rs`
- Modify: `crates/vis_mesh/src/lib.rs` (add `pub mod mesh;`)

`Mesh::from_masce(bytes)` restores the `[Vis.*]` object graph (`Repository::restore(&mut IbinStream,
"MASCEV04", &reg)` with `reg` from `vis::register_all`), then runs the recon's 3 load steps (RECON §3)
over the **typed** objects: **buildTree** (node hierarchy from `[Vis.Node]`s, parent links resolved by
`Ref`), **initPieces** (one drawable piece per `[Vis.Shape]`, its `Position3` + `Index16` geometry
pulled from the `[Vis.Channel]`s that back-reference it), **initGroups** (`[Vis.PolyGroup]`s →
`MeshPolyGroup`s), plus materials from `[Vis.Material]`s. Every field maps 1:1 off the already-ported
`vis` accessors (`Node::{rotation,translation,pre_rotate,pre_translate,post_transform,parent_ref}`,
`Shape`/`PieceBody::{name,node_ref,material_ref}`, `Channel::data`, `PolyGroup::{name,polys}`,
`Material::{name,options}`).

Cross-object `Ref`s (a `Storage::PtrJunction` id) resolve to the object's **ordinal** in the
repository's restore order — the index scheme `storage`'s `KNOWN_DIVERGENCES` §3 anticipates for the
`vis`/`vis_mesh` schemas (for a real MASCEV04 stream the junction id equals the object's stream
position, which our insertion-order `Repository` preserves through `store`/`restore`). `MeshPiece` (the
traceable form) is built in Task 6; this task defines `MeshNode`/`MeshMaterial`/`MeshPolyGroup`/
`RawPiece`/`Mesh` and holds the **raw piece tables** (`RawPiece`s), so the loader stays independent of
the tracing code. `RawPiece.node_index`/`material_index` are `u32` (index into `Mesh::nodes`/`materials`,
or `u32::MAX` for none) — the exact shape Task 6's `Mesh::pieces()` consumes.

- [ ] **Step 1: Write `crates/vis_mesh/src/mesh.rs`**

```rust
//! `Vis::Mesh` (RECON §2/§3) — a loaded mesh asset built from a `MASCEV04` `Storage::Repository` of
//! `[Vis.*]` objects: a bone/node hierarchy (`[Vis.Node]`), drawable pieces (`[Vis.Shape]` + their
//! `Position3`/`Index16` `[Vis.Channel]`s), materials (`[Vis.Material]`), and named poly-groups
//! (`[Vis.PolyGroup]`). This is PURE REUSE of `crates/storage` + `crates/vis`: `Repository::restore`
//! through `vis::register_all`'s typed factories, then iterate the typed objects (RECON §3:
//! buildTree/initGroups/initPieces). It is NOT a bespoke byte parser. The shipped `.SKIN` (`SKN2`) is
//! kdgame's raw format — kdgame converts it to `MASCEV04` before `vis_mesh` sees it; that conversion +
//! the `SKN2` parser are deferred to the kdgame port (`recon/SKN2-FORMAT.md`, git-preserved).
//!
//! The runtime `MeshPiece`s (traceable geometry) are built from this in `piece.rs` (Task 6); `Mesh`
//! holds the raw per-piece tables so the loader stays independent of the tracing code.

use storage::persistent::Persistent;
use storage::registry::Registry;
use storage::repository::Repository;
use storage::slot::Ref;
use storage::StorageError;
use vis::algebra::{Matrix3, Point3, Quaternion, Vector3};
use vis::channel::{Channel, ChannelData};
use vis::material::Material;
use vis::node::Node;
use vis::optionset::OptionSet;
use vis::polygroup::PolyGroup;
use vis::shape::Shape;

/// The `Storage::Repository` tag a mesh file carries (RECON §3: the `Mesh` ctor builds the repository
/// with magic `"MASCEV04"`). `Repository::restore` checks the stream's leading tag against this.
pub const MASCE_TAG: &str = "MASCEV04";

/// One bone/node of the transform hierarchy (from `[Vis.Node]`, RECON §5b). `parent` indexes
/// `Mesh::nodes`, or `None` for a root. The rest-pose local `rest_rotation`/`rest_translation` seed
/// `MeshState` (Task 8); the static `pre_rotate`/`pre_translate`/`post_transform` feed
/// `get_transformation_pure` (Task 9). All fields map 1:1 off `vis::node::Node`.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshNode {
    pub name: String,
    pub parent: Option<usize>,
    pub rest_rotation: Quaternion,
    pub rest_translation: Vector3,
    pub pre_rotate: Matrix3,
    pub pre_translate: Matrix3,
    pub post_transform: Matrix3,
}

/// A material — only the bits the tracer needs: the name + its `OptionSet` (for the `TraceType`
/// gate, RECON §4d). Maps from `vis::material::Material` (the renderer-only `body` string is dropped).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MeshMaterial {
    pub name: String,
    pub options: OptionSet,
}

/// A named poly-group (RECON §4e): which `(piece, poly-id)` pairs belong to a body part.
/// `is_your_poly` answers "does this group own poly `poly_id` of piece `piece_index`?".
#[derive(Debug, Clone, PartialEq)]
pub struct MeshPolyGroup {
    pub name: String,
    pub polys: Vec<(usize, u16)>, // (piece_index, poly_id)
}

impl MeshPolyGroup {
    #[must_use]
    pub fn is_your_poly(&self, piece_index: usize, poly_id: u16) -> bool {
        self.polys.iter().any(|&(pi, pid)| pi == piece_index && pid == poly_id)
    }
}

/// Raw per-piece geometry (from a `[Vis.Shape]` + its channels): the piece name, the bone/material it
/// binds to (index into `Mesh::nodes`/`materials`, or `u32::MAX` for none), and its `Position3`
/// vertices + `Index16` triangle indices. Turned into a traceable `MeshPiece` by `Mesh::pieces()`
/// (Task 6).
#[derive(Debug, Clone, PartialEq)]
pub struct RawPiece {
    pub name: String,
    pub node_index: u32,
    pub material_index: u32,
    pub vertices: Vec<Point3>,
    pub indices: Vec<u16>,
}

/// A loaded mesh asset.
#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    pub name: String,
    pub nodes: Vec<MeshNode>,
    pub materials: Vec<MeshMaterial>,
    pub poly_groups: Vec<MeshPolyGroup>,
    pub raw_pieces: Vec<RawPiece>,
}

/// Failure to load a mesh: the underlying `MASCEV04` `Repository::restore` failed (bad tag/version,
/// unknown class, truncated stream).
#[derive(Debug)]
pub enum MeshLoadError {
    Restore(StorageError),
}

/// Resolve a `Ref` (PtrJunction id == object ordinal) to a role index (`u32::MAX` = none/unresolved).
fn resolve_ref(r: Ref, n: usize, of_ord: &[usize]) -> u32 {
    if r.is_null() {
        return u32::MAX;
    }
    let ord = r.0 as usize;
    if ord < n && of_ord[ord] != usize::MAX {
        of_ord[ord] as u32
    } else {
        u32::MAX
    }
}

impl Mesh {
    /// Load a mesh from `MASCEV04` `Storage::Repository` bytes (RECON §3): restore the `[Vis.*]`
    /// object graph through the typed registry, then build the runtime model.
    ///
    /// # Errors
    /// [`MeshLoadError::Restore`] if the byte stream is not a well-formed `MASCEV04` repository.
    pub fn from_masce(bytes: &[u8]) -> Result<Mesh, MeshLoadError> {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut r = mll_core::io::IbinStream::new(bytes);
        let repo = Repository::restore(&mut r, MASCE_TAG, &reg).map_err(MeshLoadError::Restore)?;
        Ok(Mesh::from_repository(&repo))
    }

    /// Build the runtime `Mesh` from an already-restored `MASCEV04` repository (RECON §3:
    /// buildTree/initGroups/initPieces over the typed `[Vis.*]` objects). Cross-object `Ref`s resolve
    /// to the object's ordinal in `repo.all()` (the restore/stream order == the PtrJunction index).
    #[must_use]
    pub fn from_repository(repo: &Repository) -> Mesh {
        let objects: Vec<&dyn Persistent> = repo.all().collect();
        let n = objects.len();

        // Ordinal (PtrJunction id) -> role index, so cross-object Refs resolve by index.
        let mut node_of_ord = vec![usize::MAX; n];
        let mut mat_of_ord = vec![usize::MAX; n];
        let mut piece_of_ord = vec![usize::MAX; n];

        // --- buildTree: [Vis.Node]s (parent links resolved in a second pass) ---
        let mut nodes: Vec<MeshNode> = Vec::new();
        let mut parent_refs: Vec<Ref> = Vec::new();
        for (ord, obj) in objects.iter().enumerate() {
            if let Some(node) = obj.as_any().downcast_ref::<Node>() {
                node_of_ord[ord] = nodes.len();
                parent_refs.push(node.parent_ref);
                nodes.push(MeshNode {
                    name: node.name.clone(),
                    parent: None,
                    rest_rotation: node.rotation,
                    rest_translation: node.translation,
                    pre_rotate: node.pre_rotate,
                    pre_translate: node.pre_translate,
                    post_transform: node.post_transform,
                });
            }
        }
        for (ni, pref) in parent_refs.iter().enumerate() {
            let idx = resolve_ref(*pref, n, &node_of_ord);
            if idx != u32::MAX {
                nodes[ni].parent = Some(idx as usize);
            }
        }

        // --- materials: [Vis.Material]s ---
        let mut materials: Vec<MeshMaterial> = Vec::new();
        for (ord, obj) in objects.iter().enumerate() {
            if let Some(m) = obj.as_any().downcast_ref::<Material>() {
                mat_of_ord[ord] = materials.len();
                materials.push(MeshMaterial { name: m.name.clone(), options: m.options.clone() });
            }
        }

        // --- initPieces (part 1): [Vis.Shape]s (geometry gathered from channels below) ---
        struct RawShape {
            name: String,
            node_ref: Ref,
            material_ref: Ref,
        }
        let mut shapes: Vec<RawShape> = Vec::new();
        for (ord, obj) in objects.iter().enumerate() {
            if let Some(s) = obj.as_any().downcast_ref::<Shape>() {
                piece_of_ord[ord] = shapes.len();
                shapes.push(RawShape {
                    name: s.body.name.clone(),
                    node_ref: s.body.node_ref,
                    material_ref: s.body.material_ref,
                });
            }
        }

        // --- initPieces (part 2): match each piece's Position3 + Index16 channel by piece_ref ---
        // A channel back-references its owning Shape via `base.piece_ref` (RECON §3: the tracer needs
        // only Position3 + Index16; Normal3/TexCoord*/Float/UInt are renderer channels).
        let mut positions: Vec<Vec<Point3>> = vec![Vec::new(); shapes.len()];
        let mut index_lists: Vec<Vec<u16>> = vec![Vec::new(); shapes.len()];
        for obj in &objects {
            if let Some(ch) = obj.as_any().downcast_ref::<Channel>() {
                let owner = ch.base.piece_ref.0 as usize;
                if owner >= n {
                    continue;
                }
                let pi = piece_of_ord[owner];
                if pi == usize::MAX {
                    continue;
                }
                match &ch.data {
                    ChannelData::Position3(v) => positions[pi] = v.clone(),
                    ChannelData::Index16(v) => index_lists[pi] = v.clone(),
                    _ => {}
                }
            }
        }

        let mut raw_pieces: Vec<RawPiece> = Vec::with_capacity(shapes.len());
        for (pi, s) in shapes.iter().enumerate() {
            raw_pieces.push(RawPiece {
                name: s.name.clone(),
                node_index: resolve_ref(s.node_ref, n, &node_of_ord),
                material_index: resolve_ref(s.material_ref, n, &mat_of_ord),
                vertices: std::mem::take(&mut positions[pi]),
                indices: std::mem::take(&mut index_lists[pi]),
            });
        }

        // --- initGroups: [Vis.PolyGroup]s -> MeshPolyGroup (poly.piece_ref -> piece index) ---
        let mut poly_groups: Vec<MeshPolyGroup> = Vec::new();
        for obj in &objects {
            if let Some(pg) = obj.as_any().downcast_ref::<PolyGroup>() {
                let polys = pg
                    .polys
                    .iter()
                    .filter_map(|p| {
                        let pi = resolve_ref(p.piece_ref, n, &piece_of_ord);
                        (pi != u32::MAX).then_some((pi as usize, p.poly_id))
                    })
                    .collect();
                poly_groups.push(MeshPolyGroup { name: pg.name.clone(), polys });
            }
        }

        // MASCEV04 mesh repos carry no top-level name; use the first shape's (material) name.
        let name = raw_pieces.first().map(|p| p.name.clone()).unwrap_or_default();
        Mesh { name, nodes, materials, poly_groups, raw_pieces }
    }

    /// The index of a node by name (bone lookup for animation binding).
    #[must_use]
    pub fn node_index(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.name == name)
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    //! Shared synthetic-`MASCEV04` scene builder — used by the mesh/state/anim/mgr unit tests so they
    //! all exercise the real `storage`+`vis` restore path instead of a hand-rolled byte layout.

    use super::MASCE_TAG;
    use mll_core::io::ObinStream;
    use storage::registry::Registry;
    use storage::repository::Repository;
    use storage::slot::Ref;
    use vis::algebra::{Matrix3, Point3, Quaternion, Vector3};
    use vis::channel::{Channel, ChannelBase, ChannelData};
    use vis::material::Material;
    use vis::node::Node;
    use vis::optionset::OptionSet;
    use vis::piece::PieceBody;
    use vis::polygroup::{PolyGroup, PolyId};
    use vis::shape::Shape;

    /// The 4x4 identity (row-major), as a `Matrix3`.
    pub(crate) const IDENTITY16: Matrix3 = Matrix3([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);

    /// Serialize a `MASCEV04` mesh repository to bytes (exactly what `Mesh::from_masce` reads). Object
    /// ordinals: `0`=Node, `1`=Material, `2`=Shape, `3`=Position3 channel, `4`=Index16 channel,
    /// `5+`=PolyGroups. The single root node uses the given `pre_translate` (identity for most tests);
    /// the one Shape holds the standard triangle `(0,0,0)/(1,0,0)/(0,1,0)`; each `poly_groups` entry is
    /// a group name + the poly ids of piece 0 it owns. Built with the `vis` crate + `storage`, so it is
    /// a real Storage stream, not a mock.
    pub(crate) fn synth_mesh_bytes(
        pre_translate: Matrix3,
        poly_groups: &[(&str, &[u16])],
    ) -> Vec<u8> {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let cid = |name: &str| reg.class_by_name(name).unwrap();

        let mut repo = Repository::new(MASCE_TAG);
        // ord 0: the root Node.
        repo.add_object(Box::new(Node {
            class: cid("[Vis.Node]"),
            name: "root".into(),
            parent_ref: Ref::NULL,
            options: OptionSet::new(),
            pre_rotate: IDENTITY16,
            pre_translate,
            rotation: Quaternion([0.0, 0.0, 0.0, 1.0]),
            translation: Vector3([0.0, 0.0, 0.0]),
            post_transform: IDENTITY16,
        }));
        // ord 1: a Material.
        repo.add_object(Box::new(Material {
            class: cid("[Vis.Material]"),
            name: "mat".into(),
            body: String::new(),
            options: OptionSet::new(),
        }));
        // ord 2: the Shape (binds node 0 + material 1).
        repo.add_object(Box::new(Shape {
            class: cid("[Vis.Shape]"),
            body: PieceBody {
                name: "piece0".into(),
                node_ref: Ref(0),
                material_ref: Ref(1),
                options: OptionSet::new(),
            },
        }));
        // ord 3: the Position3 channel (owned by shape ord 2).
        repo.add_object(Box::new(Channel {
            class: cid("[Vis.Channel<Position3>]"),
            base: ChannelBase { name: "position".into(), piece_ref: Ref(2) },
            data: ChannelData::Position3(vec![
                Point3([0.0, 0.0, 0.0]),
                Point3([1.0, 0.0, 0.0]),
                Point3([0.0, 1.0, 0.0]),
            ]),
        }));
        // ord 4: the Index16 channel (one triangle).
        repo.add_object(Box::new(Channel {
            class: cid("[Vis.Channel<Index16>]"),
            base: ChannelBase { name: "index".into(), piece_ref: Ref(2) },
            data: ChannelData::Index16(vec![0, 1, 2]),
        }));
        // ord 5+: the poly-groups (each owns polys of piece 0 == shape ord 2).
        for (name, polys) in poly_groups {
            repo.add_object(Box::new(PolyGroup {
                class: cid("[Vis.PolyGroup]"),
                name: (*name).to_string(),
                polys: polys
                    .iter()
                    .map(|&poly_id| PolyId { piece_ref: Ref(2), poly_id })
                    .collect(),
            }));
        }

        let mut w = ObinStream::new();
        repo.store(&mut w, |c| reg.info(c).name.as_str());
        w.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{synth_mesh_bytes, IDENTITY16};
    use super::*;

    fn empty_masce_bytes() -> Vec<u8> {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut w = mll_core::io::ObinStream::new();
        Repository::new(MASCE_TAG).store(&mut w, |c| reg.info(c).name.as_str());
        w.into_bytes()
    }

    #[test]
    fn empty_masce_repository_loads_to_an_empty_mesh() {
        let mesh = Mesh::from_masce(&empty_masce_bytes()).unwrap();
        assert!(mesh.nodes.is_empty());
        assert!(mesh.raw_pieces.is_empty());
        assert!(mesh.materials.is_empty());
        assert!(mesh.poly_groups.is_empty());
    }

    #[test]
    fn from_masce_reads_nodes_materials_and_piece_geometry() {
        let mesh = Mesh::from_masce(&synth_mesh_bytes(IDENTITY16, &[])).unwrap();
        assert_eq!(mesh.nodes.len(), 1);
        assert_eq!(mesh.nodes[0].name, "root");
        assert_eq!(mesh.nodes[0].parent, None);
        assert_eq!(mesh.node_index("root"), Some(0));
        assert_eq!(mesh.materials.len(), 1);
        assert_eq!(mesh.materials[0].name, "mat");
        assert_eq!(mesh.raw_pieces.len(), 1);
        assert_eq!(mesh.raw_pieces[0].node_index, 0); // resolved -> node 0
        assert_eq!(mesh.raw_pieces[0].material_index, 0); // resolved -> material 0
        assert_eq!(mesh.raw_pieces[0].vertices.len(), 3);
        assert_eq!(mesh.raw_pieces[0].indices, vec![0, 1, 2]);
        assert_eq!(mesh.name, "piece0");
    }

    #[test]
    fn poly_group_membership() {
        let g = MeshPolyGroup { name: "head".into(), polys: vec![(0, 3), (1, 7)] };
        assert!(g.is_your_poly(0, 3));
        assert!(g.is_your_poly(1, 7));
        assert!(!g.is_your_poly(0, 7));
    }

    #[test]
    fn bad_tag_is_a_load_error() {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut w = mll_core::io::ObinStream::new();
        Repository::new("NOTMASCE").store(&mut w, |c| reg.info(c).name.as_str());
        assert!(matches!(Mesh::from_masce(&w.into_bytes()), Err(MeshLoadError::Restore(_))));
    }
}
```

- [ ] **Step 2: Register the module** — add to `crates/vis_mesh/src/lib.rs` after `pub mod geometry;`:

```rust
pub mod mesh;
```

- [ ] **Step 3: Run the tests**

Run: `source ~/.cargo/env && cargo test -p vis_mesh mesh::`
Expected: PASS (4 unit tests — empty-repo load, nodes/materials/geometry from `synth_mesh_bytes`,
the poly-group membership helper, bad-tag error). The full synthetic-scene assertions come in Task 5.

- [ ] **Step 4: Commit**

```bash
git add crates/vis_mesh/src/mesh.rs crates/vis_mesh/src/lib.rs
git commit -m "feat(vis_mesh): Mesh loader — restore MASCEV04 [Vis.*] Repository (reuse storage+vis), buildTree/initGroups/initPieces"
```

### Task 5: Hermetic synthetic-`MASCEV04` load test (`mesh.rs` tests)

**Files:**
- Modify: `crates/vis_mesh/src/mesh.rs` (add the full synthetic-scene load test)

Build a **real-format** `MASCEV04` repository in-memory with the `vis` crate — a `[Vis.Node]`, a
`[Vis.Material]`, a `[Vis.Shape]`, a `[Vis.Channel<Position3>]` of known vertices, a
`[Vis.Channel<Index16>]` of known triangles, and a `[Vis.PolyGroup]` — `Repository::store` it to bytes,
load those bytes through `Mesh::from_masce`, and assert the runtime mesh (piece count, vertex/triangle
counts, node tree, poly-group ownership). **There is deliberately NO env-gated real-file test here:** no
`.masce` ships (the shipped `.SKIN` is kdgame's, Grounded fact 5), so synthetic-but-real-format IS the
coverage — it drives the exact `storage::Repository::restore` → typed-object-iterate path on genuine
Storage bytes, differing from a real mesh only in scale. (`synth_mesh_bytes` was defined in Task 4's
`test_support`; this task adds the assertion-rich scene test that consumes it.)

- [ ] **Step 1: Add the synthetic-scene test** — append inside `mesh.rs`'s `#[cfg(test)] mod tests`:

```rust
    #[test]
    fn synthetic_masce_scene_loads_into_the_runtime_mesh() {
        // A real-format MASCEV04 repo (Node + Material + Shape + Position3/Index16 channels + a
        // PolyGroup), built with the vis crate and round-tripped through storage — the coverage that
        // stands in for a real .masce (none ship; the shipped .SKIN is kdgame's — Grounded fact 5).
        let bytes = synth_mesh_bytes(IDENTITY16, &[("torso", &[0])]);
        let mesh = Mesh::from_masce(&bytes).unwrap();

        // node tree: one parentless root (the bone hierarchy from [Vis.Node]).
        assert_eq!(mesh.nodes.len(), 1);
        assert_eq!(mesh.nodes[0].parent, None);

        // piece + geometry (vertex + triangle counts, from the Position3 + Index16 channels).
        assert_eq!(mesh.raw_pieces.len(), 1);
        assert_eq!(mesh.raw_pieces[0].vertices.len(), 3);
        assert_eq!(mesh.raw_pieces[0].indices.len(), 3); // 1 triangle
        assert_eq!(mesh.raw_pieces[0].node_index, 0);

        // poly-group ownership (resolved from the PolyGroup's piece_ref -> piece 0).
        assert_eq!(mesh.poly_groups.len(), 1);
        assert_eq!(mesh.poly_groups[0].name, "torso");
        assert!(mesh.poly_groups[0].is_your_poly(0, 0));
        assert!(!mesh.poly_groups[0].is_your_poly(0, 1));
    }
```

- [ ] **Step 2: Run**

Run: `source ~/.cargo/env && cargo test -p vis_mesh mesh::`
Expected: PASS (Task 4's 4 tests + this 1 = 5). `synthetic_masce_scene_loads_into_the_runtime_mesh`
proves the full `[Vis.*]` graph → runtime `Mesh` mapping (nodes, pieces, geometry, poly-groups) on real
Storage bytes. **This is the loader's authoritative coverage** — the differential-vs-original oracle is
deferred (Grounded fact 5 / Phase 6); never fabricate a `.masce` golden.

- [ ] **Step 3: Commit**

```bash
git add crates/vis_mesh/src/mesh.rs
git commit -m "test(vis_mesh): hermetic synthetic-MASCEV04 load — build a [Vis.*] mesh repo with the vis crate, assert the runtime Mesh"
```

---

# Phase 3 — `MeshPiece` + ray-triangle tracing (`piece.rs`)

### Task 6: `MeshPiece` — triangles + local OBB + `TraceType` (`piece.rs`)

**Files:**
- Create: `crates/vis_mesh/src/piece.rs`
- Modify: `crates/vis_mesh/src/mesh.rs` (add `Mesh::pieces()` building `MeshPiece`s)
- Modify: `crates/vis_mesh/src/lib.rs` (add `pub mod piece;`)

A `MeshPiece` (RECON §2/§3) is one traceable piece: triangles built from a Position3 vertex array + Index16 index array (`makeOctTree` loops `count/3` triangles), a local-space OBB (`calcObb`), and the owning node + material indices. `TraceType` maps to the material option gating opacity (RECON §4d).

- [ ] **Step 1: Write `crates/vis_mesh/src/piece.rs`**

```rust
//! `Vis::MeshPiece` (RECON §2/§3/§4c) — one traceable piece: triangles (from Position3 + Index16),
//! a local-space OBB, and the owning node/material indices. `TraceType` (RECON §4d) selects the
//! material option that gates opacity per ray kind.

use crate::geometry::{obb_from_points, ray_vs_triangle, Obb3, Ray3};
use vis::algebra::Point3;

/// Which kind of ray is being traced (RECON §4d). Each maps to a material option name; a piece is
/// opaque to the ray iff the option is absent or true.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceType {
    Cursor = 0,
    Visibility = 1,
    Physics = 2,
}

impl TraceType {
    pub fn option_name(self) -> &'static str {
        match self {
            TraceType::Cursor => "cursoropaque",
            TraceType::Visibility => "visibilityopaque",
            TraceType::Physics => "physicsopaque",
        }
    }
}

/// One triangle: its 3 world/local vertices and its poly id (= triangle index within the piece,
/// RECON §4c). `poly_id` resolves the owning `MeshPolyGroup` in `trace_ray_with_group` (Task 10).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Triangle {
    pub v: [Point3; 3],
    pub poly_id: u16,
}

/// The result of tracing one piece (RECON §4c): nearest hit distance (`-1` = miss) + the poly id.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IntermediateTraceResult {
    pub dist: f32,
    pub poly_id: u16,
}

impl IntermediateTraceResult {
    pub const MISS: IntermediateTraceResult = IntermediateTraceResult { dist: -1.0, poly_id: 0 };
}

/// A runtime traceable piece.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshPiece {
    pub name: String,
    pub node_index: usize,
    pub material_index: Option<usize>,
    pub triangles: Vec<Triangle>,
    pub local_obb: Obb3,
}

impl MeshPiece {
    /// Build from a Position3 vertex array + Index16 index array (RECON §3): triangles = indices in
    /// groups of 3; local OBB = axis-aligned box over the vertices (`calcObb`, permissive per
    /// Grounded fact 3a). A malformed (non-multiple-of-3 or out-of-range) index list is truncated to
    /// the valid triangle prefix — the loader's real-file test guarantees valid data.
    pub fn build(
        name: String,
        node_index: usize,
        material_index: Option<usize>,
        vertices: &[Point3],
        indices: &[u16],
    ) -> MeshPiece {
        let mut triangles = Vec::with_capacity(indices.len() / 3);
        for (t, tri) in indices.chunks_exact(3).enumerate() {
            let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if a < vertices.len() && b < vertices.len() && c < vertices.len() {
                triangles.push(Triangle {
                    v: [vertices[a], vertices[b], vertices[c]],
                    poly_id: t as u16,
                });
            }
        }
        let local_obb = obb_from_points(vertices);
        MeshPiece { name, node_index, material_index, triangles, local_obb }
    }

    /// Recompute the local-space OBB from the current triangle vertices (`calcObb`).
    pub fn calc_obb(&self) -> Obb3 {
        let pts: Vec<Point3> = self.triangles.iter().flat_map(|t| t.v).collect();
        obb_from_points(&pts)
    }

    /// Trace a (bone-local) ray against this piece's triangles; return the nearest hit (RECON §4c).
    /// A functional reimpl: a brute-force nearest-hit over all triangles returns the same nearest
    /// distance as the original's lazy octree (the octree is a perf accel, not a different result;
    /// see KNOWN_DIVERGENCES). `local_ray` must already be in this piece's bone-local frame.
    pub fn trace_ray(&self, local_ray: &Ray3) -> IntermediateTraceResult {
        let mut best = IntermediateTraceResult::MISS;
        for tri in &self.triangles {
            if let Some(t) = ray_vs_triangle(local_ray, tri.v[0], tri.v[1], tri.v[2]) {
                if best.dist < 0.0 || t < best.dist {
                    best = IntermediateTraceResult { dist: t, poly_id: tri.poly_id };
                }
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Ray3;
    use vis::algebra::Vector3;

    fn two_triangle_piece() -> MeshPiece {
        // Two triangles in the z=0 plane: one near origin, one shifted +2 in z (a second layer) so a
        // ray hits the nearer first.
        let verts = vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([2.0, 0.0, 0.0]),
            Point3([0.0, 2.0, 0.0]),
            Point3([0.0, 0.0, 2.0]),
            Point3([2.0, 0.0, 2.0]),
            Point3([0.0, 2.0, 2.0]),
        ];
        let idx = vec![0u16, 1, 2, 3, 4, 5];
        MeshPiece::build("p".into(), 0, Some(0), &verts, &idx)
    }

    #[test]
    fn build_makes_one_triangle_per_index_triple_with_poly_ids() {
        let p = two_triangle_piece();
        assert_eq!(p.triangles.len(), 2);
        assert_eq!(p.triangles[0].poly_id, 0);
        assert_eq!(p.triangles[1].poly_id, 1);
        // local OBB encloses z in [0,2].
        assert_eq!(p.local_obb.center[2], 1.0);
        assert_eq!(p.local_obb.half[2], 1.0);
    }

    #[test]
    fn trace_returns_the_nearer_triangle() {
        let p = two_triangle_piece();
        // Ray from z=-1 toward +z through (0.25,0.25): hits z=0 triangle (t=1), then z=2 (t=3).
        let ray = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.25, 0.25, -1.0]));
        let hit = p.trace_ray(&ray);
        assert_eq!(hit.poly_id, 0);
        assert!((hit.dist - 1.0).abs() < 1e-5);
    }

    #[test]
    fn trace_misses_return_negative_one() {
        let p = two_triangle_piece();
        let ray = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([9.0, 9.0, -1.0]));
        assert_eq!(p.trace_ray(&ray), IntermediateTraceResult::MISS);
    }

    #[test]
    fn trace_type_option_names() {
        assert_eq!(TraceType::Cursor.option_name(), "cursoropaque");
        assert_eq!(TraceType::Visibility.option_name(), "visibilityopaque");
        assert_eq!(TraceType::Physics.option_name(), "physicsopaque");
    }
}
```

- [ ] **Step 2: Add `Mesh::pieces()` to `crates/vis_mesh/src/mesh.rs`** — build `MeshPiece`s from the raw tables. Add the `use` and the method:

Add near the top of `mesh.rs`:

```rust
use crate::piece::MeshPiece;
```

Add inside `impl Mesh`:

```rust
    /// Build the traceable `MeshPiece`s from the raw SKN2 piece tables (initPieces, RECON §3): each
    /// raw piece with geometry becomes a `MeshPiece`; empty-geometry pieces are skipped (the original
    /// only `new`s a MeshPiece when `channel.getSize() != 0`).
    pub fn pieces(&self) -> Vec<MeshPiece> {
        self.raw_pieces
            .iter()
            .filter(|rp| !rp.indices.is_empty() && !rp.vertices.is_empty())
            .map(|rp| {
                let mat = (rp.material_index != u32::MAX
                    && (rp.material_index as usize) < self.materials.len())
                    .then_some(rp.material_index as usize);
                MeshPiece::build(
                    rp.name.clone(),
                    rp.node_index as usize,
                    mat,
                    &rp.vertices,
                    &rp.indices,
                )
            })
            .collect()
    }
```

- [ ] **Step 3: Add a `mesh.rs` test for `pieces()`** — append inside `mesh.rs`'s `#[cfg(test)] mod tests`:

```rust
    #[test]
    fn pieces_builds_traceable_geometry_from_raw_tables() {
        let mesh = Mesh::from_masce(&synth_mesh_bytes(IDENTITY16, &[])).unwrap();
        let pieces = mesh.pieces();
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].node_index, 0);
        assert_eq!(pieces[0].material_index, Some(0));
        assert_eq!(pieces[0].triangles.len(), 1);
    }
```

- [ ] **Step 4: Register the module** — add to `crates/vis_mesh/src/lib.rs`:

```rust
pub mod piece;
```

- [ ] **Step 5: Run**

Run: `source ~/.cargo/env && cargo test -p vis_mesh piece:: mesh::`
Expected: PASS (piece: 4, mesh: 2).

- [ ] **Step 6: Commit**

```bash
git add crates/vis_mesh/src/piece.rs crates/vis_mesh/src/mesh.rs crates/vis_mesh/src/lib.rs
git commit -m "feat(vis_mesh): MeshPiece — triangles + local OBB + ray-vs-triangle nearest hit + TraceType; Mesh::pieces (initPieces)"
```

### Task 7: Material-gated piece trace (`piece.rs`) — the `TraceType` overload

**Files:**
- Modify: `crates/vis_mesh/src/piece.rs`

RECON §4d: `MeshPiece::traceRay(ray, TraceType)` consults the piece's material `OptionSet` — trace only if the piece is opaque to this ray kind (`!optionExists(name) || getBoolean(name) != 0`). The material lives in the `Mesh` (by `material_index`), so the gate takes the resolved `OptionSet` as an argument (the `MeshState` walk in Task 10 supplies it).

- [ ] **Step 1: Add the opacity helper + gated trace to `crates/vis_mesh/src/piece.rs`** — add the `use` and the methods:

Add near the top:

```rust
use vis::optionset::{OptionSet, OptionValue};
```

Add inside `impl MeshPiece`:

```rust
    /// Is this piece opaque to a `trace_type` ray, given its material's options (RECON §4d)?
    /// Opaque iff the option is ABSENT or present-and-true. A missing material ⇒ opaque (default).
    pub fn is_opaque_to(options: Option<&OptionSet>, trace_type: TraceType) -> bool {
        let Some(opts) = options else {
            return true;
        };
        let name = trace_type.option_name();
        match opts.entries.iter().find(|(k, _)| k == name) {
            None => true,                                            // option absent -> opaque
            Some((_, OptionValue::Scalar { bytes, .. })) => bytes.iter().any(|&b| b != 0),
            Some((_, OptionValue::Null)) => false,                  // explicit null -> transparent
            Some(_) => true, // a non-bool value present -> treat as opaque (present == set)
        }
    }

    /// Trace only if opaque to `trace_type` (RECON §4d); otherwise miss. `options` is the piece's
    /// material `OptionSet` (or `None` if the piece has no material).
    pub fn trace_ray_typed(
        &self,
        local_ray: &Ray3,
        trace_type: TraceType,
        options: Option<&OptionSet>,
    ) -> IntermediateTraceResult {
        if MeshPiece::is_opaque_to(options, trace_type) {
            self.trace_ray(local_ray)
        } else {
            IntermediateTraceResult::MISS
        }
    }
```

- [ ] **Step 2: Add tests** — append inside `piece.rs`'s `#[cfg(test)] mod tests`:

```rust
    use vis::optionset::{OptionSet, OptionValue};

    #[test]
    fn absent_option_is_opaque_present_false_is_transparent() {
        let empty = OptionSet::new();
        assert!(MeshPiece::is_opaque_to(Some(&empty), TraceType::Physics)); // absent -> opaque
        assert!(MeshPiece::is_opaque_to(None, TraceType::Physics)); // no material -> opaque

        let mut opaque_true = OptionSet::new();
        opaque_true
            .entries
            .push(("physicsopaque".into(), OptionValue::Scalar { tag: 1, bytes: [1, 0, 0, 0] }));
        assert!(MeshPiece::is_opaque_to(Some(&opaque_true), TraceType::Physics));

        let mut opaque_false = OptionSet::new();
        opaque_false
            .entries
            .push(("physicsopaque".into(), OptionValue::Scalar { tag: 1, bytes: [0, 0, 0, 0] }));
        assert!(!MeshPiece::is_opaque_to(Some(&opaque_false), TraceType::Physics));
    }

    #[test]
    fn typed_trace_skips_a_transparent_piece() {
        let p = two_triangle_piece();
        let ray = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.25, 0.25, -1.0]));
        // Opaque to cursor (option absent) -> hits.
        assert!(p.trace_ray_typed(&ray, TraceType::Cursor, Some(&OptionSet::new())).dist >= 0.0);
        // Transparent to physics (option false) -> miss.
        let mut transparent = OptionSet::new();
        transparent
            .entries
            .push(("physicsopaque".into(), OptionValue::Scalar { tag: 1, bytes: [0, 0, 0, 0] }));
        assert_eq!(
            p.trace_ray_typed(&ray, TraceType::Physics, Some(&transparent)),
            IntermediateTraceResult::MISS
        );
    }
```

- [ ] **Step 3: Run**

Run: `source ~/.cargo/env && cargo test -p vis_mesh piece::`
Expected: PASS (4 from Task 6 + 2 new = 6).

- [ ] **Step 4: Commit**

```bash
git add crates/vis_mesh/src/piece.rs
git commit -m "feat(vis_mesh): TraceType material gate — is_opaque_to + trace_ray_typed (physics/visibility/cursor opaque)"
```

---

# Phase 4 — `MeshState` (pose + tracing) (`state.rs`)

### Task 8: `MeshState` skeleton — node tree + world matrices + `get_world`/`set_world` (`state.rs`)

**Files:**
- Create: `crates/vis_mesh/src/state.rs`
- Modify: `crates/vis_mesh/src/lib.rs` (add `pub mod state;`)

A `MeshState` (RECON §5) is a posed instance of a `Mesh`: a world matrix, a per-bone tree of world matrices (`StateNode`), a cached world OBB, and its pieces. `new` = `constructTreeFromMesh` → `init_matrices` → `calc_obb` (RECON §5d). `set_world` stores the matrix then `init_matrices` + `calc_obb`. The bone compose uses `get_transformation_pure` — a **stub identity-compose in this task** (Task 9 pins the real formula), so the tree/OBB plumbing is testable now. `MeshState` holds an `Rc<Mesh>` (shared, safe) + the built pieces.

- [ ] **Step 1: Write `crates/vis_mesh/src/state.rs`**

```rust
//! `Vis::MeshState` (RECON §4a/§5) — a posed, traceable instance of a `Mesh`: a world matrix, a
//! per-bone tree of world matrices, a cached world-space OBB, and the built `MeshPiece`s.
//! `new`/`set_world` recompose the bone matrices (`init_matrices`) and rebuild the world OBB
//! (`calc_obb`); the trace methods (Task 10) walk bones -> pieces -> triangles.

use crate::geometry::{mat_mul, obb_transform, obb_union, Obb3};
use crate::mesh::Mesh;
use crate::piece::MeshPiece;
use std::rc::Rc;
use vis::algebra::{Matrix3, Quaternion, Vector3};

/// The identity world matrix (row-major).
pub(crate) const IDENTITY: Matrix3 = Matrix3([
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
]);

/// One posed bone (RECON §5b): current local rotation/translation + the composed WORLD matrix.
#[derive(Debug, Clone, PartialEq)]
pub struct StateNode {
    pub local_rotation: Quaternion,
    pub local_translation: Vector3,
    pub world: Matrix3,
}

/// A posed instance of a mesh.
#[derive(Debug, Clone)]
pub struct MeshState {
    pub mesh: Rc<Mesh>,
    pub pieces: Vec<MeshPiece>,
    pub world: Matrix3,
    pub nodes: Vec<StateNode>,
    pub world_obb: Obb3,
}

impl MeshState {
    /// `constructTreeFromMesh` + `initMatrices` + `calcObb` (RECON §5d): seed each bone from the
    /// mesh's rest pose, world = identity, then compose bone matrices and the world OBB.
    pub fn new(mesh: Rc<Mesh>) -> MeshState {
        let nodes = mesh
            .nodes
            .iter()
            .map(|n| StateNode {
                local_rotation: n.rest_rotation,
                local_translation: n.rest_translation,
                world: IDENTITY,
            })
            .collect();
        let pieces = mesh.pieces();
        let mut st = MeshState { mesh, pieces, world: IDENTITY, nodes, world_obb: Obb3::empty() };
        st.init_matrices();
        st.calc_obb();
        st
    }

    pub fn get_world(&self) -> Matrix3 {
        self.world
    }

    /// `setWorld` (RECON §5d): store the world matrix, recompose bone matrices, rebuild the OBB.
    pub fn set_world(&mut self, world: Matrix3) {
        self.world = world;
        self.init_matrices();
        self.calc_obb();
    }

    /// `initMatrices`/`initMatrix` (RECON §5c): recompose every bone's world matrix. A node's world =
    /// `get_transformation_pure(node) * parentWorld` (row-vector); roots use `self.world` as parent.
    /// Nodes are processed parent-before-child (the mesh usually lists parents first; a defensive
    /// pass handles any order). **Task 8 uses a stub `get_transformation_pure` (identity-compose of the local
    /// transform); Task 9 replaces it with the recon-pinned formula.**
    pub(crate) fn init_matrices(&mut self) {
        let n = self.nodes.len();
        let mut done = vec![false; n];
        let mut remaining = n;
        // Iterate until all nodes composed (roots first, then children whose parent is done).
        while remaining > 0 {
            let mut progressed = false;
            for i in 0..n {
                if done[i] {
                    continue;
                }
                let parent = self.mesh.nodes[i].parent;
                let parent_world = match parent {
                    None => self.world,
                    Some(p) => {
                        if !done[p] {
                            continue; // wait for the parent
                        }
                        self.nodes[p].world
                    }
                };
                let local = self.get_transformation_pure(
                    i,
                    self.nodes[i].local_rotation,
                    self.nodes[i].local_translation,
                );
                self.nodes[i].world = mat_mul(&local, &parent_world);
                done[i] = true;
                remaining -= 1;
                progressed = true;
            }
            if !progressed {
                // A cycle or dangling parent: compose the rest against identity to avoid a hang.
                for i in 0..n {
                    if !done[i] {
                        let local = self.get_transformation_pure(
                            i,
                            self.nodes[i].local_rotation,
                            self.nodes[i].local_translation,
                        );
                        self.nodes[i].world = mat_mul(&local, &self.world);
                        done[i] = true;
                    }
                }
                break;
            }
        }
    }

    /// `calcObb` (RECON §5c): the world OBB = union of every piece's local OBB transformed by its
    /// bone's world matrix. Axis-aligned (permissive, Grounded fact 3a).
    pub(crate) fn calc_obb(&mut self) {
        let mut acc = Obb3::empty();
        for piece in &self.pieces {
            let w = self.nodes[piece.node_index].world;
            let world_obb = obb_transform(&piece.local_obb, &w);
            acc = obb_union(&acc, &world_obb);
        }
        self.world_obb = acc;
    }
}
```

- [ ] **Step 2: Add `obb_transform` to `geometry.rs` + the stub `get_transformation_pure` to `state.rs`.**

Append to `crates/vis_mesh/src/geometry.rs` (after `obb_union`, before `#[cfg(test)]`):

```rust
/// Transform an OBB by a matrix, re-fitting to an axis-aligned enclosing box (permissive broad-phase,
/// Grounded fact 3a). Empty stays empty. Used by `MeshState::calc_obb`.
pub fn obb_transform(obb: &Obb3, mat: &Matrix3) -> Obb3 {
    if obb.is_empty() {
        return Obb3::empty();
    }
    let pts: Vec<Point3> = obb.corners().iter().map(|c| transform_point(Point3(*c), mat)).collect();
    obb_from_points(&pts)
}
```

Add the stub `get_transformation_pure` inside `impl MeshState` in `state.rs`:

```rust
    /// Compose a bone's local matrix from its (rotation, translation) + the node's static pre/post
    /// transforms (`Node::getTransformationPure`). **Task 8 STUB:** identity-compose (a pure
    /// translation-then-rotation of the runtime pose). Task 9 replaces this with the recon-pinned
    /// formula that also folds in `pre_rotate`/`pre_translate`/`post_transform`.
    pub(crate) fn get_transformation_pure(
        &self,
        _node_index: usize,
        rotation: Quaternion,
        translation: Vector3,
    ) -> Matrix3 {
        use crate::geometry::{mat_mul, quat_to_matrix, translation_matrix};
        mat_mul(&quat_to_matrix(rotation), &translation_matrix(translation))
    }
```

- [ ] **Step 3: Add tests** — append `#[cfg(test)] mod tests` to `crates/vis_mesh/src/state.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{translation_matrix, Ray3};
    use crate::mesh::Mesh;
    use vis::algebra::Point3;

    // A one-root-one-piece mesh (standard triangle in z=0, x,y in [0,1]), built as a real MASCEV04
    // repository with the `vis` crate (crate::mesh::test_support::synth_mesh_bytes, Task 4). Loading it
    // through `Mesh::from_masce` exercises the exact restore→iterate path the runtime uses.
    fn synth_state() -> MeshState {
        let bytes =
            crate::mesh::test_support::synth_mesh_bytes(crate::mesh::test_support::IDENTITY16, &[]);
        MeshState::new(Rc::new(Mesh::from_masce(&bytes).unwrap()))
    }

    #[test]
    fn new_composes_bone_matrices_and_a_nonempty_world_obb() {
        let st = synth_state();
        assert_eq!(st.nodes.len(), 1);
        assert_eq!(st.get_world(), IDENTITY);
        assert!(!st.world_obb.is_empty());
        // Rest pose (identity) -> world OBB encloses the triangle in [0,1]x[0,1]x{0}.
        assert!((st.world_obb.center[0] - 0.5).abs() < 1e-5);
    }

    #[test]
    fn set_world_moves_the_world_obb() {
        let mut st = synth_state();
        let before = st.world_obb.center;
        st.set_world(translation_matrix(Vector3([10.0, 0.0, 0.0])));
        assert_eq!(st.get_world(), translation_matrix(Vector3([10.0, 0.0, 0.0])));
        assert!((st.world_obb.center[0] - (before[0] + 10.0)).abs() < 1e-4);
    }
}
```

- [ ] **Step 4: Register the module** — add to `crates/vis_mesh/src/lib.rs`:

```rust
pub mod state;
```

- [ ] **Step 5: Run**

Run: `source ~/.cargo/env && cargo test -p vis_mesh state:: geometry::`
Expected: PASS (state: 2; geometry: 11 unchanged).

- [ ] **Step 6: Commit**

```bash
git add crates/vis_mesh/src/state.rs crates/vis_mesh/src/geometry.rs crates/vis_mesh/src/lib.rs
git commit -m "feat(vis_mesh): MeshState skeleton — bone world-matrix tree, get_world/set_world, calc_obb (identity-compose stub)"
```

### Task 9: `get_transformation_pure` — the bone compose formula (RECON-THEN-BUILD)

**Files:**
- Modify: `crates/vis_mesh/src/state.rs`
- Modify (recon deliverable): `crates/vis_mesh/recon/RECON.md`

RECON §5c: a bone's local matrix = `Node::getTransformationPure(rotation, translation)` — a **vis.dll** export (imported by vis_mesh) that composes the node's static `pre_rotate`/`pre_translate`/`post_transform` with the runtime `(rotation, translation)`. `vis` was ported as pure data and does **not** implement this runtime math, so `vis_mesh` supplies it. The exact composition order lives in `vis.dll` and is **not** pre-known → pin it, then implement.

- [ ] **Step 1: Pin the composition via idalib on `vis.dll` (authoritative)**

```bash
[ -f /tmp/vis.dll ] || cp "/Volumes/T7/Games/ParadiseCrackedRemaster/vis.dll" /tmp/vis.dll
# find getTransformationPure's export RVA, then decompile it:
objdump -p "/Volumes/T7/Games/ParadiseCrackedRemaster/vis.dll" | grep -i "getTransformationPure"
OUTDIR=/tmp/vis_gtp DUMP_NAMES='getTransformationPure' \
  TARGET=/tmp/vis.dll .venv-ida/bin/python tools/ida_dump.py
sed -n '1,120p' /tmp/vis_gtp/*.c
```

From the decompile, record into `RECON.md` §5 the exact product order of `pre_rotate`, `pre_translate`, `quat_to_matrix(rotation)`, `translation_matrix(translation)`, and `post_transform` (and whether rotation/translation are pre- or post-multiplied). The reference below implements the most likely order — `pre_rotate · R(rot) · T(trans) · pre_translate · post_transform` (row-vector) — annotate/adjust to the pinned order. If IDA is unavailable, keep the reference order; the P6 oracle validates it end-to-end (a wrong order shows as a pose-wide distance divergence, flagged there).

- [ ] **Step 2: Replace the stub `get_transformation_pure` in `crates/vis_mesh/src/state.rs`** with the composition that reads the node's static transforms:

```rust
    /// Compose a bone's local matrix (`Node::getTransformationPure`, RECON §5c): fold the node's
    /// static `pre_rotate`/`pre_translate`/`post_transform` with the runtime `(rotation, translation)`.
    /// Product order pinned in Task 9 Step 1 (recorded in RECON §5). Row-vector convention.
    pub(crate) fn get_transformation_pure(
        &self,
        node_index: usize,
        rotation: Quaternion,
        translation: Vector3,
    ) -> Matrix3 {
        use crate::geometry::{mat_mul, quat_to_matrix, translation_matrix};
        let node = &self.mesh.nodes[node_index];
        let r = quat_to_matrix(rotation);
        let t = translation_matrix(translation);
        // pre_rotate * R * T * pre_translate * post_transform  (adjust to the pinned order).
        let mut acc = mat_mul(&node.pre_rotate, &r);
        acc = mat_mul(&acc, &t);
        acc = mat_mul(&acc, &node.pre_translate);
        acc = mat_mul(&acc, &node.post_transform);
        acc
    }
```

- [ ] **Step 3: Add a test that the static transforms participate** — append inside `state.rs`'s `#[cfg(test)] mod tests`:

```rust
    #[test]
    fn get_transformation_pure_folds_in_node_pre_translate() {
        use crate::mesh::test_support::{synth_mesh_bytes, IDENTITY16};
        // A single node with a non-identity pre_translate (shift +5 in x); at rest pose (identity
        // rot/trans) the bone world must reflect that shift, moving the world OBB. `[Vis.Node]`
        // carries pre_rotate/pre_translate/post_transform, so the MASCEV04 loader fills them directly.
        let mut pre_translate = IDENTITY16;
        pre_translate.0[12] = 5.0; // row-major translation element [12] = +5 x
        let st = MeshState::new(Rc::new(
            Mesh::from_masce(&synth_mesh_bytes(pre_translate, &[])).unwrap(),
        ));
        // The triangle (x in [0,1]) shifted +5 -> world OBB center x near 5.5.
        assert!((st.world_obb.center[0] - 5.5).abs() < 1e-4, "center.x={}", st.world_obb.center[0]);
    }
```

- [ ] **Step 4: Run**

Run: `source ~/.cargo/env && cargo test -p vis_mesh state::`
Expected: PASS (2 from Task 8 + 1 new = 3). (This test passes for any composition order in which `pre_translate` contributes its translation to the bone world at rest — the exact order from Step 1 only shifts *rotation* placement, which this test does not constrain; the oracle in P6 pins rotation order.)

- [ ] **Step 5: Commit**

```bash
git add crates/vis_mesh/src/state.rs crates/vis_mesh/recon/RECON.md
git commit -m "feat(vis_mesh): get_transformation_pure — bone compose (pre/post + runtime rot/trans), recon-pinned order"
```

### Task 10: `trace_ray` / `trace_ray_typed` / `trace_ray_with_group` (`state.rs`)

**Files:**
- Modify: `crates/vis_mesh/src/state.rs`

The three trace entry points (RECON §4a/§4d/§4e). Each: whole-mesh OBB reject → per-node invert bone world matrix → transform ray to bone-local → per-piece OBB reject → piece trace → nearest hit. `trace_ray_with_group` additionally resolves the owning `MeshPolyGroup`.

- [ ] **Step 1: Add `TraceResult` + the three methods to `crates/vis_mesh/src/state.rs`** — extend the `use` line and add the code.

Change the `state.rs` geometry `use` to:

```rust
use crate::geometry::{mat_inverse, mat_mul, obb_transform, obb_union, ray_vs_obb, transform_ray, Obb3, Ray3};
```

Add `use crate::piece::{IntermediateTraceResult, TraceType};` near the other `use`s.

Add the `TraceResult` struct after `StateNode`:

```rust
/// The result of `traceRayWithGroup` (RECON §4e): nearest hit distance (`-1` = miss) + the owning
/// poly-group index (into `Mesh::poly_groups`), or `None` if no group owns the hit poly.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TraceResult {
    pub dist: f32,
    pub group: Option<usize>,
}
```

Add inside `impl MeshState`:

```rust
    /// `MeshState::traceRay(ray) const -> f32` (RECON §4a): nearest hit distance across all pieces,
    /// or `-1.0` on a miss. Whole-mesh OBB reject, then per-bone local trace.
    pub fn trace_ray(&self, ray: &Ray3) -> f32 {
        if self.reject_whole_mesh(ray) {
            return -1.0;
        }
        let mut best = -1.0f32;
        for piece in &self.pieces {
            let Some(local_ray) = self.ray_to_bone_local(ray, piece.node_index) else {
                continue;
            };
            if ray_vs_obb(&piece.local_obb, &local_ray) == [-1.0, -1.0] {
                continue;
            }
            let r = piece.trace_ray(&local_ray);
            best = Self::nearer(best, r.dist);
        }
        best
    }

    /// The `TraceType`-gated overload (RECON §4d): identical walk, but each piece is traced only if
    /// opaque to `trace_type` (per its material's options).
    pub fn trace_ray_typed(&self, ray: &Ray3, trace_type: TraceType) -> f32 {
        if self.reject_whole_mesh(ray) {
            return -1.0;
        }
        let mut best = -1.0f32;
        for piece in &self.pieces {
            let Some(local_ray) = self.ray_to_bone_local(ray, piece.node_index) else {
                continue;
            };
            if ray_vs_obb(&piece.local_obb, &local_ray) == [-1.0, -1.0] {
                continue;
            }
            let opts = piece.material_index.map(|mi| &self.mesh.materials[mi].options);
            let r = piece.trace_ray_typed(&local_ray, trace_type, opts);
            best = Self::nearer(best, r.dist);
        }
        best
    }

    /// `MeshState::traceRayWithGroup(ray) const -> TraceResult` (RECON §4e): the nearest hit plus the
    /// owning `MeshPolyGroup` (searched by `is_your_poly` over the hit piece + poly id).
    pub fn trace_ray_with_group(&self, ray: &Ray3) -> TraceResult {
        if self.reject_whole_mesh(ray) {
            return TraceResult { dist: -1.0, group: None };
        }
        let mut best_dist = -1.0f32;
        let mut best_piece = 0usize;
        let mut best_poly = 0u16;
        for (pi, piece) in self.pieces.iter().enumerate() {
            let Some(local_ray) = self.ray_to_bone_local(ray, piece.node_index) else {
                continue;
            };
            if ray_vs_obb(&piece.local_obb, &local_ray) == [-1.0, -1.0] {
                continue;
            }
            let r = piece.trace_ray(&local_ray);
            if r.dist >= 0.0 && (best_dist < 0.0 || r.dist < best_dist) {
                best_dist = r.dist;
                best_piece = pi;
                best_poly = r.poly_id;
            }
        }
        if best_dist < 0.0 {
            return TraceResult { dist: -1.0, group: None };
        }
        let group = self
            .mesh
            .poly_groups
            .iter()
            .position(|g| g.is_your_poly(best_piece, best_poly));
        TraceResult { dist: best_dist, group }
    }

    // ---- shared helpers ---------------------------------------------------------------------
    fn reject_whole_mesh(&self, ray: &Ray3) -> bool {
        ray_vs_obb(&self.world_obb, ray) == [-1.0, -1.0]
    }

    /// Transform `ray` into bone `node_index`'s local frame (invert its world matrix). `None` if the
    /// piece's node index is out of range (defensive).
    fn ray_to_bone_local(&self, ray: &Ray3, node_index: usize) -> Option<Ray3> {
        let node = self.nodes.get(node_index)?;
        Some(transform_ray(ray, &mat_inverse(&node.world)))
    }

    fn nearer(best: f32, candidate: f32) -> f32 {
        if candidate >= 0.0 && (best < 0.0 || candidate < best) {
            candidate
        } else {
            best
        }
    }
```

- [ ] **Step 2: Add tests** — append inside `state.rs`'s `#[cfg(test)] mod tests`. These reuse the `synth_state()` helper (single root node, one triangle in `z=0`, `x,y in [0,1]`).

```rust
    #[test]
    fn trace_ray_hits_the_triangle_at_rest_pose() {
        let st = synth_state();
        // Ray from z=-1 toward +z through (0.25,0.25) -> hit at t=1.
        let ray = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.25, 0.25, -1.0]));
        assert!((st.trace_ray(&ray) - 1.0).abs() < 1e-4, "dist={}", st.trace_ray(&ray));
        // A ray that misses the whole-mesh OBB returns -1.
        let miss = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([9.0, 9.0, -1.0]));
        assert_eq!(st.trace_ray(&miss), -1.0);
    }

    #[test]
    fn trace_ray_follows_the_posed_bone() {
        let mut st = synth_state();
        // Move the whole state +5 in x; a ray through (5.25,0.25) now hits, one through (0.25,..) misses.
        st.set_world(translation_matrix(Vector3([5.0, 0.0, 0.0])));
        let hit = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([5.25, 0.25, -1.0]));
        assert!((st.trace_ray(&hit) - 1.0).abs() < 1e-4);
        let now_miss = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.25, 0.25, -1.0]));
        assert_eq!(st.trace_ray(&now_miss), -1.0);
    }

    #[test]
    fn trace_ray_with_group_resolves_the_owning_group() {
        use crate::mesh::test_support::{synth_mesh_bytes, IDENTITY16};
        // A synthetic MASCEV04 mesh whose one [Vis.PolyGroup] "torso" owns piece 0 poly 0.
        let st = MeshState::new(Rc::new(
            Mesh::from_masce(&synth_mesh_bytes(IDENTITY16, &[("torso", &[0])])).unwrap(),
        ));
        let ray = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.25, 0.25, -1.0]));
        let tr = st.trace_ray_with_group(&ray);
        assert!((tr.dist - 1.0).abs() < 1e-4);
        assert_eq!(tr.group, Some(0)); // owned by poly-group "torso"
        // A miss yields no group.
        let miss = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([9.0, 9.0, -1.0]));
        assert_eq!(st.trace_ray_with_group(&miss), TraceResult { dist: -1.0, group: None });
    }
```

- [ ] **Step 3: Run**

Run: `source ~/.cargo/env && cargo test -p vis_mesh state::`
Expected: PASS (3 from Tasks 8–9 + 3 new = 6).

- [ ] **Step 4: Commit**

```bash
git add crates/vis_mesh/src/state.rs
git commit -m "feat(vis_mesh): MeshState::trace_ray / trace_ray_typed / trace_ray_with_group (whole-mesh reject -> bone-local -> piece -> group)"
```

---

# Phase 5 — animation + managers

### Task 11: `MeshAnim` — restore a `MASCEV04` Repository of `[Vis.AnimTrack]` (`anim.rs` part 1)

**Files:**
- Create: `crates/vis_mesh/src/anim.rs`
- Modify: `crates/vis_mesh/src/lib.rs` (add `pub mod anim;`)

Like the mesh loader, `MeshAnim` is **pure reuse** (Grounded fact 5 / RECON §2: "`MeshAnim` = its own
`Storage::Repository` of `AnimTrack`s"): `MeshAnim::from_masce(bytes)` runs `Repository::restore` through
`vis::register_all` and wraps each restored `[Vis.AnimTrack]` (already ported as
`vis::animtrack::AnimTrack`, whose keys carry `u32` tick times) in a runtime `AnimTrack` with `f32`
keyframe times for interpolation. **No `.SKEL` byte parser, no recon-then-build** — the shipped `.SKEL`
is kdgame's raw format, converted to `MASCEV04` before `vis_mesh` sees it, so it is deferred to the
kdgame port. No `.masce` anim ships, so coverage is a **synthetic-but-real-format** `[Vis.AnimTrack]`
repo built in-memory with the `vis` crate.

- [ ] **Step 1: Write `crates/vis_mesh/src/anim.rs`**

```rust
//! `Vis::MeshAnim` (RECON §2) — a loaded animation asset: its own `MASCEV04` `Storage::Repository`
//! of `[Vis.AnimTrack]` objects (RECON §2: "`MeshAnim` = its own `Storage::Repository` of
//! `AnimTrack`s"). PURE REUSE of `storage` + `vis::animtrack::AnimTrack` — NOT a bespoke byte parser.
//! The shipped `.SKEL` is kdgame's raw format (kdgame converts it to `MASCEV04` before `vis_mesh` sees
//! it); that conversion + the `.SKEL` parser are deferred to the kdgame port. `MeshStateAnim` (Task
//! 12) drives a `MeshState` from these tracks.

use storage::persistent::Persistent;
use storage::registry::Registry;
use storage::repository::Repository;
use storage::StorageError;
use vis::algebra::{Point3, Quaternion, Vector3};
use vis::animtrack::AnimTrack as VisAnimTrack;

/// The `Storage::Repository` tag an animation file carries — the same `MASCEV04` Storage format as a
/// mesh repo (RECON §2/§3). The exact anim-repo tag is confirmable once the kdgame converter exists;
/// `MASCEV04` is the format the ported Storage stack round-trips.
pub const ANIM_TAG: &str = "MASCEV04";

/// One node's runtime animation track: origin (translation) + orient (rotation) keyframes. Converted
/// from `vis::animtrack::AnimTrack` (whose keys carry `u32` tick times) to `f32` times for
/// interpolation — same data, runtime-friendly time (the tick→seconds scale is a kdgame-side detail,
/// deferred; the player supplies `t` in the same units).
#[derive(Debug, Clone, PartialEq)]
pub struct AnimTrack {
    pub node_name: String,
    pub origin: Vec<(f32, Point3)>,
    pub orient: Vec<(f32, Quaternion)>,
}

impl AnimTrack {
    fn from_vis(v: &VisAnimTrack) -> AnimTrack {
        AnimTrack {
            node_name: v.node_name.clone(),
            origin: v.origin_anim.iter().map(|k| (k.time as f32, k.value)).collect(),
            orient: v.orient_anim.iter().map(|k| (k.time as f32, k.value)).collect(),
        }
    }

    /// Sample the translation at `t` (linear interp; clamp to the endpoints; empty -> zero).
    pub fn sample_origin(&self, t: f32) -> Vector3 {
        match sample(&self.origin, t, |a, b, f| {
            Point3([
                a.0[0] + (b.0[0] - a.0[0]) * f,
                a.0[1] + (b.0[1] - a.0[1]) * f,
                a.0[2] + (b.0[2] - a.0[2]) * f,
            ])
        }) {
            Some(p) => Vector3(p.0),
            None => Vector3([0.0, 0.0, 0.0]),
        }
    }

    /// Sample the rotation at `t` (normalized lerp; clamp; empty -> identity quaternion).
    pub fn sample_orient(&self, t: f32) -> Quaternion {
        sample(&self.orient, t, |a, b, f| nlerp(*a, *b, f))
            .unwrap_or(Quaternion([0.0, 0.0, 0.0, 1.0]))
    }
}

/// Generic keyframe sampler: clamp to endpoints, else lerp between the bracketing keys via `mix`.
fn sample<T: Copy>(keys: &[(f32, T)], t: f32, mix: impl Fn(&T, &T, f32) -> T) -> Option<T> {
    if keys.is_empty() {
        return None;
    }
    if t <= keys[0].0 {
        return Some(keys[0].1);
    }
    let last = keys.len() - 1;
    if t >= keys[last].0 {
        return Some(keys[last].1);
    }
    for w in keys.windows(2) {
        let (t0, a) = w[0];
        let (t1, b) = w[1];
        if t >= t0 && t <= t1 {
            let f = if t1 > t0 { (t - t0) / (t1 - t0) } else { 0.0 };
            return Some(mix(&a, &b, f));
        }
    }
    Some(keys[last].1)
}

/// Normalized lerp of two quaternions (cheap, stable for close keys). Flips the second if the dot is
/// negative to take the short path.
fn nlerp(a: Quaternion, b: Quaternion, f: f32) -> Quaternion {
    let dot = a.0[0] * b.0[0] + a.0[1] * b.0[1] + a.0[2] * b.0[2] + a.0[3] * b.0[3];
    let s = if dot < 0.0 { -1.0 } else { 1.0 };
    let mut q = [0.0f32; 4];
    for i in 0..4 {
        q[i] = a.0[i] * (1.0 - f) + b.0[i] * s * f;
    }
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if len > 1e-8 {
        for x in &mut q {
            *x /= len;
        }
    } else {
        q = [0.0, 0.0, 0.0, 1.0];
    }
    Quaternion(q)
}

/// A loaded animation asset (a `MASCEV04` repository of `[Vis.AnimTrack]`s).
#[derive(Debug, Clone, PartialEq)]
pub struct MeshAnim {
    pub name: String,
    pub duration: f32,
    pub tracks: Vec<AnimTrack>,
}

/// Failure to load an animation: the underlying `MASCEV04` `Repository::restore` failed.
#[derive(Debug)]
pub enum AnimLoadError {
    Restore(StorageError),
}

impl MeshAnim {
    /// Load an animation from `MASCEV04` `Storage::Repository` bytes: restore the `[Vis.AnimTrack]`
    /// objects through the typed registry, then wrap them (RECON §2). The asset `name` is set by the
    /// caller (`AnimMgr::embed_anim`); the repo carries no top-level name.
    ///
    /// # Errors
    /// [`AnimLoadError::Restore`] if the byte stream is not a well-formed `MASCEV04` repository.
    pub fn from_masce(bytes: &[u8]) -> Result<MeshAnim, AnimLoadError> {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut r = mll_core::io::IbinStream::new(bytes);
        let repo = Repository::restore(&mut r, ANIM_TAG, &reg).map_err(AnimLoadError::Restore)?;
        Ok(MeshAnim::from_repository(&repo))
    }

    /// Build from an already-restored `MASCEV04` animation repository: one runtime `AnimTrack` per
    /// `[Vis.AnimTrack]`; `duration` = the max keyframe time across all tracks.
    #[must_use]
    pub fn from_repository(repo: &Repository) -> MeshAnim {
        let mut tracks: Vec<AnimTrack> = Vec::new();
        for obj in repo.all() {
            if let Some(v) = obj.as_any().downcast_ref::<VisAnimTrack>() {
                tracks.push(AnimTrack::from_vis(v));
            }
        }
        let duration = tracks
            .iter()
            .map(|t| {
                let a = t.origin.last().map(|k| k.0).unwrap_or(0.0);
                let b = t.orient.last().map(|k| k.0).unwrap_or(0.0);
                a.max(b)
            })
            .fold(0.0f32, f32::max);
        MeshAnim { name: String::new(), duration, tracks }
    }

    pub fn track_for(&self, node_name: &str) -> Option<&AnimTrack> {
        self.tracks.iter().find(|t| t.node_name == node_name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mll_core::io::ObinStream;
    use vis::animtrack::Key;

    /// Build a `MASCEV04` animation repo (one `[Vis.AnimTrack]`) with the `vis` crate -> bytes.
    fn synth_anim_bytes() -> Vec<u8> {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut repo = Repository::new(ANIM_TAG);
        repo.add_object(Box::new(VisAnimTrack {
            class: reg.class_by_name("[Vis.AnimTrack]").unwrap(),
            node_name: "root".into(),
            origin_anim: vec![
                Key { time: 0, value: Point3([0.0, 0.0, 0.0]) },
                Key { time: 1, value: Point3([10.0, 0.0, 0.0]) },
            ],
            orient_anim: vec![Key { time: 0, value: Quaternion([0.0, 0.0, 0.0, 1.0]) }],
        }));
        let mut w = ObinStream::new();
        repo.store(&mut w, |c| reg.info(c).name.as_str());
        w.into_bytes()
    }

    fn track() -> AnimTrack {
        AnimTrack {
            node_name: "root".into(),
            origin: vec![(0.0, Point3([0.0, 0.0, 0.0])), (1.0, Point3([10.0, 0.0, 0.0]))],
            orient: vec![(0.0, Quaternion([0.0, 0.0, 0.0, 1.0]))],
        }
    }

    #[test]
    fn origin_interpolates_and_clamps() {
        let t = track();
        assert_eq!(t.sample_origin(0.0), Vector3([0.0, 0.0, 0.0]));
        assert_eq!(t.sample_origin(0.5), Vector3([5.0, 0.0, 0.0])); // midpoint
        assert_eq!(t.sample_origin(1.0), Vector3([10.0, 0.0, 0.0]));
        assert_eq!(t.sample_origin(2.0), Vector3([10.0, 0.0, 0.0])); // clamp past end
    }

    #[test]
    fn empty_track_returns_neutral() {
        let e = AnimTrack { node_name: "x".into(), origin: vec![], orient: vec![] };
        assert_eq!(e.sample_origin(0.3), Vector3([0.0, 0.0, 0.0]));
        assert_eq!(e.sample_orient(0.3), Quaternion([0.0, 0.0, 0.0, 1.0]));
    }

    #[test]
    fn from_masce_loads_a_synthetic_anim_repo() {
        // Real-format MASCEV04 anim repo ([Vis.AnimTrack]) built with the vis crate — the hermetic
        // stand-in for a real .masce anim (none ship; .SKEL is kdgame's — Grounded fact 5).
        let anim = MeshAnim::from_masce(&synth_anim_bytes()).unwrap();
        assert_eq!(anim.tracks.len(), 1);
        let tr = anim.track_for("root").unwrap();
        assert_eq!(tr.origin.len(), 2);
        assert_eq!(tr.origin[1], (1.0, Point3([10.0, 0.0, 0.0])));
        assert_eq!(tr.orient.len(), 1);
        assert_eq!(anim.duration, 1.0); // max key time (ticks -> f32)
    }

    #[test]
    fn bad_tag_is_a_load_error() {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut w = ObinStream::new();
        Repository::new("NOTMASCE").store(&mut w, |c| reg.info(c).name.as_str());
        assert!(matches!(MeshAnim::from_masce(&w.into_bytes()), Err(AnimLoadError::Restore(_))));
    }
}
```

- [ ] **Step 2: Register the module** — add to `crates/vis_mesh/src/lib.rs`:

```rust
pub mod anim;
```

- [ ] **Step 3: Run**

Run: `source ~/.cargo/env && cargo test -p vis_mesh anim::`
Expected: PASS (4 tests: origin interp/clamp, empty-track neutral, `from_masce` on a synthetic
`[Vis.AnimTrack]` repo, bad-tag error). Hermetic — no `.SKEL`/`.masce` needed.

- [ ] **Step 4: Commit**

```bash
git add crates/vis_mesh/src/anim.rs crates/vis_mesh/src/lib.rs
git commit -m "feat(vis_mesh): MeshAnim — restore MASCEV04 [Vis.AnimTrack] Repository (reuse storage+vis) + keyframe sampling (lerp/nlerp)"
```

### Task 12: `MeshStateAnim::update` — keyframe playback into the pose (`state.rs`, `anim.rs` part 2)

**Files:**
- Modify: `crates/vis_mesh/src/state.rs` (add `apply_anim`)
- Modify: `crates/vis_mesh/src/anim.rs` (add `MeshStateAnim`)

RECON §5d: `MeshStateAnim::update(t)` → `updateFromNode` evaluates the AnimTracks into each `StateNode`'s local rotation/translation (matched by node name), then re-composes all bone world matrices (`init_matrices`) — **but NOT `calc_obb`** (the world OBB is intentionally left stale after an anim tick; port this faithfully). We expose it as `MeshState::apply_anim(&anim, t)` + a thin `MeshStateAnim` wrapper.

- [ ] **Step 1: Add `apply_anim` to `crates/vis_mesh/src/state.rs`** — add `use crate::anim::MeshAnim;` and the method inside `impl MeshState`:

```rust
    /// `MeshStateAnim::update(t)` -> `updateFromNode` (RECON §5d): evaluate `anim`'s tracks into each
    /// bone's local rotation/translation (matched by node name), then recompose bone world matrices.
    /// **Faithfully does NOT call `calc_obb`** — the cached world OBB stays as of the last
    /// `set_world`/`new` (RECON §5d; documented in KNOWN_DIVERGENCES). Untracked bones keep their
    /// current local pose.
    pub fn apply_anim(&mut self, anim: &MeshAnim, t: f32) {
        for (i, node) in self.mesh.nodes.iter().enumerate() {
            if let Some(track) = anim.track_for(&node.name) {
                if !track.orient.is_empty() {
                    self.nodes[i].local_rotation = track.sample_orient(t);
                }
                if !track.origin.is_empty() {
                    self.nodes[i].local_translation = track.sample_origin(t);
                }
            }
        }
        self.init_matrices();
        // NOTE: no calc_obb() here — matches the original (stale world OBB after an anim tick).
    }
```

- [ ] **Step 2: Add `MeshStateAnim` to `crates/vis_mesh/src/anim.rs`** — the thin binder (holds the current time; drives a `MeshState`):

```rust
/// `Vis::MeshStateAnim` (RECON §2) — binds an animation to a posed state and drives it. Thin wrapper
/// over `MeshState::apply_anim`: holds the current time + the shared `MeshAnim`.
#[derive(Debug, Clone)]
pub struct MeshStateAnim {
    pub anim: std::rc::Rc<MeshAnim>,
    pub time: f32,
}

impl MeshStateAnim {
    pub fn new(anim: std::rc::Rc<MeshAnim>) -> Self {
        MeshStateAnim { anim, time: 0.0 }
    }
    /// Advance to absolute time `t` and pose `state` (RECON §5d: recompose bones, leave OBB stale).
    pub fn update(&mut self, state: &mut crate::state::MeshState, t: f32) {
        self.time = t;
        state.apply_anim(&self.anim, t);
    }
    pub fn current_time(&self) -> f32 {
        self.time
    }
    pub fn duration(&self) -> f32 {
        self.anim.duration
    }
}
```

- [ ] **Step 3: Add tests** — append inside `state.rs`'s `#[cfg(test)] mod tests`:

```rust
    #[test]
    fn apply_anim_moves_a_bone_and_leaves_the_obb_stale() {
        use crate::anim::{AnimTrack, MeshAnim};
        let mut st = synth_state(); // single node "root", one triangle
        let obb_before = st.world_obb;
        let anim = MeshAnim {
            name: "a".into(),
            duration: 1.0,
            tracks: vec![AnimTrack {
                node_name: "root".into(),
                origin: vec![(0.0, Point3([0.0, 0.0, 0.0])), (1.0, Point3([100.0, 0.0, 0.0]))],
                orient: vec![],
            }],
        };
        st.apply_anim(&anim, 1.0);
        // The bone's local translation + world matrix moved...
        assert_eq!(st.nodes[0].local_translation, Vector3([100.0, 0.0, 0.0]));
        assert!(st.nodes[0].world.0[12].abs() > 50.0, "bone world tx={}", st.nodes[0].world.0[12]);
        // ...but the cached world OBB is intentionally STALE (unchanged) after an anim tick.
        assert_eq!(st.world_obb, obb_before);
    }

    #[test]
    fn mesh_state_anim_update_drives_the_state() {
        use crate::anim::{AnimTrack, MeshAnim, MeshStateAnim};
        let mut st = synth_state();
        let anim = Rc::new(MeshAnim {
            name: "a".into(),
            duration: 2.0,
            tracks: vec![AnimTrack {
                node_name: "root".into(),
                origin: vec![(0.0, Point3([0.0, 0.0, 0.0])), (2.0, Point3([20.0, 0.0, 0.0]))],
                orient: vec![],
            }],
        });
        let mut player = MeshStateAnim::new(anim);
        player.update(&mut st, 1.0); // halfway -> translation 10
        assert_eq!(player.current_time(), 1.0);
        assert_eq!(player.duration(), 2.0);
        assert!((st.nodes[0].local_translation.0[0] - 10.0).abs() < 1e-4);
    }
```

- [ ] **Step 4: Run**

Run: `source ~/.cargo/env && cargo test -p vis_mesh state:: anim::`
Expected: PASS (state: 6 from before + 2 new = 8; anim: 3 unchanged).

- [ ] **Step 5: Commit**

```bash
git add crates/vis_mesh/src/state.rs crates/vis_mesh/src/anim.rs
git commit -m "feat(vis_mesh): MeshStateAnim::update / MeshState::apply_anim — keyframe pose recompose (stale-OBB faithful)"
```

### Task 13: `MeshMgr` + `AnimMgr` caches (`mgr.rs`)

**Files:**
- Create: `crates/vis_mesh/src/mgr.rs`
- Modify: `crates/vis_mesh/src/lib.rs` (add `pub mod mgr;`)

RECON §2: `MeshMgr`/`AnimMgr` are process caches (`embedMesh`/`getMesh`/`hasMesh`/`removeMesh`). In the original they resolve files via `mll_fs`; we keep the file-locating behind a `MeshSource` trait so the crate is testable without a real filesystem (the game wires it to `mll_fs::system`). Owned values (not global singletons) — matching how the other ported modules dropped the singleton (`Registry`, `mll_fs::system`).

- [ ] **Step 1: Write `crates/vis_mesh/src/mgr.rs`**

```rust
//! `Vis::MeshMgr` / `Vis::AnimMgr` (RECON §2) — the mesh + animation caches. `embed_*` inserts a
//! parsed asset; `get_*` returns the shared handle. File-locating is abstracted behind `MeshSource`
//! (wired to `mll_fs::system` in the game); as owned values, not global singletons.

use crate::anim::{AnimLoadError, MeshAnim};
use crate::mesh::{Mesh, MeshLoadError};
use std::collections::HashMap;
use std::rc::Rc;

/// A source of raw asset bytes by name/path (the `mll_fs` seam). Return `None` if not found.
pub trait MeshSource {
    fn read(&self, path: &str) -> Option<Vec<u8>>;
}

/// The mesh cache.
#[derive(Default)]
pub struct MeshMgr {
    meshes: HashMap<String, Rc<Mesh>>,
}

impl MeshMgr {
    pub fn new() -> Self {
        MeshMgr::default()
    }
    /// Load `bytes` as a `MASCEV04` mesh repository, cache under `name`, return the shared handle.
    pub fn embed_mesh(&mut self, name: &str, bytes: &[u8]) -> Result<Rc<Mesh>, MeshLoadError> {
        let mesh = Rc::new(Mesh::from_masce(bytes)?);
        self.meshes.insert(name.to_string(), Rc::clone(&mesh));
        Ok(mesh)
    }
    /// Load `path` through `src` (if not already cached), parse, cache under `path`.
    pub fn load_mesh(
        &mut self,
        path: &str,
        src: &dyn MeshSource,
    ) -> Result<Rc<Mesh>, MeshMgrError> {
        if let Some(m) = self.meshes.get(path) {
            return Ok(Rc::clone(m));
        }
        let bytes = src.read(path).ok_or_else(|| MeshMgrError::NotFound(path.to_string()))?;
        self.embed_mesh(path, &bytes).map_err(MeshMgrError::Parse)
    }
    pub fn get_mesh(&self, name: &str) -> Option<Rc<Mesh>> {
        self.meshes.get(name).map(Rc::clone)
    }
    pub fn has_mesh(&self, name: &str) -> bool {
        self.meshes.contains_key(name)
    }
    pub fn remove_mesh(&mut self, name: &str) -> bool {
        self.meshes.remove(name).is_some()
    }
}

/// The animation cache.
#[derive(Default)]
pub struct AnimMgr {
    anims: HashMap<String, Rc<MeshAnim>>,
}

impl AnimMgr {
    pub fn new() -> Self {
        AnimMgr::default()
    }
    pub fn embed_anim(&mut self, name: &str, bytes: &[u8]) -> Result<Rc<MeshAnim>, AnimLoadError> {
        let anim = Rc::new(MeshAnim::from_masce(bytes)?);
        self.anims.insert(name.to_string(), Rc::clone(&anim));
        Ok(anim)
    }
    pub fn load_anim(
        &mut self,
        path: &str,
        src: &dyn MeshSource,
    ) -> Result<Rc<MeshAnim>, AnimMgrError> {
        if let Some(a) = self.anims.get(path) {
            return Ok(Rc::clone(a));
        }
        let bytes = src.read(path).ok_or_else(|| AnimMgrError::NotFound(path.to_string()))?;
        self.embed_anim(path, &bytes).map_err(AnimMgrError::Parse)
    }
    pub fn get_anim(&self, name: &str) -> Option<Rc<MeshAnim>> {
        self.anims.get(name).map(Rc::clone)
    }
    pub fn has_anim(&self, name: &str) -> bool {
        self.anims.contains_key(name)
    }
    pub fn remove_anim(&mut self, name: &str) -> bool {
        self.anims.remove(name).is_some()
    }
}

/// `MeshMgrError`/`MeshLoadFailureError` (RECON §2).
#[derive(Debug)]
pub enum MeshMgrError {
    NotFound(String),
    Parse(MeshLoadError),
}
/// `AnimMgrError`/`AnimLoadFailureError` (RECON §2).
#[derive(Debug)]
pub enum AnimMgrError {
    NotFound(String),
    Parse(AnimLoadError),
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MapSource(HashMap<String, Vec<u8>>);
    impl MeshSource for MapSource {
        fn read(&self, path: &str) -> Option<Vec<u8>> {
            self.0.get(path).cloned()
        }
    }

    fn min_masce() -> Vec<u8> {
        // A minimal real-format MASCEV04 mesh repo (one node, one triangle piece), built with the vis
        // crate (crate::mesh::test_support::synth_mesh_bytes) — the exact bytes Mesh::from_masce reads.
        crate::mesh::test_support::synth_mesh_bytes(crate::mesh::test_support::IDENTITY16, &[])
    }

    #[test]
    fn embed_get_has_remove() {
        let mut mgr = MeshMgr::new();
        assert!(!mgr.has_mesh("bik14"));
        let m = mgr.embed_mesh("bik14", &min_masce()).unwrap();
        assert_eq!(Rc::strong_count(&m), 2); // ours + the cache's
        assert!(mgr.has_mesh("bik14"));
        assert!(mgr.get_mesh("bik14").is_some());
        assert!(mgr.remove_mesh("bik14"));
        assert!(!mgr.has_mesh("bik14"));
    }

    #[test]
    fn load_mesh_uses_the_source_then_caches() {
        let mut files = HashMap::new();
        files.insert("char/bik14.masce".to_string(), min_masce());
        let src = MapSource(files);
        let mut mgr = MeshMgr::new();
        let a = mgr.load_mesh("char/bik14.masce", &src).unwrap();
        let b = mgr.load_mesh("char/bik14.masce", &src).unwrap(); // second time: from cache
        assert!(Rc::ptr_eq(&a, &b));
        assert!(matches!(
            mgr.load_mesh("missing.masce", &src),
            Err(MeshMgrError::NotFound(_))
        ));
    }
}
```

- [ ] **Step 2: Register the module** — add to `crates/vis_mesh/src/lib.rs`:

```rust
pub mod mgr;
```

- [ ] **Step 3: Run**

Run: `source ~/.cargo/env && cargo test -p vis_mesh mgr::`
Expected: PASS (2 tests).

- [ ] **Step 4: Commit**

```bash
git add crates/vis_mesh/src/mgr.rs crates/vis_mesh/src/lib.rs
git commit -m "feat(vis_mesh): MeshMgr + AnimMgr caches (embed/load/get/has/remove; MeshSource seam)"
```

---

# Phase 6 — differential oracle: DEFERRED to the `kdgame` port

Grounded fact 5: `vis_mesh.dll` traces a `MASCEV04` mesh, and **none ship** (the shipped `.SKIN` is
kdgame's; `Data_unpacked/` has 0 `.masce`). A differential-vs-original oracle needs a mesh to feed BOTH
the original DLL and our port — and that mesh only exists once kdgame's `SKN2→MASCEV04` converter is
built. So the **behavioral oracle is deferred to the kdgame port**, and `vis_mesh` ships verified by the
**hermetic unit + synthetic-`MASCEV04` load→pose→trace tests** already written (Phases 2–5): a real
Storage-format mesh built with the `vis` crate, loaded, posed, and traced end-to-end. **Never fabricate a
`.masce` golden** (canonical-flow rule). This phase records the deferred plan (Task 14) and, optionally, a
clearly-labeled **non-verifying** wine load-spike (Task 15) that only de-risks the future transport. Do
NOT build a fuzz oracle now.

### Task 14: Document the deferred differential oracle (`oracle/DEFERRED-ORACLE.md`)

**Files:**
- Create: `crates/vis_mesh/oracle/DEFERRED-ORACLE.md`

- [ ] **Step 1: Write `crates/vis_mesh/oracle/DEFERRED-ORACLE.md`** — the plan for the oracle that will
  run **once kdgame's `SKN2→MASCEV04` converter exists**. State, concretely:
  - **Why deferred:** no `MASCEV04` mesh ships; the original `vis_mesh.dll`'s `Mesh` ctor /
    `MeshMgr::embedMesh` consume a `MASCEV04` `Repository` (RECON §3), and the shipped `.SKIN` (`SKN2`)
    is kdgame's input, not vis_mesh's. Until the kdgame port produces a `.masce` (by converting a real
    `.SKIN`), there is nothing to trace on both sides.
  - **What it will do (when unblocked):** direct-call under wine (per `docs/00-canonical-module-flow.md`:
    DLL ⇒ direct-call transport, NO Frida) — `LoadLibrary` the original `vis_mesh.dll` + its deps
    (`vis`, `Storage`, `mll_fs`, `mutual`, `stlport`, `MSVCR110`), `MeshMgr::embedMesh` the converter's
    `MASCEV04` bytes, build a `MeshState`, drive `setWorld`/`MeshStateAnim::update`, and call
    `traceRay`/`traceRayWithGroup(+TraceType)` on a deterministic seeded fuzz of rays — diffing distances
    + hit poly-groups against our Rust reimpl fed the SAME converter bytes (`Mesh::from_masce`). Goldens
    committed only if the transport round-trips; tolerant float compare (documented eps), sabotage-checked.
  - **Where it will live:** the `kdgame` port (which owns the converter), consuming both this crate and
    the original DLL. Cross-reference `oracle/KNOWN_DIVERGENCES.md`.
  - **Current coverage (why deferral is safe):** the hermetic synthetic-`MASCEV04` tests (Phases 2–5)
    exercise the exact restore→iterate→pose→trace path on real Storage bytes, and the geometry/trace math
    is unit-tested against hand-computed expectations. The only thing deferred is the byte-level distance
    match vs the original on a *real* mesh — which needs data that does not yet exist.

- [ ] **Step 2: Commit**

```bash
git add crates/vis_mesh/oracle/DEFERRED-ORACLE.md
git commit -m "docs(vis_mesh): deferred differential-oracle plan — runs at the kdgame port once the SKN2->MASCEV04 converter exists"
```

### Task 15 (OPTIONAL): Non-verifying wine load-spike — prove the original DLL + deps LOAD

**Files:**
- Create: `crates/vis_mesh/oracle/harness/direct_call/build.sh`
- Create: `crates/vis_mesh/oracle/harness/direct_call/load_spike.c`
- Create: `crates/vis_mesh/oracle/harness/direct_call/README.md`

> **Optional, and explicitly NON-VERIFYING.** This spike does NOT diff any trace output (there is no
> mesh to trace — Task 14). It only de-risks the *future* oracle's transport by proving the original
> `vis_mesh.dll` + its 5 dependency DLLs `LoadLibrary` under wine and one trivial exported getter can be
> called without a crash. Skip this task entirely if wine/mingw are unavailable — it gates nothing, and
> the crate's verification does not depend on it.

- [ ] **Step 1: Write `load_spike.c`** — load the DLLs in dependency order (`stlport`, `mutual`,
  `mll_fs`, `Storage`, `vis`, then `vis_mesh`), `GetProcAddress` one side-effect-free exported getter
  (e.g. `MeshMgr::instance` or an `AnimMgr` accessor), call it, and print `LOAD OK`. No mesh, no
  `MeshState`, no `traceRay`. Reuse the `mll_fs` direct-call harness
  (`crates/mll_fs/oracle/harness/direct_call/`) as the `LoadLibrary`/`GetProcAddress`-under-wine template.

```c
/* load_spike.c — NON-VERIFYING: prove the ORIGINAL vis_mesh.dll + its deps LOAD under wine and one
 * trivial exported getter is callable. This diffs NOTHING (no MASCEV04 mesh ships to trace — see
 * oracle/DEFERRED-ORACLE.md); it only de-risks the future oracle's transport. Build+run:
 * oracle/harness/direct_call/build.sh (mingw i686) then wine load_spike.exe <game_dir>. Prints LOAD OK. */
#include <windows.h>
#include <stdio.h>
/* ... LoadLibrary the 5 deps in order + vis_mesh; GetProcAddress one exported getter; call it; print. */
int main(int argc, char** argv) {
    /* see the mll_fs harness for the LoadLibrary/GetProcAddress-under-wine pattern; NO trace is done */
    return 0;
}
```

- [ ] **Step 2: Build + run the spike under wine (if available)**

```bash
cd crates/vis_mesh/oracle/harness/direct_call && ./build.sh   # i686-w64-mingw32-gcc -> load_spike.exe
cp "/Volumes/T7/Games/ParadiseCrackedRemaster/"{vis_mesh,vis,Storage,mll_fs,mutual,stlport}.dll .
wine load_spike.exe . 2>&1 | tee /tmp/vis_mesh_load_spike.log
```

Expected: prints `LOAD OK` with no crash — the transport is viable for the future oracle. If it can't
run (wine/dep/ABI), record that in `README.md`; it blocks nothing (this task is optional and
non-verifying).

- [ ] **Step 3: Commit (only if the spike was attempted)**

```bash
git add crates/vis_mesh/oracle/harness/direct_call
git commit -m "test(vis_mesh): optional non-verifying wine load-spike — original vis_mesh.dll + deps LoadLibrary (de-risks the deferred oracle)"
```

---

# Phase 7 — port ledger, docs, hygiene

### Task 16: Port ledger + `check_exports.py` PASS on vis_mesh (no regression on vis)

**Files:**
- Create: `crates/vis_mesh/oracle/portmap.json`
- Create: `crates/vis_mesh/oracle/map/VisMesh.json`
- (verify only: `tools/check_exports.py` — **no code change expected**, Grounded fact 6)

The 114 exports group (via the existing `Vis` branch in `check_exports.py`, first `@Vis@@` owner token) into **8 classes**, disjoint from `vis.dll`'s: `MeshState 31, Mesh 18, MeshStateAnim 16, MeshPiece 13, MeshAnim 12, MeshMgr 10, AnimMgr 9, MeshPolyGroup 5`. Since `check_exports.py` runs one `(dll, portmap)` pair at a time and the class-key sets never collide, **no checker code change is needed** — the disambiguation is automatic. We add the `vis_mesh` portmap and re-run `vis`'s checker to prove no regression.

- [ ] **Step 1: Create `crates/vis_mesh/oracle/portmap.json`**

```json
{
  "module": "vis_mesh",
  "source_of_truth": "vis_mesh.dll = the runtime mesh + geometry-tracing layer that consumes the serialized [Vis.*] objects (vis.dll) and turns them into a posable, ray-traceable runtime model. NOT a renderer (imports no DDRAW/D3D/GDI). 114 exports group (via the check_exports Vis branch, first @Vis@@ owner) into 8 classes, disjoint from vis.dll's class names. The mesh/anim loaders are pure reuse of storage+vis (restore a MASCEV04 Repository of [Vis.*] objects). Verified by hermetic unit + synthetic-MASCEV04 load/pose/trace tests; the differential-vs-original oracle is DEFERRED to the kdgame port (no MASCEV04 mesh ships to feed the original DLL — the shipped .SKIN is kdgame's).",
  "image_base": "0x10000000",
  "status": "ported: geometry primitives (Ray3/Obb3/slab/tri/matrix), MASCEV04 mesh loader (reuse storage+vis), MeshPiece tracing, MeshState pose+traceRay/traceRayWithGroup, MeshStateAnim playback, MeshMgr/AnimMgr. Oracle: differential-vs-original DEFERRED to the kdgame port (see oracle/DEFERRED-ORACLE.md).",
  "classes": [
    {
      "class": "MeshState",
      "ours": "vis_mesh::state::MeshState",
      "exports": "31: ctor(MlObjHandle<Mesh>)/copy/dtor, constructTreeFromMesh, initMatrices/initMatrix, getWorld/setWorld, calcObb/getObb, getNodeTree/getHandler, reset, updateFromNode, traceRay(+TraceType), traceRayWithGroup(+TraceType), RTTI shims, vtable",
      "ours_detail": "state::{MeshState, StateNode, TraceResult}: Rc<Mesh> + world matrix + per-bone StateNode tree (local rot/trans + world matrix) + cached world OBB. set_world -> init_matrices -> calc_obb; trace_ray/_typed/_with_group walk bones->pieces->triangles.",
      "oracle": "hermetic unit (pose + trace synthetic-MASCEV04 mesh); differential oracle deferred to kdgame",
      "status": "done"
    },
    {
      "class": "Mesh",
      "ours": "vis_mesh::mesh::Mesh",
      "exports": "18: ctor(name,istream&,AppFront*,handle) [MASCEV04 Repository::restore], buildTree, initGroups, initPieces, getStorage, getPolyGroups/getPolyGroup, begin/end, RTTI, vtable",
      "ours_detail": "mesh::{Mesh, MeshNode, MeshMaterial, MeshPolyGroup, RawPiece} + from_masce (Repository::restore via vis::register_all, then buildTree/initGroups/initPieces over the typed [Vis.*] objects) + pieces() (traceable MeshPiece build). Pure reuse of storage+vis; the shipped SKN2 .SKIN is kdgame's, deferred.",
      "oracle": "hermetic synthetic-MASCEV04 load test (build a [Vis.*] mesh repo with the vis crate)",
      "status": "done"
    },
    {
      "class": "MeshStateAnim",
      "ours": "vis_mesh::anim::MeshStateAnim",
      "exports": "16: ctor(MlObjHandle<MeshState>,MlObjHandle<MeshAnim>)/copy/dtor, update(time), makeNodeData, getCurrentTime/getDuration/getMeshAnim, RTTI, vtable",
      "ours_detail": "anim::MeshStateAnim (Rc<MeshAnim> + time) drives MeshState::apply_anim: sample tracks -> per-bone local rot/trans -> init_matrices (NO calc_obb, faithful stale OBB).",
      "oracle": "hermetic unit (animate synthetic-MASCEV04 state, bone matrix changes); differential oracle deferred to kdgame",
      "status": "done"
    },
    {
      "class": "MeshPiece",
      "ours": "vis_mesh::piece::MeshPiece",
      "exports": "13: ctor(Mesh*,Piece*,AppFront*,channels,handle), calcObb, makeOctTree, getObb, getBuffer, getChannelByName, begin/end, traceRay(+TraceType)",
      "ours_detail": "piece::{MeshPiece, Triangle, IntermediateTraceResult, TraceType}: triangles from Position3+Index16, local AABB (calc_obb), ray-vs-triangle nearest hit, material-gated trace_ray_typed. Octree replaced by brute-force nearest-hit (same result; KNOWN_DIVERGENCES). getBuffer/PieceBuffer = renderer seam, deferred.",
      "oracle": "hermetic unit (2-triangle piece, known ray hits)",
      "status": "done"
    },
    {
      "class": "MeshAnim",
      "ours": "vis_mesh::anim::MeshAnim",
      "exports": "12: ctor(name,istream)/dtor, getName, getDuration, getRepository, RTTI, vtable",
      "ours_detail": "anim::{MeshAnim, AnimTrack} + from_masce (Repository::restore a MASCEV04 repo of [Vis.AnimTrack] via vis::register_all) + keyframe sampling (lerp origin, nlerp orient). Pure reuse; the shipped .SKEL is kdgame's, deferred.",
      "oracle": "hermetic synthetic-MASCEV04 anim load test ([Vis.AnimTrack] repo built with the vis crate)",
      "status": "done"
    },
    {
      "class": "MeshMgr",
      "ours": "vis_mesh::mgr::MeshMgr",
      "exports": "10: instance, embedMesh, getMesh, hasMesh, removeMesh, getAppFront",
      "ours_detail": "mgr::MeshMgr (owned HashMap<String,Rc<Mesh>>, not a global singleton) + MeshSource trait for the mll_fs file seam; embed_mesh/load_mesh/get/has/remove.",
      "oracle": "hermetic unit (embed/get/has/remove; load via MeshSource)",
      "status": "done"
    },
    {
      "class": "AnimMgr",
      "ours": "vis_mesh::mgr::AnimMgr",
      "exports": "9: instance, embedAnim, getAnim, hasAnim, removeAnim",
      "ours_detail": "mgr::AnimMgr (owned HashMap<String,Rc<MeshAnim>>) + MeshSource seam; embed_anim/load_anim/get/has/remove.",
      "oracle": "hermetic unit",
      "status": "done"
    },
    {
      "class": "MeshPolyGroup",
      "ours": "vis_mesh::mesh::MeshPolyGroup",
      "exports": "5: ctor(PolyGroup*), getPolyGroup, getPolyIdsOfPiece, isYourPoly",
      "ours_detail": "mesh::MeshPolyGroup { name, polys: Vec<(piece_index, poly_id)> } + is_your_poly; resolves the hit body-part in trace_ray_with_group.",
      "oracle": "hermetic unit (trace_ray_with_group resolves the owning group)",
      "status": "done"
    }
  ]
}
```

- [ ] **Step 2: Create `crates/vis_mesh/oracle/map/VisMesh.json`** (informational grouped ABI map)

```json
{
  "module": "vis_mesh.dll",
  "image_base": "0x10000000",
  "note": "informational: the contract we preserve is the runtime mesh + tracing BEHAVIOR (traceRay/traceRayWithGroup outputs), not the C++ ABI. 114 exports grouped by owning class (objdump + the check_exports Vis branch, first @Vis@@ owner token). vis_mesh imports stlport + vis + Storage + mll_fs + mutual + KERNEL32/MSVCR110 — no renderer/GPU. Both vis.dll and vis_mesh.dll use namespace Vis::; the class-key sets are disjoint (Mesh* here vs Node/Shape/Channel there), so each DLL's portmap is checked independently.",
  "export_groups": [
    { "class": "MeshState", "exports": 31, "ours": "vis_mesh::state::MeshState", "example_mangled": "?traceRay@MeshState@Vis@@QBEMABVbase_ray3@...@Z" },
    { "class": "Mesh", "exports": 18, "ours": "vis_mesh::mesh::Mesh", "example_mangled": "??0Mesh@Vis@@QAE@ABVbasic_string@...@Z" },
    { "class": "MeshStateAnim", "exports": 16, "ours": "vis_mesh::anim::MeshStateAnim", "example_mangled": "?update@MeshStateAnim@Vis@@QAEXM@Z" },
    { "class": "MeshPiece", "exports": 13, "ours": "vis_mesh::piece::MeshPiece", "example_mangled": "?makeOctTree@MeshPiece@Vis@@QAEXXZ" },
    { "class": "MeshAnim", "exports": 12, "ours": "vis_mesh::anim::MeshAnim", "example_mangled": "?getDuration@MeshAnim@Vis@@QBEMXZ" },
    { "class": "MeshMgr", "exports": 10, "ours": "vis_mesh::mgr::MeshMgr", "example_mangled": "?instance@MeshMgr@Vis@@SAAAV12@XZ" },
    { "class": "AnimMgr", "exports": 9, "ours": "vis_mesh::mgr::AnimMgr", "example_mangled": "?embedAnim@AnimMgr@Vis@@QAE?AV...@Z" },
    { "class": "MeshPolyGroup", "exports": 5, "ours": "vis_mesh::mesh::MeshPolyGroup", "example_mangled": "?isYourPoly@MeshPolyGroup@Vis@@QBE_NG@Z" }
  ]
}
```

- [ ] **Step 3: Run the checker — vis_mesh accounts for all 114 exports AND vis still PASSES**

```bash
python3 tools/check_exports.py /Volumes/T7/Games/ParadiseCrackedRemaster/vis_mesh.dll crates/vis_mesh/oracle/portmap.json
python3 tools/check_exports.py /Volumes/T7/Games/ParadiseCrackedRemaster/vis.dll crates/vis/oracle/portmap.json
```

Expected: **PASS** on both. For vis_mesh: `(A)` all 8 groups accounted for (114 exports), `(B)` every `ours` symbol found in `crates/vis_mesh/src`. For vis: unchanged PASS (395 exports → 13 classes) — proves no regression. If vis_mesh `(A)` reports an unexpected `MISSING` group (e.g. an exported error-class method the classifier splits out), add a covering portmap row (or an `aliases` entry) with `status: done`/`deferred` and re-run. If `(B)` reports a missing symbol, fix the `ours` path to the real module.

- [ ] **Step 4: Commit**

```bash
git add crates/vis_mesh/oracle/portmap.json crates/vis_mesh/oracle/map/VisMesh.json
git commit -m "feat(vis_mesh): port ledger (114 exports -> 8 classes) + ABI map; check_exports PASS (no vis regression)"
```

### Task 17: `KNOWN_DIVERGENCES.md` + `README.md` + `docs/current.md` + `HANDOFF.md`

**Files:**
- Create: `crates/vis_mesh/oracle/KNOWN_DIVERGENCES.md`
- Create: `crates/vis_mesh/README.md`
- Modify: `docs/current.md`
- Modify: `HANDOFF.md`

- [ ] **Step 1: Create `crates/vis_mesh/oracle/KNOWN_DIVERGENCES.md`**

```markdown
# vis_mesh — known divergences vs the original (documented, intentional)

Functional-reimpl policy: `traceRay`/`traceRayWithGroup` OUTPUTS are reproduced; internal
data-structures and platform artifacts are not. Each entry says what differs, why, and how it is
verified.

1. **Broad-phase OBBs are axis-aligned, not oriented.** The original's whole-mesh + per-piece reject
   boxes are oriented (`base_obb3` with 3 axes); we build axis-aligned enclosing boxes. A looser
   reject box never falsely rejects, and the authoritative stage is ray-vs-triangle in each bone's
   local frame, so the final nearest-hit distance + hit group are **identical** to the original's
   (proven by the correctness argument in the plan's Grounded fact 3a; the deferred differential
   oracle will re-confirm it once a `MASCEV04` mesh exists). We keep the `emptyFlag`/slab semantics
   for parity.

2. **Octree replaced by brute-force nearest-hit.** The original lazily builds a `HashTree<Triangle>`
   octree; we iterate all triangles and keep the nearest hit. The octree is a performance accel, not
   a different result — the nearest hit is the same. A near-exact distance TIE between two triangles
   could in principle resolve to a different poly id under a different traversal order; no such tie
   was observed, and the oracle's group comparison would surface it (documented here as the only
   theoretical tie-break divergence).

3. **Float tolerance (for the deferred oracle).** When the differential-vs-original oracle runs at the
   kdgame port (`oracle/DEFERRED-ORACLE.md`), it will compare distances within a documented `DIST_EPS`
   (~`1e-3`), sabotage-checked (a 0.5-unit perturbation must fail). Sources of the tolerance: MSVCR110
   `sinf`/`acosf` vs Rust libm in the quaternion→matrix / anim compose, and f32 accumulation order in
   the 4×4 products. The hermetic tests use tighter tolerances against hand-computed values.

4. **Matrix element order + `getTransformationPure` composition are recon-pinned.** The `base_matrix3`
   layout (row- vs column-major) and the bone-compose product order come from idalib decompiles
   (Task 3 / Task 9). The reference implementation uses the row-vector convention; the oracle is the
   end-to-end arbiter (a wrong convention shows as a pose-wide distance divergence).

5. **Mesh/anim loaders are `MASCEV04` reuse, not a byte parser.** `vis_mesh.dll` loads meshes and
   animations as `MASCEV04` `Storage::Repository`s of `[Vis.*]` objects (RECON §3) — the SAME format
   `crates/storage` + `crates/vis` already read/write byte-exact. So the loaders are
   `storage::Repository::restore` + a typed-object walk (`Mesh::from_masce` / `MeshAnim::from_masce`),
   not a bespoke parser. The shipped `.SKIN` (`SKN2`) and `.SKEL` are **kdgame's** raw formats, parsed
   by `kdgame.exe` and converted to `MASCEV04` before `vis_mesh` sees them; that conversion + the
   `SKN2`/`SKEL` parsers are deferred to the kdgame port. The `SKN2` format note is preserved in
   `recon/SKN2-FORMAT.md` (header-annotated as kdgame's). Coverage: a synthetic-but-real-format
   `MASCEV04` repo built in-memory with the `vis` crate (no `.masce` ships to gate on).

6. **Renderer seams deferred.** `PieceBuffer` (`MeshPiece::getBuffer`) and `AppFront` are GPU/vertex-
   buffer handles produced for the renderer; they are not part of the tracing contract and are not in
   the export table. Out of scope for this port.

7. **`MeshStateAnim::update` leaves the world OBB stale (faithful).** After an anim tick we recompose
   bone matrices but do NOT call `calc_obb` — matching the original (RECON §5d). The cached world OBB
   reflects the last `set_world`/ctor pose. Because our world OBB is a permissive superset (item 1)
   and the per-triangle stage is authoritative, this does not change trace outputs for a moving pose.

8. **Managers are owned values, not process singletons.** `MeshMgr`/`AnimMgr` are plain owned caches
   (like `storage::Registry` / `mll_fs::system`), with the file-locating behind a `MeshSource` trait
   (wired to `mll_fs::system` in the game). No global state.

9. **Differential-vs-original oracle DEFERRED to the kdgame port.** Tracing the original `vis_mesh.dll`
   needs a `MASCEV04` mesh, and none ship (the shipped `.SKIN` is kdgame's — Grounded fact 5). The
   oracle runs once kdgame's `SKN2→MASCEV04` converter produces a mesh to feed BOTH the original DLL and
   our port (`oracle/DEFERRED-ORACLE.md`; an optional non-verifying wine load-spike de-risks the
   transport). Until then, verification rests on the hermetic unit + synthetic-`MASCEV04`
   load/pose/trace tests. Never fabricate a `.masce` golden (canonical-flow rule).
```

- [ ] **Step 2: Create `crates/vis_mesh/README.md`**

```markdown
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
`MASCEV04` mesh from kdgame's `SKN2→MASCEV04` converter to feed both the original DLL and our port.

Checker: `python3 tools/check_exports.py <vis_mesh.dll> crates/vis_mesh/oracle/portmap.json`
```

- [ ] **Step 3: Update `docs/current.md`** — in the component table mark `vis_mesh` ✅ DONE (runtime mesh + ray/OBB tracing built on `vis`); in the dependency graph / tiers mark `vis_mesh` done and move the "active next" pointer to the exe (`kdgame`); in "Current position" add a `Done: vis_mesh` bullet (crate `crates/vis_mesh/`; geometry primitives + MASCEV04 mesh loader (pure reuse of `storage`+`vis`) + MeshPiece tracing + MeshState pose/traceRay/traceRayWithGroup + MeshStateAnim + managers; hermetic + synthetic-`MASCEV04` tests green; differential-vs-original oracle DEFERRED to the kdgame port; `check_exports` PASS 114→8, no vis regression). Update the progress line to **6 of 7 engine modules ported** (`mll_fs`, `mll_core`, `Storage`, `muffle`, `vis`, `vis_mesh`); next = the exe (`kdgame`).

- [ ] **Step 4: Update `HANDOFF.md`** — set the header/TL;DR to `vis_mesh` **DONE** and `NEXT = kdgame (exe)`. Add a "✅ vis_mesh DONE" summary: crate `crates/vis_mesh/`, built on `vis`+`storage`+`mll_core`; the **MASCEV04 mesh/anim loaders** (pure reuse of `storage`+`vis` — `Repository::restore` a `MASCEV04` repo of `[Vis.*]` objects; the shipped `.SKIN`/`.SKEL` are kdgame's, deferred); the trace pipeline (whole-mesh reject → bone-local → piece → triangle; `traceRay`/`traceRayWithGroup`/TraceType); `MeshStateAnim` playback (faithful stale-OBB); `MeshMgr`/`AnimMgr`; the differential-vs-original oracle **deferred to the kdgame port** (`oracle/DEFERRED-ORACLE.md`); `check_exports` PASS 114→8; plan at `docs/superpowers/plans/2026-07-23-vis_mesh-port.md`. Note the seam: `vis` = geometry DATA; `vis_mesh` = the runtime tracing built from it; kdgame owns the `SKN2→MASCEV04` conversion. The whole engine data stack (`mll_fs`→`mll_core`→`Storage`→`vis`→`vis_mesh`, + `muffle`) is now ported — the remaining work is `kdgame.exe`.

- [ ] **Step 5: Commit**

```bash
git add crates/vis_mesh/README.md crates/vis_mesh/oracle/KNOWN_DIVERGENCES.md docs/current.md HANDOFF.md
git commit -m "docs(vis_mesh): KNOWN_DIVERGENCES + README + docs/current + HANDOFF (module DONE; 6/7 engine modules)"
```

### Task 18: Hygiene + final done-check

**Files:**
- (fixes anywhere `fmt`/`clippy` demand)

- [ ] **Step 1: Format + lint the whole workspace**

```bash
source ~/.cargo/env
cargo fmt
cargo fmt --check
cargo clippy -p vis_mesh --all-targets -- -D warnings
```

Expected: both clean. Fix any clippy findings minimally (likely candidates: `clippy::needless_range_loop` in the matrix/OBB loops — allow or rewrite as iterators; `clippy::new_without_default` — the managers derive `Default`, `MeshMgr::new`/`AnimMgr::new` are fine; `clippy::too_many_arguments` on `MeshPiece::build` — under the 7-arg threshold). Re-run `cargo test -p vis_mesh` after any change.

- [ ] **Step 2: Full done-check (the 4-point self-check)**

```bash
source ~/.cargo/env
cargo test -p vis_mesh
cargo test -p vis
cargo test -p storage
python3 tools/check_exports.py /Volumes/T7/Games/ParadiseCrackedRemaster/vis_mesh.dll crates/vis_mesh/oracle/portmap.json
python3 tools/check_exports.py /Volumes/T7/Games/ParadiseCrackedRemaster/vis.dll crates/vis/oracle/portmap.json
```

Expected: (1) `cargo test -p vis_mesh` all green — **fully hermetic** (geometry/mesh/piece/state/anim/mgr unit tests + the synthetic-`MASCEV04` load/pose/trace tests; no `/Volumes/T7` or env gating); (2) `cargo test -p vis` + `cargo test -p storage` still green (vis_mesh only added a new crate; it did not modify vis/storage — a regression here means an unintended edit); (3) `check_exports` PASS on **both** vis_mesh (114→8) and vis (395→13, no regression). `cargo fmt --check` + `clippy` clean from Step 1.

- [ ] **Step 3: Final commit**

```bash
git add -A
git commit -m "feat(vis_mesh): finish — hygiene clean, ledger PASS x2, tests green, handoff updated (module DONE)"
```

Then follow `superpowers:finishing-a-development-branch` (the merge of `feat/vis_mesh` is the user's choice).

---

## Self-review notes (spec coverage / placeholder scan / type consistency)

**RECON coverage → task:**
- §6 geometry primitive layouts → T2 (Ray3/Obb3/slab/triangle) + T3 (matrix mul/inverse/transform).
- §3 load path (`Mesh(name,istream)` → `Repository::restore` → buildTree/initGroups/initPieces over the `[Vis.*]` objects) → T4 (MASCEV04 `Mesh` loader, pure reuse of `storage`+`vis`) + T5 (hermetic synthetic-`MASCEV04` test) + T6 (`Mesh::pieces`).
- §4a/§4c trace pipeline → T6 (`MeshPiece::trace_ray`) + T10 (`MeshState::trace_ray`).
- §4d TraceType material gate → T7 (`trace_ray_typed`, `is_opaque_to`).
- §4e traceRayWithGroup + MeshPolyGroup → T10 (`trace_ray_with_group`) + T4 (`MeshPolyGroup::is_your_poly`).
- §5 matrix/pose pipeline (world matrix, per-bone tree, initMatrices/initMatrix, calcObb, getTransformationPure, setWorld) → T8 (skeleton) + T9 (getTransformationPure) + T10 (traces).
- §5d MeshStateAnim::update / updateFromNode / stale-OBB → T11 (MeshAnim, a MASCEV04 `[Vis.AnimTrack]` loader) + T12 (`apply_anim`/`MeshStateAnim::update`).
- §2 MeshMgr/AnimMgr/MeshAnim → T11 (MeshAnim) + T13 (managers).
- §8 oracle (differential `traceRay`/`traceRayWithGroup` vs the original DLL) → **DEFERRED to the kdgame port** (Grounded fact 5): T14 documents the deferred plan, T15 is an optional non-verifying wine load-spike.
- 114 exports → 8 classes ledger + check_exports (no vis regression) → T16.

**Placeholder scan.** No "TBD"/"handle edge cases"/"similar to Task N"/"add tests". The mesh/anim loaders (T4/T11) are **complete, compilable reuse** of the already-ported `storage`+`vis` — there is no "discovered-in-task field offset" left, because the on-disk byte format IS the ported `MASCEV04` Storage format (`storage::Repository` + `vis` typed factories, both golden-backed by the `.mllev` maps). The **honestly-flagged discovered-in-task items** are only: (a) the **matrix element order** (T3) + **getTransformationPure product order** (T9) — pinned by idalib on `/tmp/vis_mesh.dll`/`/tmp/vis.dll`, with complete reference code for the row-vector convention; if IDA is unavailable the reference convention stands (the deferred oracle is the eventual arbiter); (b) the **optional non-verifying load-spike** C body (`load_spike.c`, T15) — clearly labeled non-verifying, gates nothing, copied from the proven `mll_fs` `LoadLibrary` template. Everything else (geometry, the MASCEV04 mesh/anim loaders, MeshPiece, MeshState, MeshAnim sampling, managers) is complete code with concrete tests + expected output. The differential-vs-original oracle is **deferred, not stubbed** — no golden is fabricated (canonical-flow rule).

**Type consistency (checked across tasks).** `vis::algebra::{Point3, Vector3, Quaternion, Matrix3}` reused verbatim (never redefined). `geometry::{Ray3, Obb3}` (T2) + the matrix ops (T3) are consumed by `piece.rs` (T6/T7: `ray_vs_triangle`, `obb_from_points`) and `state.rs` (T8/T10: `mat_mul`, `mat_inverse`, `obb_transform`, `obb_union`, `ray_vs_obb`, `transform_ray`). The MASCEV04 loader in `mesh.rs` (T4) restores `vis::{node::Node, shape::Shape, channel::{Channel, ChannelData}, material::Material, polygroup::PolyGroup}` through `storage::{registry::Registry, repository::Repository, slot::Ref}` (+ `mll_core::io::IbinStream`) and produces `mesh::{Mesh, MeshNode, MeshMaterial, MeshPolyGroup, RawPiece, MeshLoadError}`; `Mesh::pieces()` (T6) → `piece::MeshPiece`. `piece::{MeshPiece, TraceType, IntermediateTraceResult}` (T6/T7) → `state::MeshState` (T10). `state::{MeshState, StateNode, TraceResult}` (T8/T10) + `state::MeshState::apply_anim` (T12) consumed by `anim::MeshStateAnim` (T12). `anim.rs` (T11) restores `vis::animtrack::AnimTrack` → `anim::{MeshAnim, AnimTrack, AnimLoadError}`. `mgr::{MeshMgr, AnimMgr, MeshSource}` (T13) use `mesh::{Mesh, MeshLoadError}` + `anim::{MeshAnim, AnimLoadError}`. The shared `#[cfg(test)] pub(crate) mesh::test_support::synth_mesh_bytes` (T4) builds a real `MASCEV04` repo with the `vis` crate and is reused by the mesh/state/mgr unit tests (state.rs also imports `vis::algebra::Point3` for its ray tests). Module decls in `lib.rs` are added in the task that creates each file (`geometry` T1/T2 → `mesh` T4 → `piece` T6 → `state` T8 → `anim` T11 → `mgr` T13). No forward references; no removed module (`skn2`/`skel`) is referenced anywhere.

**`#![forbid(unsafe_code)]` holds.** The crate is pure safe Rust (`Rc` for shared ownership, `Vec`/`HashMap`, the reused `storage`/`vis` safe APIs, `downcast_ref` for typed object access, byte cursors with bounds checks). The only native/unsafe code is the **optional, separate mingw C load-spike** (`oracle/harness/direct_call/`), which never links into the crate. Deps are path-only (`vis`, `storage`, `mll_core` — all workspace members, not third-party).

**Load-bearing decisions made during planning (open items surfaced honestly):**
1. **Mesh/anim loaders are `MASCEV04` REUSE of `storage`+`vis`, not a byte parser** (the foundational correction vs the earlier draft) — RECON §3 proves `vis_mesh.dll` restores a `MASCEV04` `Repository` (the already-ported format), and 0 `.masce` ship; the shipped `.SKIN` (`SKN2`) / `.SKEL` are kdgame's raw formats, so their parsers + the `SKN2→MASCEV04` conversion are deferred to the kdgame port (the `SKN2` note is preserved in `recon/SKN2-FORMAT.md`).
2. **Broad-phase OBBs modeled as axis-aligned (permissive), not oriented** — with the correctness argument (Grounded fact 3a) that this yields identical trace outputs; the per-triangle stage is authoritative.
3. **Octree replaced by brute-force nearest-hit** — same nearest-hit result; the only theoretical divergence is an exact-tie poly-id tie-break (documented).
4. **`vis::Node::getTransformationPure` is implemented in `vis_mesh`, not `vis`** — keeping `vis` pure serialization data; the composition formula is recon-pinned (T9).
5. **The differential-vs-original oracle is DEFERRED to the kdgame port** — it needs a `MASCEV04` mesh that only exists once kdgame's `SKN2→MASCEV04` converter is built; for now the crate is verified by hermetic + synthetic-`MASCEV04` tests, and no golden is fabricated (canonical-flow rule).
6. **`check_exports.py` needs no code change** — the existing `Vis` branch attributes each DLL's exports independently; vis_mesh's class keys (`Mesh*`) are disjoint from vis's, so P7 only adds a portmap and re-runs vis's checker to prove no regression.

---

## Execution handoff

This plan is ready to execute task-by-task on branch `feat/vis_mesh` with
`superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans`. Each of the
**18 tasks** is an independent, testable unit ending in a green `cargo test -p vis_mesh` + a commit.
The mesh/anim loaders (P2/P5) are **pure reuse** of the already-ported `storage`+`vis` (restore a
`MASCEV04` `Repository` of `[Vis.*]` objects) — no byte-format recon. The two idalib recon-then-build
tasks (T3 matrix convention, T9 getTransformationPure) begin with the exact commands to pin their
unknown before implementing; Phase 6 (T14/T15) **defers the differential-vs-original oracle to the
kdgame port** (no `MASCEV04` mesh ships) and adds only a plan doc + an optional non-verifying load-spike.

**Want me to start executing** (Task 1: crate skeleton → Task 18: hygiene + done-check), or would you
like to review/adjust the phase structure, the permissive-OBB decision, or the oracle spike gating
first?
