# vis — the `[Vis.*]` scene/geometry object model (Rust port of `vis.dll`)

Port of the KDR/ВЗ:ПИ 1.64 engine's `vis.dll`: the **serializable scene/geometry object model** —
the ~13 concrete `Storage::PersistentBase` subclasses whose `store`/`from_slot` fill Storage's opaque
object bodies. **NOT a graphics renderer** (no wgpu/DirectDraw; rasterization + ray-tracing live in
`vis_mesh`/`kdgame`). Pure safe Rust (`#![forbid(unsafe_code)]`), built on `crates/storage/`.

- Recon (field schemas, Channel model, Storage integration): `recon/RECON.md`
- Ledger: `oracle/portmap.json` (395 exports → 13 classes); divergences: `oracle/KNOWN_DIVERGENCES.md`

## Layout
`algebra.rs` POD value types (Point2/3, Vector3, Quaternion, Matrix3) ·
`optionset.rs` order-preserving key/value bag · `channel.rs` ChannelBase + 7 `Channel<T>` ·
`node.rs`/`piece.rs`/`shape.rs`/`particles.rs`/`material.rs`/`polygroup.rs`/`animtrack.rs` the
concrete classes · `registry.rs` `register_all` (typed factories, byte-exact type-table order).
References are a `u32` junction id (`storage::slot::Ref`, null `0xFFFFFFFF`); resolution isn't needed
for a byte-exact round-trip.

## Tests & oracle
`cargo test -p vis` — hermetic by default (unit round-trips + `tests/synthetic_roundtrip.rs` for all
13 classes). With `<диск с играми>` mounted (or `$KDR_MAPS` set) the env-gated
`tests/mllev_vis_oracle.rs` restores the 32 real `.mllev` maps through the **typed** factories and
asserts byte-exact re-serialization of the 7 golden classes (+ depth walk + sabotage). The shipped
`[Vis.Shape]` OptionSets are all **non-empty** and round-trip byte-exact — empirical proof that the
order-preserving `Vec` model reproduces the original STLport hash wire-order (KNOWN_DIVERGENCES §2).

Checker: `python3 tools/check_exports.py <vis.dll> crates/vis/oracle/portmap.json`
