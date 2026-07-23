//! `mll::geometry` runtime primitives that `vis.dll` inlined and never exported (RECON §6): the
//! `base_ray3`/`base_obb3` POD layouts, the ray-vs-OBB slab test (`sub_10011970`), ray-vs-triangle,
//! and the axis-aligned OBB builders. Matrix ops (multiply/inverse/transform) are added in Task 3.
//! Reuses `vis::algebra` value types verbatim (already byte-exact POD).

use vis::algebra::{Point3, Vector3};

/// `base_ray3<float>` — 24 bytes: `{ Vector3 direction @0 ; Point3 origin @12 }` (RECON §4b/§6:
/// `dir` in the slab denominator, `origin` in the numerator).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray3 {
    pub dir: Vector3,
    pub origin: Point3,
}

impl Ray3 {
    pub const BYTES: usize = 24;
    pub fn new(dir: Vector3, origin: Point3) -> Self {
        Ray3 { dir, origin }
    }
    pub fn from_le_bytes(b: &[u8]) -> Self {
        Ray3 {
            dir: Vector3::from_le_bytes(&b[0..12]),
            origin: Point3::from_le_bytes(&b[12..24]),
        }
    }
    pub fn to_le_bytes(&self) -> [u8; 24] {
        let mut o = [0u8; 24];
        o[0..12].copy_from_slice(&self.dir.to_le_bytes());
        o[12..24].copy_from_slice(&self.origin.to_le_bytes());
        o
    }
}

/// `base_obb3<float>` — 64 bytes: `{ u32 emptyFlag @0 ; f32 axes[9] @4 (3 orthonormal axes) ;
/// f32 halfExtents[3] @40 ; f32 center[3] @52 }` (RECON §6). We build these axis-aligned (identity
/// axes) as a permissive broad-phase reject box (Grounded fact 3a).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Obb3 {
    pub empty: u32,
    pub axes: [f32; 9],
    pub half: [f32; 3],
    pub center: [f32; 3],
}

impl Obb3 {
    pub const BYTES: usize = 64;

    /// The "empty" box — rejects every ray (RECON §4b: `emptyFlag != 0 ⇒ miss`).
    pub fn empty() -> Self {
        Obb3 {
            empty: 1,
            axes: [0.0; 9],
            half: [0.0; 3],
            center: [0.0; 3],
        }
    }
    pub fn is_empty(&self) -> bool {
        self.empty != 0
    }
    /// An axis-aligned box (identity axes) from center + half-extents.
    pub fn aabb(center: [f32; 3], half: [f32; 3]) -> Self {
        Obb3 {
            empty: 0,
            axes: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            half,
            center,
        }
    }
    pub fn from_le_bytes(b: &[u8]) -> Self {
        let rd = |o: usize| f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        Obb3 {
            empty: u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            axes: std::array::from_fn(|i| rd(4 + i * 4)),
            half: std::array::from_fn(|i| rd(40 + i * 4)),
            center: std::array::from_fn(|i| rd(52 + i * 4)),
        }
    }
    pub fn to_le_bytes(&self) -> [u8; 64] {
        let mut o = [0u8; 64];
        o[0..4].copy_from_slice(&self.empty.to_le_bytes());
        for i in 0..9 {
            o[4 + i * 4..8 + i * 4].copy_from_slice(&self.axes[i].to_le_bytes());
        }
        for i in 0..3 {
            o[40 + i * 4..44 + i * 4].copy_from_slice(&self.half[i].to_le_bytes());
        }
        for i in 0..3 {
            o[52 + i * 4..56 + i * 4].copy_from_slice(&self.center[i].to_le_bytes());
        }
        o
    }

    /// The 8 corner points of the box, in world space.
    pub fn corners(&self) -> [[f32; 3]; 8] {
        let ax = |k: usize| [self.axes[3 * k], self.axes[3 * k + 1], self.axes[3 * k + 2]];
        let (a, b, c) = (ax(0), ax(1), ax(2));
        let mut out = [[0.0f32; 3]; 8];
        let mut n = 0;
        for si in [-1.0f32, 1.0] {
            for sj in [-1.0f32, 1.0] {
                for sk in [-1.0f32, 1.0] {
                    for d in 0..3 {
                        out[n][d] = self.center[d]
                            + si * self.half[0] * a[d]
                            + sj * self.half[1] * b[d]
                            + sk * self.half[2] * c[d];
                    }
                    n += 1;
                }
            }
        }
        out
    }
}

#[inline]
pub fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Ray-vs-OBB slab test (RECON §4b, `sub_10011970`). Returns `[tNear, tFar]`; miss = `[-1, -1]`.
/// Empty box or zero direction ⇒ miss. `dir` is the slab denominator, `origin` the numerator.
pub fn ray_vs_obb(obb: &Obb3, ray: &Ray3) -> [f32; 2] {
    const MISS: [f32; 2] = [-1.0, -1.0];
    // Parallel epsilon: `sub_10011970` skips an axis when |1/denom| > 1e5, i.e. |denom| < 1e-5.
    const PARALLEL_EPS: f32 = 1e-5;

    let d = ray.dir.0;
    let o = ray.origin.0;
    if obb.is_empty() || (d[0] == 0.0 && d[1] == 0.0 && d[2] == 0.0) {
        return MISS;
    }

    let mut t_near = f32::NEG_INFINITY;
    let mut t_far = f32::INFINITY;
    for k in 0..3 {
        let axis = [obb.axes[3 * k], obb.axes[3 * k + 1], obb.axes[3 * k + 2]];
        let e = dot3(axis, sub3(obb.center, o)); // dot(center,axis) - dot(origin,axis)
        let f = dot3(d, axis);
        let h = obb.half[k];
        if f.abs() > PARALLEL_EPS {
            let mut t1 = (e + h) / f;
            let mut t2 = (e - h) / f;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            if t1 > t_near {
                t_near = t1;
            }
            if t2 < t_far {
                t_far = t2;
            }
            if t_near > t_far || t_far < 0.0 {
                return MISS;
            }
        } else if -e - h > 0.0 || -e + h < 0.0 {
            // Ray parallel to this slab and origin outside it -> miss.
            return MISS;
        }
    }
    [t_near, t_far]
}

/// Ray-vs-triangle (Möller–Trumbore). Returns the hit distance `t` along `ray.dir` (in ray-dir
/// units), or `None` on a miss. Culls back faces off (double-sided, like the engine's opaque test).
pub fn ray_vs_triangle(ray: &Ray3, v0: Point3, v1: Point3, v2: Point3) -> Option<f32> {
    const EPS: f32 = 1e-7;
    let d = ray.dir.0;
    let o = ray.origin.0;
    let e1 = sub3(v1.0, v0.0);
    let e2 = sub3(v2.0, v0.0);
    let p = cross3(d, e2);
    let det = dot3(e1, p);
    if det.abs() < EPS {
        return None; // ray parallel to triangle plane
    }
    let inv = 1.0 / det;
    let t_vec = sub3(o, v0.0);
    let u = dot3(t_vec, p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross3(t_vec, e1);
    let v = dot3(d, q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = dot3(e2, q) * inv;
    if t < 0.0 {
        return None;
    }
    Some(t)
}

/// An axis-aligned OBB (identity axes) enclosing a point cloud. Empty cloud -> `Obb3::empty()`.
pub fn obb_from_points(pts: &[Point3]) -> Obb3 {
    if pts.is_empty() {
        return Obb3::empty();
    }
    let mut min = pts[0].0;
    let mut max = pts[0].0;
    for p in &pts[1..] {
        for d in 0..3 {
            if p.0[d] < min[d] {
                min[d] = p.0[d];
            }
            if p.0[d] > max[d] {
                max[d] = p.0[d];
            }
        }
    }
    let center = [
        (min[0] + max[0]) * 0.5,
        (min[1] + max[1]) * 0.5,
        (min[2] + max[2]) * 0.5,
    ];
    let half = [
        (max[0] - min[0]) * 0.5,
        (max[1] - min[1]) * 0.5,
        (max[2] - min[2]) * 0.5,
    ];
    Obb3::aabb(center, half)
}

/// The axis-aligned box enclosing both boxes' corners. A non-empty box unioned with `empty()` is the
/// non-empty box (empty contributes no corners). Permissive broad-phase (Grounded fact 3a).
pub fn obb_union(a: &Obb3, b: &Obb3) -> Obb3 {
    let mut pts: Vec<Point3> = Vec::with_capacity(16);
    if !a.is_empty() {
        pts.extend(a.corners().iter().map(|c| Point3(*c)));
    }
    if !b.is_empty() {
        pts.extend(b.corners().iter().map(|c| Point3(*c)));
    }
    obb_from_points(&pts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ray3_and_obb3_byte_layouts() {
        let r = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([1.0, 2.0, 3.0]));
        assert_eq!(r.to_le_bytes().len(), Ray3::BYTES);
        assert_eq!(Ray3::from_le_bytes(&r.to_le_bytes()), r);
        // direction occupies bytes 0..12, origin 12..24.
        assert_eq!(&r.to_le_bytes()[0..4], &0.0f32.to_le_bytes());
        assert_eq!(&r.to_le_bytes()[20..24], &3.0f32.to_le_bytes());

        let o = Obb3::aabb([1.0, 2.0, 3.0], [4.0, 5.0, 6.0]);
        assert_eq!(o.to_le_bytes().len(), Obb3::BYTES);
        assert_eq!(Obb3::from_le_bytes(&o.to_le_bytes()), o);
        // emptyFlag @0, axes @4, half @40, center @52.
        assert_eq!(&o.to_le_bytes()[0..4], &0u32.to_le_bytes());
        assert_eq!(&o.to_le_bytes()[40..44], &4.0f32.to_le_bytes());
        assert_eq!(&o.to_le_bytes()[52..56], &1.0f32.to_le_bytes());
    }

    #[test]
    fn empty_box_and_zero_dir_ray_both_miss() {
        let ray = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.0, 0.0, -5.0]));
        assert_eq!(ray_vs_obb(&Obb3::empty(), &ray), [-1.0, -1.0]);
        let zero = Ray3::new(Vector3([0.0, 0.0, 0.0]), Point3([0.0, 0.0, 0.0]));
        assert_eq!(
            ray_vs_obb(&Obb3::aabb([0.0; 3], [1.0; 3]), &zero),
            [-1.0, -1.0]
        );
    }

    #[test]
    fn slab_test_hits_unit_box_head_on() {
        // Unit box at origin (half=1), ray from z=-5 toward +z: enters at z=-1 (t=4), exits z=+1 (t=6).
        let obb = Obb3::aabb([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
        let ray = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.0, 0.0, -5.0]));
        let t = ray_vs_obb(&obb, &ray);
        assert!((t[0] - 4.0).abs() < 1e-5, "tNear={}", t[0]);
        assert!((t[1] - 6.0).abs() < 1e-5, "tFar={}", t[1]);
    }

    #[test]
    fn slab_test_misses_when_offset_past_the_box() {
        // Same box, ray offset in x by 5 (outside the [-1,1] x-slab), parallel to z -> miss.
        let obb = Obb3::aabb([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
        let ray = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([5.0, 0.0, -5.0]));
        assert_eq!(ray_vs_obb(&obb, &ray), [-1.0, -1.0]);
    }

    #[test]
    fn ray_triangle_hits_and_misses() {
        // Triangle in the z=0 plane; ray from z=-1 toward +z through (0.25,0.25) -> t=1.
        let (a, b, c) = (
            Point3([0.0, 0.0, 0.0]),
            Point3([1.0, 0.0, 0.0]),
            Point3([0.0, 1.0, 0.0]),
        );
        let hit = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.25, 0.25, -1.0]));
        assert!((ray_vs_triangle(&hit, a, b, c).unwrap() - 1.0).abs() < 1e-5);
        // Outside the triangle (u+v > 1).
        let miss = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.9, 0.9, -1.0]));
        assert!(ray_vs_triangle(&miss, a, b, c).is_none());
        // Pointing away.
        let away = Ray3::new(Vector3([0.0, 0.0, -1.0]), Point3([0.25, 0.25, -1.0]));
        assert!(ray_vs_triangle(&away, a, b, c).is_none());
    }

    #[test]
    fn obb_from_points_and_union() {
        let pts = [Point3([-1.0, -2.0, -3.0]), Point3([1.0, 2.0, 3.0])];
        let o = obb_from_points(&pts);
        assert_eq!(o.center, [0.0, 0.0, 0.0]);
        assert_eq!(o.half, [1.0, 2.0, 3.0]);
        assert!(obb_from_points(&[]).is_empty());
        // Union with an empty box is the original box; union of two disjoint boxes encloses both.
        assert_eq!(obb_union(&o, &Obb3::empty()).half, o.half);
        let o2 = Obb3::aabb([10.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
        let u = obb_union(&o, &o2);
        // o spans x in [-1, 1], o2 spans x in [9, 11] -> union encloses x in [-1, 11].
        assert_eq!(u.center[0], 5.0);
        assert_eq!(u.half[0], 6.0);
    }
}
