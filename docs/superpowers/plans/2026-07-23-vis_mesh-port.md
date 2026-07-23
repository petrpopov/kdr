# vis_mesh (runtime mesh + ray/OBB tracing) — Rust Port Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port `vis_mesh.dll` — the engine's **runtime mesh + geometry-tracing layer** (the ~8 `Vis::Mesh*` classes that consume the serialized `[Vis.*]` scene objects and turn them into a **posable, ray-traceable** runtime object model) — to a cross-platform Rust crate `crates/vis_mesh/`, verified by a **behavioral differential oracle** (fuzzed `traceRay`/`traceRayWithGroup` outputs diffed against the original DLL, direct-call under wine). This is a **straight functional port of the whole library** (à la DevilutionX), exactly like the just-completed `vis` port — **NOT** a bug hunt. (The recon's "aim-bug" hypothesis is incidental domain context only; there is no bug-repro goal in this plan.)

**Architecture:** `vis_mesh` sits at the **top of the engine data stack**: it is built on `crates/vis/` (the `[Vis.*]` object model + `mll::algebra` POD value types) and `crates/storage/` (`Repository`/`Registry`). It reuses `vis::algebra::{Point3, Vector3, Quaternion, Matrix3}` verbatim (already byte-exact POD) and the `vis` object model where the data overlaps; it does **NOT** re-port those. It adds: (1) `mll::geometry` primitives that `vis.dll` inlined and never exported (`base_ray3`, `base_obb3`, ray-vs-OBB slab test, 4×4 multiply/inverse, ray×matrix transform, ray-vs-triangle); (2) a **mesh loader** for the shipped `SKN2` skin files; (3) `MeshPiece` (per-shape traceable geometry + spatial accel), `MeshState` (a posed instance with a per-bone world-matrix tree + `traceRay`/`traceRayWithGroup`), `MeshStateAnim` (keyframe playback), and the `MeshMgr`/`AnimMgr` caches. It touches **no GPU/OS API** (the original imports no DDRAW/D3D/GDI) — pure math + data.

**Tech Stack:** Pure **safe** Rust (`#![forbid(unsafe_code)]`), workspace member. Deps: `vis = { path = "../vis" }`, `storage = { path = "../storage" }` (path deps only — **no new third-party crates**; the runtime object graph uses `std::rc::Rc` for shared ownership, all safe). The differential-oracle capture harness is a **separate mingw C harness under wine** (like `mll_fs`'s direct-call harness) — it never links into the Rust crate, so `#![forbid(unsafe_code)]` holds for all of `crates/vis_mesh/src`.

**Authoritative recon:** `crates/vis_mesh/recon/RECON.md` (§2 class inventory, §3 load path, §4 trace pipeline + ray-vs-OBB slab test, §5 matrix/pose pipeline, §6 geometry primitive layouts, §8 port/oracle plan). Mine §4/§5/§7 for the **ALGORITHM/LAYOUT** facts, not the bug narrative.

---

## Grounded facts (resolved during planning — the tasks bake these in; do not re-derive)

Established from the recon + direct data/binary probes during planning:

1. **Geometry primitive layouts (RECON §6), all `float` LE POD.** `base_matrix3` = 64 B (16 f32, 4×4 affine — **identical to `vis::algebra::Matrix3`; reuse it, do not redefine**). `base_ray3` = 24 B `{ Vector3 direction @0 ; Point3 origin @12 }`. `base_obb3` = 64 B `{ u32 emptyFlag @0 ; f32 axes[9] @4 ; f32 halfExtents[3] @40 ; f32 center[3] @52 }`. `base_point3`/`base_vector3` = 12 B, `base_quaternion` = 16 B (all in `vis::algebra`). `TraceResult` = `{ f32 dist ; group ptr }`. `IntermediateTraceResult` = `{ f32 dist ; group ; u16 polyId }`. `TraceType` enum `{ cursor=0 → "cursoropaque", visibility=1 → "visibilityopaque", physics=2 → "physicsopaque" }`.

2. **Ray-vs-OBB slab test (RECON §4b, `sub_10011970`).** Empty box (`emptyFlag != 0`) or zero direction ⇒ miss (`{-1,-1}`); else slab-intersect in the box's 3 axes, `dir` in the denominator, `origin` in the numerator; returns `[tNear, tFar]`, miss = `{-1, -1}`.

3. **Trace flow (RECON §4a/§4c).** `MeshState::traceRay(ray) → f32`: ray-vs-(cached world OBB) reject → per-node: invert bone world matrix → transform ray to bone-local → ray-vs-(piece local OBB) reject → `MeshPiece::traceRay` (triangles → ray-vs-triangle) → nearest hit distance (or `-1`). `traceRayWithGroup → TraceResult` additionally resolves the owning `MeshPolyGroup` for the nearest hit's poly id. The `TraceType` overload gates a piece on its material option via `OptionSet::optionExists`/`getBoolean`.

3a. **Broad-phase OBB culls are permissive-safe.** The final nearest-hit distance is decided by **ray-vs-triangle in each bone's local space**; the whole-mesh and per-piece OBB tests are only a broad-phase reject. A *looser* (axis-aligned superset) reject box never falsely rejects, so it yields **identical trace results** to the original's oriented reject boxes (a ray both accept → same per-triangle result; a ray the original rejects → ours accepts but the per-triangle stage then finds no hit → same `-1`). ⇒ we model the world/piece OBBs as **axis-aligned enclosing boxes** and lean on the per-triangle stage as authoritative. This is documented in `KNOWN_DIVERGENCES.md` and is the correctness argument that lets us skip reproducing oriented reject-box math. **The matrix convention is still load-bearing** for the per-triangle stage (the ray must be transformed into the correct bone-local frame), so it is pinned by recon (Task 3 / Task 9).

4. **Matrix/pose pipeline (RECON §5).** `MeshState` holds a world matrix, a per-bone node tree of world matrices, and a cached world OBB; `initMatrices`/`initMatrix` recompose each bone world matrix from `Node::getTransformationPure(rot, trans) × parentWorld`; `calcObb` unions piece OBBs through bone matrices; `setWorld` → `initMatrices` → `calcObb`; `MeshStateAnim::update(t)` evaluates AnimTracks into per-node local rot/trans then recomposes bone matrices (via `updateFromNode`/`initMatrix`) **without** `calcObb`. Port all of this faithfully. **The exact `base_matrix3` element order and the `getTransformationPure` composition formula are pinned by idalib in Task 3 (element order + multiply/inverse/ray-transform) and Task 9 (composition), then implemented against the pinned convention.**

5. **★ Mesh file format — `SKN2` (the one foundational data unknown).** The shipped meshes are **`.SKIN` files, magic `SKN2`** (203 character skins under `/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/datavz/Animations/Skins/Characters/*.SKIN`, e.g. `bik14.SKIN` — probed header: `53 4b 4e 32` = "SKN2", then a header block, then a NUL-terminated material/skin name string `"bigratskinn_shad4"`, then float arrays). Animations are **`.SKEL`** files (`…/Anims/**/*.SKEL`). These do **NOT** contain a `MASCEV04` `Repository` — the recon's `Mesh(name, istream)` MASCEV04 ctor @ `0x100090d0` is a *different, unused-for-shipped-data* path. The real shipped-data load path is the **`SKN2` parser**, reached via the `Mesh(name, AppFront*, MlObjHandle)` ctor @ rva `0x9260` (VA `0x10009260`) through `mll_fs`, **not yet decompiled**. `.grid` files are text pathfinding grids (NOT meshes). ⇒ **the mesh-loader phase (P2) and the anim-loader phase (P5) are RECON-THEN-BUILD**: their first step runs idalib on `/tmp/vis_mesh.dll` to pin the on-disk layout, records it into a format note, then implements the parser against the pinned layout. The exact `SKN2`/`SKEL` field offsets are **discovered in those tasks, not pre-known** — the parser bodies below are written against the probed header shape and completed from the recon output.

6. **Export inventory (probed with `tools/check_exports.py`'s classifier on the real `vis_mesh.dll`).** The **114 exports** group cleanly (first `@Vis@@` owner token) into **8 classes**, disjoint from `vis.dll`'s class names: `MeshState 31, Mesh 18, MeshStateAnim 16, MeshPiece 13, MeshAnim 12, MeshMgr 10, AnimMgr 9, MeshPolyGroup 5` (= 114, no STL/other). Both `vis.dll` and `vis_mesh.dll` use namespace `Vis::`, but `check_exports.py` processes one `(dll, portmap)` pair at a time and the two class-key sets never collide, so **no code change to `check_exports.py` is needed** — P7 just adds a `vis_mesh` portmap and re-runs `vis`'s checker to prove no regression. (`PieceBuffer`/`AppFront` are renderer seams and are **not** in the export table.)

The differential oracle is **honestly gated on a transport spike** (Task 13): driving C++ member calls across 5 interdependent DLLs under wine is nontrivial; if the spike can't round-trip one `traceRay` through the original DLL, the oracle **stays skipped** (per canonical-flow "never fabricate goldens") and the crate ships on its hermetic unit + synthetic tests, with the gap recorded.

---

## File structure (final)

```
crates/vis_mesh/
  Cargo.toml                     (Task 1)   package + path deps vis, storage
  README.md                      (Task 17)
  recon/                         (exists: RECON.md, vis_mesh_recon.py, dump/ gitignored)
    SKN2-FORMAT.md               (Task 4)   the pinned on-disk SKN2 layout (recon deliverable)
    SKEL-FORMAT.md               (Task 11)  the pinned on-disk SKEL layout (recon deliverable)
  src/
    lib.rs                       crate root, #![forbid(unsafe_code)], module decls + pub uses
    geometry.rs        (T2,T3)   Ray3, Obb3, ray-vs-OBB slab, ray-vs-triangle, mat mul/inverse,
                                 transform point/vector/ray/obb, quat->matrix, translation matrix,
                                 obb from points / union  (reuses vis::algebra::{Point3,Vector3,Quaternion,Matrix3})
    mesh.rs            (T4,T5)   MeshNode, MeshMaterial, MeshPolyGroup, Mesh + from_skn2 (loader)
    skn2.rs            (T4)      the SKN2 byte parser -> raw mesh tables (against the pinned layout)
    piece.rs           (T6,T7)   TraceType, Triangle, IntermediateTraceResult, MeshPiece + build/
                                 calc_obb/trace_ray (ray-vs-triangle nearest hit)
    state.rs           (T8,T9,T10) StateNode, TraceResult, MeshState + new/get_world/set_world/
                                 init_matrices/get_transformation_pure/calc_obb/trace_ray(+typed)/
                                 trace_ray_with_group
    anim.rs            (T11,T12) AnimTrack, MeshAnim + from_skel, MeshStateAnim + update
    skel.rs            (T11)     the SKEL byte parser -> raw anim tables (against the pinned layout)
    mgr.rs             (T13)     MeshSource trait, MeshMgr, AnimMgr caches
  tests/
    skn2_real.rs       (T5)      env-gated: parse every real .SKIN, structural sanity
    skel_real.rs       (T11)     env-gated: parse every real .SKEL, structural sanity
    vis_mesh_oracle.rs (T15)     env-gated replay: our traceRay/traceRayWithGroup vs committed goldens
  oracle/
    map/VisMesh.json   (T16)     informational grouped ABI map (114 exports -> 8 classes)
    portmap.json       (T16)     the port ledger (114 exports -> 8 classes -> our Rust symbols)
    KNOWN_DIVERGENCES.md (T17)
    harness/direct_call/         (T14)  mingw C harness + capture scripts (gitignored .venv, wine)
      README.md, SPIKE-RESULT.md, spike.c, fuzz_capture.c, build.sh
    golden/VisMesh/              (T15)  committed goldens IF the spike round-trips (else absent)
Modified:
  docs/current.md, HANDOFF.md    (T17) mark vis_mesh DONE (6/7 engine modules)
  tools/check_exports.py         (T16) NO code change expected (see Grounded fact 6) — re-run only
```

**Execution conventions:** run all commands from the repo root `/Users/petrpopov/Developer/projects/main/kdr`; run `source ~/.cargo/env` before any `cargo` command. Every task ends with `cargo test -p vis_mesh` green + a commit on `feat/vis_mesh` (already checked out). Env-gated tests print a skip line and pass when `/Volumes/T7` is absent; honor `$KDR_SKINS`/`$KDR_ANIMS`. The idalib recon steps work on a **/tmp copy** of the DLL (`cp "/Volumes/T7/Games/ParadiseCrackedRemaster/vis_mesh.dll" /tmp/vis_mesh.dll`) and use the existing `crates/vis_mesh/recon/vis_mesh_recon.py` `SEED_EAS=` mechanism; if IDA is unavailable a task's recon step is skipped and the code proceeds against the layout already recorded in the format note.

**Phase map:** P1 geometry primitives (T1–T3) · P2 SKN2 loader recon-then-build (T4–T5) · P3 MeshPiece + tracing (T6–T7) · P4 MeshState + matrices + traces (T8–T10) · P5 animation + managers (T11–T13) · P6 differential oracle (T14 spike, T15 fuzz+replay) · P7 ledger + docs + hygiene (T16–T18). **18 tasks total.**

---

# Phase 1 — geometry primitives (`geometry.rs`)

### Task 1: Crate skeleton + workspace wiring

**Files:**
- Create: `crates/vis_mesh/Cargo.toml`
- Create: `crates/vis_mesh/src/lib.rs`

- [ ] **Step 1: Create `crates/vis_mesh/Cargo.toml`**

No root `Cargo.toml` change is needed: the workspace `members = ["crates/*"]` glob auto-includes any `crates/<dir>` with a `Cargo.toml`, and both deps are path deps.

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

# Phase 2 — SKN2 mesh loader (RECON-THEN-BUILD)

The shipped meshes are `SKN2` `.SKIN` files, **not** a `MASCEV04` `Repository` (Grounded fact 5). The on-disk layout is not pre-known; Task 4 pins it via idalib, records it into `recon/SKN2-FORMAT.md`, then implements the parser against the pinned layout. This mirrors the `vis` plan's Task 3 (determine-then-implement). **Be honest:** the exact `SKN2` field offsets in `skn2.rs` are filled from Task 4 Step 1's output — the code below is written against the *probed header shape* (magic `SKN2`, a header block, a NUL-terminated name string, then per-piece/per-vertex float+index arrays) and is completed once the recon pins the field widths.

### Task 4: Pin the SKN2 layout + implement the byte parser (`skn2.rs`)

**Files:**
- Create: `crates/vis_mesh/recon/SKN2-FORMAT.md`
- Create: `crates/vis_mesh/src/skn2.rs`
- Modify: `crates/vis_mesh/src/lib.rs` (add `pub mod skn2;`)

- [ ] **Step 1: Pin the SKN2 on-disk layout via idalib (authoritative)**

Seed the `Mesh(name, AppFront*, MlObjHandle)` ctor @ `0x10009260` and let the recon script chase the read helpers it calls (the ones that consume the `mll_fs` file handle / istream). Then decompile the chased subs:

```bash
[ -f /tmp/vis_mesh.dll ] || cp "/Volumes/T7/Games/ParadiseCrackedRemaster/vis_mesh.dll" /tmp/vis_mesh.dll
TARGET=/tmp/vis_mesh.dll SEED_EAS=0x10009260 \
  .venv-ida/bin/python crates/vis_mesh/recon/vis_mesh_recon.py \
      > crates/vis_mesh/recon/dump/_skn2_ctor.txt 2>&1
# From _skn2_ctor.txt, collect the sub_1000xxxx it calls to read the stream, then chase them:
TARGET=/tmp/vis_mesh.dll SEED_EAS=<comma-separated read-helper EAs from the ctor> \
  .venv-ida/bin/python crates/vis_mesh/recon/vis_mesh_recon.py \
      > crates/vis_mesh/recon/dump/_skn2_readers.txt 2>&1
```

Cross-check the decompile against a real file's bytes:

```bash
xxd "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/datavz/Animations/Skins/Characters/bik14.SKIN" | head -40
```

Record into `recon/SKN2-FORMAT.md` the exact sequence: magic (`"SKN2"`, 4 bytes), the header block after it (from the probe: `00 26 4e 01 …` — pin whether these are version/counts/flags), the material/skin name c-string (`"bigratskinn_shad4"`), then how vertices (Position3 = 3×f32), indices (Index16 = u16), poly-groups, the node/bone hierarchy, and per-piece grouping are laid out (counts, order, any per-vertex skin weights/bone ids). Note byte offsets for each field. This file is the durable deliverable — the parser reads exactly it.

- [ ] **Step 2: Write `crates/vis_mesh/src/skn2.rs`** against the pinned layout. The struct below is the loader's raw output (parsed tables, before they become `MeshPiece`/`MeshNode` in Task 5). **Fill the parse body from `SKN2-FORMAT.md`**; the skeleton encodes the reader mechanics (cursor over LE bytes, magic check, error type) and the fields we know must exist (name, vertices, indices, per-piece ranges, bone table, poly-groups). Replace each `read_*` sequence with the pinned field order.

```rust
//! `SKN2` `.SKIN` byte parser (RECON-THEN-BUILD; layout pinned in `recon/SKN2-FORMAT.md` via idalib
//! on the `Mesh(name, AppFront*, MlObjHandle)` ctor @ 0x10009260). Produces the raw mesh tables the
//! `Mesh` loader (mesh.rs) turns into `MeshPiece`/`MeshNode`. Pure safe Rust: a little cursor over a
//! borrowed `&[u8]`, no unsafe, bounds-checked.

use vis::algebra::{Matrix3, Point3, Quaternion, Vector3};

pub const MAGIC: &[u8; 4] = b"SKN2";

/// Failure to parse a `.SKIN` (truncation, bad magic, or an out-of-range count/index).
#[derive(Debug, PartialEq, Eq)]
pub enum Skn2Error {
    BadMagic,
    UnexpectedEof { pos: usize, need: usize },
    UnterminatedString { pos: usize },
    BadCount { what: &'static str, value: u32 },
}

/// One raw bone/node from the skin's hierarchy (fields it carries in SKN2; the transform fields map
/// onto `MeshNode` in Task 5). `parent` is an index into the node table, or `u32::MAX` for a root.
#[derive(Debug, Clone, PartialEq)]
pub struct RawNode {
    pub name: String,
    pub parent: u32,
    pub rest_rotation: Quaternion,
    pub rest_translation: Vector3,
    pub pre_rotate: Matrix3,
    pub pre_translate: Matrix3,
    pub post_transform: Matrix3,
}

/// One raw drawable piece: a contiguous vertex/index range + the node it is bound to + its material.
#[derive(Debug, Clone, PartialEq)]
pub struct RawPiece {
    pub name: String,
    pub node_index: u32,
    pub material_index: u32,
    pub vertices: Vec<Point3>,
    pub indices: Vec<u16>,
}

/// One raw poly-group: a named set of (piece, poly-id) pairs.
#[derive(Debug, Clone, PartialEq)]
pub struct RawPolyGroup {
    pub name: String,
    pub polys: Vec<(u32, u16)>, // (piece_index, poly_id)
}

/// The whole parsed skin.
#[derive(Debug, Clone, PartialEq)]
pub struct RawSkin {
    pub name: String,
    pub nodes: Vec<RawNode>,
    pub pieces: Vec<RawPiece>,
    pub poly_groups: Vec<RawPolyGroup>,
    pub materials: Vec<String>, // material names (options loaded separately / empty in shipped data)
}

/// A bounds-checked LE cursor.
struct Cur<'a> {
    b: &'a [u8],
    pos: usize,
}
impl<'a> Cur<'a> {
    fn new(b: &'a [u8]) -> Self {
        Cur { b, pos: 0 }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], Skn2Error> {
        if self.pos + n > self.b.len() {
            return Err(Skn2Error::UnexpectedEof { pos: self.pos, need: n });
        }
        let s = &self.b[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    fn u32(&mut self) -> Result<u32, Skn2Error> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn u16(&mut self) -> Result<u16, Skn2Error> {
        let s = self.take(2)?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }
    fn f32(&mut self) -> Result<f32, Skn2Error> {
        let s = self.take(4)?;
        Ok(f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn point3(&mut self) -> Result<Point3, Skn2Error> {
        Ok(Point3([self.f32()?, self.f32()?, self.f32()?]))
    }
    fn vector3(&mut self) -> Result<Vector3, Skn2Error> {
        Ok(Vector3([self.f32()?, self.f32()?, self.f32()?]))
    }
    fn quaternion(&mut self) -> Result<Quaternion, Skn2Error> {
        Ok(Quaternion([self.f32()?, self.f32()?, self.f32()?, self.f32()?]))
    }
    fn matrix3(&mut self) -> Result<Matrix3, Skn2Error> {
        let mut a = [0.0f32; 16];
        for x in &mut a {
            *x = self.f32()?;
        }
        Ok(Matrix3(a))
    }
    /// A NUL-terminated c-string (SKN2 name fields). If the format uses a length-prefixed string
    /// instead, replace this per `SKN2-FORMAT.md`.
    fn cstr(&mut self) -> Result<String, Skn2Error> {
        let start = self.pos;
        while self.pos < self.b.len() && self.b[self.pos] != 0 {
            self.pos += 1;
        }
        if self.pos >= self.b.len() {
            return Err(Skn2Error::UnterminatedString { pos: start });
        }
        let s = String::from_utf8_lossy(&self.b[start..self.pos]).into_owned();
        self.pos += 1;
        Ok(s)
    }
}

const MAX_COUNT: u32 = 10_000_000; // sanity guard against a corrupt/misparsed count

fn guard(what: &'static str, n: u32) -> Result<usize, Skn2Error> {
    if n > MAX_COUNT {
        return Err(Skn2Error::BadCount { what, value: n });
    }
    Ok(n as usize)
}

/// Parse a `SKN2` `.SKIN`. **The body order below is filled from `recon/SKN2-FORMAT.md` (Task 4
/// Step 1).** The structure shown is the shape the parser produces; the exact field order/widths
/// between the name and the vertex arrays come from the recon. Anything not yet pinned is read in the
/// order the decompile dictates.
pub fn parse(bytes: &[u8]) -> Result<RawSkin, Skn2Error> {
    let mut c = Cur::new(bytes);
    if c.take(4)? != MAGIC {
        return Err(Skn2Error::BadMagic);
    }

    // --- header block (pinned in SKN2-FORMAT.md): version/flags/global counts ---
    // e.g. let _version = c.u32()?; let n_nodes = c.u32()?; let n_pieces = c.u32()?; ...
    // (exact fields from the recon)

    // --- skin/material name ---
    let name = c.cstr()?;

    // --- materials ---
    let n_mat = c.u32()?;
    let mut materials = Vec::with_capacity(guard("materials", n_mat)?);
    for _ in 0..n_mat {
        materials.push(c.cstr()?);
    }

    // --- node/bone hierarchy ---
    let n_nodes = c.u32()?;
    let mut nodes = Vec::with_capacity(guard("nodes", n_nodes)?);
    for _ in 0..n_nodes {
        nodes.push(RawNode {
            name: c.cstr()?,
            parent: c.u32()?,
            rest_rotation: c.quaternion()?,
            rest_translation: c.vector3()?,
            pre_rotate: c.matrix3()?,
            pre_translate: c.matrix3()?,
            post_transform: c.matrix3()?,
        });
    }

    // --- drawable pieces ---
    let n_pieces = c.u32()?;
    let mut pieces = Vec::with_capacity(guard("pieces", n_pieces)?);
    for _ in 0..n_pieces {
        let piece_name = c.cstr()?;
        let node_index = c.u32()?;
        let material_index = c.u32()?;
        let n_verts = c.u32()?;
        let mut vertices = Vec::with_capacity(guard("vertices", n_verts)?);
        for _ in 0..n_verts {
            vertices.push(c.point3()?);
        }
        let n_idx = c.u32()?;
        let mut indices = Vec::with_capacity(guard("indices", n_idx)?);
        for _ in 0..n_idx {
            indices.push(c.u16()?);
        }
        pieces.push(RawPiece { name: piece_name, node_index, material_index, vertices, indices });
    }

    // --- poly-groups ---
    let n_pg = c.u32()?;
    let mut poly_groups = Vec::with_capacity(guard("poly_groups", n_pg)?);
    for _ in 0..n_pg {
        let pg_name = c.cstr()?;
        let n_polys = c.u32()?;
        let mut polys = Vec::with_capacity(guard("polys", n_polys)?);
        for _ in 0..n_polys {
            let piece_index = c.u32()?;
            let poly_id = c.u16()?;
            polys.push((piece_index, poly_id));
        }
        poly_groups.push(RawPolyGroup { name: pg_name, polys });
    }

    Ok(RawSkin { name, nodes, pieces, poly_groups, materials })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a minimal SKN2 buffer matching the parser's assumed layout (so the test is
    /// self-consistent with `parse`; the real-file structural test in tests/skn2_real.rs validates
    /// against actual `.SKIN` bytes once SKN2-FORMAT.md is pinned).
    fn synth() -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(MAGIC);
        // name
        b.extend_from_slice(b"skin0\0");
        // materials: 1
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(b"mat0\0");
        // nodes: 1 root
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(b"root\0");
        b.extend_from_slice(&u32::MAX.to_le_bytes()); // parent = none
        for _ in 0..4 {
            b.extend_from_slice(&0.0f32.to_le_bytes()); // rest_rotation (x,y,z,w) -> set w below
        }
        // fix rotation w = 1
        let wlen = b.len();
        b[wlen - 4..wlen].copy_from_slice(&1.0f32.to_le_bytes());
        for _ in 0..3 {
            b.extend_from_slice(&0.0f32.to_le_bytes()); // rest_translation
        }
        for _ in 0..(16 * 3) {
            b.extend_from_slice(&0.0f32.to_le_bytes()); // pre_rotate, pre_translate, post_transform
        }
        // pieces: 1 (one triangle)
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(b"piece0\0");
        b.extend_from_slice(&0u32.to_le_bytes()); // node_index
        b.extend_from_slice(&0u32.to_le_bytes()); // material_index
        b.extend_from_slice(&3u32.to_le_bytes()); // 3 vertices
        for v in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for x in v {
                b.extend_from_slice(&x.to_le_bytes());
            }
        }
        b.extend_from_slice(&3u32.to_le_bytes()); // 3 indices
        for i in [0u16, 1, 2] {
            b.extend_from_slice(&i.to_le_bytes());
        }
        // poly-groups: 1
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(b"head\0");
        b.extend_from_slice(&1u32.to_le_bytes()); // 1 poly
        b.extend_from_slice(&0u32.to_le_bytes()); // piece_index
        b.extend_from_slice(&0u16.to_le_bytes()); // poly_id
        b
    }

    #[test]
    fn bad_magic_is_rejected() {
        assert_eq!(parse(b"XXXX....").unwrap_err(), Skn2Error::BadMagic);
    }

    #[test]
    fn synthetic_skn2_parses_to_expected_tables() {
        let skin = parse(&synth()).unwrap();
        assert_eq!(skin.name, "skin0");
        assert_eq!(skin.materials, vec!["mat0".to_string()]);
        assert_eq!(skin.nodes.len(), 1);
        assert_eq!(skin.nodes[0].name, "root");
        assert_eq!(skin.nodes[0].parent, u32::MAX);
        assert_eq!(skin.nodes[0].rest_rotation, Quaternion([0.0, 0.0, 0.0, 1.0]));
        assert_eq!(skin.pieces.len(), 1);
        assert_eq!(skin.pieces[0].vertices.len(), 3);
        assert_eq!(skin.pieces[0].indices, vec![0, 1, 2]);
        assert_eq!(skin.poly_groups.len(), 1);
        assert_eq!(skin.poly_groups[0].name, "head");
        assert_eq!(skin.poly_groups[0].polys, vec![(0u32, 0u16)]);
    }

    #[test]
    fn truncation_is_an_error_not_a_panic() {
        let full = synth();
        let err = parse(&full[..full.len() - 3]).unwrap_err();
        assert!(matches!(err, Skn2Error::UnexpectedEof { .. } | Skn2Error::BadCount { .. }));
    }

    #[test]
    fn corrupt_count_is_rejected_before_allocating() {
        // A 4-byte magic + huge material count must error via the guard, not OOM.
        let mut b = Vec::new();
        b.extend_from_slice(MAGIC);
        b.extend_from_slice(b"n\0");
        b.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes()); // absurd material count
        assert!(matches!(parse(&b), Err(Skn2Error::BadCount { .. })));
    }
}
```

- [ ] **Step 3: Register the module** — add to `crates/vis_mesh/src/lib.rs` after `pub mod geometry;`:

```rust
pub mod skn2;
```

- [ ] **Step 4: Run the tests**

Run: `source ~/.cargo/env && cargo test -p vis_mesh skn2::`
Expected: PASS (4 tests). If Task 4 Step 1 pinned a different field order, the `synth()` builder and `parse` move together (both edited to the pinned order) so the round-trip stays green; the real-file check in Task 5 is what validates against actual bytes.

- [ ] **Step 5: Commit**

```bash
git add crates/vis_mesh/recon/SKN2-FORMAT.md crates/vis_mesh/src/skn2.rs crates/vis_mesh/src/lib.rs
git commit -m "feat(vis_mesh): SKN2 .SKIN byte parser (recon-pinned layout) -> raw mesh tables"
```

### Task 5: `Mesh` loader — SKN2 tables → runtime mesh (`mesh.rs`) + real-`.SKIN` structural test

**Files:**
- Create: `crates/vis_mesh/src/mesh.rs`
- Create: `crates/vis_mesh/tests/skn2_real.rs`
- Modify: `crates/vis_mesh/src/lib.rs` (add `pub mod mesh;`)

`Mesh::from_skn2` runs the recon's load steps (RECON §3) against the SKN2 tables: `buildTree` (node parent links), `initGroups` (poly-groups by name), `initPieces` (drawable pieces with geometry). `MeshPiece` is defined in Task 6, so this task defines `MeshNode`, `MeshMaterial`, `MeshPolyGroup`, and `Mesh` holding the **raw piece tables** (`RawPiece`s); Task 6 adds the `pieces()` accessor that builds `MeshPiece`s. (Keeping the raw tables here and building `MeshPiece`s in Task 6 keeps the two tasks independently testable.)

- [ ] **Step 1: Write `crates/vis_mesh/src/mesh.rs`**

```rust
//! `Vis::Mesh` (RECON §2/§3) — a loaded mesh asset: a node/bone hierarchy, drawable pieces, named
//! poly-groups, and materials, built from a parsed `SKN2` skin. The runtime `MeshPiece`s (traceable
//! geometry) are built from this in piece.rs (Task 6); `Mesh` holds the raw per-piece tables so the
//! loader stays independent of the tracing code.

use crate::skn2::{self, RawPiece, Skn2Error};
use vis::algebra::{Matrix3, Quaternion, Vector3};
use vis::optionset::OptionSet;

/// One bone/node of the transform hierarchy (RECON §5b). `parent` indexes `Mesh::nodes`, or `None`
/// for a root. The rest-pose local rotation/translation seed `MeshState` (Task 8); the pre/post
/// transforms feed `get_transformation_pure` (Task 9).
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
/// gate, RECON §4d). The renderer-only "body"/shader string is kept verbatim but unused here.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MeshMaterial {
    pub name: String,
    pub options: OptionSet,
}

/// A named poly-group (RECON §4e): which `(piece, poly-id)` pairs belong to a body part. `is_your_poly`
/// answers "does this group own poly `poly_id` of piece `piece_index`?".
#[derive(Debug, Clone, PartialEq)]
pub struct MeshPolyGroup {
    pub name: String,
    pub polys: Vec<(usize, u16)>, // (piece_index, poly_id)
}

impl MeshPolyGroup {
    pub fn is_your_poly(&self, piece_index: usize, poly_id: u16) -> bool {
        self.polys.iter().any(|&(pi, pid)| pi == piece_index && pid == poly_id)
    }
}

/// A loaded mesh asset.
#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    pub name: String,
    pub nodes: Vec<MeshNode>,
    pub materials: Vec<MeshMaterial>,
    pub poly_groups: Vec<MeshPolyGroup>,
    /// Raw per-piece geometry tables (name, node/material index, vertices, indices) — turned into
    /// traceable `MeshPiece`s by `Mesh::pieces()` (Task 6).
    pub raw_pieces: Vec<RawPiece>,
}

impl Mesh {
    /// Load from `SKN2` `.SKIN` bytes (RECON §3): parse, then buildTree/initGroups/initPieces.
    pub fn from_skn2(bytes: &[u8]) -> Result<Mesh, Skn2Error> {
        let raw = skn2::parse(bytes)?;

        // buildTree: parent u32::MAX -> None, else Some(index).
        let nodes = raw
            .nodes
            .into_iter()
            .map(|n| MeshNode {
                name: n.name,
                parent: (n.parent != u32::MAX).then_some(n.parent as usize),
                rest_rotation: n.rest_rotation,
                rest_translation: n.rest_translation,
                pre_rotate: n.pre_rotate,
                pre_translate: n.pre_translate,
                post_transform: n.post_transform,
            })
            .collect();

        let materials =
            raw.materials.into_iter().map(|name| MeshMaterial { name, ..Default::default() }).collect();

        // initGroups: keep group order; map (piece_index, poly_id).
        let poly_groups = raw
            .poly_groups
            .into_iter()
            .map(|g| MeshPolyGroup {
                name: g.name,
                polys: g.polys.into_iter().map(|(pi, pid)| (pi as usize, pid)).collect(),
            })
            .collect();

        Ok(Mesh { name: raw.name, nodes, materials, poly_groups, raw_pieces: raw.pieces })
    }

    /// The index of a node by name (bone lookup for animation binding, Task 12).
    pub fn node_index(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Reuse the SKN2 synthetic builder via a tiny inline copy of a minimal valid skin.
    fn synth_skin() -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(crate::skn2::MAGIC);
        b.extend_from_slice(b"skin0\0");
        b.extend_from_slice(&1u32.to_le_bytes()); // 1 material
        b.extend_from_slice(b"mat0\0");
        b.extend_from_slice(&2u32.to_le_bytes()); // 2 nodes: root + child
        b.extend_from_slice(b"root\0");
        b.extend_from_slice(&u32::MAX.to_le_bytes());
        push_node_transforms(&mut b);
        b.extend_from_slice(b"child\0");
        b.extend_from_slice(&0u32.to_le_bytes()); // parent = node 0
        push_node_transforms(&mut b);
        b.extend_from_slice(&1u32.to_le_bytes()); // 1 piece
        b.extend_from_slice(b"piece0\0");
        b.extend_from_slice(&1u32.to_le_bytes()); // node_index = child
        b.extend_from_slice(&0u32.to_le_bytes()); // material_index
        b.extend_from_slice(&3u32.to_le_bytes()); // 3 verts
        for v in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for x in v {
                b.extend_from_slice(&x.to_le_bytes());
            }
        }
        b.extend_from_slice(&3u32.to_le_bytes());
        for i in [0u16, 1, 2] {
            b.extend_from_slice(&i.to_le_bytes());
        }
        b.extend_from_slice(&1u32.to_le_bytes()); // 1 poly-group
        b.extend_from_slice(b"torso\0");
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes()); // piece 0
        b.extend_from_slice(&0u16.to_le_bytes()); // poly 0
        b
    }
    fn push_node_transforms(b: &mut Vec<u8>) {
        for _ in 0..3 {
            b.extend_from_slice(&0.0f32.to_le_bytes()); // rest_rotation x,y,z
        }
        b.extend_from_slice(&1.0f32.to_le_bytes()); // rest_rotation w = 1
        for _ in 0..3 {
            b.extend_from_slice(&0.0f32.to_le_bytes()); // rest_translation
        }
        for _ in 0..(16 * 3) {
            b.extend_from_slice(&0.0f32.to_le_bytes()); // 3 matrices
        }
    }

    #[test]
    fn from_skn2_builds_tree_groups_and_pieces() {
        let mesh = Mesh::from_skn2(&synth_skin()).unwrap();
        assert_eq!(mesh.name, "skin0");
        assert_eq!(mesh.nodes.len(), 2);
        assert_eq!(mesh.nodes[0].parent, None); // root
        assert_eq!(mesh.nodes[1].parent, Some(0)); // child -> root
        assert_eq!(mesh.node_index("child"), Some(1));
        assert_eq!(mesh.materials.len(), 1);
        assert_eq!(mesh.raw_pieces.len(), 1);
        assert_eq!(mesh.raw_pieces[0].node_index, 1);
        assert_eq!(mesh.poly_groups.len(), 1);
        assert!(mesh.poly_groups[0].is_your_poly(0, 0));
        assert!(!mesh.poly_groups[0].is_your_poly(0, 1));
    }
}
```

- [ ] **Step 2: Write `crates/vis_mesh/tests/skn2_real.rs`** — the env-gated real-file structural test (proves the pinned parser handles every shipped `.SKIN`; hermetic-clean when `/Volumes/T7` is absent).

```rust
//! Env-gated: parse EVERY shipped `.SKIN` and assert structural sanity (parses; sane node/piece
//! counts; every triangle index is in range for its piece). Skips cleanly when the skin dir is
//! absent. Honors `$KDR_SKINS`.

use std::path::PathBuf;
use vis_mesh::mesh::Mesh;

fn skins_dir() -> Option<PathBuf> {
    let p = std::env::var("KDR_SKINS").unwrap_or_else(|_| {
        "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/datavz/Animations/Skins/Characters"
            .to_string()
    });
    let p = PathBuf::from(p);
    p.is_dir().then_some(p)
}

#[test]
fn every_shipped_skin_parses_with_sane_geometry() {
    let Some(dir) = skins_dir() else {
        eprintln!("KDR_SKINS not present — skipping");
        return;
    };
    let mut checked = 0usize;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("skin"))
            != Some(true)
        {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let mesh = Mesh::from_skn2(&bytes)
            .unwrap_or_else(|e| panic!("parse {} failed: {e:?}", path.display()));
        assert!(!mesh.nodes.is_empty(), "no nodes in {}", path.display());
        assert!(!mesh.raw_pieces.is_empty(), "no pieces in {}", path.display());
        for (pi, p) in mesh.raw_pieces.iter().enumerate() {
            assert_eq!(p.indices.len() % 3, 0, "piece {pi} index count not a multiple of 3");
            let nv = p.vertices.len() as u16;
            for &idx in &p.indices {
                assert!(idx < nv, "piece {pi} index {idx} >= {nv} verts in {}", path.display());
            }
        }
        checked += 1;
    }
    eprintln!("skn2_real: {checked} .SKIN files parsed with in-range geometry");
    assert!(checked >= 30, "expected ~203 skins, checked {checked}");
}
```

- [ ] **Step 3: Register the module** — add to `crates/vis_mesh/src/lib.rs`:

```rust
pub mod mesh;
```

- [ ] **Step 4: Run**

Run: `source ~/.cargo/env && cargo test -p vis_mesh mesh:: && cargo test -p vis_mesh --test skn2_real -- --nocapture`
Expected: `mesh::` unit test PASS (1); with `/Volumes/T7` mounted the real-file test prints `skn2_real: N .SKIN files parsed …` and PASSES. **If a real `.SKIN` fails to parse, STOP and fix `SKN2-FORMAT.md` + `skn2::parse` — do not weaken the assertion.** (Absent drive ⇒ prints skip, passes.)

- [ ] **Step 5: Commit**

```bash
git add crates/vis_mesh/src/mesh.rs crates/vis_mesh/tests/skn2_real.rs crates/vis_mesh/src/lib.rs
git commit -m "feat(vis_mesh): Mesh loader (buildTree/initGroups/initPieces from SKN2) + real-.SKIN structural test"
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
        let mesh = Mesh::from_skn2(&synth_skin()).unwrap();
        let pieces = mesh.pieces();
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].node_index, 1);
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
    /// Nodes are processed parent-before-child (SKN2 lists parents first; a defensive pass handles
    /// any order). **Task 8 uses a stub `get_transformation_pure` (identity-compose of the local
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

    // A one-root-one-piece mesh, offset so we can see set_world move the world OBB.
    fn synth_state() -> MeshState {
        let mut b = Vec::new();
        b.extend_from_slice(crate::skn2::MAGIC);
        b.extend_from_slice(b"s\0");
        b.extend_from_slice(&0u32.to_le_bytes()); // 0 materials
        b.extend_from_slice(&1u32.to_le_bytes()); // 1 node
        b.extend_from_slice(b"root\0");
        b.extend_from_slice(&u32::MAX.to_le_bytes());
        for _ in 0..3 {
            b.extend_from_slice(&0.0f32.to_le_bytes());
        }
        b.extend_from_slice(&1.0f32.to_le_bytes()); // rest_rotation w=1
        for _ in 0..3 {
            b.extend_from_slice(&0.0f32.to_le_bytes()); // rest_translation
        }
        for _ in 0..(16 * 3) {
            b.extend_from_slice(&0.0f32.to_le_bytes());
        }
        b.extend_from_slice(&1u32.to_le_bytes()); // 1 piece
        b.extend_from_slice(b"p\0");
        b.extend_from_slice(&0u32.to_le_bytes()); // node 0
        b.extend_from_slice(&u32::MAX.to_le_bytes()); // no material
        b.extend_from_slice(&3u32.to_le_bytes());
        for v in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for x in v {
                b.extend_from_slice(&x.to_le_bytes());
            }
        }
        b.extend_from_slice(&3u32.to_le_bytes());
        for i in [0u16, 1, 2] {
            b.extend_from_slice(&i.to_le_bytes());
        }
        b.extend_from_slice(&0u32.to_le_bytes()); // 0 poly-groups
        let mesh = Rc::new(Mesh::from_skn2(&b).unwrap());
        MeshState::new(mesh)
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
        // Build a state whose single node has a non-identity pre_translate (shift +5 in x); at rest
        // pose (identity rot/trans) the bone world must reflect that shift, moving the world OBB.
        let mut b = Vec::new();
        b.extend_from_slice(crate::skn2::MAGIC);
        b.extend_from_slice(b"s\0");
        b.extend_from_slice(&0u32.to_le_bytes()); // materials
        b.extend_from_slice(&1u32.to_le_bytes()); // 1 node
        b.extend_from_slice(b"root\0");
        b.extend_from_slice(&u32::MAX.to_le_bytes());
        for _ in 0..3 {
            b.extend_from_slice(&0.0f32.to_le_bytes());
        }
        b.extend_from_slice(&1.0f32.to_le_bytes()); // rot w=1
        for _ in 0..3 {
            b.extend_from_slice(&0.0f32.to_le_bytes()); // rest_translation
        }
        // pre_rotate = identity
        push_identity_matrix(&mut b);
        // pre_translate = translate +5 x  (row-major: [12]=5)
        let mut pre_t = identity16();
        pre_t[12] = 5.0;
        for x in pre_t {
            b.extend_from_slice(&x.to_le_bytes());
        }
        // post_transform = identity
        push_identity_matrix(&mut b);
        b.extend_from_slice(&1u32.to_le_bytes()); // 1 piece
        b.extend_from_slice(b"p\0");
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&u32::MAX.to_le_bytes());
        b.extend_from_slice(&3u32.to_le_bytes());
        for v in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for x in v {
                b.extend_from_slice(&x.to_le_bytes());
            }
        }
        b.extend_from_slice(&3u32.to_le_bytes());
        for i in [0u16, 1, 2] {
            b.extend_from_slice(&i.to_le_bytes());
        }
        b.extend_from_slice(&0u32.to_le_bytes()); // poly-groups
        let st = MeshState::new(Rc::new(Mesh::from_skn2(&b).unwrap()));
        // The triangle (x in [0,1]) shifted +5 -> world OBB center x near 5.5.
        assert!((st.world_obb.center[0] - 5.5).abs() < 1e-4, "center.x={}", st.world_obb.center[0]);
    }

    fn identity16() -> [f32; 16] {
        [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]
    }
    fn push_identity_matrix(b: &mut Vec<u8>) {
        for x in identity16() {
            b.extend_from_slice(&x.to_le_bytes());
        }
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
        // Rebuild synth with a poly-group owning piece 0 poly 0, named "torso".
        let mut b = Vec::new();
        b.extend_from_slice(crate::skn2::MAGIC);
        b.extend_from_slice(b"s\0");
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(b"root\0");
        b.extend_from_slice(&u32::MAX.to_le_bytes());
        for _ in 0..3 {
            b.extend_from_slice(&0.0f32.to_le_bytes());
        }
        b.extend_from_slice(&1.0f32.to_le_bytes());
        for _ in 0..3 {
            b.extend_from_slice(&0.0f32.to_le_bytes());
        }
        for _ in 0..(16 * 3) {
            b.extend_from_slice(&0.0f32.to_le_bytes());
        }
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(b"p\0");
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&u32::MAX.to_le_bytes());
        b.extend_from_slice(&3u32.to_le_bytes());
        for v in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for x in v {
                b.extend_from_slice(&x.to_le_bytes());
            }
        }
        b.extend_from_slice(&3u32.to_le_bytes());
        for i in [0u16, 1, 2] {
            b.extend_from_slice(&i.to_le_bytes());
        }
        b.extend_from_slice(&1u32.to_le_bytes()); // 1 poly-group
        b.extend_from_slice(b"torso\0");
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        let st = MeshState::new(Rc::new(Mesh::from_skn2(&b).unwrap()));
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

### Task 11: `MeshAnim` — SKEL loader (RECON-THEN-BUILD) (`skel.rs`, `anim.rs` part 1)

**Files:**
- Create: `crates/vis_mesh/recon/SKEL-FORMAT.md`
- Create: `crates/vis_mesh/src/skel.rs`
- Create: `crates/vis_mesh/src/anim.rs`
- Create: `crates/vis_mesh/tests/skel_real.rs`
- Modify: `crates/vis_mesh/src/lib.rs` (add `pub mod anim;` + `pub mod skel;`)

Animations are `.SKEL` files (Grounded fact 5). Like SKN2, the layout is not pre-known → pin via idalib on the `MeshAnim(name, istream)` ctor (RECON §2), record into `recon/SKEL-FORMAT.md`, then implement. A `MeshAnim` is a set of per-node `AnimTrack`s (origin keyframes = time+Point3; orient keyframes = time+Quaternion), matching `vis::AnimTrack`'s model but with runtime `f32` time for interpolation.

- [ ] **Step 1: Pin the SKEL layout via idalib (authoritative)**

```bash
[ -f /tmp/vis_mesh.dll ] || cp "/Volumes/T7/Games/ParadiseCrackedRemaster/vis_mesh.dll" /tmp/vis_mesh.dll
# MeshAnim ctor RVA from the export table, then decompile it + its read helpers:
objdump -p "/Volumes/T7/Games/ParadiseCrackedRemaster/vis_mesh.dll" | grep -iE "MeshAnim@Vis@@QAE@"
TARGET=/tmp/vis_mesh.dll SEED_EAS=<MeshAnim ctor EA>,<read-helper EAs> \
  .venv-ida/bin/python crates/vis_mesh/recon/vis_mesh_recon.py \
      > crates/vis_mesh/recon/dump/_skel.txt 2>&1
xxd "$(find /Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/datavz/Animations/Anims -iname '*.SKEL' | head -1)" | head -30
```

Record `recon/SKEL-FORMAT.md`: magic/header, duration, per-node track count, and each track's `node_name` + origin keys (`[u32 n] + n×{time, Point3}`) + orient keys (`[u32 n] + n×{time, Quaternion}`). Note whether time is `u32` ticks or `f32` seconds (convert to `f32` seconds on load).

- [ ] **Step 2: Write `crates/vis_mesh/src/skel.rs`** — the byte parser (same cursor mechanics as `skn2.rs`), against the pinned layout:

```rust
//! `SKEL` animation byte parser (RECON-THEN-BUILD; layout pinned in `recon/SKEL-FORMAT.md`). Produces
//! the raw per-node track tables that `MeshAnim` (anim.rs) wraps. Pure safe Rust cursor over `&[u8]`.

use vis::algebra::{Point3, Quaternion};

pub const MAGIC: &[u8; 4] = b"SKL2"; // exact magic pinned in Step 1 (placeholder until recorded)

#[derive(Debug, PartialEq, Eq)]
pub enum SkelError {
    BadMagic,
    UnexpectedEof { pos: usize, need: usize },
    UnterminatedString { pos: usize },
    BadCount { what: &'static str, value: u32 },
}

/// One node's raw keyframe track.
#[derive(Debug, Clone, PartialEq)]
pub struct RawTrack {
    pub node_name: String,
    pub origin: Vec<(f32, Point3)>,
    pub orient: Vec<(f32, Quaternion)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RawAnim {
    pub name: String,
    pub duration: f32,
    pub tracks: Vec<RawTrack>,
}

struct Cur<'a> {
    b: &'a [u8],
    pos: usize,
}
impl<'a> Cur<'a> {
    fn new(b: &'a [u8]) -> Self {
        Cur { b, pos: 0 }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], SkelError> {
        if self.pos + n > self.b.len() {
            return Err(SkelError::UnexpectedEof { pos: self.pos, need: n });
        }
        let s = &self.b[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    fn u32(&mut self) -> Result<u32, SkelError> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn f32(&mut self) -> Result<f32, SkelError> {
        let s = self.take(4)?;
        Ok(f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn point3(&mut self) -> Result<Point3, SkelError> {
        Ok(Point3([self.f32()?, self.f32()?, self.f32()?]))
    }
    fn quaternion(&mut self) -> Result<Quaternion, SkelError> {
        Ok(Quaternion([self.f32()?, self.f32()?, self.f32()?, self.f32()?]))
    }
    fn cstr(&mut self) -> Result<String, SkelError> {
        let start = self.pos;
        while self.pos < self.b.len() && self.b[self.pos] != 0 {
            self.pos += 1;
        }
        if self.pos >= self.b.len() {
            return Err(SkelError::UnterminatedString { pos: start });
        }
        let s = String::from_utf8_lossy(&self.b[start..self.pos]).into_owned();
        self.pos += 1;
        Ok(s)
    }
}

const MAX_COUNT: u32 = 10_000_000;
fn guard(what: &'static str, n: u32) -> Result<usize, SkelError> {
    if n > MAX_COUNT {
        return Err(SkelError::BadCount { what, value: n });
    }
    Ok(n as usize)
}

/// Parse a `.SKEL`. **Body order filled from `recon/SKEL-FORMAT.md`** (Step 1). If SKEL stores time
/// as `u32` ticks, read `u32` and divide by the pinned tick rate to get `f32` seconds here.
pub fn parse(bytes: &[u8]) -> Result<RawAnim, SkelError> {
    let mut c = Cur::new(bytes);
    if c.take(4)? != MAGIC {
        return Err(SkelError::BadMagic);
    }
    let name = c.cstr()?;
    let duration = c.f32()?;
    let n_tracks = c.u32()?;
    let mut tracks = Vec::with_capacity(guard("tracks", n_tracks)?);
    for _ in 0..n_tracks {
        let node_name = c.cstr()?;
        let n_origin = c.u32()?;
        let mut origin = Vec::with_capacity(guard("origin_keys", n_origin)?);
        for _ in 0..n_origin {
            let t = c.f32()?;
            origin.push((t, c.point3()?));
        }
        let n_orient = c.u32()?;
        let mut orient = Vec::with_capacity(guard("orient_keys", n_orient)?);
        for _ in 0..n_orient {
            let t = c.f32()?;
            orient.push((t, c.quaternion()?));
        }
        tracks.push(RawTrack { node_name, origin, orient });
    }
    Ok(RawAnim { name, duration, tracks })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synth() -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(MAGIC);
        b.extend_from_slice(b"walk\0");
        b.extend_from_slice(&1.0f32.to_le_bytes()); // duration
        b.extend_from_slice(&1u32.to_le_bytes()); // 1 track
        b.extend_from_slice(b"root\0");
        b.extend_from_slice(&2u32.to_le_bytes()); // 2 origin keys
        b.extend_from_slice(&0.0f32.to_le_bytes());
        for x in [0.0f32, 0.0, 0.0] {
            b.extend_from_slice(&x.to_le_bytes());
        }
        b.extend_from_slice(&1.0f32.to_le_bytes());
        for x in [10.0f32, 0.0, 0.0] {
            b.extend_from_slice(&x.to_le_bytes());
        }
        b.extend_from_slice(&1u32.to_le_bytes()); // 1 orient key
        b.extend_from_slice(&0.5f32.to_le_bytes());
        for x in [0.0f32, 0.0, 0.0, 1.0] {
            b.extend_from_slice(&x.to_le_bytes());
        }
        b
    }

    #[test]
    fn bad_magic_rejected() {
        assert_eq!(parse(b"ZZZZ....").unwrap_err(), SkelError::BadMagic);
    }

    #[test]
    fn synthetic_skel_parses() {
        let a = parse(&synth()).unwrap();
        assert_eq!(a.name, "walk");
        assert_eq!(a.duration, 1.0);
        assert_eq!(a.tracks.len(), 1);
        assert_eq!(a.tracks[0].node_name, "root");
        assert_eq!(a.tracks[0].origin.len(), 2);
        assert_eq!(a.tracks[0].origin[1], (1.0, Point3([10.0, 0.0, 0.0])));
        assert_eq!(a.tracks[0].orient.len(), 1);
    }

    #[test]
    fn truncation_errors() {
        let full = synth();
        assert!(parse(&full[..full.len() - 2]).is_err());
    }
}
```

- [ ] **Step 3: Write `crates/vis_mesh/src/anim.rs`** — `MeshAnim` wraps the raw tracks with keyframe **sampling** (linear interp for origin, nlerp for orient):

```rust
//! `Vis::MeshAnim` (RECON §2) — a loaded animation asset: per-node keyframe tracks. `MeshStateAnim`
//! (Task 12) drives a `MeshState` from these. Built from a parsed `.SKEL`.

use crate::skel::{self, SkelError};
use vis::algebra::{Point3, Quaternion, Vector3};

/// One node's animation track: origin (translation) + orient (rotation) keyframes.
#[derive(Debug, Clone, PartialEq)]
pub struct AnimTrack {
    pub node_name: String,
    pub origin: Vec<(f32, Point3)>,
    pub orient: Vec<(f32, Quaternion)>,
}

impl AnimTrack {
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

/// A loaded animation asset.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshAnim {
    pub name: String,
    pub duration: f32,
    pub tracks: Vec<AnimTrack>,
}

impl MeshAnim {
    pub fn from_skel(bytes: &[u8]) -> Result<MeshAnim, SkelError> {
        let raw = skel::parse(bytes)?;
        Ok(MeshAnim {
            name: raw.name,
            duration: raw.duration,
            tracks: raw
                .tracks
                .into_iter()
                .map(|t| AnimTrack { node_name: t.node_name, origin: t.origin, orient: t.orient })
                .collect(),
        })
    }

    pub fn track_for(&self, node_name: &str) -> Option<&AnimTrack> {
        self.tracks.iter().find(|t| t.node_name == node_name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn from_skel_roundtrips_a_synthetic_anim() {
        // Reuse skel::tests::synth via a fresh minimal buffer.
        let mut b = Vec::new();
        b.extend_from_slice(crate::skel::MAGIC);
        b.extend_from_slice(b"walk\0");
        b.extend_from_slice(&1.0f32.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(b"root\0");
        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&0.0f32.to_le_bytes());
        for x in [0.0f32, 0.0, 0.0] {
            b.extend_from_slice(&x.to_le_bytes());
        }
        b.extend_from_slice(&0u32.to_le_bytes()); // 0 orient keys
        let a = MeshAnim::from_skel(&b).unwrap();
        assert_eq!(a.name, "walk");
        assert_eq!(a.track_for("root").unwrap().origin.len(), 1);
    }
}
```

- [ ] **Step 4: Write `crates/vis_mesh/tests/skel_real.rs`** — env-gated real-file structural test:

```rust
//! Env-gated: parse EVERY shipped `.SKEL` and assert structural sanity (parses; non-negative
//! duration; monotonic-ish keyframe times). Skips cleanly when the anim dir is absent. Honors
//! `$KDR_ANIMS`.

use std::path::PathBuf;
use vis_mesh::anim::MeshAnim;

fn anims_dir() -> Option<PathBuf> {
    let p = std::env::var("KDR_ANIMS").unwrap_or_else(|_| {
        "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/datavz/Animations/Anims".to_string()
    });
    let p = PathBuf::from(p);
    p.is_dir().then_some(p)
}

fn skels(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            skels(&p, out);
        } else if p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("skel"))
            == Some(true)
        {
            out.push(p);
        }
    }
}

#[test]
fn every_shipped_skel_parses() {
    let Some(dir) = anims_dir() else {
        eprintln!("KDR_ANIMS not present — skipping");
        return;
    };
    let mut files = Vec::new();
    skels(&dir, &mut files);
    let mut checked = 0usize;
    for path in &files {
        let bytes = std::fs::read(path).unwrap();
        let anim = MeshAnim::from_skel(&bytes)
            .unwrap_or_else(|e| panic!("parse {} failed: {e:?}", path.display()));
        assert!(anim.duration >= 0.0, "negative duration in {}", path.display());
        checked += 1;
    }
    eprintln!("skel_real: {checked} .SKEL files parsed");
    assert!(checked >= 30, "expected many anims, checked {checked}");
}
```

- [ ] **Step 5: Register the modules** — add to `crates/vis_mesh/src/lib.rs`:

```rust
pub mod anim;
pub mod skel;
```

- [ ] **Step 6: Run**

Run: `source ~/.cargo/env && cargo test -p vis_mesh skel:: anim:: && cargo test -p vis_mesh --test skel_real -- --nocapture`
Expected: `skel::` (3) + `anim::` (3) PASS; real-file test prints `skel_real: N …` and PASSES with the drive mounted (skip otherwise). **If a real `.SKEL` fails, fix `SKEL-FORMAT.md` + `skel::parse` — do not weaken the assertion.**

- [ ] **Step 7: Commit**

```bash
git add crates/vis_mesh/recon/SKEL-FORMAT.md crates/vis_mesh/src/skel.rs crates/vis_mesh/src/anim.rs crates/vis_mesh/tests/skel_real.rs crates/vis_mesh/src/lib.rs
git commit -m "feat(vis_mesh): MeshAnim — SKEL parser (recon-pinned) + keyframe sampling (lerp/nlerp) + real-.SKEL test"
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

use crate::anim::MeshAnim;
use crate::mesh::Mesh;
use crate::skel::SkelError;
use crate::skn2::Skn2Error;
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
    /// Parse `bytes` as a `SKN2` skin, cache under `name`, return the shared handle.
    pub fn embed_mesh(&mut self, name: &str, bytes: &[u8]) -> Result<Rc<Mesh>, Skn2Error> {
        let mesh = Rc::new(Mesh::from_skn2(bytes)?);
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
    pub fn embed_anim(&mut self, name: &str, bytes: &[u8]) -> Result<Rc<MeshAnim>, SkelError> {
        let anim = Rc::new(MeshAnim::from_skel(bytes)?);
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
    Parse(Skn2Error),
}
/// `AnimMgrError`/`AnimLoadFailureError` (RECON §2).
#[derive(Debug)]
pub enum AnimMgrError {
    NotFound(String),
    Parse(SkelError),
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

    fn min_skin() -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(crate::skn2::MAGIC);
        b.extend_from_slice(b"m\0");
        b.extend_from_slice(&0u32.to_le_bytes()); // materials
        b.extend_from_slice(&1u32.to_le_bytes()); // 1 node
        b.extend_from_slice(b"root\0");
        b.extend_from_slice(&u32::MAX.to_le_bytes());
        for _ in 0..3 {
            b.extend_from_slice(&0.0f32.to_le_bytes());
        }
        b.extend_from_slice(&1.0f32.to_le_bytes());
        for _ in 0..3 {
            b.extend_from_slice(&0.0f32.to_le_bytes());
        }
        for _ in 0..(16 * 3) {
            b.extend_from_slice(&0.0f32.to_le_bytes());
        }
        b.extend_from_slice(&1u32.to_le_bytes()); // 1 piece
        b.extend_from_slice(b"p\0");
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&u32::MAX.to_le_bytes());
        b.extend_from_slice(&3u32.to_le_bytes());
        for v in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for x in v {
                b.extend_from_slice(&x.to_le_bytes());
            }
        }
        b.extend_from_slice(&3u32.to_le_bytes());
        for i in [0u16, 1, 2] {
            b.extend_from_slice(&i.to_le_bytes());
        }
        b.extend_from_slice(&0u32.to_le_bytes()); // poly-groups
        b
    }

    #[test]
    fn embed_get_has_remove() {
        let mut mgr = MeshMgr::new();
        assert!(!mgr.has_mesh("bik14"));
        let m = mgr.embed_mesh("bik14", &min_skin()).unwrap();
        assert_eq!(Rc::strong_count(&m), 2); // ours + the cache's
        assert!(mgr.has_mesh("bik14"));
        assert!(mgr.get_mesh("bik14").is_some());
        assert!(mgr.remove_mesh("bik14"));
        assert!(!mgr.has_mesh("bik14"));
    }

    #[test]
    fn load_mesh_uses_the_source_then_caches() {
        let mut files = HashMap::new();
        files.insert("char/bik14.SKIN".to_string(), min_skin());
        let src = MapSource(files);
        let mut mgr = MeshMgr::new();
        let a = mgr.load_mesh("char/bik14.SKIN", &src).unwrap();
        let b = mgr.load_mesh("char/bik14.SKIN", &src).unwrap(); // second time: from cache
        assert!(Rc::ptr_eq(&a, &b));
        assert!(matches!(
            mgr.load_mesh("missing.SKIN", &src),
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

# Phase 6 — differential oracle (direct-call, wine, NO Frida)

Per `docs/00-canonical-module-flow.md`: a DLL uses the **direct-call** transport (a mingw C harness `LoadLibrary`s the original `vis_mesh.dll` + its deps under wine, calls the exports on fuzzed inputs, dumps outputs → committed goldens; a native Rust replay diffs our reimpl vs the goldens). Because this is C++ member calls across **5 interdependent DLLs** (`vis_mesh` + `vis` + `Storage` + `mll_fs` + `mutual` + stlport + MSVCR110), Task 14 is a **spike** that proves ONE `traceRay` round-trips before the full fuzz harness. **If the spike can't run, the oracle stays skipped** (record it in `SPIKE-RESULT.md`; the crate ships on hermetic unit + synthetic + real-file-structural tests) — never fabricate goldens.

### Task 14: Oracle SPIKE — prove one `traceRay` round-trips through the original DLL

**Files:**
- Create: `crates/vis_mesh/oracle/harness/direct_call/build.sh`
- Create: `crates/vis_mesh/oracle/harness/direct_call/spike.c`
- Create: `crates/vis_mesh/oracle/harness/direct_call/README.md`
- Create: `crates/vis_mesh/oracle/SPIKE-RESULT.md`

- [ ] **Step 1: Map the entry points needed for a single trace.** Extend the recon (`tools/ida_dump.py` MAP_EMIT / the export table) to record, into `README.md`, the RVAs + thiscall ABIs for: `MeshMgr::instance`, `MeshMgr::embedMesh(name, istream&, handle)` (or the `Mesh(name, AppFront*, handle)` ctor @ `0x10009260` for the SKN2 path), `MeshState` ctor `(MlObjHandle<Mesh>)`, `MeshState::setWorld(base_matrix3&)`, `MeshState::traceRay(base_ray3&) const`, and `MeshState::traceRayWithGroup(base_ray3&) const`. Reuse the `mll_fs` direct-call harness (`crates/mll_fs/oracle/harness/direct_call/`) as the template for STLport-string construction + `LoadLibrary`/`GetProcAddress` under wine.

- [ ] **Step 2: Write `spike.c`** — the minimal round-trip. It: loads the 5 dep DLLs in order (`stlport`, `mutual`, `mll_fs`, `Storage`, `vis`, then `vis_mesh`); gets `MeshMgr::instance`; embeds ONE real `.SKIN` (`bik14.SKIN`) via the SKN2 ctor; builds a `MeshState`; calls `setWorld(identity)`; calls `traceRay` with ONE hand-picked ray aimed through the model's bounding center; prints the returned `float` distance. (Concrete `NativeFunction`/`__thiscall` shims + STLport arg construction are filled from Step 1's ABI map, mirroring the `mll_fs` harness — this is the load-bearing unknown the spike de-risks.)

```c
/* spike.c — prove ONE MeshState::traceRay round-trips through the ORIGINAL vis_mesh.dll under wine.
 * Build+run: oracle/harness/direct_call/build.sh (mingw i686) then wine spike.exe <game_dir> <skin>.
 * ABI shims (thiscall wrappers, STLport basic_string ctor) are copied from the mll_fs direct-call
 * harness and specialized to the RVAs recorded in README.md (Task 14 Step 1). Prints: TRACE <dist>. */
#include <windows.h>
#include <stdio.h>
/* ... LoadLibrary the 5 deps + vis_mesh; GetProcAddress the mapped exports; construct the STLport
 * string arg; embed bik14.SKIN; build MeshState; setWorld(identity); traceRay(ray); print dist. */
int main(int argc, char** argv) {
    /* filled from README.md ABI map — see mll_fs harness for the thiscall + basic_string pattern */
    return 0;
}
```

- [ ] **Step 3: Build + run the spike under wine**

```bash
cd crates/vis_mesh/oracle/harness/direct_call && ./build.sh   # i686-w64-mingw32-gcc -> spike.exe
cp "/Volumes/T7/Games/ParadiseCrackedRemaster/"{vis_mesh,vis,Storage,mll_fs,mutual,stlport}.dll .
cp "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/datavz/Animations/Skins/Characters/bik14.SKIN" .
wine spike.exe . bik14.SKIN 2>&1 | tee /tmp/vis_mesh_spike.log
```

Expected (SUCCESS): prints `TRACE <finite float>` (a real distance, or `-1` for a clean miss) with no crash. Run it **twice** and confirm the value is identical (wine determinism check, per canonical-flow).

- [ ] **Step 4: Record the outcome in `SPIKE-RESULT.md`** — honestly, one of:
  - **PASS:** the round-trip works → Task 15 builds the full fuzz harness + goldens.
  - **BLOCKED:** the transport can't run (dep load order, STLport ABI, thiscall, wine crash) → record exactly what failed; **the oracle stays skipped**; the crate's verification is the hermetic unit tests + synthetic round-trips + the real-`.SKIN`/`.SKEL` structural tests. Note this in `KNOWN_DIVERGENCES.md` and `HANDOFF.md`.

- [ ] **Step 5: Commit**

```bash
git add crates/vis_mesh/oracle/harness/direct_call crates/vis_mesh/oracle/SPIKE-RESULT.md
git commit -m "test(vis_mesh): oracle spike — direct-call MeshState::traceRay through original vis_mesh.dll (result recorded)"
```

### Task 15: Fuzz harness + goldens + native replay (GATED on Task 14 = PASS)

**Files:**
- Create: `crates/vis_mesh/oracle/harness/direct_call/fuzz_capture.c`
- Create: `crates/vis_mesh/oracle/golden/VisMesh/*.json` (committed goldens)
- Create: `crates/vis_mesh/tests/vis_mesh_oracle.rs`

> **If Task 14 is BLOCKED, SKIP this task.** Write `tests/vis_mesh_oracle.rs` as a stub that prints a skip line referencing `SPIKE-RESULT.md` and passes, and record the deferral. Do NOT fabricate goldens.

- [ ] **Step 1: Write `fuzz_capture.c`** — extends the spike: for a fixed set of real skins (e.g. `bik14`, `police_men`, `roy`) and a deterministic fuzz of rays (seeded RNG: origins on a sphere around the model center + directions toward/through it, plus a few grazing/edge rays), and a few world matrices (identity, a translation, a rotation) and a couple `MeshStateAnim::update(t)` poses, call `traceRay`/`traceRayWithGroup(+TraceType)` and dump each `{skin, world, anim_time, ray, trace_type} -> {dist, group_name}` record to `golden/VisMesh/<skin>.json`. Deterministic seed so re-capture is byte-stable.

- [ ] **Step 2: Capture the goldens under wine**

```bash
cd crates/vis_mesh/oracle/harness/direct_call && ./build.sh fuzz
wine fuzz_capture.exe . ../../golden/VisMesh 2>&1 | tee /tmp/vis_mesh_capture.log
# re-run once and diff to confirm determinism:
wine fuzz_capture.exe . /tmp/vis_mesh_golden_2 && diff -r ../../golden/VisMesh /tmp/vis_mesh_golden_2
```

Expected: `golden/VisMesh/*.json` written; the re-capture `diff -r` is empty (deterministic).

- [ ] **Step 3: Write `crates/vis_mesh/tests/vis_mesh_oracle.rs`** — the native replay: parse each golden record, reconstruct the scene in our Rust reimpl (`MeshMgr::embed_mesh` the same `.SKIN`, build `MeshState`, `set_world`, `apply_anim`, then `trace_ray`/`trace_ray_typed`/`trace_ray_with_group` on the same ray), and compare **functionally** (distance within tolerance; hit group name equal). Env-gated on the goldens' presence; **sabotage-checked** (perturbing a distance must fail).

```rust
//! Differential oracle replay (RECON §8): our `MeshState` tracing vs goldens captured from the
//! ORIGINAL `vis_mesh.dll` (direct-call under wine, Task 15). Functional comparison: distances within
//! `DIST_EPS` (documented in KNOWN_DIVERGENCES), hit group names equal. Env-gated on the goldens and
//! the skin dir; skips cleanly when absent. Sabotage-checked. If Task 14 was BLOCKED there are no
//! goldens and this test prints a skip line + passes.

use std::path::{Path, PathBuf};
use vis_mesh::geometry::Ray3;
use vis_mesh::mgr::MeshMgr;
use vis_mesh::piece::TraceType;
use vis_mesh::state::MeshState;
use vis::algebra::{Matrix3, Point3, Vector3};
use std::rc::Rc;

/// Float tolerance for a functional distance match (see KNOWN_DIVERGENCES: MSVCR110 vs Rust libm on
/// transcendental ops in the pose compose, + our permissive broad-phase). Sabotage-checked below.
const DIST_EPS: f32 = 1e-3;

fn golden_dir() -> Option<PathBuf> {
    let p = PathBuf::from(
        std::env::var("KDR_VIS_MESH_GOLDEN")
            .unwrap_or_else(|_| "crates/vis_mesh/oracle/golden/VisMesh".to_string()),
    );
    // Empty (Task 14 BLOCKED) or absent -> skip.
    (p.is_dir() && std::fs::read_dir(&p).map(|mut d| d.next().is_some()).unwrap_or(false))
        .then_some(p)
}

/// One golden record (schema written by fuzz_capture.c). Parsed with a tiny hand-rolled reader to
/// avoid a serde dep (no new third-party crates).
struct Record {
    skin_path: String,
    world: [f32; 16],
    anim_path: Option<String>,
    anim_time: f32,
    ray: [f32; 6], // dir(3) + origin(3)
    trace_type: Option<u8>,
    dist: f32,
    group: Option<String>,
}

// parse_records(json_text) -> Vec<Record>: implemented against fuzz_capture.c's exact JSON schema
// (Task 15 Step 1). A minimal reader (each record on one line as flat key:number/string) keeps this
// dependency-free; see oracle/harness/direct_call/README.md for the schema.
fn parse_records(_text: &str) -> Vec<Record> {
    // filled to match fuzz_capture.c's schema (Task 15 Step 1)
    Vec::new()
}

fn replay(rec: &Record, mgr: &mut MeshMgr) -> (f32, Option<String>) {
    let bytes = std::fs::read(&rec.skin_path).expect("skin bytes");
    let mesh = mgr.embed_mesh(&rec.skin_path, &bytes).expect("embed");
    let mut st = MeshState::new(Rc::clone(&mesh));
    st.set_world(Matrix3(rec.world));
    if let Some(ap) = &rec.anim_path {
        let ab = std::fs::read(ap).expect("anim bytes");
        let anim = vis_mesh::anim::MeshAnim::from_skel(&ab).expect("skel");
        st.apply_anim(&anim, rec.anim_time);
    }
    let ray = Ray3::new(
        Vector3([rec.ray[0], rec.ray[1], rec.ray[2]]),
        Point3([rec.ray[3], rec.ray[4], rec.ray[5]]),
    );
    match rec.trace_type {
        None => {
            let tr = st.trace_ray_with_group(&ray);
            let name = tr.group.map(|g| st.mesh.poly_groups[g].name.clone());
            (tr.dist, name)
        }
        Some(0) => (st.trace_ray_typed(&ray, TraceType::Cursor), None),
        Some(1) => (st.trace_ray_typed(&ray, TraceType::Visibility), None),
        _ => (st.trace_ray_typed(&ray, TraceType::Physics), None),
    }
}

fn dist_matches(a: f32, b: f32) -> bool {
    // both miss, or both finite within eps.
    (a < 0.0 && b < 0.0) || (a >= 0.0 && b >= 0.0 && (a - b).abs() <= DIST_EPS)
}

fn all_records(dir: &Path) -> Vec<Record> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) == Some("json") {
            out.extend(parse_records(&std::fs::read_to_string(&p).unwrap()));
        }
    }
    out
}

#[test]
fn our_traces_match_the_original_dll_goldens() {
    let Some(dir) = golden_dir() else {
        eprintln!("no vis_mesh goldens (Task 14 BLOCKED or drive absent) — skipping");
        return;
    };
    let records = all_records(&dir);
    assert!(!records.is_empty(), "golden dir present but empty");
    let mut mgr = MeshMgr::new();
    let mut checked = 0usize;
    for rec in &records {
        if !Path::new(&rec.skin_path).exists() {
            continue; // skin dir not mounted -> skip this record
        }
        let (dist, group) = replay(rec, &mut mgr);
        assert!(
            dist_matches(dist, rec.dist),
            "dist mismatch: ours={dist} golden={} (skin {})",
            rec.dist,
            rec.skin_path
        );
        assert_eq!(group, rec.group, "hit group mismatch for {}", rec.skin_path);
        checked += 1;
    }
    eprintln!("vis_mesh oracle: {checked} traces matched the original DLL within {DIST_EPS}");
    assert!(checked > 0, "no records replayable (skins not mounted?)");
}

#[test]
fn comparator_is_sabotage_checked() {
    // The tolerant comparator must still catch a real value bug.
    assert!(dist_matches(5.0, 5.0005)); // within eps
    assert!(!dist_matches(5.0, 5.5)); // real divergence caught
    assert!(dist_matches(-1.0, -1.0)); // both miss
    assert!(!dist_matches(-1.0, 5.0)); // miss vs hit caught
}
```

- [ ] **Step 4: Run**

Run: `source ~/.cargo/env && cargo test -p vis_mesh --test vis_mesh_oracle -- --nocapture`
Expected: with goldens present + skins mounted, prints `vis_mesh oracle: N traces matched …` and PASSES; the `comparator_is_sabotage_checked` test always runs and PASSES. If Task 14 was BLOCKED (no goldens), prints the skip line and passes (only the sabotage test runs).

- [ ] **Step 5: Commit**

```bash
git add crates/vis_mesh/oracle/harness/direct_call/fuzz_capture.c crates/vis_mesh/oracle/golden crates/vis_mesh/tests/vis_mesh_oracle.rs
git commit -m "test(vis_mesh): differential oracle — fuzz traceRay/traceRayWithGroup vs original DLL goldens + tolerant replay (sabotage-checked)"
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
  "source_of_truth": "vis_mesh.dll = the runtime mesh + geometry-tracing layer that consumes the serialized [Vis.*] objects (vis.dll) and turns them into a posable, ray-traceable runtime model. NOT a renderer (imports no DDRAW/D3D/GDI). 114 exports group (via the check_exports Vis branch, first @Vis@@ owner) into 8 classes, disjoint from vis.dll's class names. Verified by hermetic unit + synthetic tests, real-.SKIN/.SKEL structural tests, and a direct-call behavioral oracle (traceRay/traceRayWithGroup vs the original DLL under wine) when the transport spike passes.",
  "image_base": "0x10000000",
  "status": "ported: geometry primitives (Ray3/Obb3/slab/tri/matrix), SKN2 mesh loader, MeshPiece tracing, MeshState pose+traceRay/traceRayWithGroup, MeshStateAnim playback, MeshMgr/AnimMgr. Oracle: direct-call spike-gated (see oracle/SPIKE-RESULT.md).",
  "classes": [
    {
      "class": "MeshState",
      "ours": "vis_mesh::state::MeshState",
      "exports": "31: ctor(MlObjHandle<Mesh>)/copy/dtor, constructTreeFromMesh, initMatrices/initMatrix, getWorld/setWorld, calcObb/getObb, getNodeTree/getHandler, reset, updateFromNode, traceRay(+TraceType), traceRayWithGroup(+TraceType), RTTI shims, vtable",
      "ours_detail": "state::{MeshState, StateNode, TraceResult}: Rc<Mesh> + world matrix + per-bone StateNode tree (local rot/trans + world matrix) + cached world OBB. set_world -> init_matrices -> calc_obb; trace_ray/_typed/_with_group walk bones->pieces->triangles.",
      "oracle": "hermetic unit (pose + trace synthetic mesh) + direct-call goldens (spike-gated)",
      "status": "done"
    },
    {
      "class": "Mesh",
      "ours": "vis_mesh::mesh::Mesh",
      "exports": "18: ctor(name,istream,AppFront*,handle) / ctor(name,AppFront*,handle) [SKN2], buildTree, initGroups, initPieces, getStorage, getPolyGroups/getPolyGroup, begin/end, RTTI, vtable",
      "ours_detail": "mesh::{Mesh, MeshNode, MeshMaterial, MeshPolyGroup} + from_skn2 (buildTree/initGroups/initPieces) + pieces() (traceable MeshPiece build). SKN2 parser in skn2.rs (recon-pinned).",
      "oracle": "real-.SKIN structural test (all shipped skins) + synthetic",
      "status": "done"
    },
    {
      "class": "MeshStateAnim",
      "ours": "vis_mesh::anim::MeshStateAnim",
      "exports": "16: ctor(MlObjHandle<MeshState>,MlObjHandle<MeshAnim>)/copy/dtor, update(time), makeNodeData, getCurrentTime/getDuration/getMeshAnim, RTTI, vtable",
      "ours_detail": "anim::MeshStateAnim (Rc<MeshAnim> + time) drives MeshState::apply_anim: sample tracks -> per-bone local rot/trans -> init_matrices (NO calc_obb, faithful stale OBB).",
      "oracle": "hermetic unit (animate synthetic state, bone matrix changes) + direct-call goldens (spike-gated)",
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
      "ours_detail": "anim::{MeshAnim, AnimTrack} + from_skel (SKEL parser in skel.rs, recon-pinned) + keyframe sampling (lerp origin, nlerp orient).",
      "oracle": "real-.SKEL structural test (all shipped anims) + synthetic",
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
   (proven by the correctness argument in the plan's Grounded fact 3a and, when the spike passes, by
   the direct-call oracle). We keep the `emptyFlag`/slab semantics for parity.

2. **Octree replaced by brute-force nearest-hit.** The original lazily builds a `HashTree<Triangle>`
   octree; we iterate all triangles and keep the nearest hit. The octree is a performance accel, not
   a different result — the nearest hit is the same. A near-exact distance TIE between two triangles
   could in principle resolve to a different poly id under a different traversal order; no such tie
   was observed, and the oracle's group comparison would surface it (documented here as the only
   theoretical tie-break divergence).

3. **Float tolerance.** The oracle compares distances within `DIST_EPS = 1e-3` (see
   `tests/vis_mesh_oracle.rs`). Sources: MSVCR110 `sinf`/`acosf` vs Rust libm in the quaternion→matrix
   / anim compose, and f32 accumulation order in the 4×4 products. The tolerance is sabotage-checked
   (a 0.5-unit perturbation must fail); it never masks a real value bug.

4. **Matrix element order + `getTransformationPure` composition are recon-pinned.** The `base_matrix3`
   layout (row- vs column-major) and the bone-compose product order come from idalib decompiles
   (Task 3 / Task 9). The reference implementation uses the row-vector convention; the oracle is the
   end-to-end arbiter (a wrong convention shows as a pose-wide distance divergence).

5. **SKN2 / SKEL formats are recon-pinned.** The shipped `.SKIN` (`SKN2`) and `.SKEL` on-disk layouts
   were not exported/documented; they are pinned by idalib on the `Mesh`/`MeshAnim` ctors and recorded
   in `recon/SKN2-FORMAT.md` / `recon/SKEL-FORMAT.md`, then parsed exactly. Validated by parsing every
   shipped file (structural sanity: in-range indices, non-negative durations).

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

9. **Oracle transport (if BLOCKED).** If the Task 14 spike could not round-trip a `traceRay` through
   the original DLL under wine, the direct-call oracle is SKIPPED (per canonical-flow: never fabricate
   goldens). See `oracle/SPIKE-RESULT.md`. Verification then rests on the hermetic unit + synthetic
   tests + the real-`.SKIN`/`.SKEL` structural tests.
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

- Recon: `recon/RECON.md` (trace pipeline, matrix/pose pipeline, geometry layouts); formats:
  `recon/SKN2-FORMAT.md`, `recon/SKEL-FORMAT.md`.
- Ledger: `oracle/portmap.json` (114 exports → 8 classes); divergences: `oracle/KNOWN_DIVERGENCES.md`;
  oracle transport status: `oracle/SPIKE-RESULT.md`.

## Layout
`geometry.rs` Ray3/Obb3 + ray-vs-OBB slab + ray-vs-triangle + 4×4 matrix ops (reuses
`vis::algebra`) · `skn2.rs`/`mesh.rs` the SKN2 skin loader → `Mesh` (nodes/pieces/poly-groups/
materials) · `piece.rs` `MeshPiece` (triangles + local OBB + material-gated trace) · `state.rs`
`MeshState` (per-bone world-matrix tree + `trace_ray`/`trace_ray_typed`/`trace_ray_with_group`) ·
`skel.rs`/`anim.rs` `MeshAnim` (SKEL) + `MeshStateAnim` playback · `mgr.rs` the caches.

## Tests & oracle
`cargo test -p vis_mesh` — hermetic by default (geometry/piece/state/anim/mgr unit tests +
synthetic mesh/anim round-trips). With `/Volumes/T7` mounted (or `$KDR_SKINS`/`$KDR_ANIMS`) the
env-gated `tests/skn2_real.rs` / `tests/skel_real.rs` parse every shipped `.SKIN`/`.SKEL`. The
direct-call behavioral oracle (`tests/vis_mesh_oracle.rs`) diffs our `traceRay`/`traceRayWithGroup`
vs goldens captured from the original DLL under wine (present only if the Task-14 spike passed).

Checker: `python3 tools/check_exports.py <vis_mesh.dll> crates/vis_mesh/oracle/portmap.json`
```

- [ ] **Step 3: Update `docs/current.md`** — in the component table mark `vis_mesh` ✅ DONE (runtime mesh + ray/OBB tracing built on `vis`); in the dependency graph / tiers mark `vis_mesh` done and move the "active next" pointer to the exe (`kdgame`); in "Current position" add a `Done: vis_mesh` bullet (crate `crates/vis_mesh/`; geometry primitives + SKN2 loader + MeshPiece tracing + MeshState pose/traceRay/traceRayWithGroup + MeshStateAnim + managers; hermetic + real-file tests green; direct-call oracle spike-gated; `check_exports` PASS 114→8, no vis regression). Update the progress line to **6 of 7 engine modules ported** (`mll_fs`, `mll_core`, `Storage`, `muffle`, `vis`, `vis_mesh`); next = the exe (`kdgame`).

- [ ] **Step 4: Update `HANDOFF.md`** — set the header/TL;DR to `vis_mesh` **DONE** and `NEXT = kdgame (exe)`. Add a "✅ vis_mesh DONE" summary: crate `crates/vis_mesh/`, built on `vis`+`storage`; the SKN2/SKEL recon-pinned loaders; the trace pipeline (whole-mesh reject → bone-local → piece → triangle; `traceRay`/`traceRayWithGroup`/TraceType); `MeshStateAnim` playback (faithful stale-OBB); `MeshMgr`/`AnimMgr`; oracle status from `SPIKE-RESULT.md`; `check_exports` PASS 114→8; plan at `docs/superpowers/plans/2026-07-23-vis_mesh-port.md`. Note the seam: `vis` = geometry DATA; `vis_mesh` = the runtime tracing built from it; the whole engine data stack (`mll_fs`→`mll_core`→`Storage`→`vis`→`vis_mesh`, + `muffle`) is now ported — the remaining work is `kdgame.exe`.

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

Expected: (1) `cargo test -p vis_mesh` all green (geometry/skn2/mesh/piece/state/skel/anim/mgr unit tests + the env-gated real-file + oracle tests exercised while `/Volumes/T7` is mounted); (2) `cargo test -p vis` + `cargo test -p storage` still green (vis_mesh only added a new crate; it did not modify vis/storage — a regression here means an unintended edit); (3) `check_exports` PASS on **both** vis_mesh (114→8) and vis (395→13, no regression). `cargo fmt --check` + `clippy` clean from Step 1.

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
- §3 load path (Mesh(name,…)/buildTree/initGroups/initPieces) → T4 (SKN2 parser) + T5 (Mesh loader) + T6 (`Mesh::pieces`).
- §4a/§4c trace pipeline → T6 (`MeshPiece::trace_ray`) + T10 (`MeshState::trace_ray`).
- §4d TraceType material gate → T7 (`trace_ray_typed`, `is_opaque_to`).
- §4e traceRayWithGroup + MeshPolyGroup → T10 (`trace_ray_with_group`) + T5 (`MeshPolyGroup::is_your_poly`).
- §5 matrix/pose pipeline (world matrix, per-bone tree, initMatrices/initMatrix, calcObb, getTransformationPure, setWorld) → T8 (skeleton) + T9 (getTransformationPure) + T10 (traces).
- §5d MeshStateAnim::update / updateFromNode / stale-OBB → T11 (MeshAnim/SKEL) + T12 (`apply_anim`/`MeshStateAnim::update`).
- §2 MeshMgr/AnimMgr/MeshAnim → T11 (MeshAnim) + T13 (managers).
- §8 oracle (fuzz traceRay/traceRayWithGroup vs original DLL, direct-call under wine) → T14 (spike) + T15 (fuzz + replay).
- 114 exports → 8 classes ledger + check_exports (no vis regression) → T16.

**Placeholder scan.** No "TBD"/"handle edge cases"/"similar to Task N"/"add tests". The **honestly-flagged discovered-in-task items** (per the framing's explicit allowance) are: (a) the **SKN2 field offsets** in `skn2::parse` (T4) — the parser mechanics + known fields are complete; the exact field order is filled from `SKN2-FORMAT.md` pinned in T4 Step 1, and the self-consistent synthetic test + the real-`.SKIN` test move with it; (b) the **SKEL field offsets** in `skel::parse` (T11) — same structure; (c) the **matrix element order** (T3) + **getTransformationPure product order** (T9) — pinned by idalib, complete reference code for the row-vector convention, oracle-validated; (d) the **oracle C harness bodies** (`spike.c`/`fuzz_capture.c`, T14/T15) — the transport is the load-bearing unknown the spike de-risks; the ABI shims are copied from the proven `mll_fs` direct-call harness and specialized to the mapped RVAs, and **if the spike is BLOCKED the oracle is skipped, not faked**; (e) `parse_records` in the replay test (T15) — filled to the `fuzz_capture.c` JSON schema. Everything else (geometry, MeshPiece, MeshState, MeshAnim sampling, managers) is complete, compilable code with concrete tests + expected output.

**Type consistency (checked across tasks).** `vis::algebra::{Point3, Vector3, Quaternion, Matrix3}` reused verbatim (never redefined). `geometry::{Ray3, Obb3}` (T2) + the matrix ops (T3) are consumed by `piece.rs` (T6/T7: `ray_vs_triangle`, `obb_from_points`), `state.rs` (T8/T10: `mat_mul`, `mat_inverse`, `obb_transform`, `obb_union`, `ray_vs_obb`, `transform_ray`), and the oracle replay (T15: `Ray3`). `skn2::{RawSkin, RawPiece, RawNode, RawPolyGroup}` (T4) → `mesh::{Mesh, MeshNode, MeshMaterial, MeshPolyGroup}` (T5). `mesh::Mesh::pieces()` (T6) → `piece::MeshPiece` (T6/T7). `piece::{MeshPiece, TraceType, IntermediateTraceResult}` (T6/T7) → `state::MeshState` (T10). `state::{MeshState, StateNode, TraceResult}` (T8/T10) + `state::MeshState::apply_anim` (T12) consumed by `anim::MeshStateAnim` (T12) and the oracle (T15). `skel::RawAnim` (T11) → `anim::{MeshAnim, AnimTrack}` (T11). `mgr::{MeshMgr, AnimMgr, MeshSource}` (T13) use `mesh::Mesh` + `anim::MeshAnim`. Every `pub(crate)`/`pub` symbol used in a later task is defined in an earlier one; module decls in `lib.rs` are added in the task that creates each file (`geometry` T1/T2 → `skn2` T4 → `mesh` T5 → `piece` T6 → `state` T8 → `anim`+`skel` T11 → `mgr` T13). No forward references.

**`#![forbid(unsafe_code)]` holds.** The crate is pure safe Rust (`Rc` for shared ownership, `Vec`/`HashMap`, byte cursors with bounds checks). The only native/unsafe code is the **separate mingw C oracle harness** (`oracle/harness/direct_call/`), which never links into the crate. No new third-party crates (the replay test hand-rolls a minimal record reader to avoid a serde dep).

**Load-bearing decisions made during planning (open items surfaced honestly):**
1. **Broad-phase OBBs modeled as axis-aligned (permissive), not oriented** — with the correctness argument (Grounded fact 3a) that this yields identical trace outputs. This sidesteps reproducing oriented reject-box math while keeping the per-triangle stage authoritative.
2. **Octree replaced by brute-force nearest-hit** — same nearest-hit result; the only theoretical divergence is an exact-tie poly-id tie-break (documented).
3. **`vis::Node::getTransformationPure` is implemented in `vis_mesh`, not `vis`** — keeping `vis` pure serialization data; the composition formula is recon-pinned (T9).
4. **The oracle is spike-gated and may ship SKIPPED** — driving 5 interdependent DLLs' C++ member calls under wine is the biggest transport risk; the plan proves it with a spike first and never fabricates goldens (canonical-flow rule). If BLOCKED, the crate is still verified by hermetic + real-file-structural tests.
5. **`check_exports.py` needs no code change** — the existing `Vis` branch attributes each DLL's exports independently; vis_mesh's class keys (`Mesh*`) are disjoint from vis's, so P7 only adds a portmap and re-runs vis's checker to prove no regression.

---

## Execution handoff

This plan is ready to execute task-by-task on branch `feat/vis_mesh` with
`superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans`. Each of the
**18 tasks** is an independent, testable unit ending in a green `cargo test -p vis_mesh` + a commit;
the RECON-THEN-BUILD tasks (T3 matrix convention, T4 SKN2, T9 getTransformationPure, T11 SKEL, T14
oracle spike) begin with the exact idalib/wine commands to pin their unknown before implementing.

**Want me to start executing** (Task 1: crate skeleton → Task 18: hygiene + done-check), or would you
like to review/adjust the phase structure, the permissive-OBB decision, or the oracle spike gating
first?
