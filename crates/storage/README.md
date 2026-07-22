# storage (Rust)

Cross-platform Rust reimplementation of **`Storage.dll`**, the KDR / ВЗ:ПИ 1.64 engine's
persistent-object serialization framework. Behavior-faithful to the stock engine, verified by a
byte-exact differential oracle against real game data — **not** an ABI-compatible drop-in.

## What it does
`Storage` is a typed object database (`Repository`) whose contents (`PersistentBase` subclasses)
serialize to/from binary streams. It is where the engine's RTTI role (normally `mutual`'s job) is
consumed: objects are tagged by a `class_info`-style name string (e.g. `"[Vis.Node]"`,
`"[Vis.Shape]"`, `"[B.MB1PCN]"`) and re-instantiated by name through a class `Registry`.

The game's `.mllev` map files are, in part, `Storage`-serialized repositories — see
`recon/RECON.md` (idalib decompile of the original `Storage.dll`: class inventory, ABI table,
serialization algorithm) and `recon/FORMAT.md` (byte-verified `.mllev` grammar: the outer
document tree written by `kdgame`/`vis`, and the `"MASCEV04"`-tagged array of `Storage::Repository`
blocks nested inside it — `storage` itself only owns the inner repository block, tag through
final object blob).

## Status — core framework ported (Tasks 1–9 done)
Every `Storage` export is accounted for (see `oracle/portmap.json` for the export → symbol →
oracle ledger, and `oracle/KNOWN_DIVERGENCES.md` for the honest caveats):
- **`repository`** — `Repository::store`/`restore`, byte-exact wire format: tag, `{major,minor}`
  version, type table (class-ordinal order), object count, RLE class-index table, per-object
  `[u32 len][bytes]` blobs.
- **`persistent`** — the `Persistent` trait (port of `PersistentBase`) + `RawPersistent`, which
  keeps an unmodeled object's body as opaque bytes (matching the original: `Storage`'s own base
  `store` is a no-op — object field schemas belong to `vis`/`vis_mesh`, not yet ported).
- **`registry`** — `Registry`: class name ↔ `ClassId` ↔ `Factory`, parent-chain `is_a` (absorbs
  `mutual`'s class-identity role). An owned value, not a global singleton (matches how
  `mll_fs::system` became an owned value).
- **`class_info`** — `ClassId`/`ClassInfo` (name, parent, level).
- **`slot`** — `WriteSlot`/`ReadSlot`, the per-object field visitors an object's `store`/factory
  use, layered over `mll_core::io::{ObinStream, IbinStream}`.
- **`version`** — the `{major, minor}` repository-format version (`REPO_VERSION = {0, 2}`, the
  value real `.mllev` repositories carry).
- **`error`** — `StorageError` (`WrongTag`/`WrongVersion`/`UnknownClass`/`Stream`), the Rust
  counterpart of the original's `WrongTagLoadException`/`WrongVersionLoadException`.

Caveats (`oracle/KNOWN_DIVERGENCES.md`): object bodies stay opaque (`RawPersistent`) until
`vis`/`vis_mesh` register typed classes; the outer `.mllev` tree + array framing are out of
scope (owned by `kdgame`/`vis`); `PtrJunction` is modeled as an index scheme, not the original's
12-byte refcount node; `restore` panics (rather than erroring) on an out-of-range class index in
a malformed stream, matching the original's own unchecked-index behavior; a direct-call oracle
against the original DLL is deferred (the byte-exact `.mllev` ground truth already covers
`Storage`'s one observable contract — the serialized bytes).

## Build & test
Pure safe Rust (`#![forbid(unsafe_code)]`). Requires the Rust toolchain (`rustup`); no VM, no
Frida, no C toolchain, for the unit tests.
```bash
cargo test -p storage                     # unit tests; ground-truth tests skip cleanly if unmounted
cargo fmt -p storage --check && cargo clippy -p storage --all-targets -- -D warnings
```

### Ground-truth oracle (primary — no original DLL needed)
`tests/mllev_ground_truth.rs` reads real `.mllev` map files and byte-compares `Repository::restore`
→ re-`store` to the original bytes — the `storage` analogue of `mll_fs`'s
`data_unpacked_oracle.rs`. Env-gated (`KDR_MAPS`, defaulting to the mounted T7 drive path); skips
cleanly when the game data isn't present.
```bash
KDR_MAPS=/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps \
  cargo test -p storage --test mllev_ground_truth
```
Current results: **32/32 maps** have their first mesh repository round-trip byte-exact, and **all
216/216 repositories in `bar.mllev`** (the full mesh array of one map, walked end-to-end)
re-serialize identically to the original bytes.

## Port ledger — `oracle/portmap.json`
The source of truth mapping each **original mangled export** (`Storage::*`, e.g.
`?store@Repository@Storage@@…`) → our Rust symbol → oracle → status. It is both the
**completeness checklist** (all 58 exports, grouped into 5 classes: `Repository`,
`PersistentBase`, `Registry`, `RepositoryIteratorBase`, `RepositoryConstIteratorBase`) and the
Rosetta Stone for porting `vis`/`vis_mesh` later (they register the concrete object classes
`Storage` frames but doesn't decode). Verified by `tools/check_exports.py`, which was extended in
this task to recognize `Storage`'s own top-level namespace (`@Storage@@`) alongside the MiST Land
Library's `@mll@@` namespaces — some `Storage` exports embed `@io@mll@@` in their *signature*
(via `obinstream`/`ibinstream` stream arguments), which the tool is careful not to mistake for
`mll` ownership:
```bash
python3 tools/check_exports.py /tmp/Storage_copy.dll crates/storage/oracle/portmap.json
```

## `mutual` — absorbed, not a separate module
The engine's `mutual.dll` provides RTTI (`class_info` identity/`name()`/`parent()`/comparisons)
that `Storage::Registry` consumes to resolve serialized class names. Rather than a separate
`mutual` crate, that role is folded directly into `storage::registry::Registry` +
`storage::class_info::ClassInfo` (name, parent, level, `is_a` parent-chain walk) — the same
observable behavior with one fewer crate boundary, since `mutual`'s only consumer in this part of
the engine is `Storage`.

## Layout
```
src/       class_info, error, persistent, registry, repository, slot, version
tests/     unit tests (inline, per src/*.rs) + mllev_ground_truth.rs (byte-exact oracle)
recon/     RECON.md (idalib recon of the original DLL), FORMAT.md (.mllev grammar, byte-verified)
oracle/    portmap.json (ledger), KNOWN_DIVERGENCES.md
```
