//! Renderer-neutral projection of a [`crate::mesh::Mesh`]. This preserves the source geometry
//! channels and pose-derived transforms without coupling `vis_mesh` to a GPU backend.

use crate::geometry::{obb_from_points, obb_transform, obb_union, Obb3};
use crate::mesh::Mesh;
use crate::state::{rest_pose_worlds, IDENTITY};
use vis::algebra::{Matrix3, Point2, Point3, Vector3};

/// A mesh view ready for a renderer adapter. All values are owned, so callers need not retain the
/// source [`Mesh`]. `bounds` is the aggregate rest-pose world OBB.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderMesh {
    pub pieces: Vec<RenderPiece>,
    pub bounds: Obb3,
}

/// Renderer-neutral geometry and bindings for one source shape.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderPiece {
    pub name: String,
    pub positions: Vec<Point3>,
    pub normals: Vec<Vector3>,
    pub tex_coords: Vec<Point2>,
    /// The second (lightmap) UV set, when the source carries one.
    ///
    /// Always EMPTY for a `MASCEV04` [`Mesh`]: across the whole shipped KDR corpus every one of the
    /// 7324 `[Vis.Shape]`s owns exactly one `TexCoord2` channel, so these repositories have no
    /// second UV set to project.
    pub lightmap_uv: Vec<Point2>,
    /// (сток ВЗ): u32, а не u16 — `general/basis` стоковой карты pd_5floor несёт 74272 вершины,
    /// больше `u16::MAX`. Файловый формат (`Index16` у `MASCEV04`, `[u32; 3]` у граней basis) не
    /// меняется — расширение до u32 при проекции.
    pub indices: Vec<u32>,
    pub material_name: Option<String>,
    pub world: Matrix3,
}

fn render_bounds(mesh: &Mesh, node_worlds: &[Matrix3]) -> Obb3 {
    let mut bounds = Obb3::empty();
    for piece in &mesh.raw_pieces {
        let world = node_worlds
            .get(piece.node_index as usize)
            .copied()
            .unwrap_or(IDENTITY);
        bounds = obb_union(
            &bounds,
            &obb_transform(&obb_from_points(&piece.vertices), &world),
        );
    }
    bounds
}

impl Mesh {
    /// Project this mesh's rest pose into renderer-neutral, owned geometry. Missing normal or UV
    /// channels remain empty. Non-empty channels with a length different from `positions` are
    /// preserved verbatim; validation/rejection belongs to the renderer adapter (Task 3), not
    /// `vis_mesh`.
    #[must_use]
    pub fn render_mesh(&self) -> RenderMesh {
        let node_worlds = rest_pose_worlds(self);
        let bounds = render_bounds(self, &node_worlds);
        let pieces = self.project_pieces(&node_worlds);
        RenderMesh { pieces, bounds }
    }

    /// Pieces in the mesh rest pose, without fitting an aggregate box.
    /// Placed instances compute bounds after composing their placement transform.
    #[must_use]
    pub fn render_pieces(&self) -> Vec<RenderPiece> {
        self.project_pieces(&rest_pose_worlds(self))
    }

    fn project_pieces(&self, node_worlds: &[Matrix3]) -> Vec<RenderPiece> {
        self.raw_pieces
            .iter()
            .map(|piece| {
                let world = node_worlds
                    .get(piece.node_index as usize)
                    .copied()
                    .unwrap_or(IDENTITY);
                let material_name = self
                    .materials
                    .get(piece.material_index as usize)
                    .map(|material| material.name.clone());
                RenderPiece {
                    name: piece.name.clone(),
                    positions: piece.vertices.clone(),
                    normals: piece.normals.clone(),
                    tex_coords: piece.tex_coords.clone(),
                    lightmap_uv: Vec::new(),
                    // Расширение u16-индексов файла до u32-индексов проекции: см. поле.
                    indices: piece
                        .indices
                        .iter()
                        .map(|&index| u32::from(index))
                        .collect(),
                    material_name,
                    world,
                }
            })
            .collect()
    }
}
