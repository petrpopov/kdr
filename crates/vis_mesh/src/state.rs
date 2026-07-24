//! `Vis::MeshState` (RECON §4a/§5) — a posed, traceable instance of a `Mesh`: a world matrix, a
//! per-bone tree of world matrices, a cached world-space OBB, and the built `MeshPiece`s.
//! `new`/`set_world` recompose the bone matrices (`init_matrices`) and rebuild the world OBB
//! (`calc_obb`); the trace methods (Task 10) walk bones -> pieces -> triangles.

use crate::geometry::{mat_mul, obb_transform, obb_union, Obb3};
use crate::mesh::Mesh;
use crate::piece::MeshPiece;
use std::rc::Rc;
use vis::algebra::{Matrix3, Quaternion, Vector3};

/// The identity world matrix (row-major).
pub(crate) const IDENTITY: Matrix3 = Matrix3([
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
]);

/// One posed bone (RECON §5b): current local rotation/translation + the composed WORLD matrix.
#[derive(Debug, Clone, PartialEq)]
pub struct StateNode {
    pub local_rotation: Quaternion,
    pub local_translation: Vector3,
    pub world: Matrix3,
}

/// A posed instance of a mesh.
#[derive(Debug, Clone)]
pub struct MeshState {
    pub mesh: Rc<Mesh>,
    pub pieces: Vec<MeshPiece>,
    pub world: Matrix3,
    pub nodes: Vec<StateNode>,
    pub world_obb: Obb3,
}

impl MeshState {
    /// `constructTreeFromMesh` + `initMatrices` + `calcObb` (RECON §5d): seed each bone from the
    /// mesh's rest pose, world = identity, then compose bone matrices and the world OBB.
    #[must_use]
    pub fn new(mesh: Rc<Mesh>) -> MeshState {
        let nodes = mesh
            .nodes
            .iter()
            .map(|n| StateNode {
                local_rotation: n.rest_rotation,
                local_translation: n.rest_translation,
                world: IDENTITY,
            })
            .collect();
        let pieces = mesh.pieces();
        let mut st = MeshState {
            mesh,
            pieces,
            world: IDENTITY,
            nodes,
            world_obb: Obb3::empty(),
        };
        st.init_matrices();
        st.calc_obb();
        st
    }

    #[must_use]
    pub fn get_world(&self) -> Matrix3 {
        self.world
    }

    /// `setWorld` (RECON §5d): store the world matrix, recompose bone matrices, rebuild the OBB.
    pub fn set_world(&mut self, world: Matrix3) {
        self.world = world;
        self.init_matrices();
        self.calc_obb();
    }

    /// `initMatrices`/`initMatrix` (RECON §5c): recompose every bone's world matrix. A node's world =
    /// `get_transformation_pure(node) * parentWorld` (row-vector); roots use `self.world` as parent.
    /// Nodes are processed parent-before-child (the mesh usually lists parents first; a defensive
    /// pass handles any order). **Task 8 uses a stub `get_transformation_pure` (identity-compose of the
    /// local transform); Task 9 replaces it with the recon-pinned formula.**
    pub(crate) fn init_matrices(&mut self) {
        let n = self.nodes.len();
        let mut done = vec![false; n];
        let mut remaining = n;
        // Iterate until all nodes composed (roots first, then children whose parent is done).
        while remaining > 0 {
            let mut progressed = false;
            for i in 0..n {
                if done[i] {
                    continue;
                }
                let parent = self.mesh.nodes[i].parent;
                let parent_world = match parent {
                    None => self.world,
                    Some(p) => {
                        if !done[p] {
                            continue; // wait for the parent
                        }
                        self.nodes[p].world
                    }
                };
                let local = self.get_transformation_pure(
                    i,
                    self.nodes[i].local_rotation,
                    self.nodes[i].local_translation,
                );
                self.nodes[i].world = mat_mul(&local, &parent_world);
                done[i] = true;
                remaining -= 1;
                progressed = true;
            }
            if !progressed {
                // A cycle or dangling parent: compose the rest against identity to avoid a hang.
                // Index access is load-bearing: `get_transformation_pure` borrows `self`, then we
                // write `self.nodes[i]` — an iterator over `self.nodes` would double-borrow.
                #[allow(clippy::needless_range_loop)]
                for i in 0..n {
                    if !done[i] {
                        let local = self.get_transformation_pure(
                            i,
                            self.nodes[i].local_rotation,
                            self.nodes[i].local_translation,
                        );
                        self.nodes[i].world = mat_mul(&local, &self.world);
                        done[i] = true;
                    }
                }
                break;
            }
        }
    }

    /// Compose a bone's local matrix (`Node::getTransformationPure`, RECON §6b): fold the node's
    /// static `pre_rotate`/`pre_translate`/`post_transform` with the runtime `(rotation, translation)`.
    /// Product order PINNED by idalib (`vis.dll` `@0x1000aea0`, RECON §6b), row-vector convention:
    ///
    /// ```text
    /// local = pre_rotate · R(rotation) · pre_translate · T(translation) · post_transform
    /// ```
    ///
    /// (`R` = `quat_to_matrix`, `T` = `translation_matrix`.) The binary applies `pre_translate`
    /// BEFORE the runtime translation `T` (this swap vs the plan's assumed order is the one recon
    /// correction; all five matrices participate — `post_transform` is included).
    pub(crate) fn get_transformation_pure(
        &self,
        node_index: usize,
        rotation: Quaternion,
        translation: Vector3,
    ) -> Matrix3 {
        use crate::geometry::{mat_mul, quat_to_matrix, translation_matrix};
        let node = &self.mesh.nodes[node_index];
        let r = quat_to_matrix(rotation);
        let t = translation_matrix(translation);
        // pre_rotate · R · pre_translate · T · post_transform  (RECON §6b, idalib-pinned).
        let mut acc = mat_mul(&node.pre_rotate, &r);
        acc = mat_mul(&acc, &node.pre_translate);
        acc = mat_mul(&acc, &t);
        acc = mat_mul(&acc, &node.post_transform);
        acc
    }

    /// `calcObb` (RECON §5c): the world OBB = union of every piece's local OBB transformed by its
    /// bone's world matrix. Axis-aligned (permissive, Grounded fact 3a).
    pub(crate) fn calc_obb(&mut self) {
        let mut acc = Obb3::empty();
        for piece in &self.pieces {
            let w = self.nodes[piece.node_index].world;
            let world_obb = obb_transform(&piece.local_obb, &w);
            acc = obb_union(&acc, &world_obb);
        }
        self.world_obb = acc;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::translation_matrix;
    use crate::mesh::Mesh;

    // A one-root-one-piece mesh (standard triangle in z=0, x,y in [0,1]), built as a real MASCEV04
    // repository with the `vis` crate (crate::mesh::test_support::synth_mesh_bytes, Task 4). Loading it
    // through `Mesh::from_masce` exercises the exact restore->iterate path the runtime uses.
    fn synth_state() -> MeshState {
        let bytes =
            crate::mesh::test_support::synth_mesh_bytes(crate::mesh::test_support::IDENTITY16, &[]);
        MeshState::new(Rc::new(Mesh::from_masce(&bytes).unwrap()))
    }

    #[test]
    fn new_composes_bone_matrices_and_a_nonempty_world_obb() {
        let st = synth_state();
        assert_eq!(st.nodes.len(), 1);
        assert_eq!(st.get_world(), IDENTITY);
        assert!(!st.world_obb.is_empty());
        // Rest pose (identity) -> world OBB encloses the triangle in [0,1]x[0,1]x{0}.
        assert!((st.world_obb.center[0] - 0.5).abs() < 1e-5);
    }

    #[test]
    fn set_world_moves_the_world_obb() {
        let mut st = synth_state();
        let before = st.world_obb.center;
        st.set_world(translation_matrix(Vector3([10.0, 0.0, 0.0])));
        assert_eq!(
            st.get_world(),
            translation_matrix(Vector3([10.0, 0.0, 0.0]))
        );
        assert!((st.world_obb.center[0] - (before[0] + 10.0)).abs() < 1e-4);
    }

    #[test]
    fn get_transformation_pure_folds_in_node_pre_translate() {
        use crate::mesh::test_support::{synth_mesh_bytes, IDENTITY16};
        // A single node with a non-identity pre_translate (shift +5 in x); at rest pose (identity
        // rot/trans) the bone world must reflect that shift, moving the world OBB. `[Vis.Node]`
        // carries pre_rotate/pre_translate/post_transform, so the MASCEV04 loader fills them directly.
        let mut pre_translate = IDENTITY16;
        pre_translate.0[12] = 5.0; // row-major translation element [12] = +5 x
        let st = MeshState::new(Rc::new(
            Mesh::from_masce(&synth_mesh_bytes(pre_translate, &[])).unwrap(),
        ));
        // The triangle (x in [0,1]) shifted +5 -> world OBB center x near 5.5.
        assert!(
            (st.world_obb.center[0] - 5.5).abs() < 1e-4,
            "center.x={}",
            st.world_obb.center[0]
        );
    }
}
