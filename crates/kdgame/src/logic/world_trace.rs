//! A read-only triangle BVH for "what does a straight line through the level's solid geometry
//! actually hit" -- the ONE primitive three otherwise-unrelated callers in this crate all need,
//! because the ORIGINAL answers all three with the SAME trace: `kdgame.exe`'s `ShotTracer` class
//! (`sub_4993C0`/`sub_521180`/`sub_5208F0`) traces `general/basis`'s triangle geometry with a
//! caller-supplied bit mask selecting which categories of geometry that specific caller's ray
//! should stop at. This port never recovered the mask bits themselves (CLAUDE.md's own aim-bug
//! section), but the THREE call sites are settled:
//!
//! - the halo pass's camera->halo occlusion fade (`level::halo_pass`, M2's own pilot use of this
//!   type, mask `23`, `recon/HALO-EFFECTS.md`);
//! - the tactical cursor's screen-to-world pick (`logic::pick::pick_ray_world`, `sub_570DA0`, mask
//!   `103 = 0x67`);
//! - the vision line-of-sight check (`logic::vision::body_visible`, `sub_581D80`/`sub_581CA0`).
//!
//! **Lives in `logic`, not `level` (where the halo pass originally built it in M2), because M5.4/
//! M5.6 both needed the SAME primitive from the LOGIC layer** -- `logic` must never depend on
//! `level` (the reverse dependency already exists everywhere in this crate: `level::scene` imports
//! from `logic::pick`/`logic::vision`, never the other way around), so a type two `logic` modules
//! both need to call cannot live in `level` without either duplicating it or introducing a cycle.
//! `level::gpu`/`level::halo_pass` now import this FROM `logic` instead; see
//! `level::gpu::gameplay_trace_geometry` and `level::gpu::occlusion_geometry` for the two DIFFERENT
//! triangle sets the two production call sites each build from the SAME [`WorldTrace`] type (they
//! deliberately do not share one instance -- see `gameplay_trace_geometry`'s own doc for why the
//! halo pass's own floor-index exclusion must not leak into the gameplay trace).
//!
//! Deliberately minimal: any-hit ([`WorldTrace::occluded`]) for a caller that only wants a yes/no
//! answer, nearest-hit ([`WorldTrace::cast`]) for a caller that wants the actual surface point --
//! no surface/material data at all, because neither query needs it.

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
    ///
    /// **Guards a real degenerate case, found by this crate's own M5-tactical followup tests, not
    /// merely theorized**: a triangle set that is perfectly FLAT on one axis (every wall/floor
    /// this crate feeds in is a 2D surface, so its own AABB is always zero-width on at least one
    /// axis) combines with a ray whose `direction` has an exactly-zero component on that SAME axis
    /// (a straight vertical pick, or a level-plane-aligned horizontal line of sight -- both
    /// ordinary, expected inputs for [`crate::logic::pick::pick_ray_world`]/
    /// [`crate::logic::vision::body_visible`], not edge cases those callers avoid) to produce an
    /// infinite `inverse` on that axis. If the ray's `origin` ALSO happens to sit exactly on that
    /// axis's own `min` (a wall's base at the same Z a floor-level ray starts from is a real
    /// scenario, not a contrived one), the naive `(min - start) * inverse` formula computes
    /// `0.0 * f32::INFINITY`, which IEEE 754 defines as `NaN` -- and `NaN`'s comparisons are all
    /// `false`, which silently discards a real intersection instead of finding it (pinned by
    /// `tests::a_flat_aabb_touched_by_an_axis_aligned_ray_at_its_own_origin_is_not_missed`).
    /// Handled by treating an infinite `inverse` as "this axis is degenerate": if `origin` already
    /// sits within `[min, max]` on it, the axis constrains nothing (a ray parallel to the slab,
    /// inside it, can cross at any `t`); if `origin` sits outside `[min, max]`, the ray can never
    /// reach the slab on this axis at all, regardless of `t`.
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
            if !inverse.is_finite() {
                if start < *min || start > *max {
                    return false;
                }
                continue;
            }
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

/// One [`WorldTrace::cast`] result: the nearest surface a ray reached.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// The ray parameter the hit sits at, in the CALLER's own `direction` units (matching every
    /// other ray helper in this crate, e.g. `logic::pick::ray_vs_vertical_cylinder`'s own doc):
    /// `direction` need not be normalized, and this is `distance` such that `origin + direction *
    /// distance == point`.
    pub distance: f32,
    /// The world-space point the ray reached.
    pub point: [f32; 3],
    /// ⭐ KDR-49: единичная нормаль треугольника, в который пришли (`cross(e1, e2)`
    /// нормализованный, двусторонний — как и сам трейс). Нужна отскоку параболы гранаты
    /// (`sub_40DA40` читает нормаль попадания из своего шаг-рейкаста `sub_40DF10`); остальные
    /// потребители [`WorldTrace::cast`] поле просто не читают.
    pub normal: [f32; 3],
}

/// Triangles of one level, in a bounding-volume hierarchy.
#[derive(Debug, Default)]
pub struct WorldTrace {
    triangles: Vec<[[f32; 3]; 3]>,
    nodes: Vec<Node>,
}

impl WorldTrace {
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

    /// `true` when this trace has no triangles to walk at all -- the "geometry unavailable"
    /// signal every caller in this crate ([`crate::logic::pick::pick_ray_world`],
    /// [`crate::logic::vision::body_visible`]) checks before trusting a real trace over its own
    /// coarser fallback (height-field ground march / hex-edge walk respectively), so a level whose
    /// `general/basis` failed to load or resolved to nothing does not silently report "nothing is
    /// ever occluded" instead of falling back.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// Whether any triangle stands strictly between `from` and `to`.
    ///
    /// Endpoints are excluded by a relative epsilon so a halo sitting exactly on a surface — which
    /// is where level authors put them — is not occluded by that surface. The SAME exclusion also
    /// makes this safe for [`crate::logic::vision::body_visible`]'s own use: an observer or target
    /// standing with its feet essentially ON the floor never has that floor triangle reported as
    /// "between" it and anything else.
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

    /// The NEAREST triangle `origin + direction * t` (`t` in `(0, max_distance]`) reaches, or
    /// `None` when nothing is hit within `max_distance` -- unlike [`Self::occluded`], which stops
    /// at the FIRST triangle found (a yes/no question needs no more), a caller resolving "what
    /// surface is under the cursor" ([`crate::logic::pick::pick_ray_world`]) needs the CLOSEST one
    /// specifically, since the BVH's own traversal order is a spatial partition, not a distance
    /// order.
    ///
    /// `direction` need not be normalized; `distance` comes back in `direction`'s own units
    /// (matching [`crate::logic::pick::ray_vs_vertical_cylinder`]'s own contract). A small,
    /// absolute near-epsilon (not a fraction of `max_distance`, unlike [`Self::occluded`]'s
    /// relative one) keeps a ray whose origin sits exactly on a surface from immediately
    /// re-hitting that same surface at `t ~= 0`; there is no far-endpoint exclusion, because unlike
    /// a halo deliberately mounted flush against its own surface, a cursor ray genuinely wants
    /// whatever the true nearest surface is, all the way out to `max_distance`.
    #[must_use]
    pub fn cast(&self, origin: [f32; 3], direction: [f32; 3], max_distance: f32) -> Option<Hit> {
        if self.nodes.is_empty() || !max_distance.is_finite() || max_distance <= 0.0 {
            return None;
        }
        let scaled = [
            direction[0] * max_distance,
            direction[1] * max_distance,
            direction[2] * max_distance,
        ];
        let length_squared = scaled[0] * scaled[0] + scaled[1] * scaled[1] + scaled[2] * scaled[2];
        if !length_squared.is_finite() || length_squared <= f32::EPSILON {
            return None;
        }
        let inv_direction = [1.0 / scaled[0], 1.0 / scaled[1], 1.0 / scaled[2]];
        // Absolute, not relative to the segment length like `occluded`'s -- `max_distance` here is
        // a SEARCH CUTOFF (often a level's whole far plane), not the true length of a purpose-built
        // segment, so a fraction of it would be a wildly oversized dead zone right at the origin.
        const NEAR_EPSILON: f32 = 1e-5;
        // ⭐ KDR-49: best carries the triangle with it, so the hit comes back with a normal.
        let mut best: Option<(f32, [[f32; 3]; 3])> = None;
        let mut stack = vec![0usize];
        while let Some(index) = stack.pop() {
            match self.nodes[index] {
                Node::Leaf { bounds, start, len } => {
                    if !bounds.intersects_segment(origin, inv_direction) {
                        continue;
                    }
                    for triangle in &self.triangles[start..start + len] {
                        if let Some(t) = intersect(origin, scaled, triangle) {
                            if t > NEAR_EPSILON
                                && t <= 1.0
                                && best.as_ref().is_none_or(|(closest, _)| t < *closest)
                            {
                                best = Some((t, *triangle));
                            }
                        }
                    }
                }
                Node::Split { bounds, right } => {
                    if bounds.intersects_segment(origin, inv_direction) {
                        stack.push(index + 1);
                        stack.push(right);
                    }
                }
            }
        }
        best.map(|(t, triangle)| {
            let edge1 = sub(triangle[1], triangle[0]);
            let edge2 = sub(triangle[2], triangle[0]);
            let normal = normalized(cross(edge1, edge2));
            Hit {
                distance: t * max_distance,
                point: [
                    origin[0] + scaled[0] * t,
                    origin[1] + scaled[1] * t,
                    origin[2] + scaled[2] * t,
                ],
                normal,
            }
        })
    }
}

/// `sub(a, b)`, shared with [`intersect`] and the [`Hit::normal`] computation.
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

/// A unit-length copy of `v`; the zero vector stays the zero vector rather than turning into a
/// non-finite value a caller would have to second-guess.
fn normalized(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length > f32::EPSILON {
        [v[0] / length, v[1] / length, v[2] / length]
    } else {
        v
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
        let geometry = WorldTrace::build(wall());
        assert!(geometry.occluded([0.5, 0.5, -1.0], [0.5, 0.5, 1.0]));
    }

    #[test]
    fn a_segment_that_stops_short_of_the_wall_is_not_occluded() {
        let geometry = WorldTrace::build(wall());
        assert!(!geometry.occluded([0.5, 0.5, -1.0], [0.5, 0.5, -0.1]));
    }

    #[test]
    fn a_segment_beside_the_wall_is_not_occluded() {
        let geometry = WorldTrace::build(wall());
        assert!(!geometry.occluded([5.0, 5.0, -1.0], [5.0, 5.0, 1.0]));
    }

    #[test]
    fn a_wall_occludes_from_either_side() {
        let geometry = WorldTrace::build(wall());
        assert!(geometry.occluded([0.5, 0.5, 1.0], [0.5, 0.5, -1.0]));
    }

    #[test]
    fn an_endpoint_lying_on_the_surface_is_not_occluded_by_it() {
        // Where level authors actually put halos: flush against the lamp they belong to.
        let geometry = WorldTrace::build(wall());
        assert!(!geometry.occluded([0.5, 0.5, -1.0], [0.5, 0.5, 0.0]));
        assert!(!geometry.occluded([0.5, 0.5, 0.0], [0.5, 0.5, -1.0]));
    }

    #[test]
    fn empty_geometry_occludes_nothing() {
        let geometry = WorldTrace::build(Vec::new());
        assert!(geometry.is_empty());
        assert!(!geometry.occluded([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]));
    }

    #[test]
    fn a_degenerate_segment_is_not_occluded() {
        let geometry = WorldTrace::build(wall());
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
        let geometry = WorldTrace::build(triangles);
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
        let geometry = WorldTrace::build(triangles);
        assert_eq!(geometry.triangle_count(), 200);
        // Through triangle 100's face.
        assert!(geometry.occluded([200.7, 0.2, -1.0], [200.7, 0.2, 1.0]));
        // Through the gap between two triangles.
        assert!(!geometry.occluded([201.5, 0.2, -1.0], [201.5, 0.2, 1.0]));
    }

    // -----------------------------------------------------------------------------------------
    // cast -- WorldTrace's own nearest-hit query, added for M5.4/M5.6's real ray trace
    // -----------------------------------------------------------------------------------------

    #[test]
    fn cast_reports_the_nearest_of_two_triangles_along_the_ray() {
        let mut triangles = wall(); // z = 0
                                    // A second wall further along +Z -- the ray must report the NEARER one (z = 0), not this.
        triangles.push([[0.0, 0.0, 5.0], [1.0, 0.0, 5.0], [1.0, 1.0, 5.0]]);
        triangles.push([[0.0, 0.0, 5.0], [1.0, 1.0, 5.0], [0.0, 1.0, 5.0]]);
        let geometry = WorldTrace::build(triangles);
        let hit = geometry
            .cast([0.5, 0.5, -10.0], [0.0, 0.0, 1.0], 100.0)
            .expect("must hit the nearer wall");
        assert!((hit.distance - 10.0).abs() < 1e-3, "{hit:?}");
        assert!((hit.point[2] - 0.0).abs() < 1e-3, "{hit:?}");
    }

    #[test]
    fn cast_beyond_max_distance_misses() {
        let geometry = WorldTrace::build(wall());
        assert_eq!(geometry.cast([0.5, 0.5, -10.0], [0.0, 0.0, 1.0], 5.0), None);
    }

    #[test]
    fn cast_beside_the_wall_misses() {
        let geometry = WorldTrace::build(wall());
        assert_eq!(
            geometry.cast([5.0, 5.0, -10.0], [0.0, 0.0, 1.0], 100.0),
            None
        );
    }

    #[test]
    fn cast_against_empty_geometry_is_none() {
        let geometry = WorldTrace::build(Vec::new());
        assert_eq!(geometry.cast([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 10.0), None);
    }

    #[test]
    fn cast_rejects_non_finite_or_non_positive_max_distance() {
        let geometry = WorldTrace::build(wall());
        for max_distance in [f32::NAN, f32::INFINITY, 0.0, -1.0] {
            assert_eq!(
                geometry.cast([0.5, 0.5, -1.0], [0.0, 0.0, 1.0], max_distance),
                None,
                "max_distance={max_distance}"
            );
        }
    }

    /// A ray originating essentially ON the wall's own surface must not immediately re-hit it at
    /// `t ~= 0` -- the near-epsilon [`WorldTrace::cast`]'s own doc describes.
    #[test]
    fn cast_from_a_point_on_the_surface_does_not_self_hit() {
        let geometry = WorldTrace::build(wall());
        assert_eq!(
            geometry.cast([0.5, 0.5, 0.0], [0.0, 0.0, 1.0], 10.0),
            None,
            "a ray starting exactly on the wall must not report that same surface at t~=0"
        );
    }

    // -----------------------------------------------------------------------------------------
    // intersects_segment -- the degenerate `0 * inf == NaN` case found by the M5-tactical
    // followup's own real-wall vision test, not merely theorized (see that method's own doc)
    // -----------------------------------------------------------------------------------------

    /// A vertical wall quad standing at world `x = 2`, `y` in `-1..=1`, `z` in `0..=5` -- its own
    /// AABB is zero-width on `x` (every vertex has `x == 2` exactly), matching what every wall/
    /// floor triangle set this crate builds looks like (a flat surface).
    fn flat_wall_at_x_2() -> Vec<[[f32; 3]; 3]> {
        vec![
            [[2.0, -1.0, 0.0], [2.0, 1.0, 0.0], [2.0, 1.0, 5.0]],
            [[2.0, -1.0, 0.0], [2.0, 1.0, 5.0], [2.0, -1.0, 5.0]],
        ]
    }

    /// The exact degenerate case [`Aabb::intersects_segment`]'s own doc describes: a horizontal
    /// ray (`direction.z == 0.0` exactly -- an ordinary line-of-sight ray between two bodies at
    /// the SAME height) whose `origin.z` sits exactly on the wall's own base (`z == 0.0`, the
    /// wall's AABB `min.z`). The naive slab formula computes `(0.0 - 0.0) * f32::INFINITY ==
    /// f32::NAN` here and would silently miss a real, dead-centre hit; a Möller-Trumbore check
    /// against the raw triangle (bypassing the AABB entirely) confirms the ray really does cross
    /// the wall at `t = 0.5`, so `false` here would be a false negative, not a legitimate miss.
    #[test]
    fn a_flat_aabb_touched_by_an_axis_aligned_ray_at_its_own_origin_is_not_missed() {
        let geometry = WorldTrace::build(flat_wall_at_x_2());
        assert!(
            geometry.occluded([0.0, 0.0, 0.0], [4.0, 0.0, 0.0]),
            "a horizontal ray at z=0, the wall's own base, must still register a hit at x=2"
        );
    }

    /// The same degenerate alignment, exercised through [`WorldTrace::cast`] instead of
    /// [`WorldTrace::occluded`] -- both queries share [`Aabb::intersects_segment`], so both must
    /// be fixed by the same guard.
    #[test]
    fn cast_also_survives_the_flat_aabb_axis_aligned_degenerate_case() {
        let geometry = WorldTrace::build(flat_wall_at_x_2());
        let hit = geometry
            .cast([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 4.0)
            .expect("a horizontal ray at z=0 must still hit the wall's own base");
        assert!((hit.distance - 2.0).abs() < 1e-3, "{hit:?}");
    }
}
