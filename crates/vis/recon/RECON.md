# vis.dll — Recon Note (Phase 0)

_idalib decompile of a /tmp copy (`/tmp/vis.dll`, image base `0x10000000`); exports/entry-points from the
cached `pe_recon.py` pass (`/tmp/vis_recon/`); vtable/RTTI walk + targeted decompiles from
`vis_recon.py`. Ground truth = real `.mllev` maps under
`/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps`. Raw decompiles in `dump/`
(gitignored). This note is the durable artifact. Facts are from the decompile / real data — never guessed;
open questions are marked as such._

## 1. Summary & confirmed architecture

`vis.dll` (159 KB, **396 exports**, namespace `Vis`, MSVC-mangled) is the **serializable
scene / geometry object model — the concrete `[Vis.*]` classes that fill Storage's opaque object
bodies. It is NOT a graphics renderer.** It is literally **"Storage, part 2"**: `Storage.dll` (already
ported, `crates/storage/`) owns the `Repository` framing and keeps each object body opaque as a
`RawPersistent` blob; `vis.dll` defines the ~13 concrete `Storage::PersistentBase` subclasses whose
`store`/`ctor(ReadSlot&)` methods produce & consume those blobs.

**Evidence it is a pure data model, no renderer** (confirmed — imports/strings):
- **Imports only 5 modules**: `stlport` (STL), **`Storage`** (`PersistentBase` ctor/dtor/new/delete,
  `Repository::addObject`, `Registry::instance`, `PersistentBase::getPtrJunction`), **`mutual`**
  (`get_rtti_service`), `KERNEL32` (only OS/CRT trivia: `OutputDebugStringA`, `QueryPerformanceCounter`,
  `IsDebuggerPresent`, …), `MSVCR110` (CRT + C++ EH). **See §3.**
- **NO** `DDRAW`/`D3D`/`GDI`/`opengl`, **NO** `mll_core`, **NO** `mll_fs`, **NO** `vis_mesh`, **NO**
  `muffle`. No device/surface/texture/shader/draw strings anywhere. The only strings are `[Vis.*]` class
  tags, channel type names, option diagnostics, version-mismatch errors, and STL/source-path noise.
- Provenance: source paths `c:\work\cwp\vz_code\src\shared\vis\Vis*.h` (CWP = *Cats Who Play*, VZ_CODE =
  *Vlast Zakona* code), PDB `…\executable\bin\Retail\vis.pdb`. Confirms lineage (engine = MiST Land South's
  own, private source w/ CWP) and that this is the shared "vis" geometry layer.

**What it models:** a **mesh/scene graph** = a transform hierarchy of **`Node`s**, renderable **`Shape`s**
(a `Piece`), **`Material`s**, and vertex/index **`Channel<T>`s** (Position/Normal/TexCoord/Index), plus
`PolyGroup`s, particle `Particles`, keyframe `AnimTrack`s, and per-object `OptionSet` key/value bags. The
actual rasterization / ray-tracing lives in **`vis_mesh.dll`** (the `[B.*]` classes, e.g. the one
`[B.MB1PCN]` tag seen in maps) — a separate, not-yet-reconned module.

### ⭐ Ground truth: real `.mllev` maps decode to exactly these classes
The 32 `.mllev` maps are Storage repositories (Storage's oracle already round-trips them opaque). Across
**all 32 maps the only class tags present are** (each appears 3162× = once per mesh sub-repository
type-table; equal counts ⇒ every mesh lists the same 7):

| tag | vis class | in maps |
|---|---|---|
| `[Vis.Node]` | `Vis::Node` | ✅ |
| `[Vis.Shape]` | `Vis::Shape` (: `Piece`) | ✅ |
| `[Vis.Material]` | `Vis::Material` | ✅ |
| `[Vis.Channel<Position3>]` | `Channel<base_point3<float>, Transform>` | ✅ |
| `[Vis.Channel<Normal3>]` | `Channel<base_vector3<float>, Transform>` | ✅ |
| `[Vis.Channel<TexCoord2>]` | `Channel<base_point2<float>, NonMutating>` | ✅ |
| `[Vis.Channel<Index16>]` | `Channel<unsigned short, Grow>` | ✅ |
| `[B.MB1PCN]` (×1) | **belongs to `vis_mesh`**, not vis | — |

⇒ **The other vis classes (`Piece`, `Particles`, `PolyGroup`, `AnimTrack`, `ChannelBase`, `OptionSet`, and
`Channel<UInt/Float/TexCoord3>`) are registered/defined but do NOT appear as top-level objects in shipped
maps.** A byte-exact map oracle only needs the 7 above (§7); the rest are for completeness / other assets.

## 2. Export inventory (396) — grouped by class

396 exports = **~13 concrete persistent classes × a fixed boilerplate** + accessors + helper classes.
The per-class boilerplate (why the count is large) is: **4 ctors** (`(ReadSlot&)` deserialize,
`(const&)` copy, `(name, …)` construct, `()` default), **`~dtor`**, **`operator=`**, **`store(WriteSlot&)`**,
**`getClass`/`getClassStatic`** (→ `Storage::PersistentClass*`), and **6 RTTI shims** absorbed from
`mutual` (`rtti_cast_self`×2, `rtti_dynamic`, `rtti_get_cci`, `rtti_get_parent`, `rtti_static`) + the
**vtable** (`??_7…@6B@`) and static `theInfo`/guard pair.

| class | role | # exports (approx) | notes |
|---|---|---|---|
| **`Channel<T,Tag>`** ×7 | vertex/index array (one per attribute type) | ~168 (24×7, many shared EAs) | + `getData`/`setData`/`swapData`/`getSize`/`appendDataFrom`/`clone`/`restoreElement`/`storeElement`/`getChannelName`. See §4. |
| **`ChannelBase`** | abstract base of `Channel` (name + owning `Piece*`) | ~16 | `getName`, `getPiece`, `isIdentical`, `store` (protected). No `PersistentClassImpl` ⇒ abstract. |
| **`ChannelMerger`** | runtime channel merge/interp helper (NOT serialized) | ~8 | `doMerge`×5, `getMatrixDifference`, `operator()`. No persistence. |
| **`Node`** | transform-hierarchy node | ~35 | transforms (pre-rotate/pre-translate/post-transform/rotation/translation), `OptionSet`, parent ref. §5. |
| **`Piece`** | abstract renderable base (name + `Node*` + `Material*` + `OptionSet`) | ~20 | `getNode`/`getMaterial`/`setMaterial`, `store`. No `PersistentClassImpl` ⇒ abstract base of Shape/Particles. |
| **`Shape`** | concrete renderable mesh piece (`: Piece`) | ~16 | **empty serialized body** beyond `Piece` (§5) — geometry is in referenced `Channel`s. `clone`, `isIdentical`. |
| **`Particles`** | particle-emitter piece (`: Piece`) | ~15 | **empty serialized body** beyond `Piece`. `clone`. |
| **`Material`** | material (name + body-string + `OptionSet`) | ~20 | `getBody`/`setBody`. §5. |
| **`PolyGroup`** | named group of polygon ids ↔ pieces | ~22 | `addPoly`, `getPolyIds`, `getPolyIdsOfPiece`, `isYourPoly`, `migrate`, `sort`, `store`. §5. |
| **`AnimTrack`** | per-node keyframe animation (origin + orient) | ~20 | versioned; `getOriginAnim`/`getOrientAnim`, `getNodeName`. §5. |
| **`OptionSet`** | key→`Option` bag (bool/int/float/string/vector3) | ~24 | **NOT a PersistentBase** — has `store(obinstream&)`/`restore(ibinstream&)`, embedded inside Node/Piece/Material. §5. |
| **`Option`/`ConcreteOption<0..4>`** | the 5 typed option values | (vtables only) | polymorphic; store/restore via slots 24/28. §5. |
| exceptions | `Error`, `AnimError`, `WrongType`, `OptionNotFound` | few | version/type mismatch throwers. |
| RTTI plumbing | `caster`/`caster_impl<T>`, `theInfo`/guards | ~30 | mutual RTTI casting descriptors (one `caster_impl<T>` per class). |

**Concrete persistent classes (have `Storage::PersistentClassImpl<T>` ⇒ a factory ⇒ appear in streams),
13 total**, with their registered type-table names:
`[Vis.Node]`, `[Vis.Shape]`, `[Vis.Particles]`, `[Vis.Material]`, `[Vis.PolyGroup]`, `[Vis.AnimTrack]`,
and the 7 `[Vis.Channel<Index16|UInt|Float|TexCoord2|TexCoord3|Position3|Normal3>]`. **Abstract bases**
(`[Vis.ChannelBase]`, `[Vis.Piece]`) register a `class_info` name for the parent-chain but have **no
`PersistentClassImpl`** — never directly instantiated from a stream.

> The `V*`-prefixed names hypothesized in the brief (`VShape`/`VPiece`/`VMaterial`/…) are **not** separate
> classes here — that was a mis-read of the mangling. There is one class per concept; the "wrapper" is the
> compiler-generated `Storage::PersistentClassImpl<Vis::X>` (the factory/descriptor) + `caster_impl<Vis::X>`
> (the RTTI caster). No hand-written `V*` wrapper layer exists.

## 3. Storage integration mechanics (the foundational part)

This is what connects to `crates/storage/`. Every concrete class is a `Storage::PersistentBase` subclass
and (de)serializes through the **`WriteSlot`/`ReadSlot`** field visitors, exactly as our port already
frames (§`crates/storage/src/slot.rs`, `persistent.rs`, `registry.rs`).

### 3a. The slot API (decompiled — the read/write vtable contract)
The object never touches the byte stream directly; it asks the slot for the stream / to (de)serialize a
reference. Confirmed vtable offsets:

- **`ReadSlot`** (passed to `ctor(ReadSlot&)`):
  - **`vtbl[+4](this) → mll::io::ibinstream*`** — get the underlying input stream. *Every* field read is
    `slot.getStream()` then a raw `basic_istream::read(buf, len)`.
  - **`vtbl[+12](this, &out)`** — **read a pointer reference** (resolve a `PtrJunction` → object ptr).
    Used via helper `sub_100080A0` (reads the junction, bumps refcount, returns the linked object).
- **`WriteSlot`** (passed to `store(WriteSlot&)`):
  - **`vtbl[+0](this) → mll::io::obinstream*`** — get the output stream; raw `basic_ostream::write(buf, len)`.
  - **`vtbl[+4](this, PtrJunction*)`** — **write a pointer reference** (the object's junction, `handle+8`).
  - **`vtbl[+8](this)`** — **write a null reference**.

### 3b. Field primitives (byte layout — identical to Storage's)
| primitive | read | write | bytes |
|---|---|---|---|
| **u32 / POD** | `istream.read(&v, N)` | `ostream.write(&v, N)` | raw LE, `N = sizeof` |
| **string** | `sub_100022D0`: read bytes until `\0` | `ostream.write(c_str, size()+1)` | **NUL-terminated, no length prefix** (exactly Storage's string) |
| **reference** | `sub_100080A0` → `ReadSlot.vtbl[+12]` | `WriteSlot.vtbl[+4]`(junction) / `vtbl[+8]`(null) | a `Storage::PtrJunction` id (in-stream; already modeled by our Storage port) |
| **vector\<T\>** | `[u32 count]` then `count × read(sizeof T)` | `[u32 count]` then `count × write(sizeof T)` | see §4 |

`sub_100022D0` (read string) and `sub_100080A0` (read ref) are the two shared helpers; POD reads are
inlined `istream::read`. These map **1:1** onto `crates/storage`'s `ReadSlot`/`WriteSlot` — the vis port
just needs typed `read_pod`/`read_string`/`read_ref` helpers on top of the existing `ObinStream`/`IbinStream`.

### 3c. Class registration (name ↔ factory ↔ parent) — CRT static-init, absorbs `mutual`
Each class does **two** registrations, both at load time (CRT `_initterm`), lazy-guarded:

1. **`getClassStatic() → Storage::PersistentClass*`** returns a module-global
   (`off_10025078` for Node, `off_10025058` for a Channel, …). These globals hold a
   **`Storage::PersistentClassImpl<Vis::X>`** — the factory that `operator new`s the object and calls its
   **`ctor(ReadSlot&)`**. This is what `Storage::Registry` looks up by name during `Repository::restore`.
2. **`rtti_get_cci()`** (a lazy `local static guard`) builds a **`concrete_class_info`** with
   `{ name, source-file, parent class_info, RTTI descriptor }` and hands it to **`get_rtti_service()`**
   (mutual). E.g. `Node::rtti_get_cci` registers name **`"[Vis.Node]"`**, parent = none (→ PersistentBase).
   For a `Channel`, the name is computed: **`"[Vis.Channel<" + getChannelName() + ">]"`** and parent =
   `ChannelBase::rtti_get_cci()`. So `Channel<point3,Transform>` ⇒ `[Vis.Channel<Position3>]`, parent
   `[Vis.ChannelBase]`.

⇒ **Onto our `crates/storage` model:** `Registry::register(name, parent, factory)` is exactly this.
The vis port registers its 13 concrete classes' names + a factory (`|class, slot| Box::new(X::from_slot(class, slot))`)
and the 2 abstract parents (`[Vis.ChannelBase]`, `[Vis.Piece]`) as parentless-of-nothing (for the
`is_a`/parent chain). Replace `RawPersistent` factories with the typed ones. Parent chain confirmed:
`Shape:Piece`, `Particles:Piece`, `Channel<*>:ChannelBase`; everything else → directly PersistentBase.

### 3d. `PtrJunction` graph = inverse ownership
Objects reference each other by junction (already modeled by Storage). Key structural fact: **ownership is
mostly inverse** — a `Channel`/`ChannelBase` stores a back-reference to its owning `Piece` (not the Piece
listing its channels), a `Node` stores its parent (not its children), a `PolyGroup` entry stores the
`Piece` it belongs to. On restore, the runtime child/channel lists (the `reserve(100)` `vector<void*>` at
`Node+252`, `Piece+40`, `Material+36`) are **rebuilt from the references — they are NOT serialized**.

## 4. The `Channel<T, Tag>` model

A `Channel` = **`ChannelBase`** (name + owning-`Piece` reference) **+ a `std::vector<T>`** of fixed-stride
elements. There are **3 Tags** and **7 instantiations**. The Tag is a compile-time policy (growable vs
non-mutating vs transformable) and does **not** change the serialized layout — only `T`'s size matters.

**Tag decode** (the leading `G`/`I`/`M` in mangled names like `GUGrowChannelTag` is the *value-type* code,
`U` is MSVC's "struct" code; the tag itself is `Grow`/`NonMutating`/`Transform`):
- **`GrowChannelTag`** — a growable buffer (index arrays; supports `appendDataFrom`, `migrate`).
- **`NonMutatingChannelTag`** — read-only-after-build attribute arrays (uv, scalar, extra positions).
- **`TransformChannelTag`** — attributes transformed by the node matrix (positions, normals).

**The 7 instantiations** (element size ⇒ serialized stride), name from `getChannelName()`:

| logical name | `Channel<T, Tag>` | `sizeof(T)` | in maps |
|---|---|---|---|
| `Index16` | `<unsigned short, Grow>` | 2 | ✅ |
| `UInt` | `<unsigned int, NonMutating>` | 4 | — |
| `Float` | `<float, NonMutating>` | 4 | — |
| `TexCoord2` | `<base_point2<float>, NonMutating>` | 8 | ✅ |
| `TexCoord3` | `<base_point3<float>, NonMutating>` | 12 | — |
| `Position3` | `<base_point3<float>, Transform>` | 12 | ✅ |
| `Normal3` | `<base_vector3<float>, Transform>` | 12 | ✅ |

### Serialized layout (decompiled `ctor(ReadSlot&)` + `store`, e.g. `Channel<point3,Transform>`)
```
ChannelBase:                              # base, always first
    name        : string   (NUL-term)     # ChannelBase::store writes this
    piece_ref   : reference (junction)     # owning Piece (nullable)
Channel body:
    count       : u32
    elements    : count × T                # each element raw sizeof(T) bytes, LE
```
`ctor` reads `count`, resizes the vector, then loops `count` times reading `sizeof(T)` bytes per element
(`restoreElement`). `store` writes `count` then each element (`storeElement`). Verified for
`<u16,Grow>` (2B), `<uint,NonMut>` (4B), `<point2,NonMut>` (8B), `<point3,Transform>` (12B),
`<vector3,Transform>` (12B). No per-element framing — a flat packed array.

## 5. Per-class serialized field schemas (decompiled)

All schemas below are **complete and verified** from `ctor(ReadSlot&)` (read) cross-checked with `store`
(write). Field order = wire order. `ref` = PtrJunction reference; `str` = NUL-terminated string;
`matrix3` = 64 B (4×4 floats), `quat` = 16 B, `vec3`/`point3` = 12 B, `point2` = 8 B.

### `Node`  (`[Vis.Node]`) — FULLY MAPPED
```
1  name          : str                     # +8
2  parent_ref    : ref                      # +20  (parent Node, nullable)
3  options       : OptionSet                # +248 (embedded, see below)
4  preRotate     : matrix3 (64B)            # +28
5  preTranslate  : matrix3 (64B)            # +92
6  rotation      : quat    (16B)            # +220
7  translation   : vec3    (12B)            # +236
8  postTransform : matrix3 (64B)            # +156
```
(The `vector<void*>` children list @ +252 is runtime-rebuilt, not serialized.)

### `Piece`  (`[Vis.Piece]`, abstract) — FULLY MAPPED
```
1  name          : str                      # +8
2  node_ref      : ref                       # +20  (the Node it hangs on, nullable)
3  material_ref  : ref                       # +28  (its Material, nullable)
4  options       : OptionSet                 # +36  (embedded)
```

### `Shape` (`[Vis.Shape]`) & `Particles` (`[Vis.Particles]`) — FULLY MAPPED
**Zero own serialized fields** — `Shape::Shape(ReadSlot&)` / `Particles::Particles(ReadSlot&)` just call
`Piece::Piece(ReadSlot&)` and set the vtable. `Shape`/`Particles` inherit `Piece::store`. The only
difference from `Piece` is the **class tag** (and runtime behavior). ⇒ In serialized form a `Shape` **==**
a `Piece`. Its geometry lives in separate `Channel` objects that back-reference this Shape (§3d).

### `Material`  (`[Vis.Material]`) — FULLY MAPPED
```
1  name    : str          # +8
2  body    : str          # +20  (material "body" — a shader/material-def string; getBody/setBody)
3  options : OptionSet     # +32  (embedded)
```

### `ChannelBase` (`[Vis.ChannelBase]`, abstract) — FULLY MAPPED
```
1  name      : str         # +8
2  piece_ref : ref          # +20 (owning Piece, nullable)
```
(then `Channel<T>` appends `[u32 count][count × T]`, §4.)

### `PolyGroup`  (`[Vis.PolyGroup]`) — FULLY MAPPED
```
1  name  : str                              # +8; lower-cased on read (tolower loop)
2  count : u32
3  polys : count × PolyId                    # each PolyId (12B stored):
             piece_ref : ref                 #   owning Piece (junction)
             poly_id   : u16                 #   +8 in the 12B record
```
`store` writes `count` then per entry `writeRef(piece)` + `write(u16)`. (Read lower-cases the name; a
byte-exact re-store reproduces the lower-cased name since it's stored lower-cased.)

### `AnimTrack`  (`[Vis.AnimTrack]`) — FULLY MAPPED (versioned)
```
0  version    : {u32 major, u32 minor}       # checked vs module globals; throws AnimError on mismatch
1  node_name  : str                          # +8 (which Node this animates)
2  originAnim : animation<point3>            # +20; = [u32 nkeys] then nkeys × {u32 key; point3 (12B)}  (16B/key)
3  orientAnim : animation<quaternion>        # +32; = [u32 nkeys] then nkeys × {u32 key; quat  (16B)}  (20B/key)
```
`animation<T>` layout confirmed from read helper (`[u32 count]` + per key `[u32 time][T]`) and
`AnimTrack::store` (writes the `{major,minor}` header from globals, then name, then the two animations).

### `OptionSet` (embedded value, NOT a persistent object) — MAPPED, one byte-order caveat
`store(obinstream&)` / `restore(ibinstream&)`. It is an STLport **`hash_map<string, Option*>`**:
```
1  count   : u32                              # number of options
2  entries : count × {
       name : str                             # option key (NUL-term)
       tag  : u32                             # option type (0..4), or 0xFFFFFFFF = null option
       value: (per tag, via ConcreteOption<tag>::store/restore over the stream)
   }
```
**Option value by tag** (from the `sub_1000B480` factory + `new` sizes; value r/w via option
`vtbl[+28]`(read) / `vtbl[+24]`(write)):
| tag | ConcreteOption | value on wire | getter |
|---|---|---|---|
| 0 | `<0>` | **vec3** (12B) | `getVector` |
| 1 | `<1>` | scalar (4B) | one of bool/int/float |
| 2 | `<2>` | **string** (NUL-term) | `getString` |
| 3 | `<3>` | scalar (4B) | one of bool/int/float |
| 4 | `<4>` | scalar (4B) | one of bool/int/float |
| 0xFFFFFFFF | — | (none) | null option |

Tags 1/3/4 are the three 4-byte scalars (`bool`/`integer`/`float` — each stored as 4 bytes, so
byte-identical regardless of which tag is which; exact tag→bool/int/float labelling is a minor open item,
§8). **Byte-order caveat:** `store` iterates the **hash-map buckets** (STLport hash `h = h*5 + ch`, mod a
`_Stl_prime` bucket count), so option order in the stream is the **hash order**, not insertion order. A
byte-exact typed re-serialize must reproduce that bucket ordering (or the oracle keeps the OptionSet
sub-span opaque, §7).

## 6. `mll::algebra` value types used (small header-only, to reimplement)

All are `float`-based POD, serialized as raw LE bytes (no endian/pack surprises — x86):
| type | bytes | notes |
|---|---|---|
| `base_point2<float>` | 8 | 2× f32 (uv) |
| `base_point3<float>` | 12 | 3× f32 (position / texcoord3) |
| `base_vector3<float>` | 12 | 3× f32 (normal / translation / option vec3) |
| `base_quaternion<float>` | 16 | 4× f32 (rotation) |
| `base_matrix3<float>` | 64 | 16× f32 = 4×4 (pre-rotate / pre-translate / post-transform) — "matrix3" = 3-D affine in 4×4 |
| `unsigned short` / `unsigned int` / `float` | 2 / 4 / 4 | channel scalars & indices |

⇒ a tiny `mll::algebra` module in Rust: `Point2/Point3/Vector3/Quaternion([f32;N])` + `Matrix3([f32;16])`,
all `#[repr(C)]` with `from_le_bytes`/`to_le_bytes`. No math needed for the serializer — just byte-exact
POD; math (transform compose, etc.) is only for the eventual renderer, not this crate's oracle.

## 7. Oracle plan (byte-exact round-trip of real `.mllev`)

**Feasible and cheap — extends Storage's existing ground-truth oracle from opaque blobs to typed objects.**
Storage already parses/round-trips the 32 `.mllev` byte-exact with `RawPersistent` bodies. The vis oracle:

1. **Register the 7 map classes** (`Node`, `Shape`, `Material`, `Channel<{Index16,Position3,Normal3,
   TexCoord2}>`) with typed factories in the Storage `Registry` (others stay `RawPersistent`).
2. **restore → re-`store`** each object's body through the typed `ctor(ReadSlot&)` / `store(WriteSlot&)`
   and assert the re-emitted blob **== the original blob bytes** (per object), then assert the whole
   repository re-serializes byte-identical (Storage already checks the framing).
3. Ground truth needs **no VM/Frida** — the maps on disk are the oracle (same as `mll_fs`/Storage).

**Difficulty ranking (start easy):** `Material` (str+str+OptionSet) ≈ `ChannelBase`/`Channel` (str+ref+
vector) → `Node` (transforms+OptionSet) → `Shape`==`Piece` (str+2refs+OptionSet). The **one real risk is
`OptionSet`** (hash-bucket order, §5). Two mitigations: (a) reproduce STLport's `hash<string>` (`h=h*5+ch`)
+ `_Stl_prime` bucket sizing so typed re-store matches; or (b) **keep the OptionSet sub-span opaque** —
capture its exact byte range within the parent blob and re-emit verbatim while typing everything around it
(pragmatic; still byte-exact; defer the hash-map faithful-order to a later pass). Recommend (b) first to
unblock, then (a) for a fully-typed model.

**References into the graph:** the `ref` fields are `Storage::PtrJunction` ids already handled by our
Storage port; the typed reader just consumes/emits the same junction via the slot API (§3a). No new framing.

## 8. Open questions for the plan

1. **`OptionSet` byte-exact order** — reproduce STLport `hash_map` bucket iteration (`h=h*5+ch`, `_Stl_prime`
   table) vs. opaque-span passthrough? (Pick per §7; decides whether OptionSet is fully typed now or later.)
2. **Option scalar tag mapping** — which of tags {1,3,4} is `bool`/`integer`/`float`? (All 4-byte ⇒ doesn't
   affect byte-exactness; needed only for a semantically-typed API. Resolve via `setBoolean/Integer/Float`
   decompile.)
3. **`AnimTrack`/`Particles`/`PolyGroup`/`Channel<UInt/Float/TexCoord3>` real data** — absent from `.mllev`
   maps. Do they appear in other assets (`.mll*` model files in packs, animation files)? Find a golden
   sample to test these paths, or accept they're exercised only by synthetic round-trip.
4. **`AnimTrack` version globals** — the `{major,minor}` compared against `dword_10025050/54`; confirm the
   exact shipped values (read the initialized data) so the writer emits the right header.
5. **`Material.body` semantics** — the second string ("body") is a material/shader definition; is it a
   nested mini-format or an opaque token? (Not needed for round-trip; matters for the renderer.)
6. **`vis_mesh` boundary** — `[B.MB1PCN]` and the runtime ray/OBB code (the aim-bug suspect) live in
   `vis_mesh.dll`, which consumes these `vis` objects. That module is the next recon; note where the seam
   is (vis = geometry data; vis_mesh = the runtime mesh + tracing built from it).
7. **`ChannelMerger`** — a runtime interp/merge helper (matrix-difference blend of channels), not
   serialized; only relevant if we port animation blending. Defer.

---

_Method: `crates/vis/recon/vis_recon.py` (idalib) walks the vtables/RTTI, dumps strings/imports, and
decompiles the seed set (all `ctor(ReadSlot&)` + `store` + slot helpers + `getChannelName` + `rtti_*` +
registration). Raw output in `dump/` (gitignored: `_orientation.txt`, `seed/*.c`). 40 pre-decompiled funcs
also cached at `/tmp/vis_recon/decomp/`._
