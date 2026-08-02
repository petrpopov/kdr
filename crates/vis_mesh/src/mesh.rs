//! `Vis::Mesh` (RECON §2/§3) — a loaded mesh asset built from a `MASCEV04` `Storage::Repository` of
//! `[Vis.*]` objects: a bone/node hierarchy (`[Vis.Node]`), drawable pieces (`[Vis.Shape]` + their
//! `Position3`/`Index16` `[Vis.Channel]`s), materials (`[Vis.Material]`), and named poly-groups
//! (`[Vis.PolyGroup]`). This is PURE REUSE of `crates/storage` + `crates/vis`: `Repository::restore`
//! through `vis::register_all`'s typed factories, then iterate the typed objects (RECON §3:
//! buildTree/initGroups/initPieces). It is NOT a bespoke byte parser. The shipped `.SKIN` (`SKN2`) is
//! kdgame's raw format — kdgame converts it to `MASCEV04` before `vis_mesh` sees it
//! (`kdgame::model::skin_mesh::SkinMesh::to_vis_mesh` + [`Mesh::to_masce`], `recon/SKN2-FORMAT.md`).
//!
//! Real `MASCEV04` meshes DO ship — 3162 of them, embedded in the `.mllev` maps at
//! `root/general/shared/mesh/<n>`, the very repositories `kdgame.exe` feeds to
//! `Vis::MeshMgr::embedMesh`. `tests/masce_corpus.rs` gates this loader and the writer on all of
//! them; `oracle/DEFERRED-ORACLE.md` traces them against the original DLL.
//!
//! The runtime `MeshPiece`s (traceable geometry) are built from this in `piece.rs` (Task 6); `Mesh`
//! holds the raw per-piece tables so the loader stays independent of the tracing code.

use crate::piece::MeshPiece;
use storage::persistent::Persistent;
use storage::registry::Registry;
use storage::repository::Repository;
use storage::slot::Ref;
use storage::StorageError;
use vis::algebra::{Matrix3, Point2, Point3, Quaternion, Vector3};
use vis::channel::{Channel, ChannelData};
use vis::material::Material;
use vis::node::Node;
use vis::optionset::OptionSet;
use vis::polygroup::PolyGroup;
use vis::shape::Shape;

/// The `Storage::Repository` tag a mesh file carries (RECON §3: the `Mesh` ctor builds the repository
/// with magic `"MASCEV04"`). `Repository::restore` checks the stream's leading tag against this.
pub const MASCE_TAG: &str = "MASCEV04";

/// One bone/node of the transform hierarchy (from `[Vis.Node]`, RECON §5b). `parent` indexes
/// `Mesh::nodes`, or `None` for a root; a manually constructed `Mesh` must keep this index in
/// range (the repository loader guarantees it). The rest-pose local `rest_rotation`/`rest_translation` seed
/// `MeshState` (Task 8); the static `pre_rotate`/`pre_translate`/`post_transform` feed
/// `get_transformation_pure` (Task 9). All fields map 1:1 off `vis::node::Node`.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshNode {
    pub name: String,
    pub parent: Option<usize>,
    pub rest_rotation: Quaternion,
    pub rest_translation: Vector3,
    pub pre_rotate: Matrix3,
    pub pre_translate: Matrix3,
    pub post_transform: Matrix3,
}

/// A material — only the bits the tracer needs: the name + its `OptionSet` (for the `TraceType`
/// gate, RECON §4d). Maps from `vis::material::Material` (the renderer-only `body` string is dropped).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MeshMaterial {
    pub name: String,
    pub options: OptionSet,
}

/// A named poly-group (RECON §4e): which `(piece, poly-id)` pairs belong to a body part.
/// `is_your_poly` answers "does this group own poly `poly_id` of piece `piece_index`?".
#[derive(Debug, Clone, PartialEq)]
pub struct MeshPolyGroup {
    pub name: String,
    pub polys: Vec<(usize, u16)>, // (piece_index, poly_id)
}

impl MeshPolyGroup {
    #[must_use]
    pub fn is_your_poly(&self, piece_index: usize, poly_id: u16) -> bool {
        self.polys
            .iter()
            .any(|&(pi, pid)| pi == piece_index && pid == poly_id)
    }
}

/// Raw per-piece geometry (from a `[Vis.Shape]` + its channels): the piece name, the bone/material it
/// binds to (index into `Mesh::nodes`/`materials`, or `u32::MAX` for none), and its `Position3`
/// vertices + `Index16` triangle indices, plus renderer-neutral normal/UV channels. Turned into a
/// traceable `MeshPiece` by `Mesh::pieces()` (Task 6); the additional channels are retained for
/// [`crate::render::RenderMesh`] without changing tracing. Normal/UV channel lengths are preserved
/// verbatim even when they differ from `vertices`; renderer validation/rejection is deferred to
/// Task 3 rather than normalized here.
#[derive(Debug, Clone, PartialEq)]
pub struct RawPiece {
    pub name: String,
    pub node_index: u32,
    pub material_index: u32,
    pub vertices: Vec<Point3>,
    pub normals: Vec<Vector3>,
    pub tex_coords: Vec<Point2>,
    pub indices: Vec<u16>,
}

/// A loaded mesh asset.
#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    pub name: String,
    pub nodes: Vec<MeshNode>,
    pub materials: Vec<MeshMaterial>,
    pub poly_groups: Vec<MeshPolyGroup>,
    pub raw_pieces: Vec<RawPiece>,
}

/// Failure to load a mesh: the underlying `MASCEV04` `Repository::restore` failed (bad tag/version,
/// unknown class, truncated stream).
#[derive(Debug)]
pub enum MeshLoadError {
    Restore(StorageError),
}

/// Resolve a `Ref` (PtrJunction id == object ordinal) to a role index (`u32::MAX` = none/unresolved).
fn resolve_ref(r: Ref, n: usize, of_ord: &[usize]) -> u32 {
    if r.is_null() {
        return u32::MAX;
    }
    let ord = r.0 as usize;
    if ord < n && of_ord[ord] != usize::MAX {
        of_ord[ord] as u32
    } else {
        u32::MAX
    }
}

impl Mesh {
    /// Load a mesh from `MASCEV04` `Storage::Repository` bytes (RECON §3): restore the `[Vis.*]`
    /// object graph through the typed registry, then build the runtime model.
    ///
    /// # Errors
    /// [`MeshLoadError::Restore`] if the byte stream is not a well-formed `MASCEV04` repository.
    pub fn from_masce(bytes: &[u8]) -> Result<Mesh, MeshLoadError> {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut r = mll_core::io::IbinStream::new(bytes);
        let repo = Repository::restore(&mut r, MASCE_TAG, &reg).map_err(MeshLoadError::Restore)?;
        Ok(Mesh::from_repository(&repo))
    }

    /// Build the runtime `Mesh` from an already-restored `MASCEV04` repository (RECON §3:
    /// buildTree/initGroups/initPieces over the typed `[Vis.*]` objects). Cross-object `Ref`s resolve
    /// to the object's ordinal in `repo.all()` (the restore/stream order == the PtrJunction index).
    #[must_use]
    pub fn from_repository(repo: &Repository) -> Mesh {
        let objects: Vec<&dyn Persistent> = repo.all().collect();
        let n = objects.len();

        // Ordinal (PtrJunction id) -> role index, so cross-object Refs resolve by index.
        let mut node_of_ord = vec![usize::MAX; n];
        let mut mat_of_ord = vec![usize::MAX; n];
        let mut piece_of_ord = vec![usize::MAX; n];

        // --- buildTree: [Vis.Node]s (parent links resolved in a second pass) ---
        let mut nodes: Vec<MeshNode> = Vec::new();
        let mut parent_refs: Vec<Ref> = Vec::new();
        for (ord, obj) in objects.iter().enumerate() {
            if let Some(node) = obj.as_any().downcast_ref::<Node>() {
                node_of_ord[ord] = nodes.len();
                parent_refs.push(node.parent_ref);
                nodes.push(MeshNode {
                    name: node.name.clone(),
                    parent: None,
                    rest_rotation: node.rotation,
                    rest_translation: node.translation,
                    pre_rotate: node.pre_rotate,
                    pre_translate: node.pre_translate,
                    post_transform: node.post_transform,
                });
            }
        }
        for (ni, pref) in parent_refs.iter().enumerate() {
            let idx = resolve_ref(*pref, n, &node_of_ord);
            if idx != u32::MAX {
                nodes[ni].parent = Some(idx as usize);
            }
        }

        // --- materials: [Vis.Material]s ---
        let mut materials: Vec<MeshMaterial> = Vec::new();
        for (ord, obj) in objects.iter().enumerate() {
            if let Some(m) = obj.as_any().downcast_ref::<Material>() {
                mat_of_ord[ord] = materials.len();
                materials.push(MeshMaterial {
                    name: m.name.clone(),
                    options: m.options.clone(),
                });
            }
        }

        // --- initPieces (part 1): [Vis.Shape]s (geometry gathered from channels below) ---
        struct RawShape {
            name: String,
            node_ref: Ref,
            material_ref: Ref,
        }
        let mut shapes: Vec<RawShape> = Vec::new();
        for (ord, obj) in objects.iter().enumerate() {
            if let Some(s) = obj.as_any().downcast_ref::<Shape>() {
                piece_of_ord[ord] = shapes.len();
                shapes.push(RawShape {
                    name: s.body.name.clone(),
                    node_ref: s.body.node_ref,
                    material_ref: s.body.material_ref,
                });
            }
        }

        // --- initPieces (part 2): match each channel to its owning Shape by piece_ref ---
        // A channel back-references its owning Shape via `base.piece_ref`. The tracer consumes only
        // Position3 + Index16, while the renderer-neutral projection retains Normal3 + TexCoord2.
        let mut positions: Vec<Vec<Point3>> = vec![Vec::new(); shapes.len()];
        let mut normals: Vec<Vec<Vector3>> = vec![Vec::new(); shapes.len()];
        let mut tex_coords: Vec<Vec<Point2>> = vec![Vec::new(); shapes.len()];
        let mut index_lists: Vec<Vec<u16>> = vec![Vec::new(); shapes.len()];
        for obj in &objects {
            if let Some(ch) = obj.as_any().downcast_ref::<Channel>() {
                let owner = ch.base.piece_ref.0 as usize;
                if owner >= n {
                    continue;
                }
                let pi = piece_of_ord[owner];
                if pi == usize::MAX {
                    continue;
                }
                match &ch.data {
                    ChannelData::Position3(v) => positions[pi] = v.clone(),
                    ChannelData::Normal3(v) => normals[pi] = v.clone(),
                    ChannelData::TexCoord2(v) => tex_coords[pi] = v.clone(),
                    ChannelData::Index16(v) => index_lists[pi] = v.clone(),
                    _ => {}
                }
            }
        }

        let mut raw_pieces: Vec<RawPiece> = Vec::with_capacity(shapes.len());
        for (pi, s) in shapes.iter().enumerate() {
            raw_pieces.push(RawPiece {
                name: s.name.clone(),
                node_index: resolve_ref(s.node_ref, n, &node_of_ord),
                material_index: resolve_ref(s.material_ref, n, &mat_of_ord),
                vertices: std::mem::take(&mut positions[pi]),
                normals: std::mem::take(&mut normals[pi]),
                tex_coords: std::mem::take(&mut tex_coords[pi]),
                indices: std::mem::take(&mut index_lists[pi]),
            });
        }

        // --- initGroups: [Vis.PolyGroup]s -> MeshPolyGroup (poly.piece_ref -> piece index) ---
        let mut poly_groups: Vec<MeshPolyGroup> = Vec::new();
        for obj in &objects {
            if let Some(pg) = obj.as_any().downcast_ref::<PolyGroup>() {
                let polys = pg
                    .polys
                    .iter()
                    .filter_map(|p| {
                        let pi = resolve_ref(p.piece_ref, n, &piece_of_ord);
                        (pi != u32::MAX).then_some((pi as usize, p.poly_id))
                    })
                    .collect();
                poly_groups.push(MeshPolyGroup {
                    name: pg.name.clone(),
                    polys,
                });
            }
        }

        // MASCEV04 mesh repos carry no top-level name; use the first shape/piece's name.
        let name = raw_pieces
            .first()
            .map(|p| p.name.clone())
            .unwrap_or_default();
        Mesh {
            name,
            nodes,
            materials,
            poly_groups,
            raw_pieces,
        }
    }

    /// The index of a node by name (bone lookup for animation binding).
    #[must_use]
    pub fn node_index(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.name == name)
    }

    /// Build the traceable `MeshPiece`s from the raw MASCEV04 piece tables (initPieces, RECON §3): each
    /// raw piece with geometry becomes a `MeshPiece`; empty-geometry pieces are skipped (the original
    /// only `new`s a MeshPiece when `channel.getSize() != 0`).
    pub fn pieces(&self) -> Vec<MeshPiece> {
        self.raw_pieces
            .iter()
            .filter(|rp| !rp.indices.is_empty() && !rp.vertices.is_empty())
            .map(|rp| {
                let mat = (rp.material_index != u32::MAX
                    && (rp.material_index as usize) < self.materials.len())
                .then_some(rp.material_index as usize);
                MeshPiece::build(
                    rp.name.clone(),
                    rp.node_index as usize,
                    mat,
                    &rp.vertices,
                    &rp.indices,
                )
            })
            .collect()
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    //! Shared synthetic-`MASCEV04` scene builder — used by the mesh/state/anim/mgr unit tests so they
    //! all exercise the real `storage`+`vis` restore path instead of a hand-rolled byte layout.

    use super::MASCE_TAG;
    use mll_core::io::ObinStream;
    use storage::registry::Registry;
    use storage::repository::Repository;
    use storage::slot::Ref;
    use vis::algebra::{Matrix3, Point3, Quaternion, Vector3};
    use vis::channel::{Channel, ChannelBase, ChannelData};
    use vis::material::Material;
    use vis::node::Node;
    use vis::optionset::OptionSet;
    use vis::piece::PieceBody;
    use vis::polygroup::{PolyGroup, PolyId};
    use vis::shape::Shape;

    /// The 4x4 identity (row-major), as a `Matrix3`.
    pub(crate) const IDENTITY16: Matrix3 = Matrix3([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);

    /// Serialize a `MASCEV04` mesh repository to bytes (exactly what `Mesh::from_masce` reads). Object
    /// ordinals: `0`=Node, `1`=Material, `2`=Shape, `3`=Position3 channel, `4`=Index16 channel,
    /// `5+`=PolyGroups. The single root node uses the given `pre_translate` (identity for most tests);
    /// the one Shape holds the standard triangle `(0,0,0)/(1,0,0)/(0,1,0)`; each `poly_groups` entry is
    /// a group name + the poly ids of piece 0 it owns. Built with the `vis` crate + `storage`, so it is
    /// a real Storage stream, not a mock.
    pub(crate) fn synth_mesh_bytes(
        pre_translate: Matrix3,
        poly_groups: &[(&str, &[u16])],
    ) -> Vec<u8> {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let cid = |name: &str| reg.class_by_name(name).unwrap();

        let mut repo = Repository::new(MASCE_TAG);
        // ord 0: the root Node.
        repo.add_object(Box::new(Node {
            class: cid("[Vis.Node]"),
            name: "root".into(),
            parent_ref: Ref::NULL,
            options: OptionSet::new(),
            pre_rotate: IDENTITY16,
            pre_translate,
            rotation: Quaternion([0.0, 0.0, 0.0, 1.0]),
            translation: Vector3([0.0, 0.0, 0.0]),
            post_transform: IDENTITY16,
        }));
        // ord 1: a Material.
        repo.add_object(Box::new(Material {
            class: cid("[Vis.Material]"),
            name: "mat".into(),
            body: String::new(),
            options: OptionSet::new(),
        }));
        // ord 2: the Shape (binds node 0 + material 1).
        repo.add_object(Box::new(Shape {
            class: cid("[Vis.Shape]"),
            body: PieceBody {
                name: "piece0".into(),
                node_ref: Ref(0),
                material_ref: Ref(1),
                options: OptionSet::new(),
            },
        }));
        // ord 3: the Position3 channel (owned by shape ord 2).
        repo.add_object(Box::new(Channel {
            class: cid("[Vis.Channel<Position3>]"),
            base: ChannelBase {
                name: "position".into(),
                piece_ref: Ref(2),
            },
            data: ChannelData::Position3(vec![
                Point3([0.0, 0.0, 0.0]),
                Point3([1.0, 0.0, 0.0]),
                Point3([0.0, 1.0, 0.0]),
            ]),
        }));
        // ord 4: the Index16 channel (one triangle).
        repo.add_object(Box::new(Channel {
            class: cid("[Vis.Channel<Index16>]"),
            base: ChannelBase {
                name: "index".into(),
                piece_ref: Ref(2),
            },
            data: ChannelData::Index16(vec![0, 1, 2]),
        }));
        // ord 5+: the poly-groups (each owns polys of piece 0 == shape ord 2).
        for (name, polys) in poly_groups {
            repo.add_object(Box::new(PolyGroup {
                class: cid("[Vis.PolyGroup]"),
                name: (*name).to_string(),
                polys: polys
                    .iter()
                    .map(|&poly_id| PolyId {
                        piece_ref: Ref(2),
                        poly_id,
                    })
                    .collect(),
            }));
        }

        let mut w = ObinStream::new();
        repo.store(&mut w, |c| reg.info(c).name.as_str());
        w.into_bytes()
    }

    /// A richer `MASCEV04` mesh repository (via the `vis` crate) that exercises the loader's
    /// parent-link branch and its cross-object global-ordinal `Ref` scheme across MORE THAN ONE object
    /// of each role. Object ordinals: `0`=Node root, `1`=Node child (parent -> ord 0), `2`=Material
    /// mat0, `3`=Material mat1, `4`=Shape piece0 (node ord 0 / material ord 2), `5`=Shape piece1
    /// (node ord 1 / material ord 3), `6`=piece0 Position3 (3 verts), `7`=piece0 Index16 (1 tri),
    /// `8`=piece1 Position3 (4 verts), `9`=piece1 Index16 (2 tris). The DISTINCT non-zero node/material
    /// refs on piece1 make a wrong ref interpretation visibly mis-resolve.
    pub(crate) fn synth_multi_mesh_bytes() -> Vec<u8> {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let cid = |name: &str| reg.class_by_name(name).unwrap();
        let node = |name: &str, parent_ref: Ref| Node {
            class: cid("[Vis.Node]"),
            name: name.into(),
            parent_ref,
            options: OptionSet::new(),
            pre_rotate: IDENTITY16,
            pre_translate: IDENTITY16,
            rotation: Quaternion([0.0, 0.0, 0.0, 1.0]),
            translation: Vector3([0.0, 0.0, 0.0]),
            post_transform: IDENTITY16,
        };
        let material = |name: &str| Material {
            class: cid("[Vis.Material]"),
            name: name.into(),
            body: String::new(),
            options: OptionSet::new(),
        };
        let shape = |name: &str, node_ref: Ref, material_ref: Ref| Shape {
            class: cid("[Vis.Shape]"),
            body: PieceBody {
                name: name.into(),
                node_ref,
                material_ref,
                options: OptionSet::new(),
            },
        };
        let positions = |piece_ref: Ref, verts: Vec<Point3>| Channel {
            class: cid("[Vis.Channel<Position3>]"),
            base: ChannelBase {
                name: "position".into(),
                piece_ref,
            },
            data: ChannelData::Position3(verts),
        };
        let indices = |piece_ref: Ref, idx: Vec<u16>| Channel {
            class: cid("[Vis.Channel<Index16>]"),
            base: ChannelBase {
                name: "index".into(),
                piece_ref,
            },
            data: ChannelData::Index16(idx),
        };

        let mut repo = Repository::new(MASCE_TAG);
        // ord 0/1: root + child node (child parent -> node ord 0).
        repo.add_object(Box::new(node("root", Ref::NULL)));
        repo.add_object(Box::new(node("child", Ref(0))));
        // ord 2/3: two materials.
        repo.add_object(Box::new(material("mat0")));
        repo.add_object(Box::new(material("mat1")));
        // ord 4/5: two shapes with DISTINCT node/material refs (piece1 -> node 1 / material 3).
        repo.add_object(Box::new(shape("piece0", Ref(0), Ref(2))));
        repo.add_object(Box::new(shape("piece1", Ref(1), Ref(3))));
        // ord 6/7: piece0 geometry — 3 verts, 1 triangle (piece_ref -> shape ord 4).
        repo.add_object(Box::new(positions(
            Ref(4),
            vec![
                Point3([0.0, 0.0, 0.0]),
                Point3([1.0, 0.0, 0.0]),
                Point3([0.0, 1.0, 0.0]),
            ],
        )));
        repo.add_object(Box::new(indices(Ref(4), vec![0, 1, 2])));
        // ord 8/9: piece1 geometry — 4 verts, 2 triangles (piece_ref -> shape ord 5).
        repo.add_object(Box::new(positions(
            Ref(5),
            vec![
                Point3([0.0, 0.0, 0.0]),
                Point3([1.0, 0.0, 0.0]),
                Point3([1.0, 1.0, 0.0]),
                Point3([0.0, 1.0, 0.0]),
            ],
        )));
        repo.add_object(Box::new(indices(Ref(5), vec![0, 1, 2, 0, 2, 3])));

        let mut w = ObinStream::new();
        repo.store(&mut w, |c| reg.info(c).name.as_str());
        w.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{synth_mesh_bytes, synth_multi_mesh_bytes, IDENTITY16};
    use super::*;

    fn empty_masce_bytes() -> Vec<u8> {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut w = mll_core::io::ObinStream::new();
        Repository::new(MASCE_TAG).store(&mut w, |c| reg.info(c).name.as_str());
        w.into_bytes()
    }

    #[test]
    fn empty_masce_repository_loads_to_an_empty_mesh() {
        let mesh = Mesh::from_masce(&empty_masce_bytes()).unwrap();
        assert!(mesh.nodes.is_empty());
        assert!(mesh.raw_pieces.is_empty());
        assert!(mesh.materials.is_empty());
        assert!(mesh.poly_groups.is_empty());
    }

    #[test]
    fn from_masce_reads_nodes_materials_and_piece_geometry() {
        let mesh = Mesh::from_masce(&synth_mesh_bytes(IDENTITY16, &[])).unwrap();
        assert_eq!(mesh.nodes.len(), 1);
        assert_eq!(mesh.nodes[0].name, "root");
        assert_eq!(mesh.nodes[0].parent, None);
        assert_eq!(mesh.node_index("root"), Some(0));
        assert_eq!(mesh.materials.len(), 1);
        assert_eq!(mesh.materials[0].name, "mat");
        assert_eq!(mesh.raw_pieces.len(), 1);
        assert_eq!(mesh.raw_pieces[0].node_index, 0); // resolved -> node 0
        assert_eq!(mesh.raw_pieces[0].material_index, 0); // resolved -> material 0
        assert_eq!(mesh.raw_pieces[0].vertices.len(), 3);
        assert_eq!(mesh.raw_pieces[0].indices, vec![0, 1, 2]);
        assert_eq!(mesh.name, "piece0");
    }

    #[test]
    fn poly_group_membership() {
        let g = MeshPolyGroup {
            name: "head".into(),
            polys: vec![(0, 3), (1, 7)],
        };
        assert!(g.is_your_poly(0, 3));
        assert!(g.is_your_poly(1, 7));
        assert!(!g.is_your_poly(0, 7));
    }

    #[test]
    fn bad_tag_is_a_load_error() {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut w = mll_core::io::ObinStream::new();
        Repository::new("NOTMASCE").store(&mut w, |c| reg.info(c).name.as_str());
        assert!(matches!(
            Mesh::from_masce(&w.into_bytes()),
            Err(MeshLoadError::Restore(_))
        ));
    }

    #[test]
    fn synthetic_masce_scene_loads_into_the_runtime_mesh() {
        // A real-format MASCEV04 repo (Node + Material + Shape + Position3/Index16 channels + a
        // PolyGroup), built with the vis crate and round-tripped through storage — the coverage that
        // stands in for a real .masce (none ship; the shipped .SKIN is kdgame's — Grounded fact 5).
        let bytes = synth_mesh_bytes(IDENTITY16, &[("torso", &[0])]);
        let mesh = Mesh::from_masce(&bytes).unwrap();

        // node tree: one parentless root (the bone hierarchy from [Vis.Node]).
        assert_eq!(mesh.nodes.len(), 1);
        assert_eq!(mesh.nodes[0].parent, None);

        // piece + geometry (vertex + triangle counts, from the Position3 + Index16 channels).
        assert_eq!(mesh.raw_pieces.len(), 1);
        assert_eq!(mesh.raw_pieces[0].vertices.len(), 3);
        assert_eq!(mesh.raw_pieces[0].indices.len(), 3); // 1 triangle
        assert_eq!(mesh.raw_pieces[0].node_index, 0);

        // poly-group ownership (resolved from the PolyGroup's piece_ref -> piece 0).
        assert_eq!(mesh.poly_groups.len(), 1);
        assert_eq!(mesh.poly_groups[0].name, "torso");
        assert!(mesh.poly_groups[0].is_your_poly(0, 0));
        assert!(!mesh.poly_groups[0].is_your_poly(0, 1));
    }

    #[test]
    fn multi_node_multi_piece_scene_resolves_parents_and_refs() {
        // A richer real-format MASCEV04 repo (2 nodes, 2 materials, 2 shapes each with its own
        // Position3/Index16 channels) — exercises buildTree's non-null parent branch and makes the
        // global-ordinal Ref scheme observable across >1 object of each role.
        let mesh = Mesh::from_masce(&synth_multi_mesh_bytes()).unwrap();

        // node tree: root (ord 0) + child whose parent link resolves to node 0.
        assert_eq!(mesh.nodes.len(), 2);
        assert_eq!(mesh.nodes[0].name, "root");
        assert_eq!(mesh.nodes[0].parent, None);
        assert_eq!(mesh.nodes[1].name, "child");
        assert_eq!(mesh.nodes[1].parent, Some(0)); // non-null parent branch ran

        assert_eq!(mesh.materials.len(), 2);
        assert_eq!(mesh.materials[0].name, "mat0");
        assert_eq!(mesh.materials[1].name, "mat1");

        // two pieces with DISTINCT geometry + DISTINCT resolved node/material indices.
        assert_eq!(mesh.raw_pieces.len(), 2);
        // piece0 -> node 0 / material 0, 3 verts, 1 triangle.
        assert_eq!(mesh.raw_pieces[0].name, "piece0");
        assert_eq!(mesh.raw_pieces[0].node_index, 0);
        assert_eq!(mesh.raw_pieces[0].material_index, 0);
        assert_eq!(mesh.raw_pieces[0].vertices.len(), 3);
        assert_eq!(mesh.raw_pieces[0].indices.len(), 3); // 1 triangle
                                                         // piece1 -> node 1 / material 1 (distinct non-zero), 4 verts, 2 triangles.
        assert_eq!(mesh.raw_pieces[1].name, "piece1");
        assert_eq!(mesh.raw_pieces[1].node_index, 1);
        assert_eq!(mesh.raw_pieces[1].material_index, 1);
        assert_eq!(mesh.raw_pieces[1].vertices.len(), 4);
        assert_eq!(mesh.raw_pieces[1].indices.len(), 6); // 2 triangles
    }

    #[test]
    fn pieces_builds_traceable_geometry_from_raw_tables() {
        let mesh = Mesh::from_masce(&synth_mesh_bytes(IDENTITY16, &[])).unwrap();
        let pieces = mesh.pieces();
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].node_index, 0);
        assert_eq!(pieces[0].material_index, Some(0));
        assert_eq!(pieces[0].triangles.len(), 1);
    }
}
