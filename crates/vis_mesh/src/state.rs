//! `Vis::MeshState` (RECON §4a/§5) — a posed, traceable instance of a `Mesh`: a world matrix, a
//! per-bone tree of world matrices, a cached world-space OBB, and the built `MeshPiece`s.
//! `new`/`set_world` recompose the bone matrices (`init_matrices`) and rebuild the world OBB
//! (`calc_obb`); the trace methods (Task 10) walk bones -> pieces -> triangles.

use crate::anim::MeshAnim;
use crate::geometry::{
    mat_inverse, mat_mul, obb_transform, obb_union, ray_vs_obb, transform_ray, Obb3, Ray3,
};
use crate::mesh::Mesh;
use crate::piece::{MeshPiece, TraceType};
use std::rc::Rc;
use vis::algebra::{Matrix3, Quaternion, Vector3};

/// The identity world matrix (row-major).
pub(crate) const IDENTITY: Matrix3 = Matrix3([
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
]);

/// Compose rest-pose node world matrices without cloning a [`Mesh`] or building temporary tracing
/// triangles. Bounds remain caller-specific: `MeshState` uses traceable pieces, while renderer
/// projection includes every raw position channel.
pub(crate) fn rest_pose_worlds(mesh: &Mesh) -> Vec<Matrix3> {
    let n = mesh.nodes.len();
    let mut worlds = vec![IDENTITY; n];
    let mut done = vec![false; n];
    let mut remaining = n;
    while remaining > 0 {
        let mut progressed = false;
        for i in 0..n {
            if done[i] {
                continue;
            }
            let parent_world = match mesh.nodes[i].parent {
                None => IDENTITY,
                Some(parent) if done[parent] => worlds[parent],
                Some(_) => continue,
            };
            worlds[i] = mat_mul(
                &transformation_pure(
                    &mesh.nodes[i],
                    mesh.nodes[i].rest_rotation,
                    mesh.nodes[i].rest_translation,
                ),
                &parent_world,
            );
            done[i] = true;
            remaining -= 1;
            progressed = true;
        }
        if !progressed {
            // Match `init_matrices`: a malformed cyclic tree falls back to identity-parent.
            for i in 0..n {
                if !done[i] {
                    worlds[i] = mat_mul(
                        &transformation_pure(
                            &mesh.nodes[i],
                            mesh.nodes[i].rest_rotation,
                            mesh.nodes[i].rest_translation,
                        ),
                        &IDENTITY,
                    );
                    done[i] = true;
                }
            }
            break;
        }
    }

    worlds
}

fn transformation_pure(
    node: &crate::mesh::MeshNode,
    rotation: Quaternion,
    translation: Vector3,
) -> Matrix3 {
    use crate::geometry::{quat_to_matrix, translation_matrix};
    let r = quat_to_matrix(rotation);
    let t = translation_matrix(translation);
    let mut acc = mat_mul(&node.pre_rotate, &r);
    acc = mat_mul(&acc, &node.pre_translate);
    acc = mat_mul(&acc, &t);
    mat_mul(&acc, &node.post_transform)
}

/// One posed bone (RECON §5b): current local rotation/translation + the composed WORLD matrix.
#[derive(Debug, Clone, PartialEq)]
pub struct StateNode {
    pub local_rotation: Quaternion,
    pub local_translation: Vector3,
    pub world: Matrix3,
}

/// The result of `traceRayWithGroup` (RECON §4e): nearest hit distance (`-1` = miss) + the owning
/// poly-group index (into `Mesh::poly_groups`), or `None` if no group owns the hit poly.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TraceResult {
    pub dist: f32,
    pub group: Option<usize>,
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
        let rest_worlds = rest_pose_worlds(&mesh);
        let nodes = mesh
            .nodes
            .iter()
            .zip(rest_worlds)
            .map(|(n, world)| StateNode {
                local_rotation: n.rest_rotation,
                local_translation: n.rest_translation,
                world,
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

    /// `MeshStateAnim::update(t)` -> `updateFromNode` (RECON §5d): evaluate `anim`'s tracks into each
    /// bone's local rotation/translation (matched by node name), then recompose bone world matrices.
    /// **Faithfully does NOT call `calc_obb`** — the cached world OBB stays as of the last
    /// `set_world`/`new` (RECON §5d; documented in KNOWN_DIVERGENCES). Untracked bones keep their
    /// current local pose.
    pub fn apply_anim(&mut self, anim: &MeshAnim, t: f32) {
        for (i, node) in self.mesh.nodes.iter().enumerate() {
            if let Some(track) = anim.track_for(&node.name) {
                if !track.orient.is_empty() {
                    self.nodes[i].local_rotation = track.sample_orient(t);
                }
                if !track.origin.is_empty() {
                    self.nodes[i].local_translation = track.sample_origin(t);
                }
            }
        }
        self.init_matrices();
        // NOTE: no calc_obb() here — matches the original (stale world OBB after an anim tick).
    }

    /// `initMatrices`/`initMatrix` (RECON §5c): recompose every bone's world matrix. A node's world =
    /// `get_transformation_pure(node) * parentWorld` (row-vector); roots use `self.world` as parent.
    /// Nodes are processed parent-before-child (the mesh usually lists parents first; a defensive
    /// pass handles any order). `get_transformation_pure` composes the recon-pinned formula (see its
    /// own doc below) — `pre_rotate · R(rotation) · pre_translate · T(translation) · post_transform` —
    /// confirmed against the live diff-oracle (`crates/vis_mesh/oracle/DEFERRED-ORACLE.md`, 104/104).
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
                // A cycle: compose the rest against identity to avoid a hang. Dangling parents
                // violate `MeshNode::parent`'s in-range invariant guaranteed by the loader.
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
        transformation_pure(&self.mesh.nodes[node_index], rotation, translation)
    }

    /// `calcObb` (RECON §5c): the world OBB = union of every piece's local OBB transformed by its
    /// bone's world matrix. Axis-aligned (permissive, Grounded fact 3a).
    pub(crate) fn calc_obb(&mut self) {
        let mut acc = Obb3::empty();
        for piece in &self.pieces {
            // Skip a piece whose node index is out of range (unresolved `node_ref` == usize::MAX);
            // mirrors the defensive `self.nodes.get(..)` in `ray_to_bone_local` (unreachable for
            // valid meshes, but the two paths must match — never index-panic here).
            let Some(node) = self.nodes.get(piece.node_index) else {
                continue;
            };
            let world_obb = obb_transform(&piece.local_obb, &node.world);
            acc = obb_union(&acc, &world_obb);
        }
        self.world_obb = acc;
    }

    /// `MeshState::traceRay(ray) const -> f32` (RECON §4a): nearest hit distance across all pieces,
    /// or `-1.0` on a miss. Whole-mesh OBB reject, then per-bone local trace.
    #[must_use]
    pub fn trace_ray(&self, ray: &Ray3) -> f32 {
        if self.reject_whole_mesh(ray) {
            return -1.0;
        }
        let mut best = -1.0f32;
        for piece in &self.pieces {
            let Some(local_ray) = self.ray_to_bone_local(ray, piece.node_index) else {
                continue;
            };
            if ray_vs_obb(&piece.local_obb, &local_ray) == [-1.0, -1.0] {
                continue;
            }
            let r = piece.trace_ray(&local_ray);
            best = Self::nearer(best, r.dist);
        }
        best
    }

    /// The `TraceType`-gated overload (RECON §4d): identical walk, but each piece is traced only if
    /// opaque to `trace_type` (per its material's options).
    #[must_use]
    pub fn trace_ray_typed(&self, ray: &Ray3, trace_type: TraceType) -> f32 {
        if self.reject_whole_mesh(ray) {
            return -1.0;
        }
        let mut best = -1.0f32;
        for piece in &self.pieces {
            let Some(local_ray) = self.ray_to_bone_local(ray, piece.node_index) else {
                continue;
            };
            if ray_vs_obb(&piece.local_obb, &local_ray) == [-1.0, -1.0] {
                continue;
            }
            let opts = piece
                .material_index
                .map(|mi| &self.mesh.materials[mi].options);
            let r = piece.trace_ray_typed(&local_ray, trace_type, opts);
            best = Self::nearer(best, r.dist);
        }
        best
    }

    /// `MeshState::traceRayWithGroup(ray) const -> TraceResult` (RECON §4e): the nearest hit plus the
    /// owning `MeshPolyGroup` (searched by `is_your_poly` over the hit piece + poly id).
    #[must_use]
    pub fn trace_ray_with_group(&self, ray: &Ray3) -> TraceResult {
        if self.reject_whole_mesh(ray) {
            return TraceResult {
                dist: -1.0,
                group: None,
            };
        }
        let mut best_dist = -1.0f32;
        let mut best_piece = 0usize;
        let mut best_poly = 0u16;
        for (pi, piece) in self.pieces.iter().enumerate() {
            let Some(local_ray) = self.ray_to_bone_local(ray, piece.node_index) else {
                continue;
            };
            if ray_vs_obb(&piece.local_obb, &local_ray) == [-1.0, -1.0] {
                continue;
            }
            let r = piece.trace_ray(&local_ray);
            if r.dist >= 0.0 && (best_dist < 0.0 || r.dist < best_dist) {
                best_dist = r.dist;
                best_piece = pi;
                best_poly = r.poly_id;
            }
        }
        if best_dist < 0.0 {
            return TraceResult {
                dist: -1.0,
                group: None,
            };
        }
        let group = self
            .mesh
            .poly_groups
            .iter()
            .position(|g| g.is_your_poly(best_piece, best_poly));
        TraceResult {
            dist: best_dist,
            group,
        }
    }

    // ---- shared helpers ---------------------------------------------------------------------
    fn reject_whole_mesh(&self, ray: &Ray3) -> bool {
        ray_vs_obb(&self.world_obb, ray) == [-1.0, -1.0]
    }

    /// Transform `ray` into bone `node_index`'s local frame (invert its world matrix). `None` if the
    /// piece's node index is out of range (defensive).
    fn ray_to_bone_local(&self, ray: &Ray3, node_index: usize) -> Option<Ray3> {
        let node = self.nodes.get(node_index)?;
        Some(transform_ray(ray, &mat_inverse(&node.world)))
    }

    fn nearer(best: f32, candidate: f32) -> f32 {
        if candidate >= 0.0 && (best < 0.0 || candidate < best) {
            candidate
        } else {
            best
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::translation_matrix;
    use crate::mesh::Mesh;
    use vis::algebra::Point3;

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

    #[test]
    fn trace_ray_hits_the_triangle_at_rest_pose() {
        let st = synth_state();
        // Ray from z=-1 toward +z through (0.25,0.25) -> hit at t=1.
        let ray = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.25, 0.25, -1.0]));
        assert!(
            (st.trace_ray(&ray) - 1.0).abs() < 1e-4,
            "dist={}",
            st.trace_ray(&ray)
        );
        // A ray that misses the whole-mesh OBB returns -1.
        let miss = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([9.0, 9.0, -1.0]));
        assert_eq!(st.trace_ray(&miss), -1.0);
    }

    #[test]
    fn trace_ray_follows_the_posed_bone() {
        let mut st = synth_state();
        // Move the whole state +5 in x; a ray through (5.25,0.25) now hits, one through (0.25,..) misses.
        st.set_world(translation_matrix(Vector3([5.0, 0.0, 0.0])));
        let hit = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([5.25, 0.25, -1.0]));
        assert!((st.trace_ray(&hit) - 1.0).abs() < 1e-4);
        let now_miss = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.25, 0.25, -1.0]));
        assert_eq!(st.trace_ray(&now_miss), -1.0);
    }

    #[test]
    fn trace_ray_with_group_resolves_the_owning_group() {
        use crate::mesh::test_support::{synth_mesh_bytes, IDENTITY16};
        // A synthetic MASCEV04 mesh whose one [Vis.PolyGroup] "torso" owns piece 0 poly 0.
        let st = MeshState::new(Rc::new(
            Mesh::from_masce(&synth_mesh_bytes(IDENTITY16, &[("torso", &[0])])).unwrap(),
        ));
        let ray = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.25, 0.25, -1.0]));
        let tr = st.trace_ray_with_group(&ray);
        assert!((tr.dist - 1.0).abs() < 1e-4);
        assert_eq!(tr.group, Some(0)); // owned by poly-group "torso"
                                       // A miss yields no group.
        let miss = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([9.0, 9.0, -1.0]));
        assert_eq!(
            st.trace_ray_with_group(&miss),
            TraceResult {
                dist: -1.0,
                group: None
            }
        );
    }

    #[test]
    fn apply_anim_moves_a_bone_and_leaves_the_obb_stale() {
        use crate::anim::{AnimTrack, MeshAnim};
        let mut st = synth_state(); // single node "root", one triangle
        let obb_before = st.world_obb;
        let anim = MeshAnim {
            name: "a".into(),
            duration: 1.0,
            tracks: vec![AnimTrack {
                node_name: "root".into(),
                origin: vec![
                    (0.0, Point3([0.0, 0.0, 0.0])),
                    (1.0, Point3([100.0, 0.0, 0.0])),
                ],
                orient: vec![],
            }],
        };
        st.apply_anim(&anim, 1.0);
        // The bone's local translation + world matrix moved...
        assert_eq!(st.nodes[0].local_translation, Vector3([100.0, 0.0, 0.0]));
        assert!(
            st.nodes[0].world.0[12].abs() > 50.0,
            "bone world tx={}",
            st.nodes[0].world.0[12]
        );
        // ...but the cached world OBB is intentionally STALE (unchanged) after an anim tick.
        assert_eq!(st.world_obb, obb_before);
    }

    #[test]
    fn mesh_state_anim_update_drives_the_state() {
        use crate::anim::{AnimTrack, MeshAnim, MeshStateAnim};
        let mut st = synth_state();
        let anim = Rc::new(MeshAnim {
            name: "a".into(),
            duration: 2.0,
            tracks: vec![AnimTrack {
                node_name: "root".into(),
                origin: vec![
                    (0.0, Point3([0.0, 0.0, 0.0])),
                    (2.0, Point3([20.0, 0.0, 0.0])),
                ],
                orient: vec![],
            }],
        });
        let mut player = MeshStateAnim::new(anim);
        player.update(&mut st, 1.0); // halfway -> translation 10
        assert_eq!(player.current_time(), 1.0);
        assert_eq!(player.duration(), 2.0);
        assert!((st.nodes[0].local_translation.0[0] - 10.0).abs() < 1e-4);
    }

    #[test]
    fn get_transformation_pure_pins_pre_translate_before_the_runtime_translation() {
        // The Task-9 compose order is idalib-pinned (RECON §6b) as
        //   pre_rotate · R · pre_translate · T · post_transform,
        // i.e. the node's static `pre_translate` is applied BEFORE the runtime translation `T`. The
        // other pre_translate test uses a PURE-translation pre_translate, which COMMUTES with `T` and
        // therefore CANNOT distinguish the pinned order from the swapped one. Here `pre_translate`
        // carries a non-uniform SCALE block, so it does NOT commute with `T`: the pinned order and the
        // swapped order (pre_rotate · R · T · pre_translate · post_transform) yield different matrices,
        // and we assert `get_transformation_pure` matches the PINNED one — catching a future regression
        // that swaps `pre_translate` past `T`.
        use crate::geometry::{mat_mul, quat_to_matrix, translation_matrix};
        use crate::mesh::test_support::{synth_mesh_bytes, IDENTITY16};

        // pre_translate = non-uniform scale diag(2,3,4) + a translation -> NOT a pure translation.
        let mut pre_t = IDENTITY16;
        pre_t.0[0] = 2.0;
        pre_t.0[5] = 3.0;
        pre_t.0[10] = 4.0;
        pre_t.0[12] = 1.5;
        pre_t.0[13] = -2.5;
        pre_t.0[14] = 0.5;

        let st = MeshState::new(Rc::new(
            Mesh::from_masce(&synth_mesh_bytes(pre_t, &[])).unwrap(),
        ));
        let node = &st.mesh.nodes[0];
        assert_eq!(
            node.pre_translate, pre_t,
            "loader carried the scale-block pre_translate"
        );

        // Non-trivial runtime rotation (90 deg about +z) + translation.
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let rotation = Quaternion([0.0, 0.0, s, s]);
        let translation = Vector3([3.0, 4.0, 5.0]);
        let r = quat_to_matrix(rotation);
        let t = translation_matrix(translation);
        let approx = |a: &Matrix3, b: &Matrix3| {
            a.0.iter()
                .zip(b.0.iter())
                .all(|(x, y)| (x - y).abs() < 1e-4)
        };

        // PINNED: pre_rotate · R · pre_translate · T · post_transform.
        let mut pinned = mat_mul(&node.pre_rotate, &r);
        pinned = mat_mul(&pinned, &node.pre_translate);
        pinned = mat_mul(&pinned, &t);
        pinned = mat_mul(&pinned, &node.post_transform);

        // SWAPPED: pre_rotate · R · T · pre_translate · post_transform  (the regression to catch).
        let mut swapped = mat_mul(&node.pre_rotate, &r);
        swapped = mat_mul(&swapped, &t);
        swapped = mat_mul(&swapped, &node.pre_translate);
        swapped = mat_mul(&swapped, &node.post_transform);

        // The scale block makes the two orders genuinely different (guards the test itself).
        assert!(
            !approx(&pinned, &swapped),
            "the scale-block pre_translate must not commute with T (else the test proves nothing)"
        );

        let got = st.get_transformation_pure(0, rotation, translation);
        assert!(
            approx(&got, &pinned),
            "must match the PINNED order pre_rotate·R·pre_translate·T·post"
        );
        assert!(
            !approx(&got, &swapped),
            "must NOT match the swapped order (a swap of pre_translate past T is a regression)"
        );
    }
}
