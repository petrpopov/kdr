//! `Vis::MeshPiece` (RECON §2/§3/§4c) — one traceable piece: triangles (from Position3 + Index16),
//! a local-space OBB, and the owning node/material indices. `TraceType` (RECON §4d) selects the
//! material option that gates opacity per ray kind.

use crate::geometry::{obb_from_points, ray_vs_triangle, Obb3, Ray3};
use vis::algebra::Point3;
use vis::optionset::{OptionSet, OptionValue};

/// Which kind of ray is being traced (RECON §4d). Each maps to a material option name; a piece is
/// opaque to the ray iff the option is absent or true.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceType {
    Cursor = 0,
    Visibility = 1,
    Physics = 2,
}

impl TraceType {
    pub fn option_name(self) -> &'static str {
        match self {
            TraceType::Cursor => "cursoropaque",
            TraceType::Visibility => "visibilityopaque",
            TraceType::Physics => "physicsopaque",
        }
    }
}

/// One triangle: its 3 world/local vertices and its poly id (= triangle index within the piece,
/// RECON §4c). `poly_id` resolves the owning `MeshPolyGroup` in `trace_ray_with_group` (Task 10).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Triangle {
    pub v: [Point3; 3],
    pub poly_id: u16,
}

/// The result of tracing one piece (RECON §4c): nearest hit distance (`-1` = miss) + the poly id.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IntermediateTraceResult {
    pub dist: f32,
    pub poly_id: u16,
}

impl IntermediateTraceResult {
    pub const MISS: IntermediateTraceResult = IntermediateTraceResult {
        dist: -1.0,
        poly_id: 0,
    };
}

/// A runtime traceable piece.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshPiece {
    pub name: String,
    pub node_index: usize,
    pub material_index: Option<usize>,
    pub triangles: Vec<Triangle>,
    pub local_obb: Obb3,
}

impl MeshPiece {
    /// Build from a Position3 vertex array + Index16 index array (RECON §3): triangles = indices in
    /// groups of 3; local OBB = axis-aligned box over the vertices (`calcObb`, permissive per
    /// Grounded fact 3a). A malformed (non-multiple-of-3 or out-of-range) index list is truncated to
    /// the valid triangle prefix — the loader's real-file test guarantees valid data.
    pub fn build(
        name: String,
        node_index: usize,
        material_index: Option<usize>,
        vertices: &[Point3],
        indices: &[u16],
    ) -> MeshPiece {
        let mut triangles = Vec::with_capacity(indices.len() / 3);
        for (t, tri) in indices.chunks_exact(3).enumerate() {
            let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if a < vertices.len() && b < vertices.len() && c < vertices.len() {
                triangles.push(Triangle {
                    v: [vertices[a], vertices[b], vertices[c]],
                    poly_id: t as u16,
                });
            }
        }
        let local_obb = obb_from_points(vertices);
        MeshPiece {
            name,
            node_index,
            material_index,
            triangles,
            local_obb,
        }
    }

    /// Recompute the local-space OBB from the current triangle vertices (`calcObb`).
    pub fn calc_obb(&self) -> Obb3 {
        let pts: Vec<Point3> = self.triangles.iter().flat_map(|t| t.v).collect();
        obb_from_points(&pts)
    }

    /// Trace a (bone-local) ray against this piece's triangles; return the nearest hit (RECON §4c).
    /// `local_ray` must already be in this piece's bone-local frame.
    pub fn trace_ray(&self, local_ray: &Ray3) -> IntermediateTraceResult {
        let mut best = IntermediateTraceResult::MISS;
        for tri in &self.triangles {
            if let Some(t) = ray_vs_triangle(local_ray, tri.v[0], tri.v[1], tri.v[2]) {
                if best.dist < 0.0 || t < best.dist {
                    best = IntermediateTraceResult {
                        dist: t,
                        poly_id: tri.poly_id,
                    };
                }
            }
        }
        best
    }

    /// Is this piece opaque to a `trace_type` ray, given its material's options (RECON §4d)?
    /// Opaque iff the option is ABSENT or present-and-true. A missing material ⇒ opaque (default).
    pub fn is_opaque_to(options: Option<&OptionSet>, trace_type: TraceType) -> bool {
        let Some(opts) = options else {
            return true;
        };
        let name = trace_type.option_name();
        match opts.entries.iter().find(|(k, _)| k == name) {
            None => true, // option absent -> opaque
            Some((_, OptionValue::Scalar { bytes, .. })) => bytes.iter().any(|&b| b != 0),
            Some((_, OptionValue::Null)) => false, // explicit null -> transparent
            Some(_) => true, // a non-bool value present -> treat as opaque (present == set)
        }
    }

    /// Trace only if opaque to `trace_type` (RECON §4d); otherwise miss. `options` is the piece's
    /// material `OptionSet` (or `None` if the piece has no material).
    pub fn trace_ray_typed(
        &self,
        local_ray: &Ray3,
        trace_type: TraceType,
        options: Option<&OptionSet>,
    ) -> IntermediateTraceResult {
        if MeshPiece::is_opaque_to(options, trace_type) {
            self.trace_ray(local_ray)
        } else {
            IntermediateTraceResult::MISS
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Ray3;
    use vis::algebra::Vector3;

    fn two_triangle_piece() -> MeshPiece {
        // Two triangles in the z=0 plane: one near origin, one shifted +2 in z (a second layer) so a
        // ray hits the nearer first.
        let verts = vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([2.0, 0.0, 0.0]),
            Point3([0.0, 2.0, 0.0]),
            Point3([0.0, 0.0, 2.0]),
            Point3([2.0, 0.0, 2.0]),
            Point3([0.0, 2.0, 2.0]),
        ];
        let idx = vec![0u16, 1, 2, 3, 4, 5];
        MeshPiece::build("p".into(), 0, Some(0), &verts, &idx)
    }

    #[test]
    fn build_makes_one_triangle_per_index_triple_with_poly_ids() {
        let p = two_triangle_piece();
        assert_eq!(p.triangles.len(), 2);
        assert_eq!(p.triangles[0].poly_id, 0);
        assert_eq!(p.triangles[1].poly_id, 1);
        // local OBB encloses z in [0,2].
        assert_eq!(p.local_obb.center[2], 1.0);
        assert_eq!(p.local_obb.half[2], 1.0);
    }

    #[test]
    fn trace_returns_the_nearer_triangle() {
        let p = two_triangle_piece();
        // Ray from z=-1 toward +z through (0.25,0.25): hits z=0 triangle (t=1), then z=2 (t=3).
        let ray = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.25, 0.25, -1.0]));
        let hit = p.trace_ray(&ray);
        assert_eq!(hit.poly_id, 0);
        assert!((hit.dist - 1.0).abs() < 1e-5);
    }

    #[test]
    fn trace_misses_return_negative_one() {
        let p = two_triangle_piece();
        let ray = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([9.0, 9.0, -1.0]));
        assert_eq!(p.trace_ray(&ray), IntermediateTraceResult::MISS);
    }

    #[test]
    fn each_opaque_option_of_the_material_hides_the_piece_from_its_own_trace_only() {
        // Ключ материала `<вид>opaque = 0` делает кусок прозрачным только для своего вида луча.
        let all = [TraceType::Cursor, TraceType::Visibility, TraceType::Physics];
        for (key, own) in [
            ("cursoropaque", TraceType::Cursor),
            ("visibilityopaque", TraceType::Visibility),
            ("physicsopaque", TraceType::Physics),
        ] {
            let mut options = OptionSet::new();
            options.entries.push((
                key.into(),
                OptionValue::Scalar {
                    tag: 1,
                    bytes: [0, 0, 0, 0],
                },
            ));
            for trace_type in all {
                assert_eq!(
                    MeshPiece::is_opaque_to(Some(&options), trace_type),
                    trace_type != own,
                    "{key}=0, луч {trace_type:?}"
                );
            }
        }
    }

    #[test]
    fn absent_option_is_opaque_present_false_is_transparent() {
        let empty = OptionSet::new();
        assert!(MeshPiece::is_opaque_to(Some(&empty), TraceType::Physics)); // absent -> opaque
        assert!(MeshPiece::is_opaque_to(None, TraceType::Physics)); // no material -> opaque

        let mut opaque_true = OptionSet::new();
        opaque_true.entries.push((
            "physicsopaque".into(),
            OptionValue::Scalar {
                tag: 1,
                bytes: [1, 0, 0, 0],
            },
        ));
        assert!(MeshPiece::is_opaque_to(
            Some(&opaque_true),
            TraceType::Physics
        ));

        let mut opaque_false = OptionSet::new();
        opaque_false.entries.push((
            "physicsopaque".into(),
            OptionValue::Scalar {
                tag: 1,
                bytes: [0, 0, 0, 0],
            },
        ));
        assert!(!MeshPiece::is_opaque_to(
            Some(&opaque_false),
            TraceType::Physics
        ));
    }

    #[test]
    fn typed_trace_skips_a_transparent_piece() {
        let p = two_triangle_piece();
        let ray = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.25, 0.25, -1.0]));
        // Opaque to cursor (option absent) -> hits.
        assert!(
            p.trace_ray_typed(&ray, TraceType::Cursor, Some(&OptionSet::new()))
                .dist
                >= 0.0
        );
        // Transparent to physics (option false) -> miss.
        let mut transparent = OptionSet::new();
        transparent.entries.push((
            "physicsopaque".into(),
            OptionValue::Scalar {
                tag: 1,
                bytes: [0, 0, 0, 0],
            },
        ));
        assert_eq!(
            p.trace_ray_typed(&ray, TraceType::Physics, Some(&transparent)),
            IntermediateTraceResult::MISS
        );
    }
}
