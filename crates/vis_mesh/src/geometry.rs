//! `mll::geometry` runtime primitives that `vis.dll` inlined and never exported (RECON §6): the
//! `base_ray3`/`base_obb3` POD layouts, the ray-vs-OBB slab test (`sub_10011970`), ray-vs-triangle,
//! and the axis-aligned OBB builders. Matrix ops (multiply/inverse/transform) are added in Task 3.
//! Reuses `vis::algebra` value types verbatim (already byte-exact POD).

use vis::algebra::{Matrix3, Point3, Quaternion, Vector3};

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

// f64 forms of the same three products, for `ray_vs_triangle`'s intermediates only — see the note
// on that function for why its arithmetic is widened.
#[inline]
fn f64_3(a: [f32; 3]) -> [f64; 3] {
    [a[0] as f64, a[1] as f64, a[2] as f64]
}
#[inline]
fn dot3d(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
fn sub3d(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
fn len3d(a: [f64; 3]) -> f64 {
    dot3d(a, a).sqrt()
}
#[inline]
fn cross3d(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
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
///
/// # The parallel guard is scale-RELATIVE, on purpose
///
/// The Möller–Trumbore determinant is `det = (d × e2) · e1 = -d · (e1 × e2)`, so it carries the
/// units of `|d| · |e1| · |e2|` — it is a **dimensional** quantity, not a dimensionless "how
/// parallel is this ray" measure. Comparing it against an ABSOLUTE epsilon is therefore a category
/// error: the same geometry expressed in centimetres instead of metres, or the same ray with its
/// direction scaled, moves `det` by orders of magnitude while the ray/plane angle is unchanged.
/// Dividing by `|d|·|e1|·|e2|` first makes the test what it claims to be — a bound on the sine of
/// the angle between the ray and the triangle's plane.
///
/// This is a first-principles correction, NOT a fit to the oracle: the constant is the same
/// `1e-7` the absolute form used, only the quantity it is compared against changed. It
/// specifically does **not** require reading the original's own ray-vs-triangle epsilon out of the
/// octree traversal (`sub_1000F2E0` / `sub_1000E420`, `recon/RECON.md` open question 6), which is
/// still unread.
///
/// Measured consequence (the divergence that motivated it, `oracle/KNOWN_DIVERGENCES.md` §10): on
/// `h_house`'s zero-thickness 2-triangle decal quads, the 13 rays lying in the quad's own plane
/// have `|det| ≈ 2.14e-7` — *above* the old absolute `1e-7`, so the old guard let them through and
/// we returned a hit where the original returns `-1` on all 67 such rays — but
/// `|det| / (|d|·|e1|·|e2|) ≈ 5.2e-8`, i.e. coplanar to within f32's noise floor. With the
/// relative form the guard fires and the oracle converges 104/104.
///
/// # The intermediates are f64
///
/// Inputs and result stay f32 (the geometry is f32 and `traceRay` returns a float); only the
/// products in between are widened. That is not extra precision for its own sake — the ORIGINAL is
/// a 32-bit x86 build, so its intermediates live in x87 registers at **80-bit** extended precision.
/// Computing this in f32 is the port artifact, not the fidelity choice.
///
/// It is measurable, because `1/det` amplifies input noise by `1/sin(incidence)`: on a shipped
/// `h_house` triangle met at ~0.004° the f32 form computed `u + v ≤ 1` and reported a hit on a
/// triangle the ray genuinely misses (`u + v = 1.000317` computed in f64 — and the original
/// misses it too). Widening removed 8 of the 11 divergent meshes an incidence-rich ray set had
/// exposed.
pub fn ray_vs_triangle(ray: &Ray3, v0: Point3, v1: Point3, v2: Point3) -> Option<f32> {
    /// Bound on |sin(angle between the ray and the triangle plane)| below which the ray counts as
    /// lying IN the plane. Dimensionless — see the scale-relative note on the function.
    const EPS: f64 = 1e-7;
    let d = f64_3(ray.dir.0);
    let o = f64_3(ray.origin.0);
    let e1 = sub3d(f64_3(v1.0), f64_3(v0.0));
    let e2 = sub3d(f64_3(v2.0), f64_3(v0.0));
    let p = cross3d(d, e2);
    let det = dot3d(e1, p);
    let scale = len3d(d) * len3d(e1) * len3d(e2);
    if det.abs() < EPS * scale {
        return None; // ray lies in the triangle's plane (or the triangle is degenerate)
    }
    let inv = 1.0 / det;
    let t_vec = sub3d(o, f64_3(v0.0));
    let u = dot3d(t_vec, p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross3d(t_vec, e1);
    let v = dot3d(d, q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = dot3d(e2, q) * inv;
    if t < 0.0 {
        return None;
    }
    Some(t as f32)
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

/// Transform an OBB by a matrix, re-fitting to an axis-aligned enclosing box (permissive broad-phase,
/// Grounded fact 3a). Empty stays empty. Used by `MeshState::calc_obb`.
pub fn obb_transform(obb: &Obb3, mat: &Matrix3) -> Obb3 {
    if obb.is_empty() {
        return Obb3::empty();
    }
    let pts: Vec<Point3> = obb
        .corners()
        .iter()
        .map(|c| transform_point(Point3(*c), mat))
        .collect();
    obb_from_points(&pts)
}

/// Index into a 4x4 stored row-major: element (row r, col c) = data[r*4 + c].
#[inline]
fn m(mat: &Matrix3, r: usize, c: usize) -> f32 {
    mat.0[r * 4 + c]
}

/// 4x4 matrix product `A * B` (row-major). Convention pinned in Task 3 Step 1; row-major means
/// composing bone-to-parent then parent-to-world as `local * parentWorld` under row vectors.
pub fn mat_mul(a: &Matrix3, b: &Matrix3) -> Matrix3 {
    let mut out = [0.0f32; 16];
    for r in 0..4 {
        for c in 0..4 {
            let mut s = 0.0f32;
            for k in 0..4 {
                s += m(a, r, k) * m(b, k, c);
            }
            out[r * 4 + c] = s;
        }
    }
    Matrix3(out)
}

/// Transform a point (row vector, homogeneous w=1): `out = [p 1] * M`, then perspective-divide by w.
pub fn transform_point(p: Point3, mat: &Matrix3) -> Point3 {
    let mut acc = [0.0f32; 4];
    for (c, slot) in acc.iter_mut().enumerate() {
        *slot =
            p.0[0] * m(mat, 0, c) + p.0[1] * m(mat, 1, c) + p.0[2] * m(mat, 2, c) + m(mat, 3, c);
    }
    let w = if acc[3] != 0.0 { acc[3] } else { 1.0 };
    Point3([acc[0] / w, acc[1] / w, acc[2] / w])
}

/// Transform a direction vector (row vector, w=0): `out = [v 0] * M` (no translation, no divide).
pub fn transform_vector(v: Vector3, mat: &Matrix3) -> Vector3 {
    let mut acc = [0.0f32; 3];
    for (c, slot) in acc.iter_mut().enumerate() {
        *slot = v.0[0] * m(mat, 0, c) + v.0[1] * m(mat, 1, c) + v.0[2] * m(mat, 2, c);
    }
    Vector3(acc)
}

/// Transform a ray by a matrix (`sub_10010290`): origin as a point, direction as a vector.
pub fn transform_ray(r: &Ray3, mat: &Matrix3) -> Ray3 {
    Ray3 {
        dir: transform_vector(r.dir, mat),
        origin: transform_point(r.origin, mat),
    }
}

/// Full 4x4 inverse via cofactors / adjugate / determinant (`sub_10012040`). Returns the identity if
/// the matrix is singular (|det| < 1e-12) — matches the original's degenerate-pass-through behavior.
pub fn mat_inverse(mat: &Matrix3) -> Matrix3 {
    let a = &mat.0;
    let mut inv = [0.0f32; 16];
    inv[0] = a[5] * a[10] * a[15] - a[5] * a[11] * a[14] - a[9] * a[6] * a[15]
        + a[9] * a[7] * a[14]
        + a[13] * a[6] * a[11]
        - a[13] * a[7] * a[10];
    inv[4] = -a[4] * a[10] * a[15] + a[4] * a[11] * a[14] + a[8] * a[6] * a[15]
        - a[8] * a[7] * a[14]
        - a[12] * a[6] * a[11]
        + a[12] * a[7] * a[10];
    inv[8] = a[4] * a[9] * a[15] - a[4] * a[11] * a[13] - a[8] * a[5] * a[15]
        + a[8] * a[7] * a[13]
        + a[12] * a[5] * a[11]
        - a[12] * a[7] * a[9];
    inv[12] = -a[4] * a[9] * a[14] + a[4] * a[10] * a[13] + a[8] * a[5] * a[14]
        - a[8] * a[6] * a[13]
        - a[12] * a[5] * a[10]
        + a[12] * a[6] * a[9];
    inv[1] = -a[1] * a[10] * a[15] + a[1] * a[11] * a[14] + a[9] * a[2] * a[15]
        - a[9] * a[3] * a[14]
        - a[13] * a[2] * a[11]
        + a[13] * a[3] * a[10];
    inv[5] = a[0] * a[10] * a[15] - a[0] * a[11] * a[14] - a[8] * a[2] * a[15]
        + a[8] * a[3] * a[14]
        + a[12] * a[2] * a[11]
        - a[12] * a[3] * a[10];
    inv[9] = -a[0] * a[9] * a[15] + a[0] * a[11] * a[13] + a[8] * a[1] * a[15]
        - a[8] * a[3] * a[13]
        - a[12] * a[1] * a[11]
        + a[12] * a[3] * a[9];
    inv[13] = a[0] * a[9] * a[14] - a[0] * a[10] * a[13] - a[8] * a[1] * a[14]
        + a[8] * a[2] * a[13]
        + a[12] * a[1] * a[10]
        - a[12] * a[2] * a[9];
    inv[2] = a[1] * a[6] * a[15] - a[1] * a[7] * a[14] - a[5] * a[2] * a[15]
        + a[5] * a[3] * a[14]
        + a[13] * a[2] * a[7]
        - a[13] * a[3] * a[6];
    inv[6] = -a[0] * a[6] * a[15] + a[0] * a[7] * a[14] + a[4] * a[2] * a[15]
        - a[4] * a[3] * a[14]
        - a[12] * a[2] * a[7]
        + a[12] * a[3] * a[6];
    inv[10] = a[0] * a[5] * a[15] - a[0] * a[7] * a[13] - a[4] * a[1] * a[15]
        + a[4] * a[3] * a[13]
        + a[12] * a[1] * a[7]
        - a[12] * a[3] * a[5];
    inv[14] = -a[0] * a[5] * a[14] + a[0] * a[6] * a[13] + a[4] * a[1] * a[14]
        - a[4] * a[2] * a[13]
        - a[12] * a[1] * a[6]
        + a[12] * a[2] * a[5];
    inv[3] = -a[1] * a[6] * a[11] + a[1] * a[7] * a[10] + a[5] * a[2] * a[11]
        - a[5] * a[3] * a[10]
        - a[9] * a[2] * a[7]
        + a[9] * a[3] * a[6];
    inv[7] = a[0] * a[6] * a[11] - a[0] * a[7] * a[10] - a[4] * a[2] * a[11]
        + a[4] * a[3] * a[10]
        + a[8] * a[2] * a[7]
        - a[8] * a[3] * a[6];
    inv[11] = -a[0] * a[5] * a[11] + a[0] * a[7] * a[9] + a[4] * a[1] * a[11]
        - a[4] * a[3] * a[9]
        - a[8] * a[1] * a[7]
        + a[8] * a[3] * a[5];
    inv[15] = a[0] * a[5] * a[10] - a[0] * a[6] * a[9] - a[4] * a[1] * a[10]
        + a[4] * a[2] * a[9]
        + a[8] * a[1] * a[6]
        - a[8] * a[2] * a[5];
    let det = a[0] * inv[0] + a[1] * inv[4] + a[2] * inv[8] + a[3] * inv[12];
    if det.abs() < 1e-12 {
        return Matrix3([
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ]);
    }
    let d = 1.0 / det;
    for x in &mut inv {
        *x *= d;
    }
    Matrix3(inv)
}

/// A pure-translation matrix (row-major, translation in row 3 = elements [12,13,14]).
pub fn translation_matrix(t: Vector3) -> Matrix3 {
    Matrix3([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, t.0[0], t.0[1], t.0[2], 1.0,
    ])
}

/// Quaternion (x,y,z,w) -> 4x4 rotation matrix (row-major, row-vector). Standard construction.
pub fn quat_to_matrix(q: Quaternion) -> Matrix3 {
    let [x, y, z, w] = q.0;
    let (xx, yy, zz) = (x * x, y * y, z * z);
    let (xy, xz, yz) = (x * y, x * z, y * z);
    let (wx, wy, wz) = (w * x, w * y, w * z);
    Matrix3([
        1.0 - 2.0 * (yy + zz),
        2.0 * (xy + wz),
        2.0 * (xz - wy),
        0.0,
        2.0 * (xy - wz),
        1.0 - 2.0 * (xx + zz),
        2.0 * (yz + wx),
        0.0,
        2.0 * (xz + wy),
        2.0 * (yz - wx),
        1.0 - 2.0 * (xx + yy),
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
    ])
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

    /// `oracle/KNOWN_DIVERGENCES.md` §10, reproduced as a unit test. `h_house` ships zero-thickness
    /// 2-triangle decal quads (~2 units on a side, `z` spread ~`2e-7`); a `+X` ray whose origin sits
    /// inside that band lies IN the quad's plane, and the original DLL answers `miss` on all 67 such
    /// rays. The numbers below reproduce the measured determinant: `|det| ≈ 2e-7` (ABOVE the old
    /// absolute `1e-7` guard, which is why we used to report a hit), `|det|/(|d|·|e1|·|e2|) ≈ 5e-8`
    /// (below it, so the scale-relative guard fires).
    #[test]
    fn a_ray_lying_in_a_zero_thickness_quads_plane_is_a_miss() {
        let (a, b, c) = (
            Point3([0.0, 0.0, 0.0]),
            Point3([2.0, 0.0, 1.0e-7]),
            Point3([0.0, 2.0, 0.0]),
        );
        let coplanar = Ray3::new(Vector3([1.0, 0.0, 0.0]), Point3([-1.0, 0.5, 5.0e-8]));
        assert_eq!(ray_vs_triangle(&coplanar, a, b, c), None);
        // The same quad is still hit by a ray that actually crosses its plane.
        let across = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.5, 0.5, -1.0]));
        assert!(ray_vs_triangle(&across, a, b, c).is_some());
    }

    /// Real geometry and a real ray out of `h_house` mesh 56 (the oracle's ray 127), on which the
    /// f32-intermediate form of this function reported a hit at `t = 6.5242` and the original DLL
    /// did not. The ray meets this triangle at ~0.004°, where `1/det` amplifies rounding by ~1.4e4;
    /// evaluated in f64 the barycentric sum is `u + v = 1.000317`, i.e. the ray passes OUTSIDE the
    /// triangle and the original is right. Nothing about the case is a tie — only the arithmetic
    /// width decides it, and the original's x87 intermediates are wider than f32.
    #[test]
    fn a_grazing_ray_that_misses_by_3e_4_of_a_triangle_is_not_rounded_into_a_hit() {
        let ray = Ray3::new(
            Vector3([0.396_838_78, 0.682_754_16, -0.140_470_62]),
            Point3([-2.622_602_5, -4.435_464, 4.170_036_3]),
        );
        let (a, b, c) = (
            Point3([-0.043_901_42, 0.076_040_484, 0.193_489_98]),
            Point3([-0.022_253_081, 0.038_544_465, 3.252_6]),
            Point3([-0.044_508_24, -1.042_206_6e-7, 3.252_6]),
        );
        assert_eq!(ray_vs_triangle(&ray, a, b, c), None);
        // The neighbouring triangle the original DOES hit, at 6.5529, is unaffected.
        let (a2, b2, c2) = (
            Point3([0.043_902_896, 0.076_040_83, 0.193_489_98]),
            Point3([0.022_254_683, 0.038_544_673, 3.252_6]),
            Point3([-0.022_253_081, 0.038_544_465, 3.252_6]),
        );
        let t = ray_vs_triangle(&ray, a2, b2, c2).expect("the neighbour is a real hit");
        assert!((t - 6.552_937_5).abs() < 1e-4, "t = {t}");
    }

    /// The parallel guard must depend on the ray/plane ANGLE, not on the units the model happens to
    /// be expressed in. An absolute epsilon on the determinant fails both halves of this: a
    /// millimetre-scale mesh becomes untraceable (`det` shrinks as `|d|·|e1|·|e2|`), and a
    /// kilometre-scale one stops rejecting rays that lie in its own faces.
    #[test]
    fn the_parallel_guard_is_invariant_to_model_and_direction_scale() {
        let head_on = |s: f32| {
            let (a, b, c) = (
                Point3([0.0, 0.0, 0.0]),
                Point3([s, 0.0, 0.0]),
                Point3([0.0, s, 0.0]),
            );
            let ray = Ray3::new(Vector3([0.0, 0.0, s]), Point3([0.25 * s, 0.25 * s, -s]));
            ray_vs_triangle(&ray, a, b, c)
        };
        // A clean head-on hit at t == 1 stays a hit across six orders of magnitude of scale.
        for scale in [1.0e-3, 1.0, 1.0e3] {
            let t = head_on(scale).unwrap_or_else(|| panic!("head-on hit at scale {scale}"));
            assert!((t - 1.0).abs() < 1e-4, "scale {scale}: t = {t}");
        }

        // ...and a coplanar ray stays a miss across the same range.
        let coplanar = |s: f32| {
            let (a, b, c) = (
                Point3([0.0, 0.0, 0.0]),
                Point3([2.0 * s, 0.0, 1.0e-7 * s]),
                Point3([0.0, 2.0 * s, 0.0]),
            );
            let ray = Ray3::new(Vector3([s, 0.0, 0.0]), Point3([-s, 0.5 * s, 5.0e-8 * s]));
            ray_vs_triangle(&ray, a, b, c)
        };
        for scale in [1.0, 1.0e3] {
            assert_eq!(coplanar(scale), None, "scale {scale}");
        }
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

    const IDENT: Matrix3 = Matrix3([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);

    fn approx_mat(a: &Matrix3, b: &Matrix3, eps: f32) -> bool {
        a.0.iter().zip(b.0.iter()).all(|(x, y)| (x - y).abs() < eps)
    }

    #[test]
    fn identity_is_multiplicative_and_transform_neutral() {
        let a = Matrix3(std::array::from_fn(|i| (i as f32) * 0.3 - 1.0));
        assert!(approx_mat(&mat_mul(&IDENT, &a), &a, 1e-5));
        assert!(approx_mat(&mat_mul(&a, &IDENT), &a, 1e-5));
        let p = Point3([1.0, 2.0, 3.0]);
        assert_eq!(transform_point(p, &IDENT), p);
        assert_eq!(transform_vector(Vector3(p.0), &IDENT), Vector3(p.0));
    }

    #[test]
    fn translation_matrix_translates_points_but_not_vectors() {
        let t = translation_matrix(Vector3([10.0, 20.0, 30.0]));
        assert_eq!(
            transform_point(Point3([1.0, 2.0, 3.0]), &t),
            Point3([11.0, 22.0, 33.0])
        );
        // A direction ignores translation.
        assert_eq!(
            transform_vector(Vector3([1.0, 0.0, 0.0]), &t),
            Vector3([1.0, 0.0, 0.0])
        );
        // transform_ray moves the origin, keeps the direction.
        let r = Ray3::new(Vector3([0.0, 0.0, 1.0]), Point3([0.0, 0.0, 0.0]));
        let tr = transform_ray(&r, &t);
        assert_eq!(tr.origin, Point3([10.0, 20.0, 30.0]));
        assert_eq!(tr.dir, Vector3([0.0, 0.0, 1.0]));
    }

    #[test]
    fn quat_identity_and_90deg_z() {
        assert!(approx_mat(
            &quat_to_matrix(Quaternion([0.0, 0.0, 0.0, 1.0])),
            &IDENT,
            1e-6
        ));
        // 90 deg about +z (x -> y under this convention).
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let rz = quat_to_matrix(Quaternion([0.0, 0.0, s, s]));
        let x = transform_vector(Vector3([1.0, 0.0, 0.0]), &rz);
        assert!(
            (x.0[0]).abs() < 1e-5 && (x.0[1] - 1.0).abs() < 1e-5,
            "x->{:?}",
            x
        );
    }

    #[test]
    fn inverse_times_matrix_is_identity() {
        // A rigid transform: 90 deg about z, then translate.
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let m = mat_mul(
            &quat_to_matrix(Quaternion([0.0, 0.0, s, s])),
            &translation_matrix(Vector3([5.0, -3.0, 2.0])),
        );
        let mi = mat_inverse(&m);
        assert!(approx_mat(&mat_mul(&m, &mi), &IDENT, 1e-4));
        assert!(approx_mat(&mat_mul(&mi, &m), &IDENT, 1e-4));
        // Round-trip a point through M then M^-1.
        let p = Point3([1.5, -2.5, 3.5]);
        let back = transform_point(transform_point(p, &m), &mi);
        assert!(
            (0..3).all(|i| (back.0[i] - p.0[i]).abs() < 1e-4),
            "back={:?}",
            back
        );
    }

    #[test]
    fn singular_matrix_inverse_falls_back_to_identity() {
        assert!(approx_mat(&mat_inverse(&Matrix3([0.0; 16])), &IDENT, 1e-6));
    }
}
