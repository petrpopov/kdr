//! A read-only triangle BVH for "does anything solid stand between these two points".
//!
//! Built once per level and asked a few thousand times a second by the halo pass
//! (`recon/HALO-EFFECTS.md`: the original traces camera->halo at 5 Hz per halo and fades an
//! occluded one out). Deliberately minimal — any-hit, no nearest-hit, no surface data — because
//! that is the only question asked of it.
//!
//! **What it is built from is a reconstruction.** The original traces through `ShotTracer`
//! (`sub_4993C0`) with flag mask 23, whose individual bits select categories of geometry that this
//! pass did not resolve (they belong to the shooting side of the engine). This port feeds it the
//! level's opaque geometry only: a transparent or additive surface — including the glowing lamp
//! quads that halos are placed on top of — must not block the halo sitting in front of it. See
//! `oracle/KNOWN_DIVERGENCES.md`.

/// Leaf size: splitting below this costs more traversal than the intersections it saves.
const MAX_LEAF_TRIANGLES: usize = 8;
/// Guards against a pathological split that never separates anything.
const MAX_DEPTH: usize = 32;

#[derive(Clone, Copy, Debug)]
struct Aabb {
    min: [f32; 3],
    max: [f32; 3],
}

impl Aabb {
    const EMPTY: Self = Self {
        min: [f32::INFINITY; 3],
        max: [f32::NEG_INFINITY; 3],
    };

    fn add_point(&mut self, point: [f32; 3]) {
        for ((min, max), component) in self.min.iter_mut().zip(&mut self.max).zip(point) {
            *min = min.min(component);
            *max = max.max(component);
        }
    }

    fn longest_axis(&self) -> usize {
        let extents = [
            self.max[0] - self.min[0],
            self.max[1] - self.min[1],
            self.max[2] - self.min[2],
        ];
        if extents[0] >= extents[1] && extents[0] >= extents[2] {
            0
        } else if extents[1] >= extents[2] {
            1
        } else {
            2
        }
    }

    /// Slab test against a segment expressed as `origin + t * direction`, `t` in `0..=1`.
    fn intersects_segment(&self, origin: [f32; 3], inv_direction: [f32; 3]) -> bool {
        let mut enter = 0.0f32;
        let mut exit = 1.0f32;
        for (((min, max), start), inverse) in self
            .min
            .iter()
            .zip(&self.max)
            .zip(origin)
            .zip(inv_direction)
        {
            let near = (min - start) * inverse;
            let far = (max - start) * inverse;
            let (near, far) = if near <= far {
                (near, far)
            } else {
                (far, near)
            };
            enter = enter.max(near);
            exit = exit.min(far);
            if enter > exit {
                return false;
            }
        }
        true
    }
}

#[derive(Clone, Copy, Debug)]
enum Node {
    Leaf {
        bounds: Aabb,
        start: usize,
        len: usize,
    },
    Split {
        bounds: Aabb,
        right: usize,
    },
}

/// Triangles of one level, in a bounding-volume hierarchy.
#[derive(Debug, Default)]
pub struct OcclusionGeometry {
    triangles: Vec<[[f32; 3]; 3]>,
    nodes: Vec<Node>,
}

impl OcclusionGeometry {
    /// Builds the hierarchy. Triangles with a non-finite vertex are dropped rather than poisoning
    /// every bounding box they land in.
    #[must_use]
    pub fn build(triangles: Vec<[[f32; 3]; 3]>) -> Self {
        let mut triangles: Vec<[[f32; 3]; 3]> = triangles
            .into_iter()
            .filter(|triangle| {
                triangle
                    .iter()
                    .flatten()
                    .all(|component| component.is_finite())
            })
            .collect();
        if triangles.is_empty() {
            return Self::default();
        }
        let mut nodes = Vec::new();
        let count = triangles.len();
        build_node(&mut triangles, &mut nodes, 0, count, 0);
        Self { triangles, nodes }
    }

    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// Whether any triangle stands strictly between `from` and `to`.
    ///
    /// Endpoints are excluded by a relative epsilon so a halo sitting exactly on a surface — which
    /// is where level authors put them — is not occluded by that surface.
    #[must_use]
    pub fn occluded(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let direction = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
        let length_squared =
            direction[0] * direction[0] + direction[1] * direction[1] + direction[2] * direction[2];
        if !length_squared.is_finite() || length_squared <= f32::EPSILON {
            return false;
        }
        // A zero component yields an infinite reciprocal, which the slab test handles: the
        // comparisons stay well-defined for a ray parallel to a slab.
        let inv_direction = [1.0 / direction[0], 1.0 / direction[1], 1.0 / direction[2]];
        // Excludes both endpoints. 1e-3 of the segment is under a millimetre at the ~1 m distances
        // that matter here and still clears the surface a halo is mounted on.
        let epsilon = 1e-3;
        let mut stack = vec![0usize];
        while let Some(index) = stack.pop() {
            match self.nodes[index] {
                Node::Leaf { bounds, start, len } => {
                    if !bounds.intersects_segment(from, inv_direction) {
                        continue;
                    }
                    for triangle in &self.triangles[start..start + len] {
                        if let Some(t) = intersect(from, direction, triangle) {
                            if t > epsilon && t < 1.0 - epsilon {
                                return true;
                            }
                        }
                    }
                }
                Node::Split { bounds, right } => {
                    if bounds.intersects_segment(from, inv_direction) {
                        stack.push(index + 1);
                        stack.push(right);
                    }
                }
            }
        }
        false
    }
}

fn build_node(
    triangles: &mut [[[f32; 3]; 3]],
    nodes: &mut Vec<Node>,
    start: usize,
    len: usize,
    depth: usize,
) -> usize {
    let mut bounds = Aabb::EMPTY;
    for triangle in &triangles[start..start + len] {
        for vertex in triangle {
            bounds.add_point(*vertex);
        }
    }
    let index = nodes.len();
    if len <= MAX_LEAF_TRIANGLES || depth >= MAX_DEPTH {
        nodes.push(Node::Leaf { bounds, start, len });
        return index;
    }
    let axis = bounds.longest_axis();
    let slice = &mut triangles[start..start + len];
    slice.sort_by(|a, b| {
        let centroid = |triangle: &[[f32; 3]; 3]| {
            (triangle[0][axis] + triangle[1][axis] + triangle[2][axis]) / 3.0
        };
        centroid(a)
            .partial_cmp(&centroid(b))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let half = len / 2;
    // Reserve this node's slot before recursing so the left child is always at `index + 1`.
    nodes.push(Node::Split { bounds, right: 0 });
    build_node(triangles, nodes, start, half, depth + 1);
    let right = build_node(triangles, nodes, start + half, len - half, depth + 1);
    nodes[index] = Node::Split { bounds, right };
    index
}

/// Möller-Trumbore, returning the parametric distance along `direction` (so `t` is in `0..=1` for
/// a hit inside the segment). Two-sided: a wall occludes from either face.
fn intersect(origin: [f32; 3], direction: [f32; 3], triangle: &[[f32; 3]; 3]) -> Option<f32> {
    let edge1 = sub(triangle[1], triangle[0]);
    let edge2 = sub(triangle[2], triangle[0]);
    let pvec = cross(direction, edge2);
    let determinant = dot(edge1, pvec);
    if determinant.abs() < 1e-12 {
        return None;
    }
    let inv_determinant = 1.0 / determinant;
    let tvec = sub(origin, triangle[0]);
    let u = dot(tvec, pvec) * inv_determinant;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let qvec = cross(tvec, edge1);
    let v = dot(direction, qvec) * inv_determinant;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    Some(dot(edge2, qvec) * inv_determinant)
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unit quad in the plane z = 0, spanning x,y in 0..1.
    fn wall() -> Vec<[[f32; 3]; 3]> {
        vec![
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
            [[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
        ]
    }

    #[test]
    fn a_segment_crossing_a_wall_is_occluded() {
        let geometry = OcclusionGeometry::build(wall());
        assert!(geometry.occluded([0.5, 0.5, -1.0], [0.5, 0.5, 1.0]));
    }

    #[test]
    fn a_segment_that_stops_short_of_the_wall_is_not_occluded() {
        let geometry = OcclusionGeometry::build(wall());
        assert!(!geometry.occluded([0.5, 0.5, -1.0], [0.5, 0.5, -0.1]));
    }

    #[test]
    fn a_segment_beside_the_wall_is_not_occluded() {
        let geometry = OcclusionGeometry::build(wall());
        assert!(!geometry.occluded([5.0, 5.0, -1.0], [5.0, 5.0, 1.0]));
    }

    #[test]
    fn a_wall_occludes_from_either_side() {
        let geometry = OcclusionGeometry::build(wall());
        assert!(geometry.occluded([0.5, 0.5, 1.0], [0.5, 0.5, -1.0]));
    }

    #[test]
    fn an_endpoint_lying_on_the_surface_is_not_occluded_by_it() {
        // Where level authors actually put halos: flush against the lamp they belong to.
        let geometry = OcclusionGeometry::build(wall());
        assert!(!geometry.occluded([0.5, 0.5, -1.0], [0.5, 0.5, 0.0]));
        assert!(!geometry.occluded([0.5, 0.5, 0.0], [0.5, 0.5, -1.0]));
    }

    #[test]
    fn empty_geometry_occludes_nothing() {
        let geometry = OcclusionGeometry::build(Vec::new());
        assert!(geometry.is_empty());
        assert!(!geometry.occluded([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]));
    }

    #[test]
    fn a_degenerate_segment_is_not_occluded() {
        let geometry = OcclusionGeometry::build(wall());
        assert!(!geometry.occluded([0.5, 0.5, 0.5], [0.5, 0.5, 0.5]));
    }

    #[test]
    fn non_finite_triangles_are_dropped_rather_than_poisoning_the_hierarchy() {
        let mut triangles = wall();
        triangles.push([
            [f32::NAN, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [f32::INFINITY, 1.0, 0.0],
        ]);
        let geometry = OcclusionGeometry::build(triangles);
        assert_eq!(geometry.triangle_count(), 2);
        // The surviving wall still works, which it would not if a NaN had widened a bounding box.
        assert!(geometry.occluded([0.5, 0.5, -1.0], [0.5, 0.5, 1.0]));
    }

    #[test]
    fn many_triangles_still_resolve_correctly_through_the_hierarchy() {
        // Enough to force several levels of splitting, laid out so exactly one blocks the segment.
        let mut triangles = Vec::new();
        for index in 0..200 {
            let x = index as f32 * 2.0;
            triangles.push([[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x + 1.0, 1.0, 0.0]]);
        }
        let geometry = OcclusionGeometry::build(triangles);
        assert_eq!(geometry.triangle_count(), 200);
        // Through triangle 100's face.
        assert!(geometry.occluded([200.7, 0.2, -1.0], [200.7, 0.2, 1.0]));
        // Through the gap between two triangles.
        assert!(!geometry.occluded([201.5, 0.2, -1.0], [201.5, 0.2, 1.0]));
    }
}
