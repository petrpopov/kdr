# vis_mesh — the differential-vs-original oracle is DEFERRED to the kdgame port

The canonical module flow (`docs/00-canonical-module-flow.md`) ends every module with a
**differential oracle**: call the ORIGINAL binary and our reimplementation on the same inputs and
diff the OUTPUTS, never bytes, never a fabricated golden. For `vis_mesh` that oracle is **written but
deferred** — it cannot run until the `kdgame` port produces its one missing input. This document is
the standing plan for it.

## Why it is deferred (Grounded fact 5)

`vis_mesh.dll` does not parse a bespoke on-disk mesh format. Its `Mesh(name, istream&, …)` ctor
(`0x100090d0`) and `MeshMgr::embedMesh` consume a **`MASCEV04` `Storage::Repository`** of `[Vis.*]`
objects (RECON §3) — the SAME Storage format `crates/storage` + `crates/vis` already read/write
byte-exact (the `.mllev` maps are MASCEV04 repos).

**No `MASCEV04` mesh ships.** `Data_unpacked/` holds **0** `.masce` and **614** `.SKIN`. The shipped
`.SKIN` (magic `SKN2`) + `.SKEL` are **kdgame's** raw formats, parsed by `kdgame.exe`, NOT by
`vis_mesh.dll` (confirmed: `vis_mesh.dll` strings = `MASCEV04` / `.masce` / `/meshes/`, no `SKN2`
string at all; `kdgame.exe` strings = `SKN2` / `SKEL` / `.skin` / `.skel`). kdgame parses a `.SKIN`
into its own object and feeds `vis_mesh` a `MASCEV04` mesh via `MeshMgr::embedMesh`.

So a differential oracle needs a `MASCEV04` mesh to feed BOTH the original DLL and our port — and that
mesh only exists once the `kdgame` port builds its **`SKN2 → MASCEV04` converter**. Until then there is
nothing to trace on both sides. The `SKN2`/`SKEL` parsers and the conversion belong to the future
`kdgame` port; the `SKN2` format note is preserved (git, header-annotated as kdgame's) in
`crates/vis_mesh/recon/SKN2-FORMAT.md`.

**We never fabricate a `.masce` golden** (canonical-flow rule). A synthesized mesh would test our port
against our own assumptions, not against the original — it would prove nothing.

## What the oracle will do (once unblocked)

Transport per `docs/00-canonical-module-flow.md`: **DLL ⇒ direct-call under wine, NO Frida**
(a Frida transport is for the exe/kdgame). Concretely, at the `kdgame` port:

1. **Load the original** `vis_mesh.dll` + its dependency DLLs in order — `stlport`, `mutual`,
   `mll_fs`, `Storage`, `vis`, then `vis_mesh` (+ `MSVCR110` / `KERNEL32`) — via `LoadLibrary`
   (the `oracle/harness/direct_call/` load-spike, Task 15, de-risks exactly this transport).
2. **Convert a real `.SKIN`** with kdgame's `SKN2 → MASCEV04` converter to get `MASCEV04` bytes.
3. **Feed both sides the SAME bytes:** `MeshMgr::embedMesh(bytes)` on the original; `Mesh::from_masce(bytes)`
   on our Rust port.
4. **Pose both:** build a `MeshState`, drive `setWorld` and `MeshStateAnim::update(t)` over a
   deterministic set of world matrices + animation times.
5. **Fuzz rays:** a deterministic **seeded** ray generator (fixed RNG seed, committed) spanning
   head-on / grazing / behind-origin / parallel / point-blank cases.
6. **Diff the OUTPUTS:** `traceRay`, `traceRay(TraceType)`, and `traceRayWithGroup` — compare the
   returned nearest-hit **distances** (tolerant float compare, `DIST_EPS ≈ 1e-3`, see
   `KNOWN_DIVERGENCES.md` item 9) and the **hit poly-group** (exact) against our port.
7. **Sabotage-check** the comparison: a deliberate 0.5-unit distance perturbation, or a swapped
   poly-group, MUST make the diff FAIL — proving the compare is real, not a rubber stamp.
8. **Commit goldens only if the transport round-trips** and the diff passes; store them next to the
   converter in the `kdgame` port.

## Where it will live

In the **`kdgame` port** (which owns the `SKN2 → MASCEV04` converter and thus the only source of a
real mesh), consuming BOTH this crate (`vis_mesh::{Mesh, MeshState, MeshStateAnim}`) and the original
`vis_mesh.dll`. Cross-reference `crates/vis_mesh/oracle/KNOWN_DIVERGENCES.md` (the intentional
divergences the oracle must tolerate: axis-aligned broad-phase OBBs, octree→brute-force, `Ref`→ordinal
resolution, the recon-pinned matrix/compose convention, the stale-OBB-after-anim behavior) and
`crates/vis_mesh/recon/SKN2-FORMAT.md` (kdgame's skin format the converter will read).

## Why deferral is safe (current coverage)

`vis_mesh` ships verified NOW by **hermetic unit + synthetic-`MASCEV04` load → pose → trace tests**
(Phases 2–5):

- The geometry/trace math (`ray_vs_obb` slab test, `ray_vs_triangle`, 4×4 mul/inverse, ray transform,
  `quat_to_matrix`) is unit-tested against **hand-computed** expectations.
- The mesh/anim loaders are exercised end-to-end on **genuine Storage bytes**: a synthetic-but-real
  `MASCEV04` `Repository` of `[Vis.*]` objects built in-memory with the `vis` crate
  (`mesh::test_support::synth_mesh_bytes`), driven through the exact `Repository::restore` → typed-object
  iterate → `buildTree`/`initGroups`/`initPieces` path the runtime uses.
- `MeshState` pose (`set_world` → `init_matrices` → `calc_obb`), `trace_ray` / `trace_ray_typed` /
  `trace_ray_with_group`, and `MeshStateAnim::update` playback are tested on that synthetic mesh with
  known ray hits and known posed geometry.

The ONLY thing deferred is the byte-level distance/group match vs the original DLL on a **real** mesh —
which needs data (`MASCEV04` from a converted `.SKIN`) that does not yet exist. Everything the port
computes is otherwise pinned by recon (matrix element order + `getTransformationPure` order, RECON §6b)
and checked against hand-derived math.
