//! `mll::algebra` value types used by the `[Vis.*]` schemas (RECON §6). Byte-exact POD:
//! `float`-based, raw little-endian, no math needed for (de)serialization.

/// Fill `out` from consecutive little-endian f32s in `b` (one per 4 bytes).
fn load_f32s(b: &[u8], out: &mut [f32]) {
    assert!(
        b.len() >= out.len() * 4,
        "load_f32s: need {} bytes, got {}",
        out.len() * 4,
        b.len()
    );
    for (dst, src) in out.iter_mut().zip(b.chunks_exact(4)) {
        *dst = f32::from_le_bytes([src[0], src[1], src[2], src[3]]);
    }
}

/// Write `v` as consecutive little-endian f32s into `out` (one per 4 bytes).
fn store_f32s(v: &[f32], out: &mut [u8]) {
    for (src, dst) in v.iter().zip(out.chunks_exact_mut(4)) {
        dst.copy_from_slice(&src.to_le_bytes());
    }
}

/// `base_point2<float>` (uv) — 8 bytes.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct Point2(pub [f32; 2]);

impl Point2 {
    pub const BYTES: usize = 8;
    pub fn from_le_bytes(b: &[u8]) -> Self {
        let mut a = [0f32; 2];
        load_f32s(b, &mut a);
        Point2(a)
    }
    pub fn to_le_bytes(&self) -> [u8; 8] {
        let mut o = [0u8; 8];
        store_f32s(&self.0, &mut o);
        o
    }
}

/// `base_point3<float>` (position / texcoord3) — 12 bytes.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct Point3(pub [f32; 3]);

impl Point3 {
    pub const BYTES: usize = 12;
    pub fn from_le_bytes(b: &[u8]) -> Self {
        let mut a = [0f32; 3];
        load_f32s(b, &mut a);
        Point3(a)
    }
    pub fn to_le_bytes(&self) -> [u8; 12] {
        let mut o = [0u8; 12];
        store_f32s(&self.0, &mut o);
        o
    }
}

/// `base_vector3<float>` (normal / translation / option vec3) — 12 bytes.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct Vector3(pub [f32; 3]);

impl Vector3 {
    pub const BYTES: usize = 12;
    pub fn from_le_bytes(b: &[u8]) -> Self {
        let mut a = [0f32; 3];
        load_f32s(b, &mut a);
        Vector3(a)
    }
    pub fn to_le_bytes(&self) -> [u8; 12] {
        let mut o = [0u8; 12];
        store_f32s(&self.0, &mut o);
        o
    }
}

/// `base_quaternion<float>` (rotation) — 16 bytes.
///
/// The in-memory component order is `[x, y, z, w]` (what `quat_to_matrix` and the animation
/// interpolation expect), but the STREAM stores `(w, x, y, z)` — the scalar comes first. The two
/// conversions below are the only place that difference exists; everything else sees `[x,y,z,w]`.
///
/// Evidence for the stream order, from the shipped corpus:
/// * All 3162 `[Vis.Node]` rest rotations across all 32 maps are the identical byte pattern
///   `1.0, 0.0, 0.0, 0.0`. Read as `(x,y,z,w)` that is a 180 degree rotation about X on **every**
///   mesh in the game; read as `(w,x,y,z)` it is the identity, which is what static level props
///   with no bone animation are expected to carry.
/// * Decisive cross-check: a level's `transient/floors/*/basis/mesh` repositories hold the same
///   geometry as its `general/basis` stream, and their raw vertices match it EXACTLY (`h_house`:
///   both span `[0.1195, 0.107, -1.2] .. [50.074, 60.192, 16.0]`). Those vertices are therefore
///   already posed, so the rest rotation must be the identity. Reading `(x,y,z,w)` instead yielded
///   `diag(1,-1,-1)` and mirrored the whole world on Y and Z.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct Quaternion(pub [f32; 4]);

impl Quaternion {
    pub const BYTES: usize = 16;
    /// Reads the stream's `(w, x, y, z)` into this type's `[x, y, z, w]`.
    pub fn from_le_bytes(b: &[u8]) -> Self {
        let mut a = [0f32; 4];
        load_f32s(b, &mut a);
        Quaternion([a[1], a[2], a[3], a[0]])
    }
    /// Writes this type's `[x, y, z, w]` back out as the stream's `(w, x, y, z)`.
    pub fn to_le_bytes(&self) -> [u8; 16] {
        let mut o = [0u8; 16];
        let [x, y, z, w] = self.0;
        store_f32s(&[w, x, y, z], &mut o);
        o
    }
}

/// `base_matrix3<float>` — a 3-D affine transform stored as a 4x4 (16 floats) — 64 bytes.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct Matrix3(pub [f32; 16]);

impl Matrix3 {
    pub const BYTES: usize = 64;
    pub fn from_le_bytes(b: &[u8]) -> Self {
        let mut a = [0f32; 16];
        load_f32s(b, &mut a);
        Matrix3(a)
    }
    pub fn to_le_bytes(&self) -> [u8; 64] {
        let mut o = [0u8; 64];
        store_f32s(&self.0, &mut o);
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point2_roundtrips_le() {
        let p = Point2([1.5, -2.25]);
        assert_eq!(p.to_le_bytes().len(), Point2::BYTES);
        assert_eq!(Point2::from_le_bytes(&p.to_le_bytes()), p);
        // explicit little-endian layout of the first f32
        assert_eq!(&p.to_le_bytes()[0..4], &1.5f32.to_le_bytes());
    }

    #[test]
    fn point3_and_vector3_roundtrip() {
        let a = Point3([0.0, 1.0, 2.0]);
        let b = Vector3([-3.5, 4.0, 5.5]);
        assert_eq!(Point3::from_le_bytes(&a.to_le_bytes()), a);
        assert_eq!(Vector3::from_le_bytes(&b.to_le_bytes()), b);
        assert_eq!(a.to_le_bytes().len(), 12);
        assert_eq!(b.to_le_bytes().len(), 12);
    }

    #[test]
    fn quaternion_roundtrips() {
        let q = Quaternion([0.0, 0.0, 0.0, 1.0]);
        assert_eq!(Quaternion::from_le_bytes(&q.to_le_bytes()), q);
        assert_eq!(q.to_le_bytes().len(), 16);
    }

    #[test]
    fn quaternion_stream_order_is_scalar_first() {
        // The byte pattern every shipped [Vis.Node] carries is 1,0,0,0. It must decode to the
        // IDENTITY rotation (w=1), not to a 180-degree turn about X (x=1) -- see the type's docs
        // for the corpus evidence.
        let mut bytes = [0u8; 16];
        bytes[0..4].copy_from_slice(&1.0f32.to_le_bytes());
        let q = Quaternion::from_le_bytes(&bytes);
        assert_eq!(q, Quaternion([0.0, 0.0, 0.0, 1.0]), "w must come first");

        // A distinguishable rotation pins every component, not just the scalar.
        let mut bytes = [0u8; 16];
        for (index, value) in [0.5f32, 0.5, -0.5, 0.5].iter().enumerate() {
            bytes[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }
        let q = Quaternion::from_le_bytes(&bytes);
        assert_eq!(q, Quaternion([0.5, -0.5, 0.5, 0.5]));
        // Storing must reproduce the original stream bytes exactly (the .mllev oracle depends on
        // this being symmetric).
        assert_eq!(q.to_le_bytes(), bytes);
    }

    #[test]
    fn matrix3_roundtrips_all_16_floats() {
        let m = Matrix3(std::array::from_fn(|i| i as f32 * 0.5));
        assert_eq!(m.to_le_bytes().len(), 64);
        assert_eq!(Matrix3::from_le_bytes(&m.to_le_bytes()), m);
        // element 3 lands at byte offset 12
        assert_eq!(&m.to_le_bytes()[12..16], &(1.5f32).to_le_bytes());
    }

    #[test]
    #[should_panic(expected = "load_f32s")]
    fn short_slice_panics_instead_of_zero_filling() {
        let _ = Point3::from_le_bytes(&[0u8; 3]); // needs 12 bytes
    }
}
