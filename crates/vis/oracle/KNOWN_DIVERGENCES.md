# vis — known divergences vs the original (documented, intentional)

Functional-reimpl policy: the serialized `[Vis.*]` object model is reproduced **byte-exact** where
golden data exists; runtime-only machinery is not reproduced. Each entry says what differs, why, and
how it was verified.

1. **Reference encoding (the one foundational finding).** A `Storage::PtrJunction` reference in an
   object body is a single little-endian `u32`; the null reference is `0xFFFF_FFFF`. Determined by
   solving the ref width from 3098 real `[Vis.*]` bodies across all 32 `.mllev` maps (Node.parent_ref
   all null; Shape's 2 refs + 23000 Channel piece_refs all non-null) and corroborated by decompiling
   Storage's slot. We preserve the raw id verbatim (`storage::slot::Ref`); we do NOT resolve it to an
   object pointer — unnecessary for a byte-exact round-trip, and the runtime child/channel lists are
   rebuilt from refs, not serialized (RECON §3d).

2. **OptionSet ordering.** The original iterates STLport `hash_map` buckets (`h = h*5 + ch`,
   `_Stl_prime` sizing), so the on-wire option order is hash order. We preserve **wire order** (an
   ordered `Vec<(String, OptionValue)>`), so a restore→store is byte-exact **by construction** —
   **empirically confirmed against all 5750 non-empty `[Vis.Shape]` OptionSets in the shipped maps**
   (which proves the order-preserving model reproduces the original STLport hash wire-order for the
   real data). Reproducing STLport's hash order from scratch would only be needed to author
   brand-new OptionSets that were never on disk (deferred; see §4 for what remains golden-unbacked).

3. **Option scalar tag labelling.** Tags 1/3/4 are three 4-byte scalars (bool/integer/float). All are
   4 bytes, so byte-identical regardless of which; we keep the exact tag (`OptionValue::Scalar{tag}`)
   and preserve it verbatim. The bool/int/float labelling (RECON §8 Q2) is deferred — it does not
   affect bytes and only matters for a semantically-typed authoring API.

4. **Six classes + one field have NO golden data → synthetic round-trip only.** Absent from all 32
   shipped maps: `Particles`, `PolyGroup`, `AnimTrack`, `Channel<UInt>`, `Channel<Float>`,
   `Channel<TexCoord3>`; also every shipped `Material.body` is the empty string (§8). These paths are
   verified by `tests/synthetic_roundtrip.rs` (build a populated instance → store→restore→store ==
   identity) + conformance to the decompiled RECON §5 layout, not by golden bytes. (Non-empty
   OptionSets are NOT in this list: all 5750 `[Vis.Shape]` OptionSets in the shipped maps are
   non-empty and round-trip byte-exact — see §2 — so the populated-OptionSet path is golden-backed.)
   If a future asset (packed `.mll*` model / animation file) contains the map-absent classes, promote
   them into the map oracle.

5. **AnimTrack version.** Fixed `{major:0, minor:1}` (vis.dll globals `dword_10025050`/`dword_10025054`,
   confirmed by decompiling `AnimTrack::store`). The original throws `AnimError` on a version mismatch;
   we assert the known version on restore and re-emit the constant on store.

6. **PolyGroup name case.** The original lower-cases the name in a `tolower` loop on read; we do the
   same in `from_slot` and write it verbatim, so an in-memory instance round-trips identically.

7. **ChannelMerger is not ported.** A runtime channel merge/interp helper (matrix-difference blend),
   never serialized (RECON §2/§8 Q7). Out of scope for the object model; relevant only if we port
   animation blending.

8. **`Material.body` semantics.** The "body" string is a material/shader definition; its internal
   format is opaque to us (a `vis_mesh`/renderer concern, RECON §8 Q5) and preserved verbatim.
   Empty in all shipped data — so the non-empty-body path is exercised only synthetically (§4).

9. **Abstract bases.** `[Vis.ChannelBase]` and `[Vis.Piece]` are registered (for the parent chain /
   `is_a`) with a `RawPersistent` factory that is never invoked — they carry no `PersistentClassImpl`
   in the original and never appear as top-level objects in a stream.
