//! Turns a parsed `.SKIN` ([`crate::model::skn2::Skin`]) into a deformable mesh, and deforms it
//! against a [`crate::model::pose::Pose`].
//!
//! # Why the on-disk vertex position is never read
//!
//! Every one of the 1,122,778 vertices across all 540 shipped `SKN2` files stores `(0, 0, 0)` as
//! its position (measured directly, not assumed) — `SkinVertex::position` is an accumulator
//! `sub_4562D0` zeroes at load time and `sub_4567C0` fills in by skinning; it is never the real
//! geometry. The real per-vertex geometry lives entirely in the skinning section's weight blocks,
//! as a per-influence offset already expressed in *that influence's bone's local space* (the
//! exporter premultiplied by the inverse bind matrix, so no separate bind pose is ever needed —
//! see [`Skin`]'s own doc for why a `.SKIN` carries no transforms at all). This module reads the
//! influences directly from there; it never touches [`SkinVertex::position`].
//!
//! # The skinning section, decoded (`sub_4567C0` / `sub_455950` / `sub_4562D0`)
//!
//! One `bindCount` [`BoneBind`] record exists per vertex, in an order that has **no relationship**
//! to (piece, vertex) order — each record instead carries its own placement:
//!
//! * `pad0` is the target **piece index**, `pad1` the target **vertex index within that piece**
//!   (`sub_4562D0`: `dst = pieces[pad0].vertexArray + 44*pad1`). A prior port assumption that
//!   `pad1` was a *global* vertex index disagreed with measured data on 984,949 of 1,486,789
//!   records — this module places every influence list by `(pad0, pad1)` explicitly, never by
//!   bind-record order or a running counter.
//! * The record's **influence count is the number of non-empty `bone_slots`**, not `pad0` and not
//!   any field of the weight entry itself. On all 540 shipped files this count is always a
//!   contiguous prefix of the 5 slots (slot `0..count` filled, `count..5` empty) — measured with
//!   an independent byte-follower before writing this reader, not assumed — which is what lets
//!   influence `i`'s bone name be read straight off `bone_slots[i]`.
//! * That count selects which of the 5 weight buckets (`bucket_counts[k]`, `k = count - 1`) the
//!   record's weights live in; the next unconsumed entry in that bucket (buckets are consumed in
//!   file order, each with its own cursor — [`build`] mirrors this with one cursor per bucket, so
//!   two records with different influence counts interleaved in the file draw from independent
//!   positions rather than a single shared counter) supplies `count` groups of 5 floats:
//!   `(x, y, z, weight, boneIndexRaw)`. `(x, y, z)` is the bone-local offset, `weight` the blend
//!   weight. `boneIndexRaw` is **measured to be bit-exact zero on every one of the 1,486,789
//!   shipped influences** — the engine resolves the bone by *name* (`bone_slots[i]`), not by this
//!   field, so it is read and discarded, never used to pick a bone. Building a numeric mutation
//!   that plugs it in as a bone selector instead of the name is exactly the failure mode
//!   [`build`]'s tests guard against.
//! * Vertex weights sum to `1.0` (measured, not assumed) and the deformation is a literal weighted
//!   sum of per-influence transforms — see [`SkinMesh::deform`] for the formula, unchanged from
//!   `sub_4567C0`.
//!
//! # Coverage and duplicates are not errors (`sub_4562D0`)
//!
//! A vertex no bind record ever targets, and two bind records targeting the same vertex, are both
//! valid input here, not [`SkinMeshError`]s — see that type's own doc for the full reasoning
//! (short version: `sub_4562D0`'s destination is a plain zeroed accumulator with no coverage
//! bookkeeping, so the original tolerates both shapes, and this port refusing to would make it
//! stricter than the engine it ports). What *is* still an error is `pad0`/`pad1` actually pointing
//! outside the piece/vertex arrays they index — there is no original behavior to reproduce for
//! that, only undefined behavior in the source engine.
//!
//! # Normals and vertex color
//!
//! `sub_4567C0` never touches the normal (left zeroed) or a per-vertex color (always
//! `0xFFFFFFFF`); this module reproduces that by simply not skinning normals at all — there is no
//! normal field anywhere below [`MeshPiece`].
//!
//! # Bones are matched to a pose by name, not by a shared index space
//!
//! A `.SKIN` and the `.SKEL` clip that poses it share bones only by name (see
//! [`crate::model::pose`]'s own doc) — there is no shared numbering. [`SkinMesh::bind_to`] does
//! that name resolution once, case-insensitively (the shipped corpus has stray capitalization —
//! e.g. `women_army`'s clips are missing 4 of the 633 bones its skin's other clips carry, entirely
//! by omission, not a spelling mismatch, and that omission is not an error: see
//! [`SkinMesh::bind_to`]'s doc for the identity-transform fallback this produces) and hands back a
//! cheap [`BoneBinding`] (bone index -> pose bone index) that [`SkinMesh::deform`] can be called
//! against every frame without redoing any string comparison. A [`BoneBinding`] stays valid for
//! every [`Pose`] sampled from the *same* [`Clip`](crate::model::pose::Clip) (the bone name list
//! is fixed per clip), so the intended calling pattern is: bind once per clip switch, deform once
//! per frame.
//!
//! # Performance
//!
//! [`SkinMesh::deform`] allocates nothing, and the mesh it walks is laid out for exactly that: a
//! per-vertex `Vec<Influence>` (measured: ~1.1 million of them across the shipped corpus, most
//! holding a single element) would mean `deform` chases a separate heap pointer for every single
//! vertex, every frame, across dozens of on-screen characters. Instead [`SkinMesh::build`]
//! flattens every piece's influences into one contiguous `Vec<Influence>` plus a `(start, len)`
//! range per vertex ([`SkinMesh`]'s private fields) — the per-vertex `Vec`s only ever exist as a
//! transient scratch structure inside `build` itself (once per mesh load, not per frame) before
//! being copied into that flat shape. [`DeformedMesh::for_mesh`] preallocates one output
//! `Vec<Vec3>` per piece up front, and `deform` only ever writes through existing indices into it.

use std::collections::HashMap;
use std::error::Error;
use std::fmt;

use glam::Vec3;
use vis::algebra::{Matrix3, Point2, Point3, Quaternion, Vector3};
use vis::optionset::OptionSet;
use vis_mesh::mesh::{Mesh as VisMesh, MeshMaterial, MeshNode, RawPiece};

use super::pose::Pose;
use super::skn2::Skin;

/// One vertex's contribution from one bone: a bone-local offset (already relative to that bone's
/// bind pose — see the module doc) blended in by `weight`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Influence {
    /// Index into the owning [`SkinMesh::bone_names`] — **not** a pose bone index; see
    /// [`SkinMesh::bind_to`] for how the two are connected.
    pub bone: usize,
    pub offset: Vec3,
    pub weight: f32,
}

/// One piece's render-time-static data: an SKN2 piece's name doubles as its material name (see
/// [`crate::model::skn2::SkinPiece`]'s doc), its index list, and its per-vertex UVs. Positions are
/// deliberately absent here — they only exist post-deformation, in a [`DeformedMesh`].
#[derive(Debug, Clone, PartialEq)]
pub struct MeshPiece {
    pub material: String,
    /// Triangle list, copied verbatim from the source [`crate::model::skn2::SkinPiece`].
    pub indices: Vec<u16>,
    /// One UV per vertex, same order and length as this piece's vertex count.
    pub uvs: Vec<[f32; 2]>,
}

/// A deformable mesh built from a parsed `.SKIN`: static per-piece geometry (indices, UVs) plus,
/// per vertex, the list of bone influences [`SkinMesh::deform`] blends together. See the module
/// doc for the whole derivation and the "Performance" section for why influences are stored as one
/// flat buffer rather than a `Vec` per vertex.
#[derive(Debug, Clone, PartialEq)]
pub struct SkinMesh {
    pieces: Vec<MeshPiece>,
    /// Every piece's influences, concatenated: piece-major, then vertex-minor within a piece, in
    /// the same order [`Self::vertex_ranges`] and [`Self::piece_vertex_offset`] index into it.
    influences: Vec<Influence>,
    /// One `(start, len)` range into [`Self::influences`] per vertex, in the same piece-major,
    /// vertex-minor order. A vertex no bind record targeted (see the module doc) simply gets
    /// `len == 0` here, rather than being absent or an error.
    vertex_ranges: Vec<(u32, u32)>,
    /// `piece_vertex_offset[piece] + local_vertex` is the index into [`Self::vertex_ranges`] (and,
    /// transitively, the flat vertex ordering [`Self::influences`] and [`DeformedMesh`] both use)
    /// for vertex `local_vertex` of `pieces[piece]`.
    piece_vertex_offset: Vec<u32>,
    /// Distinct exact bone-name strings this mesh's bind records reference, in sorted order — the
    /// same order [`Influence::bone`] indexes into and [`SkinMesh::bind_to`] resolves against a
    /// [`Pose`]. "Distinct" is exact-string dedup, not case-folded: the shipped corpus has stray
    /// capitalization (see [`SkinMesh::bind_to`]'s doc), so the same physical bone spelled two
    /// different ways within one file produces two entries here. That has no effect on the result
    /// — [`SkinMesh::bind_to`] matches each entry against the pose case-insensitively regardless,
    /// so both variants resolve to the same pose bone — it just means this list is not guaranteed
    /// to be one entry per physical bone.
    bone_names: Vec<String>,
}

/// Why [`SkinMesh::build`] could not turn a parsed [`Skin`] into a mesh.
///
/// Two shapes a prior version of this reader treated as hard errors — a vertex no bind record ever
/// targets, and two bind records targeting the same vertex — are deliberately **not** represented
/// here at all anymore: `sub_4562D0`'s destination is a plain pointer
/// (`pieces[pad0].vertexArray + 44*pad1`) into an accumulator the original already zeroed, with no
/// coverage bookkeeping of any kind. The original therefore loads both shapes without complaint —
/// an unbound vertex simply stays at the zeroed origin, and a duplicate simply ends up holding
/// whichever bind record wrote it last (a second store to the same address, not a merge across
/// records) — so rejecting either would make this port stricter than the engine it ports. Neither
/// shape is observed on the shipped 540-file corpus (see the corpus test), but modded data is not
/// bound by that.
///
/// What *is* still a hard error is `pad0`/`pad1` pointing outside the arrays those pointers
/// actually index (`PieceIndexOutOfRange`, `VertexIndexOutOfRange`) — there is no original
/// behavior to reproduce for a pointer past the end of an array, only undefined behavior in the
/// source engine, so refusing to guess is the safer answer. The remaining variants
/// (`ZeroInfluenceBind`, `NonPrefixBoneSlots`, `WeightBlockExhausted`, `UnknownBoneSlot`) are a
/// different kind of problem from placement/coverage: they catch a bind record whose *encoding
/// itself* disagrees with the fixed shape `sub_455950`'s bucket layout assumes (measured to hold on
/// every one of the 540 shipped files), not "a vertex nobody happened to claim".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkinMeshError {
    /// A bind record names zero bones. Every shipped vertex is skinned to at least one.
    ZeroInfluenceBind { bind_index: usize },
    /// A bind record's non-empty `bone_slots` are not a contiguous run starting at slot 0 — the
    /// assumption `Influence` index `i`'s name is `bone_slots[i]` only holds for a prefix. Never
    /// observed on the shipped corpus (see the module doc); guarded rather than assumed.
    NonPrefixBoneSlots { bind_index: usize },
    /// The weight bucket a bind record's influence count selects ran out of entries — would only
    /// happen if a record's influence count disagreed with `bucket_counts`, which [`Skin::parse`]
    /// already cross-checks in aggregate; kept as a defensive per-bucket guard.
    WeightBlockExhausted { bind_index: usize, bucket: usize },
    /// `pad0` (piece index) names a piece the file does not have.
    PieceIndexOutOfRange {
        bind_index: usize,
        pad0: u32,
        piece_count: usize,
    },
    /// `pad1` (vertex index within the named piece) is outside that piece's vertex count.
    VertexIndexOutOfRange {
        bind_index: usize,
        piece: usize,
        pad1: u32,
        vertex_count: usize,
    },
    /// A bind record's non-empty slot names a bone [`Skin::bone_names`] itself did not collect.
    /// Provably unreachable through the public API today — both this reader and
    /// [`Skin::bone_names`] derive their bone set from the exact same `binds` list, so they cannot
    /// disagree by construction — kept as a proper `Err` rather than the `.expect` panic a prior
    /// version of this reader used here, so a future change to either side that broke the
    /// invariant would surface as a `Result`, not an unwind.
    UnknownBoneSlot {
        bind_index: usize,
        slot_index: usize,
        name: String,
    },
}

impl fmt::Display for SkinMeshError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SkinMeshError::ZeroInfluenceBind { bind_index } => {
                write!(formatter, "bind record {bind_index} names zero bones")
            }
            SkinMeshError::NonPrefixBoneSlots { bind_index } => write!(
                formatter,
                "bind record {bind_index}'s non-empty bone slots are not a contiguous prefix"
            ),
            SkinMeshError::WeightBlockExhausted { bind_index, bucket } => write!(
                formatter,
                "bind record {bind_index}: weight bucket {bucket} ran out of entries"
            ),
            SkinMeshError::PieceIndexOutOfRange {
                bind_index,
                pad0,
                piece_count,
            } => write!(
                formatter,
                "bind record {bind_index}: piece index {pad0} outside {piece_count} pieces"
            ),
            SkinMeshError::VertexIndexOutOfRange {
                bind_index,
                piece,
                pad1,
                vertex_count,
            } => write!(
                formatter,
                "bind record {bind_index}: vertex index {pad1} outside piece {piece}'s \
                 {vertex_count} vertices"
            ),
            SkinMeshError::UnknownBoneSlot {
                bind_index,
                slot_index,
                name,
            } => write!(
                formatter,
                "bind record {bind_index}, slot {slot_index}: bone {name:?} was not collected \
                 into bone_names"
            ),
        }
    }
}

impl Error for SkinMeshError {}

impl SkinMesh {
    /// Builds a deformable mesh from an already-parsed `.SKIN`. See the module doc for the full
    /// derivation this mirrors (`sub_4562D0`'s placement, `sub_455950`'s bucket layout,
    /// `sub_4567C0`'s influence shape), and [`SkinMeshError`]'s doc for exactly which shapes are
    /// errors and which (coverage, duplicates) are valid input reproducing the original's
    /// behavior.
    pub fn build(skin: &Skin) -> Result<Self, SkinMeshError> {
        let bone_names: Vec<String> = skin.bone_names().into_iter().map(str::to_owned).collect();
        let bone_index: HashMap<&str, usize> = bone_names
            .iter()
            .enumerate()
            .map(|(index, name)| (name.as_str(), index))
            .collect();

        // Temporary, per-vertex influence lists -- built once here at load time, then flattened
        // below into the persisted shape `SkinMesh` actually keeps (see the module doc's
        // "Performance" section). A vertex's entry starts empty and, per `sub_4562D0`'s zeroed
        // accumulator, simply STAYS empty if no bind record ever targets it: `deform` then sums
        // zero influences to `Vec3::ZERO`, exactly where the original leaves an unbound vertex.
        let mut per_vertex_influences: Vec<Vec<Vec<Influence>>> = skin
            .pieces
            .iter()
            .map(|piece| vec![Vec::new(); piece.vertices.len()])
            .collect();

        // One cursor per weight bucket (`k = influence_count - 1`) -- `sub_455950` fills each
        // bucket in file order, and multiple bind records with the same influence count draw from
        // it in that same order, independently of any other bucket's cursor.
        let mut cursors = [0usize; 5];
        for (bind_index, bind) in skin.skinning.binds.iter().enumerate() {
            let nonempty = bind
                .bone_slots
                .iter()
                .filter(|slot| !slot.is_empty())
                .count();
            if nonempty == 0 {
                return Err(SkinMeshError::ZeroInfluenceBind { bind_index });
            }
            let is_prefix = bind.bone_slots[..nonempty]
                .iter()
                .all(|slot| !slot.is_empty())
                && bind.bone_slots[nonempty..]
                    .iter()
                    .all(|slot| slot.is_empty());
            if !is_prefix {
                return Err(SkinMeshError::NonPrefixBoneSlots { bind_index });
            }

            let bucket = nonempty - 1;
            let cursor = cursors[bucket];
            let entry = skin.skinning.weight_blocks[bucket]
                .get(cursor)
                .ok_or(SkinMeshError::WeightBlockExhausted { bind_index, bucket })?;
            cursors[bucket] += 1;

            let piece_index = bind.pad0 as usize;
            let piece =
                skin.pieces
                    .get(piece_index)
                    .ok_or(SkinMeshError::PieceIndexOutOfRange {
                        bind_index,
                        pad0: bind.pad0,
                        piece_count: skin.pieces.len(),
                    })?;
            let vertex_index = bind.pad1 as usize;
            if vertex_index >= piece.vertices.len() {
                return Err(SkinMeshError::VertexIndexOutOfRange {
                    bind_index,
                    piece: piece_index,
                    pad1: bind.pad1,
                    vertex_count: piece.vertices.len(),
                });
            }

            let mut vertex_influences = Vec::with_capacity(nonempty);
            for (slot_index, slot_name) in bind.bone_slots[..nonempty].iter().enumerate() {
                let bone = *bone_index.get(slot_name.as_str()).ok_or_else(|| {
                    SkinMeshError::UnknownBoneSlot {
                        bind_index,
                        slot_index,
                        name: slot_name.clone(),
                    }
                })?;
                let base = slot_index * 5;
                // `entry[base + 4]` is the raw bone-index float -- measured bit-exact zero on the
                // whole shipped corpus and deliberately never read here; the bone is `slot_name`,
                // resolved by name just above. See the module doc.
                vertex_influences.push(Influence {
                    bone,
                    offset: Vec3::new(entry[base], entry[base + 1], entry[base + 2]),
                    weight: entry[base + 3],
                });
            }

            // `sub_4562D0`'s destination is a plain pointer: a later bind record targeting the
            // same vertex overwrites whatever an earlier one wrote here, the same as a second
            // store to the same address -- not a merge across records, and not an error. See
            // `SkinMeshError`'s doc.
            per_vertex_influences[piece_index][vertex_index] = vertex_influences;
        }

        // Flatten into the persisted shape: one contiguous `Influence` buffer plus a `(start,
        // len)` range per vertex, instead of keeping one small heap-allocated `Vec` per vertex
        // around for `deform` to chase every frame (see the module doc's "Performance" section).
        let total_influences: usize = per_vertex_influences.iter().flatten().map(Vec::len).sum();
        let mut influences = Vec::with_capacity(total_influences);
        let mut vertex_ranges = Vec::with_capacity(skin.vertex_count());
        let mut piece_vertex_offset = Vec::with_capacity(skin.pieces.len());
        for piece_influences in &per_vertex_influences {
            piece_vertex_offset.push(vertex_ranges.len() as u32);
            for vertex_influences in piece_influences {
                let start = influences.len() as u32;
                influences.extend_from_slice(vertex_influences);
                vertex_ranges.push((start, vertex_influences.len() as u32));
            }
        }

        let pieces = skin
            .pieces
            .iter()
            .map(|piece| MeshPiece {
                material: piece.name.clone(),
                indices: piece.indices.clone(),
                uvs: piece.vertices.iter().map(|vertex| vertex.uv).collect(),
            })
            .collect();

        Ok(SkinMesh {
            pieces,
            influences,
            vertex_ranges,
            piece_vertex_offset,
            bone_names,
        })
    }

    #[must_use]
    pub fn pieces(&self) -> &[MeshPiece] {
        &self.pieces
    }

    /// Distinct bone names this mesh's bind records reference, in the same order
    /// [`Influence::bone`] indexes into. See this field's doc on [`SkinMesh`] itself for what
    /// "distinct" does and does not guarantee.
    #[must_use]
    pub fn bone_names(&self) -> &[String] {
        &self.bone_names
    }

    /// Vertex count of one piece — same as `pieces()[piece].uvs.len()`, exposed directly so a
    /// caller sizing a per-vertex buffer doesn't have to reach through [`MeshPiece`].
    #[must_use]
    pub fn vertex_count(&self, piece: usize) -> usize {
        self.pieces[piece].uvs.len()
    }

    /// The influence list for one vertex of one piece. Empty when no bind record targeted this
    /// vertex — see the module doc's "Coverage and duplicates" section; that is valid data, not a
    /// marker of anything having gone wrong.
    #[must_use]
    pub fn influences(&self, piece: usize, vertex: usize) -> &[Influence] {
        let flat_vertex = self.piece_vertex_offset[piece] as usize + vertex;
        let (start, len) = self.vertex_ranges[flat_vertex];
        let start = start as usize;
        &self.influences[start..start + len as usize]
    }

    /// Resolves this mesh's bones against a [`Pose`] by name (case-insensitive — the shipped
    /// corpus has stray capitalization; see the module doc), once, cheaply reusable every frame
    /// the same [`Pose`]-producing clip stays active. A mesh bone the pose does not name (the
    /// `women_army` case in the module doc) maps to `None`; [`SkinMesh::deform`] then treats that
    /// influence as an identity transform (bone-local offset passed through unchanged) rather than
    /// dropping it, since a vertex missing one of several influences would otherwise be pulled
    /// off-model by the remaining ones' weights alone.
    #[must_use]
    pub fn bind_to(&self, pose: &Pose) -> BoneBinding {
        let pose_index = self
            .bone_names
            .iter()
            .map(|name| pose.index_of(name))
            .collect();
        BoneBinding { pose_index }
    }

    /// `sub_4567C0`'s deformation, applied to every vertex of every piece:
    /// `position = Σ_i weight_i · bone_i.transform_point(offset_i)`, calling
    /// [`crate::model::pose::BonePose::transform_point`] directly (row-vector /
    /// quaternion-conjugate convention — see that function's doc) rather than reimplementing its
    /// arithmetic here. A bone [`SkinMesh::bind_to`] could not resolve against the pose has no
    /// [`crate::model::pose::BonePose`] to call that method on at all, so it takes the explicit
    /// identity branch below (offset passed through unchanged) instead.
    ///
    /// `out` must have been built from *this* mesh (typically via [`DeformedMesh::for_mesh`]) —
    /// its per-piece vertex counts are assumed, not reverified, to keep this allocation-free on
    /// the hot path; a debug build catches a mismatch via the slice index bounds check instead of
    /// silently writing the wrong shape.
    pub fn deform(&self, pose: &Pose, binding: &BoneBinding, out: &mut DeformedMesh) {
        self.accumulate(out, |influence| match binding.pose_index[influence.bone] {
            Some(pose_bone) => pose.bone(pose_bone).transform_point(influence.offset),
            None => influence.offset,
        });
    }

    /// [`Self::deform`] with EVERY bone taken as the identity transform: `position =
    /// Σ_i weight_i · offset_i`, leaving each vertex in its influencing bone's own local space.
    ///
    /// This is the only meaningful "unposed" geometry a `.SKIN` has (the module doc: the on-disk
    /// vertex positions are all bit-exact zero), and it is meaningful precisely when a mesh's
    /// influences all name ONE bone — then the result is that bone's local-space mesh, ready to be
    /// placed by a single matrix instead of re-skinned per frame.
    ///
    /// That is the shape every held prop ships in. Measured over the 49 distinct `hold_model`
    /// values in `Scripts/Logic/weapons.txt`, resolved through the overlay tree: **49/49 parse,
    /// 49/49 carry exactly ONE bone, and that bone is named `Bip01 R Hand`** — the same bone
    /// `sub_444CB0` hardcodes as the attachment point ([`crate::model::attachment::HELD_ITEM_BONE`])
    /// — with exactly one influence per vertex and weight `1.0` on every one of them. So a weapon's
    /// vertices are authored directly in the wielder's right-hand bone space, and
    /// `objWorld ∘ boneMatrix` applied to these positions is the whole placement chain.
    ///
    /// Same `out` contract as [`Self::deform`], and allocation-free for the same reason.
    pub fn rest_positions(&self, out: &mut DeformedMesh) {
        self.accumulate(out, |influence| influence.offset);
    }

    /// The weighted-sum walk both [`Self::deform`] and [`Self::rest_positions`] are: one pass over
    /// the flattened per-vertex influence ranges, with only the per-influence transform differing.
    /// Split out so the two cannot drift apart in accumulation order, weighting or output layout —
    /// the only difference between them is the closure.
    fn accumulate(&self, out: &mut DeformedMesh, transform: impl Fn(&Influence) -> Vec3) {
        let mut flat_vertex = 0usize;
        for out_piece in &mut out.pieces {
            for out_slot in out_piece.iter_mut() {
                let (start, len) = self.vertex_ranges[flat_vertex];
                let start = start as usize;
                let mut position = Vec3::ZERO;
                for influence in &self.influences[start..start + len as usize] {
                    position += transform(influence) * influence.weight;
                }
                *out_slot = position;
                flat_vertex += 1;
            }
        }
    }
}

/// Identity `base_matrix3` (the engine's 4x4, row-vector convention — see
/// [`vis_mesh::mesh::MeshNode`]).
const IDENTITY_MATRIX: Matrix3 = Matrix3([
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
]);
/// Identity rotation in [`vis::algebra::Quaternion`]'s in-memory `[x, y, z, w]` order (the stream
/// stores `(w, x, y, z)`; that reorder is that type's own business).
const IDENTITY_ROTATION: Quaternion = Quaternion([0.0, 0.0, 0.0, 1.0]);

impl SkinMesh {
    /// Converts this skinned mesh — **in the one concrete pose already baked into `deformed`** —
    /// into the runtime mesh model `vis_mesh` loads, ready for
    /// [`vis_mesh::mesh::Mesh::to_masce`] to serialize as the `MASCEV04` stream the original
    /// `Vis::MeshMgr::embedMesh(name, istream&)` accepts.
    ///
    /// # Why the conversion is of a POSED mesh, and cannot be anything else
    ///
    /// Two measurements decide this, neither of them a preference:
    ///
    /// 1. **A `.SKIN` has no unposed geometry to convert.** All 1 122 778 shipped vertex positions
    ///    are bit-exact `(0, 0, 0)` (see the module doc); the geometry exists only as per-influence
    ///    offsets expressed in each influence's *bone-local* space. An "unposed" conversion would
    ///    therefore emit a mesh of coincident origin vertices — every triangle degenerate, every
    ///    `traceRay` a miss — which would make the differential oracle compare `-1` against `-1`
    ///    and prove nothing.
    /// 2. **A `MASCEV04` mesh cannot express smooth skinning at all.** Its unit of geometry is a
    ///    `[Vis.Shape]` bound to exactly ONE `[Vis.Node]`; a vertex cannot be shared between bones.
    ///    Across the shipped `SKN2` corpus **26.4% of vertices are influenced by more than one
    ///    bone** (296 336 of 1 122 778: 21.9% by two, 3.3% by three, 0.8% by four, 0.3% by five),
    ///    spread over 263 of the 540 files — so splitting pieces per bone to keep a skeleton is not
    ///    available either. Independently, all 3162 `MASCEV04` repositories that actually ship
    ///    (inside the `.mllev` maps) carry **exactly one `[Vis.Node]` each**: the format is used as
    ///    a rigid, already-posed mesh in the original engine too.
    ///
    /// So the conversion bakes the deformation into model space and emits one identity root node,
    /// one `[Vis.Shape]` per `SKN2` piece bound to it, and one `[Vis.Material]` per piece named
    /// after that piece's material — which is exactly the shape of every shipped mesh.
    ///
    /// Normals are deliberately absent — and this is the ONE structural difference from a shipped
    /// mesh, so it is spelled out rather than left implicit: all **7324** `[Vis.Shape]`s inside the
    /// 32 shipped `.mllev` maps carry four channels (`indices`/`uv`/`xyz`/`normal`), while this
    /// conversion emits three. The original's loader accepts the result and traces it identically
    /// (`crates/vis_mesh/oracle/DEFERRED-ORACLE.md` §5), so "engine-valid" holds; "byte-structurally
    /// like a shipped mesh" does not.
    ///
    /// Writing the channel would mean inventing its contents: `sub_4567C0` (the skinning loop)
    /// never touches the normal, leaving it zeroed (the module doc's "Normals and vertex color"
    /// section), so the only faithful value available is a zero vector per vertex — a channel of
    /// degenerate normals, which claims more than "absent" does while carrying no more
    /// information. `traceRay` reads neither.
    ///
    /// `deformed` must have been produced from THIS mesh (see [`DeformedMesh::for_mesh`]);
    /// `name` labels the root node and prefixes the per-shape names, mirroring the shipped
    /// `DynObj` / `DynObj_0` convention.
    #[must_use]
    pub fn to_vis_mesh(&self, deformed: &DeformedMesh, name: &str) -> VisMesh {
        let materials = self
            .pieces
            .iter()
            .map(|piece| MeshMaterial {
                name: piece.material.clone(),
                options: OptionSet::new(),
            })
            .collect();
        let raw_pieces = self
            .pieces
            .iter()
            .enumerate()
            .map(|(index, piece)| RawPiece {
                name: format!("{name}_{index}"),
                node_index: 0,
                material_index: index as u32,
                vertices: deformed
                    .piece(index)
                    .iter()
                    .map(|position| Point3([position.x, position.y, position.z]))
                    .collect(),
                normals: Vec::new(),
                tex_coords: piece.uvs.iter().map(|&[u, v]| Point2([u, v])).collect(),
                indices: piece.indices.clone(),
            })
            .collect::<Vec<RawPiece>>();
        VisMesh {
            name: raw_pieces
                .first()
                .map(|piece| piece.name.clone())
                .unwrap_or_default(),
            nodes: vec![MeshNode {
                name: name.to_owned(),
                parent: None,
                rest_rotation: IDENTITY_ROTATION,
                rest_translation: Vector3([0.0, 0.0, 0.0]),
                pre_rotate: IDENTITY_MATRIX,
                pre_translate: IDENTITY_MATRIX,
                post_transform: IDENTITY_MATRIX,
            }],
            materials,
            poly_groups: Vec::new(),
            raw_pieces,
        }
    }
}

/// A one-time name resolution of a [`SkinMesh`]'s bones against a [`Pose`] — see
/// [`SkinMesh::bind_to`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoneBinding {
    /// One entry per [`SkinMesh::bone_names`] entry, same order.
    pose_index: Vec<Option<usize>>,
}

/// Output buffer for [`SkinMesh::deform`]: one deformed model-space position per vertex, laid out
/// piece-by-piece exactly like [`SkinMesh::pieces`]. Reused frame to frame — see
/// [`DeformedMesh::for_mesh`] and the module doc's "Performance" section.
#[derive(Debug, Clone, PartialEq)]
pub struct DeformedMesh {
    pieces: Vec<Vec<Vec3>>,
}

impl DeformedMesh {
    /// Preallocates one zero-filled position buffer per piece of `mesh`, sized to that piece's
    /// vertex count. Call once per [`SkinMesh`] instance (not per frame) and reuse the result
    /// across every [`SkinMesh::deform`] call for that mesh.
    #[must_use]
    pub fn for_mesh(mesh: &SkinMesh) -> Self {
        let pieces = mesh
            .pieces
            .iter()
            .map(|piece| vec![Vec3::ZERO; piece.uvs.len()])
            .collect();
        Self { pieces }
    }

    /// The deformed, model-space positions of one piece, in the same vertex order as
    /// [`SkinMesh::pieces`]`()[index]`.
    #[must_use]
    pub fn piece(&self, index: usize) -> &[Vec3] {
        &self.pieces[index]
    }
}

/// Logical archive path of a character `.SKIN`, in the form [`crate::shell::Assets::asset`]
/// expects (case and separators don't matter — `Assets` normalizes both). Always built under
/// `animations/skins/characters/`, never the item/weapon trees that happen to share a base name
/// with a character (`beyker`, `jack`, `stream` each name both a character skin under
/// `Animations/Skins/Characters/` and an unrelated weapon prop under
/// `Animations/Skins/items/weapons/`, measured directly on the shipped tree) — resolving to the
/// character directory unconditionally is the disambiguation rule a `people.txt` skin reference
/// needs, since it always names a character.
#[must_use]
pub fn skin_logical_path(name: &str) -> String {
    format!("animations/skins/characters/{name}.skin")
}

/// Logical archive path of the `.SKIN` a WEAPON is held by, from its `weapons.txt` `hold_model`
/// cell.
///
/// `sub_449850` builds `"animations/skins/items/weapons/" + hold_model + ".skin"` literally
/// (`sub_404050` on `unk_70C3AC`, then `sub_404100` appending the extension). `hold_model` — NOT
/// `item_model`: the two are byte-indistinguishable on the shipped corpus (KDR's `hold_model` is
/// `basename(item_model)` on all 49 rows, and both resolve 49/49), so only the code tells them
/// apart. `item_model` lives next to `item_shader`/`item_width`/`item_height` in `WeaponInfo` and
/// is the INVENTORY icon; `hold_model` is `WeaponInfo+0xDC`, fetched by `sub_537BA0` and handed to
/// `sub_547A50` -> `sub_449850`. See `recon/annotations/kdgame.jsonl` `0x5401D0`.
///
/// A `hold_model` cell may itself carry a subdirectory (`grenades.txt` writes
/// `shells_new/grenade`), so this appends the cell verbatim, the same way
/// [`clip_logical_path`] does.
#[must_use]
pub fn weapon_skin_logical_path(hold_model: &str) -> String {
    format!("animations/skins/items/weapons/{hold_model}.skin")
}

/// Logical archive path of the `.SKIN` a NON-weapon item is held by (grenades, equipment).
///
/// Same `sub_449850` call, one directory up: the `weapons/` component belongs to the weapon
/// branch only. Measured on the shipped tables: all 9 `grenades.txt` rows
/// (`shells_new/grenade`) and all 50 `equipment.txt` rows (`equipment/…`) resolve to a shipped
/// file under `Animations/Skins/items/`.
#[must_use]
pub fn item_skin_logical_path(hold_model: &str) -> String {
    format!("animations/skins/items/{hold_model}.skin")
}

/// Logical archive path of a VEHICLE/robot `.SKIN` — `Scripts/species/vehicle.txt`'s (and
/// `small_rat.txt`'s) `Skin` cell, NOT `tech.txt`'s own `skin` cell (that one is the *key* into
/// `vehicle name`; see [`crate::logic::people::PeopleTables::vehicles`]).
///
/// The engine has FOUR of these prefixes, not one, each a separate global built at startup:
/// `unk_70C3C4 = "animations/skins/vehicles/"` (`sub_67A310`), `unk_70C3B8 =
/// "animations/anims/vehicles/"` (`sub_67A2A0`), `unk_70C3A0 = "animations/skins/characters/"`
/// (`sub_67A1F0`), `unk_70C394 = "animations/anims/characters/"` (`sub_67A180`). `sub_444980`, the
/// `tech.txt`-record loader, builds its skin path from `unk_70C3C4` specifically (`sub_404050`
/// concatenates the prefix with the species row's column 1, `sub_404100` appends `".skin"`), which
/// is what this function reproduces.
///
/// The split is load-bearing on the shipped tree, not cosmetic. Measured over
/// `Data_unpacked/**/Animations/` against the 56 species rows: all 56 distinct `Skin` values
/// resolve under `vehicles/`, exactly 1 (`prison_gate`) ALSO exists under `characters/`, and of
/// the 314 distinct clip tokens those rows name, 310 resolve under `vehicles/` and **0** under
/// `characters/`. Resolving a vehicle under the character prefix therefore finds nothing at all.
#[must_use]
pub fn vehicle_skin_logical_path(name: &str) -> String {
    format!("animations/skins/vehicles/{name}.skin")
}

/// Logical archive path of a VEHICLE/robot animation clip `.SKEL` — `unk_70C3B8` (`sub_67A2A0`),
/// the prefix `sub_447200` prepends to each clip token it cuts out of a `vehicle.txt` action cell.
/// Appends `reference` verbatim under the prefix for the same reason [`clip_logical_path`] does.
#[must_use]
pub fn vehicle_clip_logical_path(reference: &str) -> String {
    format!("animations/anims/vehicles/{reference}.skel")
}

/// Logical archive path of an animation clip `.SKEL`, in the same normalized form. `reference` may
/// itself carry a subdirectory — `species/*.txt` clip cells do this for some entries (e.g.
/// `"dwarf/rl_st_lazy_01"`, which ships at `Animations/Anims/characters/dwarf/rl_st_lazy_01.SKEL`)
/// — so this simply appends `reference` under the fixed prefix rather than assuming a flat name.
#[must_use]
pub fn clip_logical_path(reference: &str) -> String {
    format!("animations/anims/characters/{reference}.skel")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::pose::Clip;
    use crate::model::skel::{Bone as SkelBone, PositionKey, RotationKey, Skel, Track};
    use crate::model::skn2::{BoneBind, SkinPiece, SkinVertex, Skinning};
    use glam::Quat;

    // -----------------------------------------------------------------------------------------
    // Test fixture builders: construct `Skin` values directly (no byte round-trip -- the reader
    // itself is `skn2.rs`'s job, already tested there) so each test can shape exactly the bind
    // layout it wants to exercise.
    // -----------------------------------------------------------------------------------------

    fn piece(name: &str, vertex_count: usize, indices: Vec<u16>) -> SkinPiece {
        SkinPiece {
            name: name.to_owned(),
            vertices: (0..vertex_count)
                .map(|_| SkinVertex {
                    position: [0.0; 3],
                    normal: [0.0; 3],
                    uv: [0.0; 2],
                })
                .collect(),
            indices,
        }
    }

    /// Like [`piece`], but with an explicit, distinguishable UV per vertex — for the tests
    /// checking [`MeshPiece::uvs`] carries them through in order rather than [`piece`]'s uniform
    /// `[0.0, 0.0]`.
    fn piece_with_uvs(name: &str, uvs: &[[f32; 2]]) -> SkinPiece {
        SkinPiece {
            name: name.to_owned(),
            vertices: uvs
                .iter()
                .map(|&uv| SkinVertex {
                    position: [0.0; 3],
                    normal: [0.0; 3],
                    uv,
                })
                .collect(),
            indices: vec![],
        }
    }

    fn bind(bones: &[&str], pad0: u32, pad1: u32) -> BoneBind {
        let mut bone_slots: [String; 5] = Default::default();
        for (slot, name) in bone_slots.iter_mut().zip(bones) {
            *slot = (*name).to_owned();
        }
        BoneBind {
            bone_slots,
            pad0,
            pad1,
        }
    }

    /// One raw 5-float weight entry: `(x, y, z, weight, boneIndexRaw)`. `bone_index_raw` is
    /// deliberately settable so a test can plant a nonsensical value there and confirm it is never
    /// read (see the module doc).
    fn entry_floats(offset: [f32; 3], weight: f32, bone_index_raw: f32) -> Vec<f32> {
        vec![offset[0], offset[1], offset[2], weight, bone_index_raw]
    }

    /// Assembles a `Skinning` from already-bucketed weight entries and a full bind list; the
    /// bucket counts are derived from the entries so tests never restate them separately.
    fn skinning(weight_blocks_by_bucket: [Vec<Vec<f32>>; 5], binds: Vec<BoneBind>) -> Skinning {
        let mut bucket_counts = [0u32; 5];
        for (bucket, entries) in weight_blocks_by_bucket.iter().enumerate() {
            bucket_counts[bucket] = entries.len() as u32;
        }
        Skinning {
            bucket_counts,
            block_b: [0; 5],
            aux: 0,
            weight_blocks: weight_blocks_by_bucket,
            binds,
        }
    }

    fn skin(pieces: Vec<SkinPiece>, skinning: Skinning) -> Skin {
        Skin {
            payload_size: 0,
            version: 0x8001,
            pieces,
            skinning,
        }
    }

    fn one_bone_pose(name: &str, position: Vec3, rotation: Quat) -> crate::model::pose::Pose {
        let skel = Skel {
            version: 0x8001,
            root: Track::default(),
            bones: vec![SkelBone {
                name: name.to_owned(),
                track: Track {
                    rotation: vec![RotationKey {
                        time: 0.0,
                        x: rotation.x,
                        y: rotation.y,
                        z: rotation.z,
                        w: rotation.w,
                    }],
                    position: vec![PositionKey {
                        time: 0.0,
                        x: position.x,
                        y: position.y,
                        z: position.z,
                    }],
                },
            }],
        };
        Clip::from_skel(skel).sample(0.0)
    }

    // --- Deformation formula --------------------------------------------------------------------

    /// Mutation coverage (mutation a, per the task): replacing `BonePose::transform_point` in
    /// `deform` with the naive `rotation * offset + position` (no conjugate) changes this result
    /// by more than the assertion's tolerance -- checked by hand by swapping the call and
    /// confirming the test goes red, then reverting (see the report; not left in the tree as a
    /// permanent branch).
    #[test]
    fn deform_applies_the_row_vector_conjugate_bone_formula() {
        let one_piece = piece("mat", 1, vec![]);
        let bone_bind = bind(&["bone"], 0, 0);
        let offset = [1.0, 0.0, 0.0];
        let weights = skinning(
            [
                vec![entry_floats(offset, 1.0, 0.0)],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            vec![bone_bind],
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");

        let half = std::f32::consts::FRAC_PI_4;
        let rotation = Quat::from_xyzw(0.0, 0.0, half.sin(), half.cos()); // 90 deg about Z
        let position = Vec3::new(1.0, 2.0, 3.0);
        let pose = one_bone_pose("bone", position, rotation);
        let binding = mesh.bind_to(&pose);
        let mut deformed = DeformedMesh::for_mesh(&mesh);
        mesh.deform(&pose, &binding, &mut deformed);

        let expected = position + rotation.conjugate() * Vec3::new(offset[0], offset[1], offset[2]);
        let wrong_naive = position + rotation * Vec3::new(offset[0], offset[1], offset[2]);
        let got = deformed.piece(0)[0];
        assert!(
            got.distance(expected) < 1.0e-5,
            "expected the conjugate-rotation reading {expected:?}, got {got:?}"
        );
        assert!(
            expected.distance(wrong_naive) > 0.5,
            "fixture must actually distinguish the two conventions"
        );
    }

    #[test]
    fn deform_blends_multiple_influences_by_weight() {
        let one_piece = piece("mat", 1, vec![]);
        let bone_bind = bind(&["a", "b"], 0, 0);
        let weights = skinning(
            [
                vec![],
                vec![vec![
                    // influence 0: bone "a"
                    1.0, 0.0, 0.0, 0.25, 0.0, // influence 1: bone "b"
                    0.0, 1.0, 0.0, 0.75, 0.0,
                ]],
                vec![],
                vec![],
                vec![],
            ],
            vec![bone_bind],
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");

        let skel = Skel {
            version: 0x8001,
            root: Track::default(),
            bones: vec![
                SkelBone {
                    name: "a".to_owned(),
                    track: Track {
                        rotation: vec![RotationKey {
                            time: 0.0,
                            x: 0.0,
                            y: 0.0,
                            z: 0.0,
                            w: 1.0,
                        }],
                        position: vec![PositionKey {
                            time: 0.0,
                            x: 10.0,
                            y: 0.0,
                            z: 0.0,
                        }],
                    },
                },
                SkelBone {
                    name: "b".to_owned(),
                    track: Track {
                        rotation: vec![RotationKey {
                            time: 0.0,
                            x: 0.0,
                            y: 0.0,
                            z: 0.0,
                            w: 1.0,
                        }],
                        position: vec![PositionKey {
                            time: 0.0,
                            x: 0.0,
                            y: 20.0,
                            z: 0.0,
                        }],
                    },
                },
            ],
        };
        let pose = Clip::from_skel(skel).sample(0.0);
        let binding = mesh.bind_to(&pose);
        let mut deformed = DeformedMesh::for_mesh(&mesh);
        mesh.deform(&pose, &binding, &mut deformed);

        // bone "a": identity rotation, position (10,0,0), offset (1,0,0) -> (11,0,0), weight 0.25
        // bone "b": identity rotation, position (0,20,0), offset (0,1,0) -> (0,21,0), weight 0.75
        let expected = Vec3::new(11.0, 0.0, 0.0) * 0.25 + Vec3::new(0.0, 21.0, 0.0) * 0.75;
        let got = deformed.piece(0)[0];
        assert!(
            got.distance(expected) < 1.0e-5,
            "expected {expected:?}, got {got:?}"
        );
    }

    /// [`SkinMesh::rest_positions`] is `deform` with every bone taken as identity: the SAME
    /// weighted sum, of the raw bone-local offsets. Reuses `deform_blends_multiple_influences_by_weight`'s
    /// two-influence layout so the only difference between the two expectations is the bone
    /// transform, not the mesh.
    ///
    /// Mutation coverage: dropping `* influence.weight` from `accumulate` (summing the offsets
    /// outright) gives `(1, 1, 0)` here, and returning the on-disk `SkinVertex::position` instead
    /// of the influences gives `(0, 0, 0)` -- both far outside the tolerance.
    #[test]
    fn rest_positions_are_the_weighted_sum_of_the_raw_bone_local_offsets() {
        let one_piece = piece("mat", 1, vec![]);
        let bone_bind = bind(&["a", "b"], 0, 0);
        let weights = skinning(
            [
                vec![],
                vec![vec![
                    // influence 0: bone "a", offset (1,0,0), weight 0.25
                    1.0, 0.0, 0.0, 0.25,
                    0.0, // influence 1: bone "b", offset (0,1,0), weight 0.75
                    0.0, 1.0, 0.0, 0.75, 0.0,
                ]],
                vec![],
                vec![],
                vec![],
            ],
            vec![bone_bind],
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");

        let mut deformed = DeformedMesh::for_mesh(&mesh);
        mesh.rest_positions(&mut deformed);

        let expected = Vec3::new(1.0, 0.0, 0.0) * 0.25 + Vec3::new(0.0, 1.0, 0.0) * 0.75;
        let got = deformed.piece(0)[0];
        assert!(
            got.distance(expected) < 1.0e-5,
            "expected {expected:?}, got {got:?}"
        );
    }

    /// The same mesh, deformed against a pose that names NONE of its bones, must land on exactly
    /// what [`SkinMesh::rest_positions`] produces -- `bind_to`'s "unresolved bone = identity
    /// transform" branch and `rest_positions` are the same rule, and a future edit that made one of
    /// them (say) drop the influence instead of passing it through would show up here.
    #[test]
    fn rest_positions_agree_with_deform_against_a_pose_naming_none_of_the_bones() {
        let one_piece = piece("mat", 1, vec![]);
        let bone_bind = bind(&["a", "b"], 0, 0);
        let weights = skinning(
            [
                vec![],
                vec![vec![1.0, 0.0, 0.0, 0.25, 0.0, 0.0, 1.0, 0.0, 0.75, 0.0]],
                vec![],
                vec![],
                vec![],
            ],
            vec![bone_bind],
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");

        let unrelated = Skel {
            version: 0x8001,
            root: Track::default(),
            bones: vec![SkelBone {
                name: "not_a_or_b".to_owned(),
                track: Track {
                    rotation: vec![RotationKey {
                        time: 0.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                        w: 1.0,
                    }],
                    position: vec![PositionKey {
                        time: 0.0,
                        x: 100.0,
                        y: 200.0,
                        z: 300.0,
                    }],
                },
            }],
        };
        let pose = Clip::from_skel(unrelated).sample(0.0);
        let binding = mesh.bind_to(&pose);
        let mut deformed = DeformedMesh::for_mesh(&mesh);
        mesh.deform(&pose, &binding, &mut deformed);
        let mut rest = DeformedMesh::for_mesh(&mesh);
        mesh.rest_positions(&mut rest);

        assert!(
            deformed.piece(0)[0].distance(rest.piece(0)[0]) < 1.0e-6,
            "deform {:?} vs rest {:?}",
            deformed.piece(0)[0],
            rest.piece(0)[0]
        );
    }

    // --- pad0/pad1 placement, independent of bind-record order ---------------------------------

    /// Mutation coverage (mutation c, per the task): reading `pad1` as a global vertex index
    /// (rather than an index within piece `pad0`) would place this piece-1 vertex's influence at
    /// global slot 0 -- piece 0's vertex 0 -- rather than piece 1's vertex 0, and the two pieces'
    /// distinguishable offsets below would come out swapped.
    #[test]
    fn bind_records_place_by_pad0_pad1_not_by_file_order_or_a_global_index() {
        let piece0 = piece("p0", 2, vec![]);
        let piece1 = piece("p1", 1, vec![]);
        // Deliberately out of (piece, vertex) order, and deliberately not in a global-index-shaped
        // sequence either.
        let binds = vec![
            bind(&["bone"], 1, 0), // piece 1, vertex 0
            bind(&["bone"], 0, 1), // piece 0, vertex 1
            bind(&["bone"], 0, 0), // piece 0, vertex 0
        ];
        let weights = skinning(
            [
                vec![
                    entry_floats([100.0, 0.0, 0.0], 1.0, 0.0), // consumed by the first bind above
                    entry_floats([0.0, 200.0, 0.0], 1.0, 0.0), // second bind
                    entry_floats([0.0, 0.0, 300.0], 1.0, 0.0), // third bind
                ],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            binds,
        );
        let mesh = SkinMesh::build(&skin(vec![piece0, piece1], weights)).expect("valid mesh");

        assert_eq!(mesh.influences(1, 0)[0].offset, Vec3::new(100.0, 0.0, 0.0));
        assert_eq!(mesh.influences(0, 1)[0].offset, Vec3::new(0.0, 200.0, 0.0));
        assert_eq!(mesh.influences(0, 0)[0].offset, Vec3::new(0.0, 0.0, 300.0));
    }

    // --- influence count comes from the bind record's non-empty slots, not pad0 ----------------

    /// Mutation coverage (mutation b, per the task): using `pad0` (here `2`, the piece index) in
    /// place of the real influence-count-derived bucket index (`0`, one influence) would look up
    /// `weight_blocks[2]`, which is empty here, and either panic or read the wrong bucket entirely.
    #[test]
    fn bucket_index_comes_from_non_empty_bone_slots_not_from_pad0() {
        // Pieces 0 and 1 carry no vertices at all, so only piece 2's single vertex needs a bind
        // record -- isolating the bucket-index question from the unrelated "every vertex must be
        // bound" check.
        let pieces = vec![
            piece("p0", 0, vec![]),
            piece("p1", 0, vec![]),
            piece("p2", 1, vec![]),
        ];
        // A single-influence vertex living in piece index 2 -- pad0 (2) deliberately disagrees
        // with the real bucket index (0, since there is exactly 1 non-empty slot).
        let binds = vec![bind(&["bone"], 2, 0)];
        let weights = skinning(
            [
                vec![entry_floats([7.0, 8.0, 9.0], 1.0, 0.0)],
                vec![],
                vec![], // if `pad0` were used as the bucket index, this (empty) bucket would be hit
                vec![],
                vec![],
            ],
            binds,
        );
        let mesh = SkinMesh::build(&skin(pieces, weights)).expect("valid mesh");
        assert_eq!(mesh.influences(2, 0)[0].offset, Vec3::new(7.0, 8.0, 9.0));
    }

    /// Mutation coverage: a single shared cursor across all 5 weight buckets (rather than one per
    /// bucket) misaligns as soon as two different influence counts interleave in bind-record
    /// order. Layout here: v0 (1 influence, bucket 0), v1 (2 influences, bucket 1), v2 (1
    /// influence, bucket 0) -- with per-bucket cursors, v0 and v2 draw the two bucket-0 entries in
    /// order and v1 draws the lone bucket-1 entry; a shared cursor would instead advance a single
    /// counter across all three binds and read past bucket 1's one entry (or read bucket 0's
    /// second entry too early), either producing wrong offsets or a `WeightBlockExhausted` error.
    #[test]
    fn each_weight_bucket_is_consumed_by_its_own_cursor_when_binds_interleave_buckets() {
        let one_piece = piece("mat", 3, vec![]);
        let binds = vec![
            bind(&["a"], 0, 0),      // bucket 0 (1 influence)
            bind(&["b", "c"], 0, 1), // bucket 1 (2 influences)
            bind(&["d"], 0, 2),      // bucket 0 (1 influence) again
        ];
        let weights = skinning(
            [
                vec![
                    entry_floats([1.0, 0.0, 0.0], 1.0, 0.0), // bucket 0, entry 0 -> must land on v0
                    entry_floats([9.0, 9.0, 9.0], 1.0, 0.0), // bucket 0, entry 1 -> must land on v2
                ],
                vec![vec![
                    2.0, 0.0, 0.0, 0.3, 0.0, // influence 0: bone "b"
                    0.0, 2.0, 0.0, 0.7, 0.0, // influence 1: bone "c"
                ]],
                vec![],
                vec![],
                vec![],
            ],
            binds,
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");

        assert_eq!(mesh.influences(0, 0)[0].offset, Vec3::new(1.0, 0.0, 0.0));
        assert_eq!(mesh.influences(0, 2)[0].offset, Vec3::new(9.0, 9.0, 9.0));
        assert_eq!(mesh.influences(0, 1).len(), 2);
        assert_eq!(mesh.influences(0, 1)[0].offset, Vec3::new(2.0, 0.0, 0.0));
        assert_eq!(mesh.influences(0, 1)[1].offset, Vec3::new(0.0, 2.0, 0.0));
    }

    // --- the 5th weight float is never read as a bone selector ---------------------------------

    /// Mutation coverage (mutation e, per the task): resolving the influence's bone from the raw
    /// float at slot 4 (here planted as `4.0`) instead of `bone_slots[i]` would silently pick the
    /// wrong bone (a naive `raw as usize % bone_names.len()` selector lands on index `0`, i.e.
    /// `"first_bone"`, deliberately not `1` so a coincidental alias with the correct index cannot
    /// mask the mutation); this fixture gives two distinguishable bones so a name/index mix-up is
    /// directly visible in the result.
    #[test]
    fn bone_resolution_uses_the_name_slot_not_the_raw_index_float() {
        // Two vertices, each with one influence: vertex 0 to "second_bone" but with a nonsensical
        // raw index float (4.0) planted in its weight entry, vertex 1 to "first_bone" with 0.0.
        // `bone_names()` sorts to `["first_bone", "second_bone"]` (indices 0 and 1) -- if
        // resolution used the raw float as a selector instead of `bone_slots[i]`, vertex 0 would
        // resolve to the wrong bone instead of "second_bone".
        let one_piece = piece("mat", 2, vec![]);
        let binds = vec![bind(&["second_bone"], 0, 0), bind(&["first_bone"], 0, 1)];
        let weights = skinning(
            [
                vec![
                    entry_floats([5.0, 0.0, 0.0], 1.0, 4.0),
                    entry_floats([0.0, 0.0, 0.0], 1.0, 0.0),
                ],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            binds,
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");
        assert_eq!(mesh.bone_names(), ["first_bone", "second_bone"]);
        let second_bone_index = mesh
            .bone_names()
            .iter()
            .position(|name| name == "second_bone")
            .unwrap();
        assert_eq!(mesh.influences(0, 0)[0].bone, second_bone_index);
        assert_eq!(mesh.influences(0, 0)[0].offset, Vec3::new(5.0, 0.0, 0.0));
    }

    // --- bind_to: case-insensitive name matching, identity fallback for a missing bone ---------

    /// Mutation coverage (mutation d, per the task): a case-sensitive `bind_to` (e.g. comparing
    /// with `==` instead of going through `Pose::index_of`'s `eq_ignore_ascii_case`) would map
    /// this mesh's `"bip01 spine"` to `None` even though the pose has the same bone spelled
    /// `"Bip01 Spine"`, and the vertex would deform to its raw offset (identity transform) instead
    /// of the intended one.
    #[test]
    fn bind_to_matches_bone_names_case_insensitively() {
        let one_piece = piece("mat", 1, vec![]);
        let bone_bind = bind(&["bip01 spine"], 0, 0);
        let weights = skinning(
            [
                vec![entry_floats([1.0, 0.0, 0.0], 1.0, 0.0)],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            vec![bone_bind],
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");
        let pose = one_bone_pose("Bip01 Spine", Vec3::new(0.0, 0.0, 5.0), Quat::IDENTITY);
        let binding = mesh.bind_to(&pose);
        assert_eq!(binding.pose_index, vec![Some(0)]);
    }

    #[test]
    fn bind_to_leaves_a_bone_missing_from_the_pose_as_none() {
        let one_piece = piece("mat", 1, vec![]);
        let bone_bind = bind(&["ghost_bone"], 0, 0);
        let weights = skinning(
            [
                vec![entry_floats([3.0, 4.0, 5.0], 1.0, 0.0)],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            vec![bone_bind],
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");
        let pose = one_bone_pose("unrelated_bone", Vec3::ONE, Quat::IDENTITY);
        let binding = mesh.bind_to(&pose);
        assert_eq!(binding.pose_index, vec![None]);

        let mut deformed = DeformedMesh::for_mesh(&mesh);
        mesh.deform(&pose, &binding, &mut deformed);
        // Missing bone -> identity transform -> the bone-local offset passes through unchanged.
        assert_eq!(deformed.piece(0)[0], Vec3::new(3.0, 4.0, 5.0));
    }

    // --- MeshPiece::material / MeshPiece::uvs ---------------------------------------------------

    /// Mutation coverage: `material: String::new()` or a swapped/zeroed UV component both pass
    /// every OTHER test in this file (none of them assert on `material` or `uvs`) -- this is the
    /// dedicated check. Two vertices with UVs whose components are all distinct from each other
    /// and from `0.0` so neither a `(u, v) -> (v, u)` swap nor a `(u, v) -> (u, 0.0)`-style
    /// override can accidentally still match.
    #[test]
    fn mesh_pieces_carry_the_source_material_name_and_per_vertex_uvs_in_order() {
        let uvs = [[0.25, 0.75], [1.0, 0.0]];
        let source_piece = piece_with_uvs("bigratskinn_shad", &uvs);
        let binds = vec![bind(&["bone"], 0, 0), bind(&["bone"], 0, 1)];
        let weights = skinning(
            [
                vec![
                    entry_floats([0.0; 3], 1.0, 0.0),
                    entry_floats([0.0; 3], 1.0, 0.0),
                ],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            binds,
        );
        let mesh = SkinMesh::build(&skin(vec![source_piece], weights)).expect("valid mesh");

        assert_eq!(mesh.pieces()[0].material, "bigratskinn_shad");
        assert_eq!(mesh.pieces()[0].uvs, uvs);
    }

    // --- Coverage and duplicates are valid input, not errors (sub_4562D0) -----------------------

    /// Mutation coverage: reverting this to the prior `UnboundVertex` hard error would turn this
    /// green-by-construction test into an `unwrap` panic -- see `SkinMeshError`'s doc for why
    /// `sub_4562D0`'s zeroed accumulator makes an unbound vertex valid input, not a failure.
    #[test]
    fn an_unbound_vertex_deforms_to_the_origin_like_sub_4562d0s_zeroed_accumulator() {
        // 2 vertices declared, only 1 bind record supplied -- vertex 1 is never targeted.
        let one_piece = piece("mat", 2, vec![]);
        let binds = vec![bind(&["bone"], 0, 0)];
        let weights = skinning(
            [
                vec![entry_floats([9.0, 9.0, 9.0], 1.0, 0.0)],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            binds,
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");
        assert!(mesh.influences(0, 1).is_empty());

        let pose = one_bone_pose("bone", Vec3::new(9.0, 9.0, 9.0), Quat::IDENTITY);
        let binding = mesh.bind_to(&pose);
        let mut deformed = DeformedMesh::for_mesh(&mesh);
        mesh.deform(&pose, &binding, &mut deformed);
        assert_eq!(deformed.piece(0)[1], Vec3::ZERO);
    }

    /// Mutation coverage: reverting this to the prior `DuplicateBindTarget` hard error would turn
    /// this green-by-construction test into an `unwrap` panic. Two bind records target the same
    /// vertex; the LAST one processed (`"second"`, offset `(2,0,0)`) must win outright -- not the
    /// first, and not some merge/average of both -- matching `sub_4562D0`'s plain-pointer,
    /// last-store-wins semantics (see `SkinMeshError`'s doc).
    #[test]
    fn a_duplicate_bind_target_lets_the_last_record_win() {
        let one_piece = piece("mat", 1, vec![]);
        let binds = vec![bind(&["first"], 0, 0), bind(&["second"], 0, 0)];
        let weights = skinning(
            [
                vec![
                    entry_floats([1.0, 0.0, 0.0], 1.0, 0.0),
                    entry_floats([2.0, 0.0, 0.0], 1.0, 0.0),
                ],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            binds,
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");
        assert_eq!(mesh.influences(0, 0).len(), 1);
        assert_eq!(mesh.influences(0, 0)[0].offset, Vec3::new(2.0, 0.0, 0.0));
        assert_eq!(mesh.bone_names()[mesh.influences(0, 0)[0].bone], "second");
    }

    // --- Error paths -----------------------------------------------------------------------------

    #[test]
    fn a_bind_record_naming_zero_bones_is_an_error() {
        let one_piece = piece("mat", 1, vec![]);
        let mut empty_bind = bind(&[], 0, 0);
        empty_bind.bone_slots = Default::default();
        let weights = skinning([vec![], vec![], vec![], vec![], vec![]], vec![empty_bind]);
        let error = SkinMesh::build(&skin(vec![one_piece], weights)).unwrap_err();
        assert_eq!(error, SkinMeshError::ZeroInfluenceBind { bind_index: 0 });
    }

    #[test]
    fn non_contiguous_bone_slots_are_an_error() {
        let one_piece = piece("mat", 1, vec![]);
        let mut scattered = bind(&[], 0, 0);
        scattered.bone_slots[1] = "bone".to_owned(); // slot 0 empty, slot 1 filled: not a prefix
        let weights = skinning(
            [
                vec![entry_floats([0.0; 3], 1.0, 0.0)],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            vec![scattered],
        );
        let error = SkinMesh::build(&skin(vec![one_piece], weights)).unwrap_err();
        assert_eq!(error, SkinMeshError::NonPrefixBoneSlots { bind_index: 0 });
    }

    #[test]
    fn a_piece_index_beyond_the_piece_count_is_an_error() {
        let one_piece = piece("mat", 1, vec![]);
        let out_of_range = bind(&["bone"], 5, 0);
        let weights = skinning(
            [
                vec![entry_floats([0.0; 3], 1.0, 0.0)],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            vec![out_of_range],
        );
        let error = SkinMesh::build(&skin(vec![one_piece], weights)).unwrap_err();
        assert_eq!(
            error,
            SkinMeshError::PieceIndexOutOfRange {
                bind_index: 0,
                pad0: 5,
                piece_count: 1,
            }
        );
    }

    #[test]
    fn a_vertex_index_beyond_the_pieces_vertex_count_is_an_error() {
        let one_piece = piece("mat", 1, vec![]);
        let out_of_range = bind(&["bone"], 0, 9);
        let weights = skinning(
            [
                vec![entry_floats([0.0; 3], 1.0, 0.0)],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            vec![out_of_range],
        );
        let error = SkinMesh::build(&skin(vec![one_piece], weights)).unwrap_err();
        assert_eq!(
            error,
            SkinMeshError::VertexIndexOutOfRange {
                bind_index: 0,
                piece: 0,
                pad1: 9,
                vertex_count: 1,
            }
        );
    }

    // --- Logical path builders -------------------------------------------------------------------

    #[test]
    fn skin_logical_path_always_resolves_under_the_characters_directory() {
        assert_eq!(
            skin_logical_path("hacker_base"),
            "animations/skins/characters/hacker_base.skin"
        );
        // Even for a name that also exists as an item/weapon prop -- see the module doc.
        assert_eq!(
            skin_logical_path("beyker"),
            "animations/skins/characters/beyker.skin"
        );
    }

    #[test]
    fn clip_logical_path_keeps_a_referenced_subdirectory() {
        assert_eq!(
            clip_logical_path("ac_gs_fall"),
            "animations/anims/characters/ac_gs_fall.skel"
        );
        assert_eq!(
            clip_logical_path("dwarf/rl_st_lazy_01"),
            "animations/anims/characters/dwarf/rl_st_lazy_01.skel"
        );
    }

    /// The vehicle tree is a DIFFERENT pair of prefixes, not the character one with a suffix --
    /// `sub_444980` reads `unk_70C3C4`/`unk_70C3B8`, never `unk_70C3A0`/`unk_70C394`. `prison_gate`
    /// is the one name that ships under BOTH trees, so it is the case where mixing the two up
    /// still finds a file and would be caught by nothing else.
    #[test]
    fn the_vehicle_path_builders_never_reuse_the_character_prefixes() {
        assert_eq!(
            vehicle_skin_logical_path("police_bus_kdr"),
            "animations/skins/vehicles/police_bus_kdr.skin"
        );
        assert_eq!(
            vehicle_skin_logical_path("prison_gate"),
            "animations/skins/vehicles/prison_gate.skin"
        );
        assert_eq!(
            vehicle_clip_logical_path("drone_lazy_01"),
            "animations/anims/vehicles/drone_lazy_01.skel"
        );
        for name in ["police_bus_kdr", "prison_gate", "minibus"] {
            assert_ne!(vehicle_skin_logical_path(name), skin_logical_path(name));
            assert_ne!(vehicle_clip_logical_path(name), clip_logical_path(name));
        }
    }
}
