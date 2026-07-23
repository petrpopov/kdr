//! `Vis::Mesh` (RECON §2/§3) — a loaded mesh asset: a bone/node set, drawable pieces (each a
//! `Position3`/`Index16` bundle), materials, and named poly-groups, built from a parsed `SKN2` skin.
//! The runtime `MeshPiece`s (traceable geometry) are built from this in `piece.rs` (Task 6); `Mesh`
//! holds the raw per-piece tables so the loader stays independent of the tracing code.
//!
//! **Adapted to the pinned `SKN2` layout (see `skn2.rs` / `recon/SKN2-FORMAT.md`).** The plan assumed
//! a `MASCEV04` `Repository` with per-node `Quaternion`/`Matrix3` transforms and stored poly-groups;
//! the shipped `.SKIN` files have none of that. What `SKN2` actually provides, and how it maps here:
//! * **pieces** — drawable geometry (`Position3` + `Normal`/`TexCoord` + `Index16`) → [`Mesh::raw_pieces`].
//! * **bone names** — the per-vertex Biped bone references → [`MeshNode`]s (**name only**; the `.SKIN`
//!   carries no transforms/hierarchy — those live in the companion `.skel`, so `parent` is `None`).
//! * **materials** — each piece's name is its material (no separate material/options block in `SKN2`).
//! * **poly-groups** — **not present** in `SKN2`; [`Mesh::poly_groups`] is empty (the type is retained
//!   for the runtime model + downstream tracing, populated when a source that carries them is added).

use crate::skn2::{self, RawPiece, Skn2Error};
use vis::optionset::OptionSet;

/// One bone/node of the skeleton (RECON §5b). `parent` indexes [`Mesh::nodes`], or `None` for a root.
///
/// `SKN2` stores only the bone **name** (a 3ds Max Biped identifier such as `"Bip01 Spine"`); the rest
/// pose (rotation/translation) and the parent hierarchy live in the companion `.skel`, so from a
/// `.SKIN` alone `parent` is always `None`. The transform fields are added when the `.skel` loader is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshNode {
    pub name: String,
    pub parent: Option<usize>,
}

/// A material — only the bits the tracer needs: the name + its `OptionSet` (for the `TraceType` gate,
/// RECON §4d). `SKN2` stores just the name (its `options` load separately / stay empty in shipped data).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MeshMaterial {
    pub name: String,
    pub options: OptionSet,
}

/// A named poly-group (RECON §4e): which `(piece, poly-id)` pairs belong to a body part. `is_your_poly`
/// answers "does this group own poly `poly_id` of piece `piece_index`?". Not present in `SKN2` (so
/// empty from [`Mesh::from_skn2`]); retained for the runtime model and `traceRayWithGroup` (Task 8+).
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

/// A loaded mesh asset.
#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    /// Skin name — `SKN2` has no top-level name, so this is the first piece's (material) name.
    pub name: String,
    /// Bones referenced by the skin (name only; see [`MeshNode`]).
    pub nodes: Vec<MeshNode>,
    /// One material per drawable piece (the piece names).
    pub materials: Vec<MeshMaterial>,
    /// Named poly-groups — empty from `SKN2` (see [`MeshPolyGroup`]).
    pub poly_groups: Vec<MeshPolyGroup>,
    /// Raw per-piece geometry tables (name, `Position3`/`Normal`/`TexCoord`, `Index16`) — turned into
    /// traceable `MeshPiece`s by `Mesh::pieces()` (Task 6).
    pub raw_pieces: Vec<RawPiece>,
}

impl Mesh {
    /// Load from `SKN2` `.SKIN` bytes (RECON §3): parse, then buildTree/initGroups/initPieces.
    ///
    /// # Errors
    /// Propagates any [`Skn2Error`] from the byte parser.
    pub fn from_skn2(bytes: &[u8]) -> Result<Mesh, Skn2Error> {
        let raw = skn2::parse(bytes)?;

        // buildTree: SKN2 carries no parent links, so every bone is a parentless node (`None`).
        let nodes = raw
            .bone_names
            .into_iter()
            .map(|name| MeshNode { name, parent: None })
            .collect();

        // initGroups analog: one material per piece (the piece name); options load separately.
        let materials = raw
            .pieces
            .iter()
            .map(|p| MeshMaterial {
                name: p.name.clone(),
                ..Default::default()
            })
            .collect();

        // SKN2 has no stored poly-groups.
        let poly_groups = Vec::new();

        let name = raw
            .pieces
            .first()
            .map(|p| p.name.clone())
            .unwrap_or_default();

        Ok(Mesh {
            name,
            nodes,
            materials,
            poly_groups,
            raw_pieces: raw.pieces,
        })
    }

    /// The index of a node by name (bone lookup for animation binding, Task 12).
    #[must_use]
    pub fn node_index(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.name == name)
    }

    /// Total vertices across all pieces.
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.raw_pieces.iter().map(|p| p.vertices.len()).sum()
    }

    /// Total triangles across all pieces.
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.raw_pieces.iter().map(RawPiece::triangle_count).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vis::algebra::Point3;

    /// Push a `u32 length`-prefixed string (SKN2 encoding, no NUL).
    fn push_str(b: &mut Vec<u8>, s: &str) {
        b.extend_from_slice(&(s.len() as u32).to_le_bytes());
        b.extend_from_slice(s.as_bytes());
    }

    /// A minimal valid `SKN2` buffer: 1 piece (one triangle), 3 verts bound to `Bip01 Spine`.
    fn synth_skin() -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(skn2::MAGIC);
        let size_pos = b.len();
        b.extend_from_slice(&0u32.to_le_bytes()); // payloadSize (fixed below)
        b.extend_from_slice(&skn2::VERSION.to_le_bytes());
        b.extend_from_slice(&1u32.to_le_bytes()); // 1 piece

        push_str(&mut b, "hero_body");
        b.extend_from_slice(&3u32.to_le_bytes()); // 3 verts
        for v in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for x in v {
                b.extend_from_slice(&x.to_le_bytes()); // position
            }
            for _ in 0..3 {
                b.extend_from_slice(&0.0f32.to_le_bytes()); // normal
            }
            for _ in 0..2 {
                b.extend_from_slice(&0.0f32.to_le_bytes()); // uv
            }
        }
        b.extend_from_slice(&3u32.to_le_bytes()); // 3 indices
        for i in [0u16, 1, 2] {
            b.extend_from_slice(&i.to_le_bytes());
        }

        // skinning: 3 verts, all 1-influence
        b.extend_from_slice(&3u32.to_le_bytes()); // bucketCounts[0]
        for _ in 0..4 {
            b.extend_from_slice(&0u32.to_le_bytes()); // bucketCounts[1..5]
        }
        for _ in 0..5 {
            b.extend_from_slice(&0u32.to_le_bytes()); // blockB
        }
        b.extend_from_slice(&0u32.to_le_bytes()); // aux
        for _ in 0..(3 * 5) {
            b.extend_from_slice(&0.0f32.to_le_bytes()); // weights
        }
        b.extend_from_slice(&3u32.to_le_bytes()); // bindCount
        for _ in 0..3 {
            push_str(&mut b, "Bip01 Spine");
            for _ in 0..4 {
                push_str(&mut b, "");
            }
            b.extend_from_slice(&0u32.to_le_bytes()); // pad0
            b.extend_from_slice(&0u32.to_le_bytes()); // pad1
        }

        let payload = (b.len() - 9) as u32;
        b[size_pos..size_pos + 4].copy_from_slice(&payload.to_le_bytes());
        b
    }

    #[test]
    fn from_skn2_builds_nodes_materials_and_pieces() {
        let mesh = Mesh::from_skn2(&synth_skin()).unwrap();
        assert_eq!(mesh.name, "hero_body");
        assert_eq!(mesh.nodes.len(), 1);
        assert_eq!(mesh.nodes[0].name, "Bip01 Spine");
        assert_eq!(mesh.nodes[0].parent, None); // no hierarchy in .SKIN
        assert_eq!(mesh.node_index("Bip01 Spine"), Some(0));
        assert_eq!(mesh.node_index("Bip01 Head"), None);
        assert_eq!(mesh.materials.len(), 1);
        assert_eq!(mesh.materials[0].name, "hero_body");
        assert!(mesh.poly_groups.is_empty()); // not present in SKN2
        assert_eq!(mesh.raw_pieces.len(), 1);
        assert_eq!(mesh.raw_pieces[0].vertices[1], Point3([1.0, 0.0, 0.0]));
        assert_eq!(mesh.vertex_count(), 3);
        assert_eq!(mesh.triangle_count(), 1);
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
}
