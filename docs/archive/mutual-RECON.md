# mutual.dll — Recon Note (Phase 0)

_idalib decompile of a /tmp copy; export table from `objdump -p`. Image base `0x10000000`._
_This note is the durable artifact; raw decompiles were in `/tmp/mutual_recon*`._

## Summary
`mutual.dll` (22.5 KB, **23 exports**, C++ MSVC-mangled) is the engine's **hand-rolled RTTI /
reflection service** plus a **type-keyed resource registry**. It is a **leaf** — imports only
`stlport.dll`, `MSVCR110.dll`, `KERNEL32` (no engine deps), so it's buildable immediately and is a
prerequisite for `Storage`/`vis`.

Two public classes + one free function:
- **`class_info`** (14 exports) — a lightweight handle (a single `const rtti_entry*`, 4 bytes) giving
  reflective access to a registered engine class.
- **`MlResourceMgr`** (7 exports) — a singleton collection of `MlResource*` kept sorted by class,
  sliceable by `class_info`.
- **`get_rtti_service()`** — returns the global `rtti_service*` registry.

**No external ground truth.** Unlike `mll_fs` (paks ⇄ `Data_unpacked/`), `mutual` is pure internal
plumbing: its only consumers are other engine modules we are also rewriting (`Storage`, `vis`,
`kdgame`). Its behavior is only observable *to those consumers*, and its inputs (the set of
registered classes + their ordinals) are produced *by* those consumers at startup — there is no data
file of classes. Any differential oracle would feed the original DLL **synthetic** class
registrations.

## Export table (23) — demangled
| # | RVA | Symbol | Meaning |
|--:|---|---|---|
| 1 | 0x10a0 | `MlResourceMgr::MlResourceMgr()` | ctor (sets `m_instance`, allocs empty list) |
| 2 | 0x1000 | `class_info::class_info(rtti_entry const*)` | wrap an entry pointer |
| 3 | 0x1110 | `MlResourceMgr::~MlResourceMgr()` | dtor (frees list, clears `m_instance`) |
| 4 | 0x1080 | `class_info::operator=(class_info const&)` | copy the entry pointer |
| 5 | 0x1020 | `class_info::operator==` const → bool | **entry-pointer identity** |
| 6 | 0x1030 | `class_info::operator!=` const → bool | identity |
| 7 | 0x1010 | `class_info::operator const void*const*() const` | = `entry()` (same RVA) |
| 8 | 0x2010 | `class_info::operator<` const → bool | **by registration ordinal** (offset 36) |
| 9 | 0x1040 | `class_info::operator<=` const → bool | `!(a > b)` |
| 10 | 0x20b0 | `class_info::operator>` const → bool | ordinal `b < a` |
| 11 | 0x1060 | `class_info::operator>=` const → bool | `!(a < b)` |
| 12 | 0x1010 | `class_info::entry() const → rtti_entry const*` | the wrapped pointer |
| 13 | 0x2000 | `class_info::get_caster() const → caster const*` | `*(entry+0)` |
| 14 | 0x2630 | `get_rtti_service() → rtti_service*` | global registry (lazy init) |
| 15 | 0x1180 | `MlResourceMgr::insertResource(MlResource*)` (private) → list_iterator | **lower_bound insert** |
| 16 | 0x1090 | `MlResourceMgr::instance() → MlResourceMgr*` | singleton accessor |
| 17 | 0x1fe0 | `class_info::level() const → unsigned` | `*(entry+20)` = hierarchy depth |
| 18 | 0x63a8 | `MlResourceMgr::m_instance` (static data) | the singleton pointer |
| 19 | 0x1fc0 | `class_info::name() const → basic_string const&` | `entry+4` |
| 20 | 0x1fd0 | `class_info::parent() const → class_info` | wrap `*(entry+16)` |
| 21 | 0x11d0 | `MlResourceMgr::removeResource(list_iterator)` (private) | unlink + free node |
| 22 | 0x1200 | `MlResourceMgr::slice(class_info const&) → pair<it,it>` | **equal_range by class** |
| 23 | 0x1ff0 | `class_info::std_type_info() const → type_info const&` | `*(entry+24)` |

## `rtti_entry` layout (recovered from the accessors)
`class_info` holds `const rtti_entry* entry` at offset 0. The entry lives inside a 52-byte
`rtti_service` list node (node = `{next(0), prev(4), <entry fields at +8>}`; `entry = node+8`).
Entry-relative offsets:
| off | field | evidence |
|--:|---|---|
| 0 | `caster*` | `get_caster()` = `**(caster***)this` = `*(entry+0)` |
| 4 | `basic_string name` | `name()` returns `entry+4` (address of the string) |
| 16 | `rtti_entry* parent` | `parent()` wraps `*(entry+16)` |
| 20 | `unsigned level` | `level()` = `*(entry+20)` (depth in the single-inheritance chain) |
| 24 | `type_info** ` (→ `std::type_info*`) | `std_type_info()` = `**(type_info***)(entry+24)` |
| 36 | `unsigned ordinal` | compare ops read `*(entry+36)`; = node offset 44 = `node[11]` |

## `class_info` comparison semantics (**load-bearing**)
- **`==` / `!=`** compare the raw `entry` pointer → **type identity** (two `class_info` are equal iff
  they name the same registered class).
- **`<` / `>` / `<=` / `>=`** compare `entry->ordinal` (offset 36). The ordinal is assigned **lazily**:
  a `byte_100063AC` "ordinals-valid" flag; when stale, walk the `rtti_service` registration list from
  the head and write `node[11] = 0,1,2,…` in **list (registration) order**, then set the flag. So the
  total order is **class registration order**. The flag is invalidated when a new class registers
  (recomputed on the next compare). ⇒ **ordinal is not stable across differently-ordered registration;
  it is an internal index, only meaningful relative to a fixed registration sequence.**

## `rtti_service` (global, `dword_100063B0`)
- `get_rtti_service()` returns `&dword_100063B0`, lazily constructed by `sub_10002150` (guarded by
  `dword_100063CC & 1`, `atexit(sub_10003F60)` teardown).
- Construction: sets vtable `rtti_service_implementation::vftable`; allocates a **circular sentinel
  list node (52 bytes)** at `dword_100063B4` (head of the registered-class list); builds a
  `vector<void*>` at `dword_100063BC` reserved to `sub_10002E50(100)` entries — the **caster / cast
  matrix** used for up/down-casting between related classes.
- So the service = *(list of rtti_entry) + (cast matrix)*. Registration (adding a class) is done by
  code not in the export table (called from the consumers'/CRT static-init); each registered class
  gets a node appended → its ordinal = append position.

## `MlResourceMgr` (singleton)
- Layout: `MlResourceMgr = { impl* }`; `impl = { list_node* head }`; list node = `{next, prev,
  MlResource*}` (12 bytes), circular with a sentinel. ctor allocates the empty sentinel and sets
  `m_instance = this`; dtor frees every node + the sentinel and nulls `m_instance`.
- The list is kept **sorted**. The comparator (in `insertResource`'s `lower_bound`, `sub_10001250`,
  and `slice`'s `equal_range`, `sub_100013D0`):
  1. Get each element's `class_info` via a **virtual call at vtable slot +20** on the `MlResource`
     (`(*(*res+20))(&out)`), i.e. `MlResource` is polymorphic and exposes its own class.
  2. If two elements' classes are **equal** → order by **resource name** (`basic_string::_M_compare`
     on the resource's name at `res+12/+16`).
  3. Else order by **class ordinal** (`*(cls+36)`).
  ⇒ resources are grouped by class (in registration order), and within a class sorted by name.
- **`insertResource(MlResource*)`** — `lower_bound` by that comparator, splice a new node in →
  returns an iterator to it. Keeps the list sorted.
- **`slice(class_info const&)`** — `equal_range`: returns `pair<begin,end>` bracketing all resources
  whose class matches the query. The comparator **walks the parent chain** (`cls = *(cls+16)` up to
  the query or null) → a slice for class `T` also includes resources of **subclasses of `T`**.
- **`removeResource(list_iterator)`** — unlink the node, `deallocate(node, 12)`.

## `caster` — the cast matrix
`get_caster()` returns `entry->caster` (offset 0). Combined with the `rtti_service` `vector<void*>`
(reserved to ~size-of-registry²?), this implements engine-level up/downcasting between related
classes without compiler `dynamic_cast`. Exact matrix indexing is internal (only used by consumers'
cast calls, none of which are in mutual's export table) — a later detail if a consumer needs it.

## ABI table (thiscall unless noted; image base 0x10000000)
| Export | RVA | Signature |
|---|---|---|
| `class_info::class_info` | `0x1000` | `__thiscall(this, const rtti_entry*)` |
| `class_info::operator==` | `0x1020` | `__thiscall(this, const class_info*) -> bool` |
| `class_info::operator<` | `0x2010` | `__thiscall(this, const class_info*) -> bool` (lazy ordinal recompute) |
| `class_info::entry` | `0x1010` | `__thiscall(this) -> const rtti_entry*` |
| `class_info::name` | `0x1fc0` | `__thiscall(this) -> const basic_string&` (addr = entry+4) |
| `class_info::parent` | `0x1fd0` | `__thiscall(this, class_info* ret) -> class_info*` (RVO) |
| `class_info::level` | `0x1fe0` | `__thiscall(this) -> unsigned` |
| `class_info::std_type_info` | `0x1ff0` | `__thiscall(this) -> const type_info&` |
| `class_info::get_caster` | `0x2000` | `__thiscall(this) -> const caster*` |
| `get_rtti_service` | `0x2630` | `__cdecl() -> rtti_service*` (global, lazy) |
| `MlResourceMgr::MlResourceMgr` | `0x10a0` | `__thiscall(this)` (sets m_instance) |
| `MlResourceMgr::instance` | `0x1090` | `static -> MlResourceMgr*` |
| `MlResourceMgr::insertResource` | `0x1180` | `__thiscall(this, ret_it, MlResource*) -> it` (private) |
| `MlResourceMgr::removeResource` | `0x11d0` | `__thiscall(this, it)` (private) |
| `MlResourceMgr::slice` | `0x1200` | `__thiscall(this, ret_pair, const class_info*) -> pair<it,it>` |

## What a Rust port reproduces (the observable semantics)
- **Type identity**: `class_info == class_info` iff same registered class (Rust: `TypeId` / a stable
  class id).
- **Single-inheritance hierarchy**: `parent()`, `level()` (depth), name (string), std `type_info`
  (Rust: `type_name` / a registered hierarchy).
- **Total order by registration ordinal**: only meaningful relative to a fixed registration order;
  drives `slice`/enumeration order.
- **Type-keyed resource registry**: `MlResourceMgr` = insert (keep sorted by class-ordinal then
  name), remove, `slice(class)` = all resources of the class **and its subclasses**, in that order.
- **Cast matrix** (`caster`): up/downcast between related classes — reproduce only when a consumer
  needs it (no consumer in-module).

## Open questions (resolve with the chosen strategy)
1. How is `class_info::name` populated (mangled vs demangled vs a hand-supplied string at
   registration)? Needs the registration path (not exported) — decompile the CRT static-init callers,
   or observe via a consumer (`Storage` serialization uses class names/ids).
2. `slice` subclass-inclusion + tie-break — confirm the parent-walk direction (looks like "match T or
   any ancestor is T", i.e. T + descendants) if we build the direct-call oracle.
3. Cast-matrix indexing (`caster` + the `vector<void*>`) — deferred until a consumer casts.
