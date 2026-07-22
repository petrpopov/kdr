# Known divergences — `storage` vs the original `Storage.dll`

Documented, deliberate differences between our Rust port and the original `Storage.dll`,
established by the recon (`recon/RECON.md`, `recon/FORMAT.md`) and the byte-exact `.mllev`
ground-truth oracle (`tests/mllev_ground_truth.rs`). Storage's one truly *observable* contract —
the serialized bytes of a `Repository` — is confirmed byte-exact (32/32 real maps parse; all
216 repositories in `bar.mllev` re-serialize identically). Everything below is either internal
(not externally observable) or explicitly out of Storage's scope.

## 1. Opaque object bodies — `PersistentBase::store` is empty in the original too

`Storage::PersistentBase::store(WriteSlot&)` is **virtual**, and the original's *base* impl is a
no-op `nullsub` (see `recon/RECON.md` §"Serialization format"): the object's actual fields are
written by whichever concrete subclass overrides `store` — and every concrete class that appears
in real `.mllev` files (`[Vis.Node]`, `[Vis.Shape]`, `[Vis.Material]`, `[Vis.Channel<...>]`,
`[B.MB1PCN]`, …) lives in **`vis`/`vis_mesh`**, not in `Storage.dll` itself. `Storage` frames
object blobs (`[u32 len][bytes]`) but never decodes what's inside them.

Our port mirrors this precisely: `RawPersistent` (`storage::persistent::RawPersistent`) keeps an
unmodeled object's body as an opaque `Vec<u8>` and round-trips it verbatim through
`WriteSlot`/`ReadSlot`. This is not a simplification relative to the original — it is what the
original itself does at the `Storage` layer. When `vis`/`vis_mesh` are ported, they will register
typed `Persistent` implementations with the `Registry` that decode these bodies field-by-field;
`Storage`'s framing does not need to change.

## 2. The outer `.mllev` tree + `MASCEV04` array framing are NOT Storage's format

`recon/FORMAT.md` documents two grammars stacked in a `.mllev` file:
- an **outer document tree** (`{major,minor}` version, then a nested `name → children` tree:
  `root → general → shared → mesh`, …) written by **`kdgame`/`vis`**, not `Storage`;
- inside a leaf, an **array of repository elements**, each prefixed by a `u32 block_size` (the
  exact byte length of the following repository block) and tagged `"MASCEV04\0"`, again written
  by the **caller** (`vis`), not by `Storage::Repository::store` itself.

`Storage::Repository::store`/`restore` operate on the **inner** repository block only — tag,
version, type table, object-count, RLE class-index table, per-object blobs — starting right after
the `"MASCEV04\0"` marker. Our `Repository::store`/`restore` reproduce exactly that inner block;
the outer tree and the `block_size`/`"MASCEV04"` array framing are out of `storage`'s scope and
are used **only** by `tests/mllev_ground_truth.rs` to locate each repository inside a real
`.mllev` file for the oracle (they are not part of the `Storage.dll` export surface being ported).

## 3. `PtrJunction` — modeled as an index scheme, not the original's refcount node

The original gives every `PersistentBase` a `MlHandle<PtrJunction>` (`recon/RECON.md` §"Class
inventory"): a ref-counted, heap-allocated 12-byte node (`{vtable, refcount, payload}`) used to
fix up object-to-object pointers across a repository as it's stored/restored (so two objects that
both reference a third serialize as *indices*, not duplicated data, and get correctly re-linked
on load). This is purely an internal bookkeeping mechanism — it has no representation in the wire
format beyond the indices it produces, and no accessor is exported in a form a caller outside
`Storage.dll` itself could exploit (`getPtrJunction` is a private/protected accessor used by
`PersistentBase` internals).

Our port has no direct `PtrJunction` type; cross-object references, when the `vis`/`vis_mesh`
object schemas are ported, will be modeled as an index/handle scheme (e.g. `ClassId`-scoped
indices into the owning `Repository`, or `Rc`/arena handles) rather than reproducing the
original's exact 12-byte refcount-node layout. This is unobservable from outside `Storage` — the
wire format only ever exposes the *result* of pointer fixup (which index refers to which object),
never the node's internal representation.

## 4. `restore` panics on an out-of-bounds class index in a malformed stream

`Repository::restore` (`crates/storage/src/repository.rs`) indexes `table[idx]` directly when
expanding the RLE class-index table:

```rust
let idx = r.read_u32()? as usize;
let run = r.read_u32()? as usize;
for _ in 0..run {
    per_object_class.push(table[idx]);
}
```

If `idx` is out of range for `table` (a corrupt or hand-crafted malicious stream), this **panics**
instead of returning a `StorageError`. This matches the original's behavior too — the decompiled
`restore` (`recon/RECON.md` §"Repository::restore") does the equivalent unchecked array index in
C++ (undefined behavior / access violation on a bad index, not a graceful error) — so this is not
a *regression* relative to the original. It is, however, a real hardening opportunity for a
functional port that may see less-trusted input than the original ever did (e.g. modded/corrupted
`.mllev` files): a follow-up could bounds-check `idx` and return `StorageError::UnknownClass` (or
a new `StorageError::BadIndex`) instead of panicking. Left as-is for now since well-formed data
(every `.mllev` in `Data_unpacked/`) never exercises this path — confirmed by the 32/32 ground
truth.

The same applies to the up-front `Vec::with_capacity(num_classes)` / `Vec::with_capacity(num_objects)`
allocations in `restore`: those counts come straight off the stream, so a corrupt count like
`0xFFFFFFFF` would attempt a huge allocation (OOM abort) before the reader ever discovers the stream
is short. This mirrors the original (which allocates its object-record array from the raw count too —
`recon/RECON.md` §"Repository::restore") and is not exercised by any real `.mllev`; the same
hardening follow-up (validate counts against remaining stream length) would cover it.

## 5. Type-table order — class-ordinal order, matching real `.mllev` (not first-appearance)

`Repository::store` writes its type table (the list of distinct classes present) in **class
registration-ordinal order** (ascending `ClassId`), not in first-appearance order within the
object sequence. This was not obvious from the decompile alone (an RB-tree keyed by `class_info`
naturally enumerates in *some* order, and first-appearance would have been an equally plausible
guess) — it was **confirmed against real `.mllev` files**: the type-table order in `bar.mllev`,
`china_town.mllev`, `factory.mllev`, and `final.mllev` does not track first-appearance and instead
matches ascending class ordinal every time (`recon/FORMAT.md`). Our port's `ClassId` is defined to
*be* the registration ordinal, so sorting the observed classes by `ClassId` before writing the
type table reproduces this exactly — regression-tested in `repository.rs`
(`store_rle_uses_type_table_position_not_raw_class_id`) with a sequence engineered so
first-appearance order and ordinal order disagree.

## 6. Direct-call oracle against the original `Storage.dll` — deferred

Unlike `mll_core`/`mll_fs`, `storage` does not yet have a wine-driven direct-call oracle that
`LoadLibrary`s the *original* `Storage.dll` and calls `Repository::store`/`restore` on
synthetic data (mirroring `mll_fs`'s deferred sub_fs-iterator oracle and `mll_core`'s completed
`io::vprintf` oracle). Building one needs: (a) `mll_core`'s real `obinstream`/`ibinstream` objects
constructed under wine (their exact STLport/vtable layout as call arguments), and (b) at least one
class registered with the original `Registry` through its real ABI (to exercise a non-empty
`store`/`restore` round trip) — both non-trivial reverse-engineering asks on their own.

This is intentionally left as a follow-up rather than attempted under time pressure. It is not a
verification gap in practice: the **byte-exact `.mllev` ground truth already covers Storage's
entire observable contract** — the wire format `Repository::store`/`restore` produce and consume.
A direct-call oracle would mainly re-confirm the same bytes from a different angle (useful
defense-in-depth, not new coverage), so it is deferred rather than blocking.

## 7. `get_objects(class)` returns exact-class matches only — subclass inclusion unconfirmed

`Repository::get_objects(class)` (`crates/storage/src/repository.rs`) currently filters on an
**exact** class match (`o.class() == class`). The original's `getObjects(class_info)` is an
`equal_range` over an RB-tree, and `recon/RECON.md` flagged (as a Phase-1 open question) that —
given `mutual::slice`'s parent-chain walk — it *may* also include **subclasses** of the queried
class. That question is **not resolvable from Storage alone**: it only matters once a real class
*hierarchy* exists, and every class in the ported scope is registered flat (`parent = None`), so
exact-match and subclass-inclusive behavior are identical on all data we can currently observe. The
subclass-walk primitive is already built and tested (`Registry::is_a`, a parent-chain walk) ready to
wire in. **Resolve this when porting `vis`/`vis_mesh`** (which register the real `[Vis.*]` hierarchy):
if a consumer relies on `getObjects(Base)` returning `Derived` instances, switch `get_objects` to
`reg.is_a(o.class(), class)`. It does **not** affect the wire format (the only byte-exact-tested
contract), so it does not block this port.
