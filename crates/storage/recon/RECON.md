# Storage.dll — Recon Note (Phase 0)

_idalib decompile of a /tmp copy; export table from `objdump -p`; ILT jmp thunks decoded
directly from the PE (`tools/storage_bytes.py` / pure-python PE reader). Image base `0x10000000`.
Raw decompiles in `dump/` (gitignored). This note is the durable artifact._

## Summary
`Storage.dll` (121 KB, **58 exports**, C++ MSVC-mangled, namespace `Storage`) is the engine's
**persistent-object serialization framework** — a typed object database (`Repository`) whose
contents (`PersistentBase` subclasses) serialize to / from **`mll::io::obinstream`/`ibinstream`**
(binary streams from `mll_core`). It is where **`mutual`'s RTTI role is consumed**: objects are
tagged by **`class_info::name()`** strings and re-instantiated by name through a class `Registry`.

**Imports:** `stlport.dll`, **`mutual.dll`** (`class_info` ctor, `==`/`!=`/`<=`/`>=`, **`name()`**,
`parent()`), `MSVCR110.dll`, `KERNEL32`. **No `mll_core` import by symbol** — the `obinstream`/
`ibinstream` are passed in by reference and driven through their **std `basic_ostream`/`basic_istream`
`write`/`read`** virtual interface (Storage just does raw `.write(buf,len)` / `.read(buf,len)`).

### ⭐ BYTE-EXACT GROUND TRUTH EXISTS — `.mllev` map files are Storage streams
`Data_unpacked/kdr_maps/Maps/*.mllev` (32 files) **are Storage-serialized repositories** (the
game's 3D level scenes). Their bytes match the decompiled format exactly — so, like `mll_fs`'s
`Data_unpacked/`, the **primary oracle parses real `.mllev` files, no VM/Frida needed**. First
bytes of `bar.mllev` decode cleanly:
```
01000000 00000000            version {major=1, minor=0}   (2×u32 LE)
01000000 "root\0" …          nested repository tree: root → general → shared → mesh
… "MASCEV04\0"               a block magic/tag (mesh container)
07000000                     u32 = 7  (num classes in the type table)
"[Vis.Channel<Index16>]\0" "[Vis.Channel<Normal3>]\0" "[Vis.Channel<Position3>]\0"
"[Vis.Channel<TexCoord2>]\0" "[Vis.Material]\0" "[Vis.Node]\0" "[Vis.Shape]\0"
…                            (per-class object-count table, then per-object [len][blob])
```
**Distinct `class_info::name()` strings across all maps** (the whole serialized-class universe):
`[Vis.Channel<Index16>]`, `[Vis.Channel<Normal3>]`, `[Vis.Channel<Position3>]`,
`[Vis.Channel<TexCoord2>]`, `[Vis.Material]`, `[Vis.Node]`, `[Vis.Shape]`, `[B.MB1PCN]`.
⇒ Name scheme = **`[Namespace.Class<TemplateArgs>]`**. The object bodies belong to **`vis`/`vis_mesh`**
(not yet ported); Storage owns only the **framing**.

## Encoding primitives (verified in the decompile)
- **u32**: 4 raw bytes LE — `ostream::write(&val, 4)` / `istream::read(&val, 4)`.
- **string**: **NUL-terminated raw bytes, NO length prefix** — write = `c_str()` with `length()+1`
  bytes (incl. the `\0`); read = read up to `\0` (`sub_10001942`).
- **version**: `{u32 major, u32 minor}` (two consecutive u32).
- The `obinstream`/`ibinstream` are thin wrappers over std string/file streams; Storage uses only
  `write`/`read`/`tellg`/`seekg`.

## Class inventory (from the export table + decompile)
- **`Repository`** (`Storage::Repository`) — the object database. Impl = a **0x34 (52)-byte** heap
  struct (`*this` → impl). Holds: an **RB-tree (`std::map`/`multimap`) of objects keyed by
  `class_info`** (root at impl `+4`; objects grouped/ordered by class ordinal), a separate
  structure at impl `+28/+32` (the `addObject` insert target), a total-count at impl `+5`
  (`*(this+5)`), and a **tag string** (the repository name, impl `+4` region used in store).
- **`PersistentBase`** (`Storage::PersistentBase`) — polymorphic base of every serializable object
  (vtable export `??_7PersistentBase@Storage@@6B@`). Custom `operator new/delete` routed through a
  `Repository` (`doAlloc(size)`, `doAlloc(size, Repository*)`, `doFree`). Each instance owns a
  **`MlHandle<PtrJunction>`** (at `this+4`) for pointer-graph fixup.
- **`WriteSlot` / `ReadSlot`** (+ concrete `WriteSlotImpl` / `ReadSlotImpl`) — the field
  serialization visitors. `PersistentBase::store(WriteSlot&)` is **virtual** (base impl = `nullsub`,
  empty); subclasses override to emit their fields. Deserialize ctor `PersistentBase(ReadSlot&)`
  reads the object's `PtrJunction` handle back.
- **`PtrJunction`** (`Storage::PtrJunction`, vtable) — a **ref-counted pointer junction**: the
  indirection that lets serialized objects reference each other (shared pointers / cycles). During
  store, pointers become junction indices; during restore, junctions are re-created (12-byte heap
  node `{vtable, refcount, payload}`) and re-linked.
- **`Registry`** (`Storage::Registry`) — process singleton (`instance()`, lazy-init guarded by
  `dword_1001C5F4 & 1`, `atexit` teardown). The **class-name → `PersistentClass`** registry:
  restore looks up each serialized class name via a **virtual call `(*(registry_vtbl+8))(reg, name)`**
  to get the `PersistentClass` used to instantiate objects. This is where `class_info::name()` is
  consumed. (Where classes register themselves = CRT static-init in the consumer modules, not in
  Storage's export table.)
- **`PersistentClass`** — the per-class descriptor (`PersistentBase::getClassStatic() →
  PersistentClass*`); knows how to allocate + deserialize an instance of that class.
- **`TypedPtr`** — `{void* ptr, <class/type>}` pair passed to `Repository::addObject`.
- **`RepositoryIteratorBase` / `RepositoryConstIteratorBase`** (+ typed `RepositoryIterator<T>`) —
  iterators over the object tree (`next`/`deref`/`equals`).
- **`MlHandle<T>`** — a weak/smart handle template (ref-counted).

## Serialization format (decompiled — the core deliverable)

### `Repository::store(obinstream&)`  (real @ `0x1000E0F0`)
1. **write tag** — the repository's name string (NUL-term). _(`sub_1000E960`: `write(c_str,len+1)`)_
2. **write version** `{u32 major, u32 minor}` (from a global `unk_1001C3D8`). _(`sub_1000E9A0`)_
3. Walk the object RB-tree, collect the **distinct set of `class_info`** present (temp RB-set).
4. **write `u32 num_classes`**, then for each distinct class **write its `class_info::name()`**
   (NUL-term) — the **type table**.
5. **write `u32 num_objects`** (`*(this+5)`).
6. Walk objects grouped by class → **write `[u32 class_index][u32 run_count]` pairs** (RLE grouping;
   uses `class_info::operator==` to detect runs). `class_index` = position in the type table.
7. For each object: build a `WriteSlotImpl` over a temp `ostringstream`, call the object's
   **virtual `store(WriteSlot&)`** (`(*(obj_vtbl+4))(obj,&slot)`) → get the field bytes, then
   **write `u32 blob_len` + the blob**.
8. Free the temp type-table set.

### `Repository::restore(ibinstream&)`  (real @ `0x1000DB00` → object loader `0x1000D100`)
1. **Clear** existing objects (virtual-destruct each).
2. **read tag**; if `!= this` repository's own tag → **throw `Storage::WrongTagLoadException`**
   ("Incompatible repository tag (expected [X], got from file [Y])").
3. **read version**; if major mismatches → **throw `Storage::WrongVersionLoadException`**
   ("Unknown repository major version [N]").
4. Object loader `sub_10001307`/`0x1000D100`:
   - _(legacy `version<=1` path)_ read a second **type-table tag** (`unk_1001C608`) → mismatch =
     `WrongTagLoadException` ("Incompatible **type table** tag"); read type-table version vs
     `dword_1001C3E0`(major)/`dword_1001C3E4`(minor) → `WrongVersionLoadException`
     ("Incompatible type table version expected [maj.min]").
   - read `u32 num_classes`; for each read the class **name** and resolve it through
     **`Registry::instance()`** → `PersistentClass*` (array `classes[]`).
   - read `u32 num_objects`; allocate the object-record array (20-byte records); create a
     **`PtrJunction`** per object (ref-counted 12-byte node).
   - read the per-object **class-index table** (RLE `[class_index][run]` in the new path; flat
     `u32 class_index` per object in the legacy path) → sets each record's `PersistentClass`.
   - read each object's **`[u32 blob_len]`**, record `tellg` position, `seekg` past the blob.
   - second pass: for each object, build a `basic_istringstream` over its blob + a **`ReadSlotImpl`**,
     call the object's virtual reader `(*(vtbl+4))(obj, …, out)` to reconstruct fields; fix up
     `PtrJunction` links.
   - `seekg` back to end; free temp arrays.

### Container ops
- **`addObject(TypedPtr&)`** (`0x1000B240`) — `TypedPtr = {ptr, type}`; `lower_bound` into the
  by-class RB-tree (`sub_10001A69`) then splice-insert (`sub_10001A87`). Keeps objects grouped by
  class ordinal.
- **`getObjects(class_info)`** (`0x1000C4C0`) → `pair<iter,iter>` = **equal_range** for the class
  (begin `sub_10001546`→`0x100069C0`, end `sub_10001A64`→`0x10006DA0`). Given `mutual::slice`'s
  parent-walk, this likely includes **subclasses** — confirm in Phase 1.
- **`begin/end(class_info)`**, **`allBegin/allEnd`**, **`getAllObjects`** — iteration.
- **`addReference/removeReference(void*, type_info&)`** — track raw pointers by C++ `type_info`
  (pointer-fixup bookkeeping used during (de)serialization).
- **`allocate/allocateStatic/deallocateStatic/clear`** — object memory pool.
- ctor(name:string) allocates the 0x34 impl (`sub_1000112C`→`0x10008670`); ctor(); dtor walks the
  object list and virtual-destructs each.

## Export table (58) → grouped
| Class | key exports |
|---|---|
| `Repository` | ctor(string)/ctor()/dtor, `store`/`restore`, `addObject`/`removeObject`, `addReference`/`removeReference`, `begin`/`end`/`allBegin`/`allEnd`/`getObjects`/`getAllObjects`, `allocate`/`allocateStatic`/`deallocateStatic`, `clear` |
| `PersistentBase` | ctor()/ctor(ReadSlot&)/copy-ctor, `~`(virtual), `operator=`, `operator new`/`delete` (×2 + static), vtable, `store(WriteSlot&)`(virtual), `getClassStatic`, `getPtrJunction`(×2), `doAlloc`(×2)/`doFree` |
| `RepositoryIteratorBase` / `…ConstIteratorBase` | ctor/copy/dtor, `operator=`, `next`, `deref`, `equals` |
| `Registry` | `instance()` |

## ABI table (thiscall unless noted; image base `0x10000000`)
| Export | RVA | real impl | Signature |
|---|---|---|---|
| `Repository::Repository(string)` | `0x1091` | `0x10008490` | `__thiscall(this, const basic_string*)` |
| `Repository::Repository()` | `0x1b31` | `0x10008520` | `__thiscall(this)` |
| `Repository::~Repository` | `0x1a23` | `0x100094C0` | `__thiscall(this)` |
| `Repository::store` | `0x1361` | `0x1000E0F0` | `__thiscall(this, obinstream*) const` |
| `Repository::restore` | `0x13bb` | `0x1000DB00` | `__thiscall(this, ibinstream*)` |
| `Repository::addObject` | `0x12bc` | `0x1000B240` | `__thiscall(this, const TypedPtr*)` (private) |
| `Repository::getObjects` (non-const) | `0x1735` | `0x1000C4C0` | `__thiscall(this, ret_pair, class_info) → pair<it,it>` |
| `Repository::begin`/`end` (class_info) | `0x134d`/`0x1645` | `0x1000B5D0`/`0x1000BD30` | `__thiscall(this, ret_it, class_info)` |
| `Repository::clear` | `0x135c` | `0x1000B900` | `__thiscall(this)` |
| `PersistentBase::store` (virtual) | `0x1258` | `nullsub` | `__thiscall(this, WriteSlot*) const` (base = empty) |
| `PersistentBase::PersistentBase(ReadSlot&)` | `0x1843` | `0x10002950` | `__thiscall(this, ReadSlot*)` |
| `PersistentBase::getClassStatic` | `0x1bcc` | `0x100036D0` | `static → PersistentClass*` |
| `Registry::instance` | `0x11e0` | `0x10005760` | `static → Registry*` (singleton) |

## What a Rust port reproduces (observable semantics)
- **Stream primitives**: LE u32, NUL-terminated string, `{major,minor}` version — over a byte
  reader/writer (our own `ObinStream`/`IbinStream`; no STLport).
- **Repository framing**: tag, version, type-table (`num_classes` + names), object-count, RLE
  class-index table, per-object `[len][blob]`. **Primary oracle = parse/round-trip real `.mllev`.**
- **Class registry (absorbs `mutual`)**: name↔type registry keyed by the **`[Ns.Class<T>]`** string;
  `class_info` identity/ordering/`parent()` → Rust `TypeId`/registry; `getObjects(class)` =
  by-class range (incl. subclasses via `parent()` walk — confirm).
- **Pointer graph (`PtrJunction`)**: object cross-references serialized as indices, re-linked on
  load. In Rust: an index/`Rc`/arena-handle scheme (idiomatic, not the raw refcount node).
- **Errors**: `WrongTagLoadException` / `WrongVersionLoadException` on tag/version mismatch.
- The concrete object field-schemas (`[Vis.*]`, `[B.MB1PCN]`) live in **`vis`/`vis_mesh`** — Storage
  provides only the framework + a way to register those classes.

## Open questions for Phase 1 (resolve via `.mllev` round-trip + optional direct-call)
1. **Repository tree nesting**: `root → general/shared/mesh` — is a `Repository` recursively
   composed of sub-repositories, and how is the tree framed vs. the flat type-table? (Decode the
   full `.mllev` header structure.)
2. **`getObjects(class)` subclass inclusion** + tie-break order (mirror `mutual::slice` parent-walk).
3. **Legacy vs new class-index encoding** (`version<=1` flat vs RLE) — which do real `.mllev` use?
4. **`MASCEV04`** block magic — is it a Storage tag or a `vis_mesh` mesh-container header embedded in
   an object blob? (Belongs to vis_mesh; note the boundary.)
5. **`obinstream`/`ibinstream`** — confirm they're `mll_core` `io` types; decide whether to add them
   to the `mll_core` crate or define a small shared `io` byte-stream in `storage`.
