# vis_mesh.dll — Recon Note (Phase 0)

_idalib decompile of a /tmp copy (`/tmp/vis_mesh.dll`, image base `0x10000000`). Orientation
(exports/vtables/RTTI/strings/imports) in `dump/_orientation.txt`; 21 targeted seed decompiles in
`dump/seed/*.c`; chased subfunctions (ray/OBB math, matrix compose, anim path) in `dump/chase/*.c`
(all `dump/` gitignored). This note is the durable artifact. Every claim is from the decompile — never
guessed; hypotheses (esp. the aim-bug mechanism, which depends on the **game-side** call sequence I have
not decompiled) are marked as such. **This is the aim-bug locus module** — §4/§5/§7 are the payload._

> Full VA = `0x10000000 + rva`. Addresses below are full VAs.

## 1. What vis_mesh IS + dependency position

`vis_mesh.dll` (156 KB, **114 exports**, namespace `Vis::`, MSVC-mangled) is the engine's **runtime mesh
+ geometry-tracing layer**: it consumes the serialized `[Vis.*]` scene objects produced by `vis.dll`
(already ported, `crates/vis/`) and turns them into a **posable, ray-traceable** runtime object model. It
is the thing kdgame's shooting/picking code calls to answer *"does this ray hit this character, where, and
which body part?"* — i.e. the point-blank **AIM BUG** lives here (ray-vs-OBB / bone-matrix pipeline).

Provenance: PDB `C:\Work\CWP\VZ_CODE\executable\bin\Retail\vis_mesh.pdb`; source files `VisMesh.cpp`,
`VisMeshAnim.cpp`, `VisMeshState.cpp`, `VisMeshStateAnim.cpp` (CWP = *Cats Who Play*, VZ_CODE = *Vlast
Zakona* code — same lineage as `vis`).

**It is NOT a renderer / rasterizer.** Imports prove it sits on top of the whole data stack and touches no
GPU/OS-graphics API:

| module | count | what vis_mesh pulls |
|---|---|---|
| **stlport** | 128 | STL (string/vector/list/hash_map, streams) |
| **vis** | 26 | the `[Vis.*]` object model it is built from — `Node::getTransformationPure(quat,vec3)→base_matrix3`, `getRotation/getTranslation/getParent/hasParent`, `Piece::getNode/getMaterial`, `ChannelBase::getName/getPiece`, `Channel<u16,Grow>::getData`, `PolyGroup::getPolyIdsOfPiece/isYourPoly/getName`, `OptionSet::getBoolean/optionExists`, `AnimTrack::getOriginAnim/getOrientAnim/getNodeName`, `rtti_static`s |
| **Storage** | 17 | `Repository::restore(ibinstream&)` (deserialize the mesh), `Repository` ctor/dtor/iterators, `PersistentBase::getPtrJunction` |
| **mll_fs** | 20 | `fs_path`, `file_id`, `fs::system::instance`, `cache::single_query_stored` (locate/load mesh & anim files) |
| **mutual** | 7 | `get_rtti_service`, `class_info`, `MlResourceMgr` (RTTI + resource registry) |
| **KERNEL32** | 12 | OS/CRT trivia only (`OutputDebugStringA`, `QueryPerformanceCounter`, `IsDebuggerPresent`, …) |
| **MSVCR110** | 32 | CRT + C++ EH + `__libm_sse2_sinf/acosf` (the only math imports) |

**NO** `DDRAW`/`D3D`/`GDI`/`opengl`, **NO** `mll_core`, **NO** `muffle`. No device/surface/texture/shader
strings. The math it does (matrix multiply/inverse, ray-vs-OBB, ray-vs-triangle, octree) is **inlined
`mll::geometry`/`mll::algebra`** — those primitives are header-only and must be reimplemented (§6).

Dependency order for the port: `vis` + `Storage` + `mll_fs` + `mutual` are all **below** vis_mesh and are
either done (`vis`, `Storage`, `mll_fs`) or pending (`mutual`) — vis_mesh is a top-of-stack consumer.

## 2. Class inventory (114 exports) — grouped

The 114 exports cover **~11 runtime classes** + one internal octree cluster. Only 4 classes are
polymorphic `MlRefCounted` (have vtables + rtti shims): `Mesh`, `MeshAnim`, `MeshState`, `MeshStateAnim`.
The rest are plain value/helper types.

| class | role | key exports | port surface |
|---|---|---|---|
| **`Mesh`** | a loaded mesh asset: a `Storage::Repository` of `[Vis.*]` objects (magic **`"MASCEV04"`**) + a built `lcrn_tree<Mesh::NodeData>` node hierarchy + `MeshPiece`s + `MeshPolyGroup`s. `MlRefCounted`. | ctor`(name,istream&,AppFront*,MlObjHandle)`, `buildTree`, `initGroups`, `initPieces`, `getStorage()→Repository*`, `getPolyGroups()→hash_map<string,MeshPolyGroup>`, `getPolyGroup`, `begin/end` (node iter) | **core** (loader) |
| **`MeshPiece`** | one runtime renderable/traceable piece (per `Vis::Shape`): channels (Position/Normal/Index), a **local-space OBB** (`+28`), a lazily-built **octree** (`+24`). | ctor`(Mesh*,Piece*,AppFront*,list<ChannelBase*>&,MlObjHandle)`, **`calcObb`**, **`makeOctTree`**, `getObb()→base_obb3&`, `getBuffer()→PieceBuffer*`, `getChannelByName`, `begin/end`, **`traceRay(ray)→IntermediateTraceResult`** (+`TraceType` overload) | **★ trace core** |
| **`MeshState`** | a **posed instance** of a `Mesh` — the object you shoot at. Holds a **world matrix** (`+20`), its own `lcrn_tree<MeshState::NodeData>` of **per-bone world matrices** (`+12`), a cached **world-space OBB** (`+84`), and up to 3 attached `MeshStateAnim` slots (`+88`). `MlRefCounted`. | ctor`(MlObjHandle<Mesh>)`, `constructTreeFromMesh`, `initMatrices`/`initMatrix`, `getWorld/setWorld`, **`calcObb`/`getObb`**, `getNodeTree`, `getHandler(name)→NodeHandler`, `reset`, `updateFromNode`, **`traceRay(ray)const→float`** (+`TraceType`), **`traceRayWithGroup(ray)const→TraceResult`** (+`TraceType`) | **★ trace + pose core** |
| **`MeshStateAnim`** | keyframe **animation player**: binds a `MeshState` to a `MeshAnim` and drives the pose. | ctor`(MlObjHandle<MeshState>,MlObjHandle<MeshAnim>)`, **`update(float time)`**, `makeNodeData`, `getCurrentTime`, `getDuration`, `getMeshAnim` | **★ pose driver** |
| **`MeshAnim`** | a loaded animation asset (its own `Storage::Repository` of `AnimTrack`s). `MlRefCounted`. | ctor`(name,istream&)`, `getName`, `getDuration`, `getRepository` | anim loader |
| **`MeshMgr`** | process-singleton mesh cache. | `instance`, `embedMesh(name,istream,MlObjHandle)→MlObjHandle<Mesh>`, `getMesh`, `hasMesh`, `removeMesh`, `getAppFront` | cache |
| **`AnimMgr`** | process-singleton anim cache (loads from `animations/`). | `instance`, `embedAnim`, `getAnim`, `hasAnim`, `removeAnim` | cache |
| **`MeshPolyGroup`** | runtime wrapper over a `Vis::PolyGroup` (named set of polys ↔ a piece); answers "which named group owns this poly". | ctor`(PolyGroup*)`, `getPolyGroup`, `getPolyIdsOfPiece(MeshPiece*)` | trace result |
| **`PieceBuffer`** | per-piece GPU-ish vertex buffer handle (opaque here; produced via `AppFront`). | `MeshPiece::getBuffer()` | opaque (renderer) |
| **`MeshState::NodeHandler`** | lightweight handle to one node of a posed state (`getHandler`). | value type | small |
| **octree (anon ns)** | spatial accel built by `makeOctTree`, traversed by `traceRay`: `Triangle`, `HashTree<Triangle>`, `ClassifiedHashTree<Triangle,TriangleFunctor>`, `calc_stat_traverser`, `lnr_iterator_traverser`, `HashTreeNode<Triangle>`. | (internal) | **★ trace accel** |

Errors (throwers): `MeshMgrError`, `MeshLoadFailureError`, `AnimMgrError`, `AnimLoadFailureError`,
`resource_failure` (all `mll::debug::exception` subclasses).

## 3. The load path — `Mesh(name, istream)` → runtime object model

`Vis::Mesh::Mesh(name, istream&, AppFront*, MlObjHandle)` @ `0x100090d0` builds a mesh in 4 steps:

```
this+0   vtable (MlRefCounted → Vis::Mesh)
this+12  name : std::string
this+24  byte flag
this+28  Storage::Repository  ← ctor'd with magic "MASCEV04" (the mesh-file format tag)
this+32  head of a node list (lcrn_tree bookkeeping; reserve(100))
this+56  hash_map<string, MeshPolyGroup>  (poly groups by name)
```

1. **`Storage::Repository::restore(this+28, istream)`** — deserialize *all* `[Vis.*]` objects (Nodes,
   Shapes, Materials, Channels, PolyGroups) into the repository. This is exactly the `crates/vis` +
   `crates/storage` layer; vis_mesh only *reads* the restored graph via the typed accessors.
2. **`Mesh::initGroups`** @ `0x10009d20` — iterate `Vis::PolyGroup` objects in the repo, wrap each in a
   `Vis::MeshPolyGroup`, key by `PolyGroup::getName()` into the `hash_map` at `this+56`.
3. **`Mesh::buildTree`** @ `0x10009a40` — iterate `Vis::Node` objects; using `Node::hasParent`/`getParent`
   build the `lcrn_tree<Mesh::NodeData>` transform hierarchy (roots = parentless nodes, children linked
   under their parent).
4. **`Mesh::initPieces`** @ `0x10009e90` — iterate `Vis::Piece` (Shape) objects; for each, gather its
   `Vis::ChannelBase` objects (matched via a second RepositoryIterator), and if the piece has geometry
   (`channel.getSize() != 0`) `operator new(0x5C)` a **`MeshPiece(mesh, piece, appFront, channels,
   handle)`** (92-byte object).

### What geometry a `MeshPiece` pulls from the vis objects
`MeshPiece::makeOctTree` @ `0x1000e230` and `calcObb` @ `0x1000d0b0` fetch channels **by name** via
`getChannelByName` (helpers `sub_1000D5F0`/`sub_1000D570` build the channel-name strings):
- a **Position3** channel (`Channel<base_point3<float>, Transform>`) → the vertices,
- an **Index16** channel (`Channel<unsigned short, Grow>`) → the triangle indices (loops `count/3`
  triangles in `makeOctTree`, stepping the vertex channel by 3).
Normals/TexCoords are for the renderer, not the tracer. So the **tracer only needs Position3 + Index16**
per piece — both already modeled by `crates/vis`.

## 4. ★ THE TRACE PIPELINE (aim-bug core), decompiled

### 4a. `MeshState::traceRay(ray) const → float`  @ `0x10012a60`  (dist, or `-1.0` = miss)
```
result = -1.0
① sub_10011970(&t[2], ray)                 // ray-vs-OBB against the WHOLE-MESH world OBB (getObb→this+84)
   near = t[0]; if(near<0) near=t[1]        // if inside box use the exit t
   if (near == -1.0) return -1.0            // ← HARD REJECT: whole traceRay misses, no piece is tested
② for each node in the node tree (this+12):
     M   = nodeData+68                      // this bone's WORLD matrix (64B), see §5
     Mi  = inverse(M)          (sub_10012040 = 4×4 cofactor inverse)
     lray= transform(ray, Mi)  (sub_10010290)   // ray into this bone's LOCAL space
     for each MeshPiece attached to the node:
        sub_10011970(&t[2], lray)           // ray-vs-OBB against the piece's LOCAL OBB (MeshPiece+28)
        if (miss) continue
        r = MeshPiece::traceRay(piece, lray)     // §4c
        if (r.dist >= 0 && (result > r.dist || result < 0)) result = r.dist
return result   // nearest hit distance across all pieces, in ray units
```
Two-level OBB cull → octree → triangles. Note `traceRay` is a **`const`** method: it CANNOT refresh the
cached OBB (this+84) — it trusts whatever `calcObb` last wrote. This matters for the aim bug (§5, §7).

### 4b. `sub_10011970` — ray-vs-OBB (the reject test)  @ `0x10011970`
Signature `(this=base_obb3*, out[2]float, ray*)`. Classic slab test in the box's own axes:
```
if (obb.emptyFlag != 0  ||  ray.dir == (0,0,0)) { out = {-1,-1}; return; }   // empty box / degenerate ray
build the 3 box planes from obb.axes;
for each of 3 axes:
   denom = dot(ray.dir,  axis)              // uses ray[0..2] = DIRECTION
   if (|1/denom| > 1e5) skip axis (parallel)
   t0 = (dot(center,axis) - dot(ray.origin,axis)) / denom      // ray[3..5] = ORIGIN
   ... track [tNear, tFar] intersection of slabs ...
out = {tNear, tFar};  miss ⇒ {-1,-1}
```
Confirms **`base_ray3 = { vec3 direction @0; point3 origin @12 }` (24 B)** and the OBB layout in §6.
The `emptyFlag != 0 ⇒ miss` branch is important: an OBB that `calcObb` left "empty" rejects *every* ray.

### 4c. `MeshPiece::traceRay(ray) → IntermediateTraceResult`  @ `0x1000f3d0`
```
if (piece is a Vis::Particles)  → result = {dist:-1.0, group:null, poly:0}   // particles never trace
if (octree == 0) makeOctTree(this)                                            // lazy build, once
best = -1.0
for each Triangle the octree yields for this ray (sub_1000F2E0 init / sub_1000E420 advance):
    d = tri.hitDist   (tri+16)
    if (d >= 0 && (best > d || best < 0)) { best = d; poly = tri.polyId (tri+... ); group = tri.group }
result = { float dist@0 ; boost::shared_ptr group @4 (8B) ; u16 polyId @12 }   // ~16 B
```
`IntermediateTraceResult` = **{ f32 dist; shared_ptr<…> hitGroup; u16 polyId }**. The octree
(`HashTree<Triangle>`) does per-triangle ray tests; `sub_1000CA90` inserts triangles, `sub_1000CF70` /
`ClassifiedHashTree` classify them into cells.

### 4d. `MeshPiece::traceRay(ray, TraceType)`  @ `0x1000f650` — the material-gated overload
Same as 4c, but first consults the piece's **material options** to decide if this piece is opaque *to this
kind of ray*. The `TraceType` enum maps to an option name:

| `TraceType` | option queried | used by |
|---|---|---|
| `0` | **`"cursoropaque"`** | mouse-cursor picking |
| `1` | **`"visibilityopaque"`** | line-of-sight / visibility |
| `2` | **`"physicsopaque"`** | physics / **shooting** (likely) |

```
opt = name(TraceType)              // default "No_Such_An_Option"
m   = Piece::getMaterial(); opts = m.getOptions()
if (!opts.optionExists(opt) || opts.getBoolean(opt) != 0)   → do the octree trace   // opaque
else                                                        → skip (transparent, dist stays -1)
```
⇒ A piece can be invisible to one ray type and solid to another. **If a character's body material has
`physicsopaque=false` (or the shooting code passes the wrong `TraceType`), shots pass straight through** —
a *data-side* candidate for point-blank misses worth checking against `weapons.txt`/material options.

### 4e. `MeshState::traceRayWithGroup(ray) const → TraceResult`  @ `0x10013010`
Same node/OBB/piece walk as 4a, but on the closest hit it resolves **which named `MeshPolyGroup`** owns the
hit poly: it takes the `MeshStateAnim`'s poly-group list (`getMeshAnim`, `sub_10011500`) and loops
`PolyGroup::isYourPoly(polyId)` to find the owner (the inner `while(1)` with the STLport string-hash
`h = h*5 + ch` is a `hash_map<string,*>` lookup of the group by name).
```
TraceResult = { float dist @0 ; MeshPolyGroup* group @4 }   // 8 B; group=0 if none
```
This is how the game knows *which body part* (head/torso/limb poly-group) was hit — directly relevant to
hit-location / damage and to diagnosing the aim bug.

## 5. ★ THE MATRIX / POSE PIPELINE — and the STALE-OBB smell

### 5a. `MeshState` memory map (confirmed via getters + ctor `0x10010830`)
```
+0    vtable
+8    MlObjHandle<Mesh>          (the source mesh, refcounted)
+12   lcrn_tree<NodeData>*       (per-bone runtime tree; getNodeTree)
+20   base_matrix3 world (64B)   (getWorld→+20 / setWorld writes here)
+84   base_obb3 (64B)            (getObb→+84 ; cached world-space bounding box)
+88   MeshStateAnim*[3]          (attached anim slots; eh-vector of 3)
```
### 5b. `MeshState::NodeData` (per-bone) layout (from `sub_10013930`, `update`, `calcObb`)
```
+0/+4/+8/+16  lcrn_tree links (child/next/parent/…)
+20           Vis::Node* (source node)          (accessed as *(iter+20))
+12  quat     local rotation      (MeshStateAnim::update writes here: v10[3..6])
+28  quat     (pre-rotate, from Node)
+44  vec3     local translation   (MeshStateAnim::update writes here: v7[11..13])
+56  vec3     (pre-translate, from Node)
+68  base_matrix3 WORLD matrix (64B, +68..+132)   ← the composed per-bone world transform
```
### 5c. Matrix composition
- **`sub_10013930(nodeData, parentWorld)`** @ `0x10013930`: `local = Node::getTransformationPure(rotation,
  translation)` (the `vis` export), store into `nodeData+68`, then multiply by the incoming `parentWorld`
  → full 4×4 write-back to `nodeData+68`. This is the bone-to-world compose.
- **`initMatrix`** @ `0x10011ee0` / **`initMatrices`** @ `0x10011e90`: recursively walk the tree, calling
  `sub_10013930` per node (root seeded from `MeshState.world` @ +20). Rebuilds *every* bone's `+68` world
  matrix.
- **`base_matrix3` = 16 floats (64 B)** — confirmed by the copy `sub_10010630` (16 dwords) and the 4×4
  cofactor inverse `sub_10012040`.

### 5d. WHO refreshes the cached OBB — the crux
```
MeshState::ctor(mesh)  →  constructTreeFromMesh → initMatrices → calcObb   ✅ OBB fresh at load
MeshState::setWorld(M) →  store M(+20) → initMatrices → calcObb            ✅ OBB fresh on move   (0x100127c0)
MeshState::reset(mesh) →  … → calcObb                                       ✅
MeshStateAnim::update(t) → eval tracks → NodeData rot/trans → updateFromNode → initMatrix   ❌ NO calcObb
```
- **`calcObb`** @ `0x10011570` rebuilds `this+84` = the **union of all piece OBBs transformed by their bone
  world matrices** (`sub_10010220` transforms each `MeshPiece` local OBB by the node `+68` matrix;
  `sub_1000DB50` grows the accumulator). So the cached OBB is a *world-space* box that depends on the
  current pose.
- **`MeshStateAnim::update(time)`** @ `0x100153f0` → **`MeshState::updateFromNode`** @ `0x10013d60`
  evaluates the `AnimTrack`s into each `NodeData`'s local rotation(+12)/translation(+44), then
  re-composes all bone world matrices (`sub_10013930` + `initMatrix`) — **but never calls `calcObb`.**

⇒ **After an animation tick, every bone's `+68` world matrix is up to date, but the whole-mesh OBB
(`+84`) is STALE** — it still reflects the pose from the last `setWorld`/`ctor`. Since `traceRay` is
`const` and hard-rejects on that stale OBB (§4a ①), this is the structural defect most consistent with the
point-blank miss (§7).

## 6. Geometry primitives (`mll::geometry` / `mll::algebra`) — layouts to reimplement

All `float`-based POD, raw LE (x86), header-only in the original (inlined — not exported):

| type | bytes | layout (from decompile) |
|---|---|---|
| `base_point3` / `base_vector3<float>` | 12 | 3× f32 |
| `base_quaternion<float>` | 16 | 4× f32 |
| **`base_matrix3<float>`** | **64** | 16× f32 = 4×4 affine (matches `vis`; inverse `0x10012040`, copy `0x10010630`, multiply `0x10013930`) |
| **`base_ray3<float>`** | **24** | `{ vec3 direction @0 ; point3 origin @12 }` (§4b: `dir` in the slab denominator, `origin` in the numerator) |
| **`base_obb3<float>`** | **64** | `{ u32 emptyFlag @0 ; f32 axes[9] @4 (3 orthonormal axes) ; f32 halfExtents[3] @40 ; f32 center[3] @52 }` (§4b + `sub_1000DB50` init/grow) |

`IntermediateTraceResult` (§4c) = `{ f32 dist ; shared_ptr group ; u16 polyId }` (~16 B).
`TraceResult` (§4e) = `{ f32 dist ; MeshPolyGroup* group }` (8 B). `TraceType` enum `{ cursor=0,
visibility=1, physics=2 }` (§4d).

### 6a. ★ Matrix convention — PINNED (idalib, `dump/_matrix_seeds.txt` + `dump/_transform_helpers.txt`)

Decompiled the multiply (`sub_10013930`), the 4×4 inverse (`sub_10012040`), the ray transform
(`sub_10010290`) and its point/vector helpers (`sub_1000FF80` / `sub_10010180`). **The convention is
row-major storage + a row-vector transform (`p' = [p 1] · M`), exactly the plan's assumed convention —
no deviation.** Specifics, all quoted from the decompile:

- **Element order = row-major.** Element `(r,c) = data[r*4+c]`. **Translation lives in elements
  `[12,13,14]`** (row 3), bottom-right `= [15]`. Column 3 (`[3],[7],[11]`) is the projective column.
- **Point transform (`sub_1000FF80`):** `out[c] = p[0]·M[0*4+c] + p[1]·M[1*4+c] + p[2]·M[2*4+c] + M[3*4+c]`,
  then perspective-divide by `w = p[0]·M[3] + p[1]·M[7] + p[2]·M[11] + M[15]` (the original computes
  `1/w` unconditionally; our port guards `w==0 → 1.0`, a safe divergence for degenerate matrices only).
  ⇒ **row-vector `p·M`, translation in `[12,13,14]`.**
- **Vector transform (`sub_10010180`):** same as the point transform **minus** the `+M[3*4+c]`
  translation term and **without** the perspective divide. ⇒ directions ignore translation.
- **Multiply (`sub_10013930`):** `out(r,c) = Σ_k L(r,k)·R(k,c)` (standard row-major `L·R`). In
  `initMatrix` the compose is `local * parentWorld` (local on the **left**), consistent with row
  vectors (`p·local·parentWorld`).
- **Inverse (`sub_10012040`):** a **full 4×4 cofactor / adjugate / determinant** inverse (nested minor
  loop + adjugate transpose swaps `v45↔v48` …), **not** a rigid transpose+neg shortcut.
- **Ray transform (`sub_10010290`):** on a `base_ray3 {dir@0, origin@12}`, the **origin** is transformed
  as a **point** (`sub_1000FF80`, uses translation) and the **direction** as a **vector**
  (`sub_10010180`, no translation). Confirms both the ray field order and `transform_ray`.

Helpers seen alongside: `sub_1000B410` = vec3 add; `sub_10010060` = quaternion (Hamilton) product —
used by `getTransformationPure` to compose rot+trans (pinned in a later task).

### 6b. ★ `Node::getTransformationPure` composition — PINNED (idalib, Task 9)

Decompiled `vis.dll` `?getTransformationPure@Node@Vis@@…` @ `0x1000aea0` (a `vis` export the
vis_mesh bone-compose `sub_10013930` calls), plus its helpers and the Node field getters.

**Node C++ memory layout (from the getter thunks — each is `lea eax,[ecx+off]; ret`):**
`getPreRotate → +0x1C(28)`, `getPreTranslate → +0x5C(92)`, `getPostTransform → +0x9C(156)`,
`getRotation → +0xDC(220)`, `getTranslation → +0xEC(236)`. So in memory the three matrices are
grouped first (`preRotate,preTranslate,postTransform`), then the rest `rotation`/`translation`
(the serialized/wire order in `crates/vis` interleaves rotation/translation between preTranslate and
postTransform — memory groups the matrices).

**Helpers, all confirmed by decompile:** `sub_1000AFE0(quat,dst)` = quaternion→4×4 rotation matrix
(the classic `2·(…)` products; matches `geometry::quat_to_matrix`). `sub_1000B150(dst,vec3)` = build a
translation matrix — loads identity (`sub_100096B0`) then sets `dst[12..14]=vec3` ⇒ **row-vector,
translation in elements [12,13,14]** (matches `geometry::translation_matrix`). `sub_10009910(this,rhs)`
= in-place row-major multiply `this = this·rhs` (`out[r*4+c]=Σ_k this[r*4+k]·rhs[k*4+c]`).
`sub_10009730(dst,lhs,rhs)` = `dst = lhs·rhs` (copy lhs into dst, then `sub_10009910(dst,rhs)`).

**The product (from the disasm at `0x1000aea0`):** the first `sub_10009730` has `lhs = [esi+0x1C] =
preRotate` (leftmost), and the chained rhs operands (Hex-Rays call order) are `R(rot)`,
`preTranslate(+0x5C)`, `T(trans)(+0x9C is postTransform; T is the runtime-translation temp)`,
`postTransform(+0x9C)`. Row-major, row-vector `p'=p·M`. Therefore:

```
Node::getTransformationPure(rot, trans)
    = preRotate · R(rot) · preTranslate · T(trans) · postTransform
```

(`R` = quat→matrix, `T` = translation-in-[12,13,14]). All 5 matrices participate; a bone vertex `p`
maps `p' = p · preRotate · R · preTranslate · T · postTransform`.

**vs the plan's assumed order** (`preRotate · R · T · preTranslate · postTransform`): the ONLY
difference is `T(trans)` and `preTranslate` are **swapped** — the binary applies `preTranslate`
BEFORE the runtime translation `T`. The port (`MeshState::get_transformation_pure`, `state.rs`)
implements the pinned order. Bone-to-world is `world = local · parentWorld` (local on the left,
confirmed in `sub_10013930`'s post-`getTransformationPure` multiply and matching `init_matrices`).

## 7. ★ AIM-BUG ANALYSIS

**Symptom (project brief):** shots miss at point-blank until you rotate the aim a bit around the axis, then
they connect.

### Leading hypothesis — STALE world-space OBB after animation (CONFIRMED mechanism, hypothesized trigger)
**Confirmed from vis_mesh:**
1. `MeshState::traceRay` (both overloads) and `traceRayWithGroup` all begin with a ray-vs-OBB test against
   the cached whole-mesh OBB (`this+84`) and **return "miss" (-1 / null group) immediately if that test
   fails** — no per-piece geometry is ever consulted (§4a ①, §4b).
2. That OBB is a **pose-dependent world-space** box (`calcObb` unions the pieces through their current bone
   matrices, §5c/§5d).
3. The OBB is refreshed by `ctor`, `setWorld`, `reset` — but **NOT by `MeshStateAnim::update`**, which
   updates the bone matrices only (§5d). `traceRay` is `const` and can't refresh it either.

**Why this produces exactly the reported symptom (hypothesis, needs game-side confirmation):** a stationary
character keeps animating (idle/aim/breathe) → its bones move but the cached OBB is frozen at the last
`setWorld` pose. The frozen box is an **oriented** box in a stale orientation/position. At point-blank the
ray origin is near the target; if it happens to sit just *outside* the stale box, the short aim ray can
fail the slab test and the whole trace returns miss — **until you rotate the aim, sweeping the ray
direction until it finally pierces the stale box**, at which point per-piece tracing (which *does* use the
fresh bone matrices, §4a ②) registers the hit. The "rotate around the axis until it hits" description is
the fingerprint of a mis-oriented reject box.

This is a **structural** finding (the code path is certain); whether it *fires* in-game depends on the
**call sequence in kdgame.exe** — specifically whether the shooting code calls `setWorld` every frame
(which would keep the OBB ~fresh) or only when the entity translates (which would freeze it during
stationary animation). That sequence is **not in vis_mesh** and is the #1 open question.

### Secondary candidates (from the same decompile, keep on the list)
- **B. Wrong `TraceType` / material option (data-side).** The shooting ray may use `TraceType::physics`
  (`"physicsopaque"`) or `cursor`; if a character material sets that option false, the piece is transparent
  to the shot (§4d). Cheap to check in `weapons.txt` + model materials.
- **C. Ray field order.** If the caller builds `base_ray3` as `{origin, direction}` while vis_mesh expects
  `{direction, origin}` (§4b/§6), the OBB/triangle math is garbage from most angles but can accidentally
  connect after rotation. The oracle (§8) pins the exact field order and lays this to rest.
- **D. `emptyFlag` OBB.** If `calcObb` ever leaves the OBB "empty" (flag≠0) for a valid mesh, every ray is
  rejected (§4b). Watch for it in the oracle.

The per-piece path itself looks **pose-correct** (it inverts the *current* bone matrix and tests the
static local OBB), so the defect is upstream of it — in the stale top-level reject, the ray encoding, or
the material/trace-type gate.

### What the differential oracle must probe
Build a real posed `MeshState`, then: (a) fuzz rays and compare `traceRay`/`traceRayWithGroup` distance +
hit group vs the original DLL; (b) **animate (`MeshStateAnim::update`) WITHOUT `setWorld`, then trace** and
show the stale-OBB false-miss directly; (c) sweep ray *direction* around a fixed near origin to reproduce
"rotate until hit"; (d) vary `TraceType` to map the material gate.

## 8. Port / oracle plan (Phase 1–3 sketch)

**Track A — faithful reimpl surface (Rust `crates/vis_mesh`):** on top of `crates/vis` +
`crates/storage`. Port order bottom-up:
1. `mll::geometry`/`mll::algebra` primitives (§6): `Matrix3`, `Ray3`, `Obb3`, plus the ops `matrix
   multiply` (`0x10013930`), `4×4 inverse` (`0x10012040`), `ray×matrix transform` (`0x10010290`),
   `ray-vs-OBB slab` (`0x10011970`), `OBB grow/transform` (`0x1000DB50`/`0x10010220`).
2. `Mesh` loader (§3): `Repository::restore` (done in Storage) → `initGroups`/`buildTree`/`initPieces`.
3. `MeshPiece` (`calcObb`, `makeOctTree` = `HashTree<Triangle>`, ray-vs-triangle, `traceRay`).
4. `MeshState` (node-tree world matrices, `setWorld`/`calcObb`, `traceRay`/`traceRayWithGroup`) +
   `MeshStateAnim::update`.

**Oracle = direct-call (DLL, wine on Mac — NO Frida)**, per `docs/archive/00-canonical-module-flow.md` (DLL ⇒
direct-call transport). Load the **original `vis_mesh.dll` + its dependency DLLs** (`vis.dll`,
`Storage.dll`, `mll_fs.dll`, `mutual.dll`, `stlport`, `MSVCR110` — all ship in the game dir), embed a real
mesh via `MeshMgr::embedMesh` (feed a real `.mll*`/model stream from `Data_unpacked/`), build a
`MeshState`, drive it with `setWorld`/`MeshStateAnim::update`, and call `traceRay`/`traceRayWithGroup` on
fuzzed rays — **diff distances + hit poly-groups** against the Rust reimpl. Because these are DLL exports
with a clean `MeshMgr::instance()` entry, no game process is needed.

**Ground-truth data:** real meshes live in the packs (`Data/*.pak` → `Data_unpacked/`, `/meshes/`
subpath, magic `"MASCEV04"`); animations under `animations/`. Find a concrete mesh sample first (open Q).

### Open questions for the plan
1. **★ Game-side call sequence (the aim-bug decider):** does kdgame call `setWorld` per frame or only on
   entity translation, and does it trace with `MeshStateAnim::update` applied but no `setWorld`? Needs
   kdgame.exe recon (`EntityShootManager`/`ShootActivity`/`ShotTracer`, strings `no line of fire`,
   `trace+as_box`). This decides whether the stale-OBB path (§7) actually fires.
2. **Which `TraceType`** does the shooting code pass (`physicsopaque`? `cursoropaque`?), and do KDR
   character materials set those options? (§4d — candidate B.)
3. **`base_ray3` field order** — direction-first is strongly implied (§4b) but must be pinned by the
   oracle (candidate C).
4. **Mesh file format** — confirm the on-disk stream `MeshMgr::embedMesh` consumes (the `"MASCEV04"`
   Repository wrapping) and locate a golden sample under `Data_unpacked/`.
5. **`NodeData` exact field roles** at +28/+56 (pre-rotate/pre-translate vs blended) and the
   `MeshPiece` 92-byte layout beyond the load-bearing fields (`+24` octree, `+28` OBB).
6. **Octree (`HashTree<Triangle>`) build + traversal** — exact cell hashing (`sub_1000CA90`/`sub_1000CF70`)
   and the ray-vs-triangle test inside `sub_1000F2E0`/`sub_1000E420`; needed for byte-faithful hit
   distances (a functional reimpl can use any correct octree, but the oracle must match distances).
7. **`IntermediateTraceResult.group`** — what the `shared_ptr` points at (a `MeshPolyGroup`? a per-triangle
   group record) vs the `MeshPolyGroup*` in `TraceResult`.

---

_Method: `crates/vis_mesh/recon/vis_mesh_recon.py` (idalib) emitted the orientation
(`dump/_orientation.txt`) + 21 seed decompiles (`dump/seed/*.c`); `tools/ida_dump.py` chased the ray/OBB
math, matrix compose, and the animation path (`dump/chase/*.c`). All `dump/` is gitignored; this note is
the durable artifact._
