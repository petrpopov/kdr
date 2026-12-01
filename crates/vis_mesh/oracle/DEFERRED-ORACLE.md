# vis_mesh — the differential-vs-original oracle is **LIVE** (was: deferred)

> **STATUS CHANGE, M4 (2026-08-01).** This document used to say the oracle was deferred to the
> `kdgame` port because **no `MASCEV04` mesh ships**. **That premise was factually wrong.** The
> oracle now runs, on real shipped data, against the original `vis_mesh.dll` under wine, and it
> converges. What follows is the correction, the transport, the results, and the one divergence the
> oracle actually found. The filename is kept because other documents reference it.

The canonical module flow (`docs/archive/00-canonical-module-flow.md`) ends every module with a
**differential oracle**: call the ORIGINAL binary and our reimplementation on the same inputs and
diff the OUTPUTS, never bytes, never a fabricated golden.

## 1. The deferral premise, and why it was wrong

The old text: *"No `MASCEV04` mesh ships. `Data_unpacked/` holds 0 `.masce` and 614 `.SKIN`."*

The first half of that is a filename observation, not a data observation. `MASCEV04` meshes do not
ship as **files** — they ship **embedded inside every `.mllev` level**, at
`root/general/shared/mesh/<n>`. Measured over all 32 shipped maps:

| measurement | number |
|---|---|
| `MASCEV04` `Storage::Repository`s embedded in the 32 shipped maps | **3162** |
| `[Vis.Shape]` pieces inside them | **7324** |
| vertices / triangles | **702 020** / **465 924** |
| `[Vis.Node]`s per repository | **exactly 1**, on all 3162 |
| distinct class-emission orders | **1**: `Index16` → `TexCoord2` → `Position3` → `Normal3` → `Material` → `Node` → `Shape` |
| channel names | `indices` / `uv` / `xyz` / `normal`, 7324 of each |

These are the original engine's own mesh input, not a reconstruction: `kdgame.exe` **imports**
`?embedMesh@MeshMgr@Vis@@…` and has exactly **one** call site for it, `sub_431620`, which walks the
`general/shared/mesh` directory of the loaded level and calls
`Vis::MeshMgr::embedMesh(name, istream&, MlObjHandle())` on each entry. Our own port has been
reading them since M2 (`crates/kdgame/src/level/document.rs` → `LevelDocument::shared_meshes`) —
the deferral note simply never connected the two.

So the oracle never needed the `SKN2 → MASCEV04` conversion as an input. It needed it for the
**skinned-character** case, which is now also covered (§5).

## 2. Transport — DLL direct-call under wine, no Frida

Per `docs/archive/00-canonical-module-flow.md` (DLL ⇒ direct-call; Frida is the exe/kdgame transport).
`harness/direct_call/load_spike.c` had already proved `LoadLibrary`+`GetProcAddress` works for the
whole dependency chain. The verifying agent is `harness/direct_call/trace_oracle.c`:

```
MlResourceMgr resources;                       // mutual.dll  — see the blocker below
MeshMgr mgr(nullptr);                          // ??0MeshMgr@Vis@@QAE@PAVAppFront@1@@Z
MlObjHandle<Mesh> h = mgr.embedMesh(name, ifstream(mesh.masce, in|binary), MlObjHandle());
MeshState state(h);                            // ??0MeshState@Vis@@QAE@V?$MlObjHandle@VMesh@Vis@@@@@Z
state.setWorld(identity);
for each ray:  printf("%d %.9g", i, state.traceRay(ray));
```

ABI facts, each pinned from the DLL's own disassembly rather than assumed:

* `MlObjHandle<T>` is a **4-byte refcounted pointer** — `??0MeshState@Vis@@QAE@V?$MlObjHandle…`
  ends in `ret $0x4` and stores its single dword into `this+8` before bumping `[arg+4]`.
* `embedMesh` returns a class by value, so MSVC passes a hidden return pointer as the **first stack
  argument** after `this` in ECX: the function ends in `ret $0x10` == `{retptr, name, istream,
  ownerHandle}`. kdgame's own decompiled call site has the identical shape.
* `traceRay` / `setWorld` both end in `ret $0x4`; `traceRay` returns its float in ST0.
* STLport pieces come from `stlport.dll` exports: `basic_string<char>(const char*, const
  allocator&)` and `basic_ifstream<char>(const char*, int)` with STLport's `in|binary == 0x08|0x04`.
* No object size is exported, so every constructed object lives in an over-sized zeroed buffer.

### The one transport blocker, and its fix

**Symptom:** `embedMesh` faulted —

```
$ wine ./trace_oracle.exe 'Z:\tmp\vm_dcall' 'Z:\tmp\vm_dcall\m103.masce' 'Z:\tmp\vm_dcall\m103.rays'
  MeshMgr constructed
  Unhandled exception: page fault on read access to 0x00000000 …
  =>0 0x7b961181 in mutual (+0x1181)
    1 0x7b3aae7b in vis_mesh (+0xae7b)
  0x7b961181 mutual+0x1181: movl (%ecx), %ecx      ; ECX == 0
```

**Cause:** a freshly loaded `Vis::Mesh` registers itself through
`MlResourceMgr::instance()->insertResource(...)`, and `mutual.dll`'s `instance()` returns a static
`m_instance` that only a **constructed** `MlResourceMgr` ever sets. Without one, `this` is null.
kdgame's `sub_431620` constructs an `MlResourceMgr` immediately before `MeshMgr(nullptr)` — the
harness now does the same (`??0MlResourceMgr@@QAE@XZ`). After that the whole path runs clean.

## 3. Running it

```bash
crates/vis_mesh/oracle/harness/direct_call/run_oracle.sh [map.mllev] [mesh_count] [rays_per_mesh]
```

For each mesh it (1) extracts the shipped `MASCEV04` bytes, (2) re-serializes them through OUR
writer (`Mesh::to_masce`), (3) generates a deterministic ray list sized to that mesh, (4) traces on
the original DLL twice (shipped bytes and our rewritten bytes) and on the Rust port, and (5) diffs
all of it, then runs the **sabotage check** — a 0.5-unit perturbation of the port's hit distances
MUST make the diff fail, or the comparison is a rubber stamp.

It also fails a run that diffed **nothing**, and treats a failed extract/rewrite/trace as a failure
rather than a skip (§4a).

Rays are generated from a fully specified LCG with a committed seed, in five classes: head-on,
grazing, triangle-targeted (perpendicular onto a named triangle's interior, from either side),
axis-parallel (a slab denominator of exactly zero), and point-blank from inside the mesh. Both sides
read the SAME ray file — neither side re-rolls it. Each class's justification, and the mutation that
proves it earns its share of the budget, is on `generate_rays` in `../examples/oracle_trace.rs`; the
third class replaced a "behind the origin" one that hit 0 of 4160 rays and could not observe the bug
it was named for.

## 4. Results (re-measured 2026-08-02, wine-11.0, Apple M3 Max)

**Shipped static meshes — 104 meshes of `h_house.mllev` × 200 rays × 2 byte variants.**

```
diffed 208 mesh/variant pairs over 104 requested meshes
ORACLE OK
```

* **208 / 208 pairs converge exactly**: identical hit/miss on every ray, **0 mismatches anywhere**,
  `max |Δdistance| = 2.27e-5` over the whole corpus, against `DIST_EPS = 1e-4`.
* **No allow-list.** Nothing is excused; a red run means a regression.
* **Sabotage check fails as required** on every mesh (a 0.5-unit shift produces one mismatch per
  hit), so the comparison is real. A run that diffs zero meshes now fails too (§4a).

### 4a. What the first pass got wrong

The first pass of this document recorded **98/104** and called the other 6 an unresolvable
ambiguity. Both halves were wrong, and one number in the harness was hiding the difference:

* the 6 divergent meshes were a **real port defect** — an absolute epsilon applied to a dimensional
  quantity. `KNOWN_DIVERGENCES.md` §10 has the correction; the fix takes the corpus to 104/104.
* `run_oracle.sh` could not fail on an empty run. Every step ended in `|| continue`, and `fail=1`
  was only ever set by a real diff mismatch — so a run of **zero** meshes printed `ORACLE OK` and
  exited 0. `./run_oracle.sh /tmp/does_not_exist.mllev` was a passing run. It now counts what it
  diffed, fails at zero, and treats a failed extract/rewrite/trace as a failure.
* `DIST_EPS` was `1e-3`, ~44× the corpus's worst case. It is now `1e-4`.
* the "behind the origin" ray class — 20% of the ray budget — landed **0 hits in 4160 rays** and
  could not observe the bug it was named for. Replaced; see `generate_rays` in
  `../examples/oracle_trace.rs`.

**Our writer, judged by the original loader.** For every mesh above, the original DLL was ALSO fed
the bytes our `Mesh::to_masce` produced from the shipped repository. It read them and returned
**bit-identical trace results to the shipped bytes** — i.e. the writer is validated against the
original engine's own loader, not merely against our reader.

## 5. The skinned-character case (`SKN2 → MASCEV04`)

`crates/kdgame/examples/skin_to_masce.rs` converts a shipped `.SKIN` posed by a real `.SKEL` clip:

```
hacker_base.SKIN + ac_gs_fall.SKEL @ t=0  ->  106 236 bytes, 6 pieces, 3536 vertices, 5741 triangles
[hacker_base SKN2->MASCEV04] rays=300 hits=91 max|delta|=1.191e-06 mismatches=0
[SABOTAGE]                  rays=300 hits=91 max|delta|=0.500001  mismatches=91
```

The **original `vis_mesh.dll` accepts a mesh converted from `SKN2` by this port and traces it
identically.** That is the end-to-end proof the conversion produces `MASCEV04` the engine's own
loader ACCEPTS AND TRACES.

**What it is not (M4-review correction): proof of structural equivalence with the shipped meshes.**
`SkinMesh::to_vis_mesh` writes `normals: Vec::new()`, so `to_masce` emits three channels
(`indices`/`uv`/`xyz`) where every one of the **7324** shipped `[Vis.Shape]`s has four — all 7324
carry a `normal` channel (§1's channel-name table). The conversion is therefore engine-valid and
trace-equivalent, but a byte-level structural comparison against a shipped repository would show a
missing channel, and any future consumer that reads normals (lighting, not `traceRay`) would find
none.

Emitting the channel anyway was considered and rejected: the values would be fabricated. The
original never skins normals — `sub_4567C0`, kdgame's skinning loop, leaves the normal zeroed
(`crates/kdgame/src/model/skin_mesh.rs`'s "Normals and vertex color" section) — so the only honest
content this port could write is a zero vector per vertex, which is a channel full of degenerate
normals rather than information. Absent says
"unknown"; all-zero would say "known to be zero". Nothing in the tracer reads either
(`Mesh::to_masce`'s own doc, and the 104/104 corpus agreement above), so the choice is the
documentation, not the geometry. Revisit if a lit path ever loads a converted `SKN2`.

## 6. The divergence the oracle found — and it was ours

6 of 104 `h_house` meshes disagreed, and they were all the **same shape**: 1 piece, 6 vertices,
**2 triangles** — a zero-thickness quad (a decal/sprite billboard) whose `z` spans `2.17e-7`.
Every mismatching ray was in the generator's *grazing* class: direction exactly `(1, 0, 0)`, origin
`z` inside that band, i.e. the ray lying **inside the quad's own plane**. Our port reported a hit
(distance 1.8–3.3 — travel *along* the plane), the original `-1`.

This was first written up as an ill-conditioned tie in which "neither answer is correct". It is
not. The original answers `miss` on **67 of 67** such rays, deterministically, and for a ray in a
triangle's plane `miss` is the right answer. The defect was the **type of our epsilon, not its
value**: `|det| ≈ 2.14e-7` is 2.1× above an absolute `1e-7`, but `|det|/(|d|·|e1|·|e2|) = 5.24e-8`
is below it — the determinant scales as `|d|·|e1|·|e2|`, so an absolute bound on it is a category
error. `ray_vs_triangle` now uses `EPS·|d|·|e1|·|e2|` with the same `1e-7` constant, and the corpus
converges 104/104.

That fix is a dimensional argument, so it does **not** depend on the ORIGINAL's own ray-vs-triangle
epsilon inside the octree traversal (`sub_1000F2E0` / `sub_1000E420`, still `RECON.md` open
question 6). Nothing here was tuned to make an experiment green: the constant did not move, and the
same correction is what stops a millimetre-scale mesh from being untraceable — see the unit tests in
`src/geometry.rs`. Details in `KNOWN_DIVERGENCES.md` §10, including the companion change (f64
intermediates, matching the original's 80-bit x87 ones).

## 7. What is still not covered

* **`traceRayWithGroup`'s hit poly-group.** 0 `[Vis.PolyGroup]` objects exist in any of the 3162
  shipped mesh repositories, so shipped data cannot exercise the group resolution on either side.
  (Our writer emits poly-groups when a mesh has them; producing a mesh that has them means deciding
  where a character's body-part groups come from, which is a `kdgame` question, not a `vis_mesh`
  one.)
* **`traceRay(ray, TraceType)`'s material gate.** All 7324 shipped `[Vis.Shape]`s carry
  `physicsopaque`/`visibilityopaque`/`cursoropaque` = the string `"true"` and all 7324
  `[Vis.Material]`s carry an **empty** `OptionSet` — so the gate cannot fire on shipped data at all.
  See `KNOWN_DIVERGENCES.md` item 11 for the related question this raises about which object the
  original actually reads those options from.
* **`MeshStateAnim::update` playback** against the original: `MeshAnim` needs a `MASCEV04` animation
  repository, and the shipped animations are kdgame's `.SKEL`. The same conversion trick would apply;
  not done here.
