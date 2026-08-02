//! `MASCEV04` **writer** — the exact inverse of [`Mesh::from_masce`].
//!
//! `vis_mesh.dll` only ever *reads* meshes (`Mesh(name, istream&)` @ `0x100090d0`,
//! `MeshMgr::embedMesh`); the writer lives in the exporter, not in the DLL. This module exists for
//! two reasons, both of them about producing bytes the ORIGINAL binary will accept:
//!
//! 1. It is what a `SKN2 → MASCEV04` conversion emits (kdgame owns the `.SKIN` reader; see
//!    [`crate::mesh`]'s module doc and `recon/SKN2-FORMAT.md`), so a skinned character mesh can be
//!    handed to the same runtime path a level's static meshes take.
//! 2. It is the differential oracle's input generator: the same bytes go to the original
//!    `vis_mesh.dll` under wine and to this crate, and the `traceRay` outputs are diffed
//!    (`oracle/DEFERRED-ORACLE.md`).
//!
//! # The emitted shape is measured, not invented
//!
//! Every claim below was counted over **all 3162 `MASCEV04` repositories embedded in the 32 shipped
//! `.mllev` maps** (`root/general/shared/mesh/<n>`, the repositories `kdgame.exe` hands to
//! `MeshMgr::embedMesh` — see [`crate::mesh`] and the census in `oracle/DEFERRED-ORACLE.md`):
//!
//! * **Class order is invariant.** All 3162 store their objects grouped in exactly one order:
//!   `Channel<Index16>`, `Channel<TexCoord2>`, `Channel<Position3>`, `Channel<Normal3>`,
//!   `Material`, `Node`, `Shape`. Not one repository deviates. [`Mesh::to_masce`] reproduces it.
//! * **Channel names are invariant**: `indices` / `uv` / `xyz` / `normal`, 7324 of each. Those are
//!   the [`CHANNEL_INDICES`]/[`CHANNEL_UV`]/[`CHANNEL_XYZ`]/[`CHANNEL_NORMAL`] constants.
//! * **Exactly one `[Vis.Node]` per mesh** on all 3162 — a `MASCEV04` mesh carries no bone
//!   hierarchy at all in shipped data, only a single root the pieces hang off. That measurement is
//!   what makes the `SKN2` conversion's design decision (bake the pose, emit one root) a match for
//!   the format rather than a shortcut; see [`crate::mesh`].
//! * **Material bodies are always empty** (0-length on all 7324) and material `OptionSet`s are
//!   always empty (0 entries on all 7324). The writer emits both empty, which is byte-faithful.
//!
//! # What the runtime model does not carry, and therefore is not written
//!
//! All 7324 shipped `[Vis.Shape]`s carry a 4-entry `OptionSet`
//! (`physicsopaque` / `visibilityopaque` / `cursoropaque`, all the string `"true"`, plus
//! `material_type`). [`crate::mesh::RawPiece`] does not model it (`Mesh::from_repository` drops the
//! shape's options), so this writer emits an empty shape `OptionSet`. On shipped data that is
//! observationally identical — [`crate::piece::MeshPiece::is_opaque_to`] treats an absent option as
//! opaque, and every shipped value is `"true"` (== opaque) — but it does mean `to_masce` is a
//! **model** round-trip, not a byte round-trip, for a mesh read out of a level file. The
//! exporter's per-repository *object order within a class* is not reproducible either: the channel
//! order relative to shape order is reversed in 1960 of 3162 repositories and forward in the other
//! 1202, i.e. the original exporter emitted them in some hash/insertion order this port has no
//! reason to model. Byte-exactness is therefore deliberately NOT a goal here; what is verified is
//! that the original DLL reads our bytes to the same `traceRay` answers (the oracle).

use crate::mesh::{Mesh, MASCE_TAG};
use mll_core::io::ObinStream;
use storage::registry::Registry;
use storage::repository::Repository;
use storage::slot::Ref;
use vis::channel::{Channel, ChannelBase, ChannelData};
use vis::material::Material;
use vis::node::Node;
use vis::optionset::OptionSet;
use vis::piece::PieceBody;
use vis::polygroup::{PolyGroup, PolyId};
use vis::shape::Shape;

/// The `Index16` channel's name in every one of the 7324 shipped channels of that class.
pub const CHANNEL_INDICES: &str = "indices";
/// The `TexCoord2` channel's name in every one of the 7324 shipped channels of that class.
pub const CHANNEL_UV: &str = "uv";
/// The `Position3` channel's name in every one of the 7324 shipped channels of that class.
pub const CHANNEL_XYZ: &str = "xyz";
/// The `Normal3` channel's name in every one of the 7324 shipped channels of that class.
pub const CHANNEL_NORMAL: &str = "normal";

impl Mesh {
    /// Serialize this mesh as a `MASCEV04` `Storage::Repository` — the byte stream
    /// [`Mesh::from_masce`] reads and the original `vis_mesh.dll` accepts through
    /// `MeshMgr::embedMesh(name, istream&)`.
    ///
    /// Object ordinals are laid out in the single class order all 3162 shipped repositories use
    /// (see the module doc); cross-object `Ref`s are the referenced object's ordinal, the same
    /// identity [`Mesh::from_repository`] resolves by (`oracle/KNOWN_DIVERGENCES.md` §3).
    ///
    /// A piece whose vertex / index / normal / UV array is empty simply gets no channel of that
    /// class — the same thing `from_masce` produces for a missing channel, so the round trip is
    /// stable.
    #[must_use]
    pub fn to_masce(&self) -> Vec<u8> {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let class = |name: &str| {
            reg.class_by_name(name)
                .expect("vis::register_all registers every [Vis.*] class this writer emits")
        };

        // --- ordinal layout, in the shipped class order --------------------------------------
        // Channels come first and forward-reference their owning Shape, exactly as shipped data
        // does (a shipped repo's first Index16 channel points at a Shape ordinal near the end).
        let with_indices: Vec<usize> = (0..self.raw_pieces.len())
            .filter(|&i| !self.raw_pieces[i].indices.is_empty())
            .collect();
        let with_uvs: Vec<usize> = (0..self.raw_pieces.len())
            .filter(|&i| !self.raw_pieces[i].tex_coords.is_empty())
            .collect();
        let with_positions: Vec<usize> = (0..self.raw_pieces.len())
            .filter(|&i| !self.raw_pieces[i].vertices.is_empty())
            .collect();
        let with_normals: Vec<usize> = (0..self.raw_pieces.len())
            .filter(|&i| !self.raw_pieces[i].normals.is_empty())
            .collect();

        let channel_count =
            with_indices.len() + with_uvs.len() + with_positions.len() + with_normals.len();
        let material_base = channel_count;
        let node_base = material_base + self.materials.len();
        let shape_base = node_base + self.nodes.len();

        let node_ref = |index: usize| Ref((node_base + index) as u32);
        let material_ref = |index: usize| Ref((material_base + index) as u32);
        let shape_ref = |index: usize| Ref((shape_base + index) as u32);
        // A role index of `u32::MAX` is `Mesh::from_repository`'s "unresolved" marker; it maps back
        // to the null Ref it came from. Anything out of range is treated the same way rather than
        // emitting a Ref that would resolve to an unrelated object on the way back in.
        let optional_ref = |index: u32, len: usize, to_ref: &dyn Fn(usize) -> Ref| {
            if index != u32::MAX && (index as usize) < len {
                to_ref(index as usize)
            } else {
                Ref::NULL
            }
        };

        let mut repo = Repository::new(MASCE_TAG);

        // --- 1..4: the four channel classes, each grouped together --------------------------
        for &piece in &with_indices {
            repo.add_object(Box::new(Channel {
                class: class("[Vis.Channel<Index16>]"),
                base: ChannelBase {
                    name: CHANNEL_INDICES.to_owned(),
                    piece_ref: shape_ref(piece),
                },
                data: ChannelData::Index16(self.raw_pieces[piece].indices.clone()),
            }));
        }
        for &piece in &with_uvs {
            repo.add_object(Box::new(Channel {
                class: class("[Vis.Channel<TexCoord2>]"),
                base: ChannelBase {
                    name: CHANNEL_UV.to_owned(),
                    piece_ref: shape_ref(piece),
                },
                data: ChannelData::TexCoord2(self.raw_pieces[piece].tex_coords.clone()),
            }));
        }
        for &piece in &with_positions {
            repo.add_object(Box::new(Channel {
                class: class("[Vis.Channel<Position3>]"),
                base: ChannelBase {
                    name: CHANNEL_XYZ.to_owned(),
                    piece_ref: shape_ref(piece),
                },
                data: ChannelData::Position3(self.raw_pieces[piece].vertices.clone()),
            }));
        }
        for &piece in &with_normals {
            repo.add_object(Box::new(Channel {
                class: class("[Vis.Channel<Normal3>]"),
                base: ChannelBase {
                    name: CHANNEL_NORMAL.to_owned(),
                    piece_ref: shape_ref(piece),
                },
                data: ChannelData::Normal3(self.raw_pieces[piece].normals.clone()),
            }));
        }

        // --- 5: materials (body + options empty on all 7324 shipped materials) ---------------
        for material in &self.materials {
            repo.add_object(Box::new(Material {
                class: class("[Vis.Material]"),
                name: material.name.clone(),
                body: String::new(),
                options: material.options.clone(),
            }));
        }

        // --- 6: nodes -------------------------------------------------------------------------
        for node in &self.nodes {
            repo.add_object(Box::new(Node {
                class: class("[Vis.Node]"),
                name: node.name.clone(),
                parent_ref: match node.parent {
                    Some(parent) if parent < self.nodes.len() => node_ref(parent),
                    _ => Ref::NULL,
                },
                options: OptionSet::new(),
                pre_rotate: node.pre_rotate,
                pre_translate: node.pre_translate,
                rotation: node.rest_rotation,
                translation: node.rest_translation,
                post_transform: node.post_transform,
            }));
        }

        // --- 7: shapes ------------------------------------------------------------------------
        for piece in &self.raw_pieces {
            repo.add_object(Box::new(Shape {
                class: class("[Vis.Shape]"),
                body: PieceBody {
                    name: piece.name.clone(),
                    node_ref: optional_ref(piece.node_index, self.nodes.len(), &node_ref),
                    material_ref: optional_ref(
                        piece.material_index,
                        self.materials.len(),
                        &material_ref,
                    ),
                    options: OptionSet::new(),
                },
            }));
        }

        // --- 8: poly-groups (0 ship inside a mesh repository; the model supports them) --------
        for group in &self.poly_groups {
            repo.add_object(Box::new(PolyGroup {
                class: class("[Vis.PolyGroup]"),
                name: group.name.clone(),
                polys: group
                    .polys
                    .iter()
                    .filter(|&&(piece, _)| piece < self.raw_pieces.len())
                    .map(|&(piece, poly_id)| PolyId {
                        piece_ref: shape_ref(piece),
                        poly_id,
                    })
                    .collect(),
            }));
        }

        let mut out = ObinStream::new();
        repo.store(&mut out, |c| reg.info(c).name.as_str());
        out.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{MeshMaterial, MeshNode, MeshPolyGroup, RawPiece};
    use vis::algebra::{Matrix3, Point2, Point3, Quaternion, Vector3};

    const IDENTITY: Matrix3 = Matrix3([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);

    /// A mesh deliberately shaped so that every ordinal-resolution mistake is observable: two
    /// nodes in a parent/child relation, two materials, and two pieces bound to *different*
    /// (node, material) pairs, each with its own distinct geometry.
    fn discriminating_mesh() -> Mesh {
        Mesh {
            name: "piece0".into(),
            nodes: vec![
                MeshNode {
                    name: "root".into(),
                    parent: None,
                    rest_rotation: Quaternion([0.0, 0.0, 0.0, 1.0]),
                    rest_translation: Vector3([1.0, 2.0, 3.0]),
                    pre_rotate: IDENTITY,
                    pre_translate: IDENTITY,
                    post_transform: IDENTITY,
                },
                MeshNode {
                    name: "child".into(),
                    parent: Some(0),
                    rest_rotation: Quaternion([0.5, 0.5, 0.5, 0.5]),
                    rest_translation: Vector3([4.0, 5.0, 6.0]),
                    pre_rotate: Matrix3(std::array::from_fn(|i| i as f32)),
                    pre_translate: Matrix3(std::array::from_fn(|i| i as f32 + 16.0)),
                    post_transform: Matrix3(std::array::from_fn(|i| i as f32 + 32.0)),
                },
            ],
            materials: vec![
                MeshMaterial {
                    name: "mat0".into(),
                    options: OptionSet::new(),
                },
                MeshMaterial {
                    name: "mat1".into(),
                    options: OptionSet::new(),
                },
            ],
            poly_groups: vec![MeshPolyGroup {
                name: "head".into(),
                polys: vec![(1, 0), (0, 0)],
            }],
            raw_pieces: vec![
                RawPiece {
                    name: "piece0".into(),
                    node_index: 0,
                    material_index: 1,
                    vertices: vec![
                        Point3([0.0, 0.0, 0.0]),
                        Point3([1.0, 0.0, 0.0]),
                        Point3([0.0, 1.0, 0.0]),
                    ],
                    normals: vec![Vector3([0.0, 0.0, 1.0]); 3],
                    tex_coords: vec![Point2([0.25, 0.75]); 3],
                    indices: vec![0, 1, 2],
                },
                RawPiece {
                    name: "piece1".into(),
                    node_index: 1,
                    material_index: 0,
                    vertices: vec![
                        Point3([5.0, 0.0, 0.0]),
                        Point3([6.0, 0.0, 0.0]),
                        Point3([5.0, 1.0, 0.0]),
                        Point3([6.0, 1.0, 0.0]),
                    ],
                    normals: vec![Vector3([0.0, 1.0, 0.0]); 4],
                    tex_coords: vec![Point2([1.0, 0.0]); 4],
                    indices: vec![0, 1, 2, 1, 3, 2],
                },
            ],
        }
    }

    #[test]
    fn to_masce_round_trips_nodes_materials_pieces_and_groups() {
        let mesh = discriminating_mesh();
        let back = Mesh::from_masce(&mesh.to_masce()).expect("our own MASCEV04 bytes load");
        assert_eq!(back, mesh);
    }

    #[test]
    fn emitted_repository_uses_the_shipped_class_order_and_channel_names() {
        // Mutation guard: reordering the four channel blocks, or renaming a channel, changes this
        // list and reddens the test even though the round-trip above would still pass.
        let bytes = discriminating_mesh().to_masce();
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut stream = mll_core::io::IbinStream::new(&bytes);
        let repo = Repository::restore(&mut stream, MASCE_TAG, &reg).expect("valid repository");
        let classes: Vec<&str> = repo
            .all()
            .map(|o| reg.info(o.class()).name.as_str())
            .collect();
        assert_eq!(
            classes,
            [
                "[Vis.Channel<Index16>]",
                "[Vis.Channel<Index16>]",
                "[Vis.Channel<TexCoord2>]",
                "[Vis.Channel<TexCoord2>]",
                "[Vis.Channel<Position3>]",
                "[Vis.Channel<Position3>]",
                "[Vis.Channel<Normal3>]",
                "[Vis.Channel<Normal3>]",
                "[Vis.Material]",
                "[Vis.Material]",
                "[Vis.Node]",
                "[Vis.Node]",
                "[Vis.Shape]",
                "[Vis.Shape]",
                "[Vis.PolyGroup]",
            ]
        );
        let names: Vec<String> = repo
            .all()
            .filter_map(|o| o.as_any().downcast_ref::<Channel>())
            .map(|c| c.base.name.clone())
            .collect();
        assert_eq!(
            names,
            ["indices", "indices", "uv", "uv", "xyz", "xyz", "normal", "normal"]
        );
    }

    #[test]
    fn cross_object_refs_point_at_the_right_ordinals() {
        // Mutation guard: a channel written with the piece's INDEX instead of its Shape ORDINAL,
        // or a shape whose node/material ref is off by the wrong base, mis-resolves here. Both
        // pieces bind to a different (node, material) pair on purpose so a swap is visible.
        let bytes = discriminating_mesh().to_masce();
        let back = Mesh::from_masce(&bytes).expect("valid");
        assert_eq!(back.raw_pieces[0].node_index, 0);
        assert_eq!(back.raw_pieces[0].material_index, 1);
        assert_eq!(back.raw_pieces[1].node_index, 1);
        assert_eq!(back.raw_pieces[1].material_index, 0);
        assert_eq!(back.raw_pieces[0].vertices.len(), 3);
        assert_eq!(back.raw_pieces[1].vertices.len(), 4);
        assert_eq!(back.nodes[1].parent, Some(0));
        assert_eq!(back.nodes[0].parent, None);
        // The poly-group's (piece, poly) pairs survive the Shape-ordinal indirection in order.
        assert_eq!(back.poly_groups[0].polys, vec![(1, 0), (0, 0)]);
    }

    #[test]
    fn an_unresolved_node_or_material_index_writes_a_null_ref() {
        let mut mesh = discriminating_mesh();
        mesh.raw_pieces[0].node_index = u32::MAX;
        mesh.raw_pieces[0].material_index = 99; // out of range -> null, not a dangling ordinal
        let bytes = mesh.to_masce();

        // Checked on the EMITTED Ref, not just on what comes back: `Mesh::from_repository` maps any
        // out-of-range ordinal to `u32::MAX` on its own, so a reload-only assertion would pass even
        // if the writer had emitted a dangling ordinal here (verified: dropping the writer's range
        // check leaves a reload-only version of this test green).
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut stream = mll_core::io::IbinStream::new(&bytes);
        let repo = Repository::restore(&mut stream, MASCE_TAG, &reg).expect("valid repository");
        let shape = repo
            .all()
            .filter_map(|o| o.as_any().downcast_ref::<Shape>())
            .next()
            .expect("a shape");
        assert_eq!(shape.body.node_ref, Ref::NULL);
        assert_eq!(shape.body.material_ref, Ref::NULL);

        let back = Mesh::from_masce(&bytes).expect("valid");
        assert_eq!(back.raw_pieces[0].node_index, u32::MAX);
        assert_eq!(back.raw_pieces[0].material_index, u32::MAX);
    }

    /// Restore our own bytes and hand back the repository plus the ordinal of each `[Vis.Shape]`
    /// and each `[Vis.Node]`. Tests that must judge an EMITTED `Ref` need the ordinals the writer
    /// actually laid down, not the ones they assume it laid down.
    fn restore_with_ordinals(bytes: &[u8]) -> (Repository, Vec<usize>, Vec<usize>) {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut stream = mll_core::io::IbinStream::new(bytes);
        let repo = Repository::restore(&mut stream, MASCE_TAG, &reg).expect("valid repository");
        let mut shapes = Vec::new();
        let mut nodes = Vec::new();
        for (ordinal, object) in repo.all().enumerate() {
            if object.as_any().downcast_ref::<Shape>().is_some() {
                shapes.push(ordinal);
            } else if object.as_any().downcast_ref::<Node>().is_some() {
                nodes.push(ordinal);
            }
        }
        (repo, shapes, nodes)
    }

    #[test]
    fn an_out_of_range_node_parent_writes_a_null_ref() {
        // Same failure mode as `an_unresolved_node_or_material_index_writes_a_null_ref`, on the
        // branch nobody was watching. Checked on the EMITTED Ref: `Mesh::from_repository` collapses
        // an out-of-range parent ordinal to `None` by itself, so a reload-only assertion stays
        // green even when the writer has emitted a dangling ordinal (verified by mutation —
        // dropping the writer's `parent < self.nodes.len()` guard leaves a reload-only check
        // passing and this one failing).
        let mut mesh = discriminating_mesh();
        mesh.nodes[1].parent = Some(99);
        let bytes = mesh.to_masce();

        let (repo, _, node_ordinals) = restore_with_ordinals(&bytes);
        let parents: Vec<Ref> = repo
            .all()
            .filter_map(|o| o.as_any().downcast_ref::<Node>())
            .map(|n| n.parent_ref)
            .collect();
        assert_eq!(parents[0], Ref::NULL);
        assert_eq!(
            parents[1],
            Ref::NULL,
            "a dangling parent must not be emitted"
        );
        // ...and the in-range case still emits the real ordinal, so the guard cannot be "fixed" by
        // nulling every parent.
        let (repo, _, in_range_nodes) = restore_with_ordinals(&discriminating_mesh().to_masce());
        let parents: Vec<Ref> = repo
            .all()
            .filter_map(|o| o.as_any().downcast_ref::<Node>())
            .map(|n| n.parent_ref)
            .collect();
        assert_eq!(parents[1], Ref(in_range_nodes[0] as u32));
        assert_eq!(node_ordinals.len(), 2);
    }

    #[test]
    fn a_poly_group_entry_for_a_missing_piece_is_dropped_not_emitted_dangling() {
        // `[Vis.PolyGroup]` is the ONE thing this writer emits that no shipped mesh contains (0 of
        // 3162 -- `oracle/DEFERRED-ORACLE.md` §7), so the differential oracle can never see it and
        // this test is the only guard it has. Again judged on the emitted `PolyId.piece_ref`:
        // `from_repository` drops an unresolvable piece ref on the way back in, so a round-trip
        // assertion passes either way (verified by mutation — removing the writer's
        // `piece < self.raw_pieces.len()` filter reddens only this test).
        let mut mesh = discriminating_mesh();
        mesh.poly_groups[0].polys = vec![(1, 0), (99, 7), (0, 3)];
        let bytes = mesh.to_masce();

        let (repo, shape_ordinals, _) = restore_with_ordinals(&bytes);
        let group = repo
            .all()
            .filter_map(|o| o.as_any().downcast_ref::<PolyGroup>())
            .next()
            .expect("a poly-group");
        let emitted: Vec<(Ref, u16)> = group
            .polys
            .iter()
            .map(|p| (p.piece_ref, p.poly_id))
            .collect();
        assert_eq!(
            emitted,
            vec![
                (Ref(shape_ordinals[1] as u32), 0),
                (Ref(shape_ordinals[0] as u32), 3),
            ],
            "the entry for piece 99 must be dropped, not written as a dangling Shape ordinal"
        );
    }

    #[test]
    fn a_piece_with_no_geometry_emits_no_channels_and_still_round_trips() {
        let mut mesh = discriminating_mesh();
        mesh.raw_pieces[1].vertices.clear();
        mesh.raw_pieces[1].normals.clear();
        mesh.raw_pieces[1].tex_coords.clear();
        mesh.raw_pieces[1].indices.clear();
        let bytes = mesh.to_masce();
        let back = Mesh::from_masce(&bytes).expect("valid");
        assert_eq!(back, mesh);
        assert!(back.raw_pieces[1].vertices.is_empty());
        // ...and the remaining piece's channels still resolve to IT, not to the emptied one.
        assert_eq!(back.raw_pieces[0].vertices.len(), 3);
        assert_eq!(back.raw_pieces[0].indices, vec![0, 1, 2]);
    }

    #[test]
    fn an_empty_mesh_round_trips_to_an_empty_mesh() {
        let empty = Mesh {
            name: String::new(),
            nodes: Vec::new(),
            materials: Vec::new(),
            poly_groups: Vec::new(),
            raw_pieces: Vec::new(),
        };
        assert_eq!(Mesh::from_masce(&empty.to_masce()).expect("valid"), empty);
    }
}
