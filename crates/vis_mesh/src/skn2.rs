//! `SKN2` `.SKIN` byte parser (RECON-THEN-BUILD; layout pinned in `recon/SKN2-FORMAT.md`).
//!
//! **Deviation from the plan (pinned, not guessed):** `SKN2` is parsed by **`kdgame.exe`**, not
//! `vis_mesh.dll` — the DLL's `Mesh` ctors load `/meshes/*.masce` (`MASCEV04` `Storage::Repository`,
//! **not shipped**: 0 `.masce` vs 614 `.SKIN`). The real reader lives in `kdgame.exe`
//! (`sub_43BFEA` → `sub_455D00` → `sub_4B2140`/`sub_4B1E80` for geometry, `sub_455950` for skinning).
//! The on-disk shape is therefore **nothing like** the plan's assumed
//! `materials/nodes(quat+matrix)/pieces/poly_groups`; it is a per-vertex **skinned** format:
//!
//! ```text
//! "SKN2\0" | u32 payloadSize(=len-9) | u32 version(=0x8001) | u32 pieceCount
//! per piece:  u32 nameLen; name; u32 vCount; vertex[32B = pos f32[3] + normal f32[3] + uv f32[2]];
//!             u32 iCount; u16 index[iCount]   (triangle list, iCount % 3 == 0)
//! skinning:   u32 bucketCounts[5]; u32 blockB[5]; u32 aux;
//!             for k in 0..5: bucketCounts[k] verts × (5*(k+1)) f32 weights;
//!             u32 bindCount; per vertex: 5× {u32 len; boneName} + 2× u32 pad
//! ```
//!
//! Produces the raw mesh tables the `Mesh` loader (`mesh.rs`) turns into runtime nodes/pieces. Pure
//! safe Rust: a bounds-checked LE cursor over a borrowed `&[u8]`, no unsafe. The parser consumes the
//! **whole** file and errors on trailing bytes — a format-drift guard that holds for all 202 shipped
//! `SKN2` files (they reach the exact EOF).

use vis::algebra::{Point2, Point3, Vector3};

/// `SKN2` magic — 5 bytes, NUL-terminated (the writer `fwrite`s 5 bytes; `sub_43BFEA` `strcmp`s it).
pub const MAGIC: &[u8; 5] = b"SKN2\0";

/// The only version whose geometry the original reads (`sub_455D00` gates on `== 0x8001`).
pub const VERSION: u32 = 0x8001;

/// Number of bone-influence buckets (1..=5 influences) and per-vertex bone-name slots.
const MAX_INFLUENCES: usize = 5;

/// Sanity guard against a corrupt/misparsed count (prevents an absurd `Vec::with_capacity`).
const MAX_COUNT: u32 = 10_000_000;

/// Failure to parse a `.SKIN`.
#[derive(Debug, PartialEq, Eq)]
pub enum Skn2Error {
    /// First 5 bytes are not `"SKN2\0"` (e.g. the legacy `"Skin "` format, `Vehicles/chmo.SKIN`).
    BadMagic,
    /// `version != 0x8001`; the original reads no geometry for other versions.
    UnsupportedVersion(u32),
    /// Ran past the end of the buffer while reading `need` bytes at `pos`.
    UnexpectedEof { pos: usize, need: usize },
    /// A count field exceeded [`MAX_COUNT`] (corrupt/misparsed).
    BadCount { what: &'static str, value: u32 },
    /// The parse finished before consuming the whole file (`remaining` bytes left) — format drift.
    TrailingBytes { remaining: usize },
}

/// One drawable piece: a `Position3`/`Normal`/`TexCoord`/`Index16` bundle (RECON §3). The tracer only
/// needs `vertices` (positions) + `indices`; `normals`/`uvs` are carried verbatim for the renderer.
#[derive(Debug, Clone, PartialEq)]
pub struct RawPiece {
    pub name: String,
    /// Position3 channel — the vertices the tracer intersects.
    pub vertices: Vec<Point3>,
    /// Normal channel (stored as read; the engine normalizes at load).
    pub normals: Vec<Vector3>,
    /// TexCoord channel (renderer-only).
    pub uvs: Vec<Point2>,
    /// Index16 triangle list. `indices.len() % 3 == 0`; every index `< vertices.len()`.
    pub indices: Vec<u16>,
}

impl RawPiece {
    /// Number of triangles (`indices.len() / 3`).
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }
}

/// The whole parsed skin (adapted to the pinned `SKN2` layout).
#[derive(Debug, Clone, PartialEq)]
pub struct RawSkin {
    /// `SKN2` version tag (always [`VERSION`] for shipped data).
    pub version: u32,
    /// Drawable pieces, in file order.
    pub pieces: Vec<RawPiece>,
    /// Distinct bone names referenced by the skinning section, in first-seen order (the node set).
    /// The `.SKIN` carries no bone transforms/hierarchy — those live in the companion `.skel`.
    pub bone_names: Vec<String>,
}

/// A bounds-checked little-endian cursor over borrowed bytes.
struct Cur<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Cur<'a> {
    fn new(b: &'a [u8]) -> Self {
        Cur { b, pos: 0 }
    }
    fn remaining(&self) -> usize {
        self.b.len() - self.pos
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], Skn2Error> {
        // No overflow: `pos <= b.len()` always, and `n` comes from small reads or guarded counts.
        if n > self.remaining() {
            return Err(Skn2Error::UnexpectedEof {
                pos: self.pos,
                need: n,
            });
        }
        let s = &self.b[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    /// Advance `n` bytes without materializing them (skip weight blocks / padding).
    fn skip(&mut self, n: usize) -> Result<(), Skn2Error> {
        self.take(n).map(|_| ())
    }
    fn u16(&mut self) -> Result<u16, Skn2Error> {
        let s = self.take(2)?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }
    fn u32(&mut self) -> Result<u32, Skn2Error> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn point3(&mut self) -> Result<Point3, Skn2Error> {
        Ok(Point3::from_le_bytes(self.take(12)?))
    }
    fn vector3(&mut self) -> Result<Vector3, Skn2Error> {
        Ok(Vector3::from_le_bytes(self.take(12)?))
    }
    fn point2(&mut self) -> Result<Point2, Skn2Error> {
        Ok(Point2::from_le_bytes(self.take(8)?))
    }
    /// A length-prefixed string: `u32 length` + `length` bytes (no NUL). Non-UTF-8 is lossy-decoded.
    fn lstring(&mut self, what: &'static str) -> Result<String, Skn2Error> {
        let n = guard(what, self.u32()?)?;
        let s = self.take(n)?;
        Ok(String::from_utf8_lossy(s).into_owned())
    }
}

/// Reject an absurd count before it drives an allocation.
fn guard(what: &'static str, n: u32) -> Result<usize, Skn2Error> {
    if n > MAX_COUNT {
        return Err(Skn2Error::BadCount { what, value: n });
    }
    Ok(n as usize)
}

/// Parse a `SKN2` `.SKIN` into raw mesh tables. Mirrors `kdgame.exe`'s reader
/// (`sub_455D00`/`sub_4B2140`/`sub_4B1E80`/`sub_455950`); see `recon/SKN2-FORMAT.md`.
///
/// # Errors
/// [`Skn2Error`] on bad magic, unsupported version, truncation, an absurd count, or trailing bytes.
pub fn parse(bytes: &[u8]) -> Result<RawSkin, Skn2Error> {
    let mut c = Cur::new(bytes);

    // --- header (sub_43BFEA / sub_455D00) ---
    if c.take(5)? != MAGIC {
        return Err(Skn2Error::BadMagic);
    }
    let _payload_size = c.u32()?; // = fileSize - 9; not needed, we bounds-check every read
    let version = c.u32()?;
    if version != VERSION {
        return Err(Skn2Error::UnsupportedVersion(version));
    }

    // --- pieces (sub_4B2140 → sub_4B1E80) ---
    let piece_count = guard("pieces", c.u32()?)?;
    let mut pieces = Vec::with_capacity(piece_count);
    for _ in 0..piece_count {
        let name = c.lstring("piece_name")?;

        let n_verts = guard("vertices", c.u32()?)?;
        let mut vertices = Vec::with_capacity(n_verts);
        let mut normals = Vec::with_capacity(n_verts);
        let mut uvs = Vec::with_capacity(n_verts);
        for _ in 0..n_verts {
            vertices.push(c.point3()?); // position
            normals.push(c.vector3()?); // normal (engine normalizes; kept raw here)
            uvs.push(c.point2()?); // uv
        }

        let n_idx = guard("indices", c.u32()?)?;
        let mut indices = Vec::with_capacity(n_idx);
        for _ in 0..n_idx {
            indices.push(c.u16()?);
        }

        pieces.push(RawPiece {
            name,
            vertices,
            normals,
            uvs,
            indices,
        });
    }

    // --- skinning section (sub_455950): vertex bone-influence buckets + per-vertex bone names ---
    let mut bucket_counts = [0usize; MAX_INFLUENCES];
    for (k, slot) in bucket_counts.iter_mut().enumerate() {
        *slot = guard(BUCKET_WHAT[k], c.u32()?)?;
    }
    c.skip(4 * MAX_INFLUENCES)?; // blockB[5]
    c.skip(4)?; // aux

    // Weight blocks: bucket k (0-based) holds verts with (k+1) influences, 5 f32 per influence.
    for (k, &count) in bucket_counts.iter().enumerate() {
        let per_vertex = 5 * (k + 1) * 4; // (5*(k+1)) f32
        c.skip(count.checked_mul(per_vertex).ok_or(Skn2Error::BadCount {
            what: "weights",
            value: MAX_COUNT,
        })?)?;
    }

    // Per-vertex bone-name records: 5 length-prefixed slots (empty = unused) + 2 padding u32.
    let bind_count = guard("bindings", c.u32()?)?;
    let mut bone_names: Vec<String> = Vec::new();
    for _ in 0..bind_count {
        for _ in 0..MAX_INFLUENCES {
            let name = c.lstring("bone_name")?;
            if !name.is_empty() && !bone_names.iter().any(|b| b == &name) {
                bone_names.push(name);
            }
        }
        c.skip(8)?; // pad0, pad1
    }

    if c.remaining() != 0 {
        return Err(Skn2Error::TrailingBytes {
            remaining: c.remaining(),
        });
    }
    Ok(RawSkin {
        version,
        pieces,
        bone_names,
    })
}

/// Per-bucket labels for [`Skn2Error::BadCount`] (bucket k = verts with k+1 bone influences).
const BUCKET_WHAT: [&str; MAX_INFLUENCES] = ["bucket1", "bucket2", "bucket3", "bucket4", "bucket5"];

#[cfg(test)]
mod tests {
    use super::*;

    /// Push a `u32 length`-prefixed string (SKN2 string encoding: no NUL).
    fn push_str(b: &mut Vec<u8>, s: &str) {
        b.extend_from_slice(&(s.len() as u32).to_le_bytes());
        b.extend_from_slice(s.as_bytes());
    }

    /// Build a minimal valid `SKN2` buffer: 1 piece (one triangle), 3 vertices, all bound to 1 bone.
    /// Byte-exact to the pinned layout so the round-trip is self-consistent; the real-file test in
    /// `tests/skn2_real.rs` validates against actual `.SKIN` bytes.
    fn synth() -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(MAGIC); // "SKN2\0"
        let size_field_pos = b.len();
        b.extend_from_slice(&0u32.to_le_bytes()); // payloadSize placeholder (fixed below)
        b.extend_from_slice(&VERSION.to_le_bytes()); // version
        b.extend_from_slice(&1u32.to_le_bytes()); // pieceCount = 1

        // piece 0
        push_str(&mut b, "mat0");
        b.extend_from_slice(&3u32.to_le_bytes()); // 3 vertices
        for v in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for x in v {
                b.extend_from_slice(&x.to_le_bytes()); // position
            }
            for x in [0.0f32, 0.0, 1.0] {
                b.extend_from_slice(&x.to_le_bytes()); // normal
            }
            for x in [0.0f32, 0.0] {
                b.extend_from_slice(&x.to_le_bytes()); // uv
            }
        }
        b.extend_from_slice(&3u32.to_le_bytes()); // 3 indices
        for i in [0u16, 1, 2] {
            b.extend_from_slice(&i.to_le_bytes());
        }

        // skinning: 3 verts, all with 1 influence
        b.extend_from_slice(&3u32.to_le_bytes()); // bucketCounts[0] = 3
        for _ in 0..4 {
            b.extend_from_slice(&0u32.to_le_bytes()); // bucketCounts[1..5] = 0
        }
        for _ in 0..5 {
            b.extend_from_slice(&0u32.to_le_bytes()); // blockB[5]
        }
        b.extend_from_slice(&0u32.to_le_bytes()); // aux
                                                  // weight blocks: bucket0 -> 3 verts × 5 f32
        for _ in 0..(3 * 5) {
            b.extend_from_slice(&0.0f32.to_le_bytes());
        }
        // bindings: 3 verts, each 5 slots (slot0 = "Bip01 Head", rest empty) + 2 pad
        b.extend_from_slice(&3u32.to_le_bytes()); // bindCount = 3
        for _ in 0..3 {
            push_str(&mut b, "Bip01 Head");
            for _ in 0..4 {
                push_str(&mut b, ""); // empty slots
            }
            b.extend_from_slice(&0u32.to_le_bytes()); // pad0
            b.extend_from_slice(&0u32.to_le_bytes()); // pad1
        }

        // fix payloadSize = fileSize - 9
        let payload = (b.len() - 9) as u32;
        b[size_field_pos..size_field_pos + 4].copy_from_slice(&payload.to_le_bytes());
        b
    }

    #[test]
    fn bad_magic_is_rejected() {
        assert_eq!(parse(b"XXXXX....").unwrap_err(), Skn2Error::BadMagic);
        // legacy "Skin " format (chmo.SKIN) is not SKN2
        assert_eq!(parse(b"Skin ....").unwrap_err(), Skn2Error::BadMagic);
    }

    #[test]
    fn unsupported_version_is_rejected() {
        let mut b = Vec::new();
        b.extend_from_slice(MAGIC);
        b.extend_from_slice(&0u32.to_le_bytes()); // payloadSize
        b.extend_from_slice(&0x1234u32.to_le_bytes()); // bad version
        assert_eq!(
            parse(&b).unwrap_err(),
            Skn2Error::UnsupportedVersion(0x1234)
        );
    }

    #[test]
    fn synthetic_skn2_parses_to_expected_tables() {
        let skin = parse(&synth()).unwrap();
        assert_eq!(skin.version, VERSION);
        assert_eq!(skin.pieces.len(), 1);
        let p = &skin.pieces[0];
        assert_eq!(p.name, "mat0");
        assert_eq!(p.vertices.len(), 3);
        assert_eq!(p.normals.len(), 3);
        assert_eq!(p.uvs.len(), 3);
        assert_eq!(p.indices, vec![0, 1, 2]);
        assert_eq!(p.triangle_count(), 1);
        assert_eq!(p.vertices[1], Point3([1.0, 0.0, 0.0]));
        assert_eq!(p.normals[0], Vector3([0.0, 0.0, 1.0]));
        // distinct bone, first-seen order
        assert_eq!(skin.bone_names, vec!["Bip01 Head".to_string()]);
    }

    #[test]
    fn truncation_is_an_error_not_a_panic() {
        let full = synth();
        let err = parse(&full[..full.len() - 3]).unwrap_err();
        assert!(matches!(
            err,
            Skn2Error::UnexpectedEof { .. } | Skn2Error::TrailingBytes { .. }
        ));
    }

    #[test]
    fn trailing_bytes_are_rejected() {
        let mut full = synth();
        full.extend_from_slice(&[0u8; 8]); // junk after the last binding record
        assert!(matches!(
            parse(&full),
            Err(Skn2Error::TrailingBytes { remaining: 8 })
        ));
    }

    #[test]
    fn corrupt_count_is_rejected_before_allocating() {
        // magic + payloadSize + version + absurd pieceCount must error via the guard, not OOM.
        let mut b = Vec::new();
        b.extend_from_slice(MAGIC);
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&VERSION.to_le_bytes());
        b.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        assert!(matches!(
            parse(&b),
            Err(Skn2Error::BadCount { what: "pieces", .. })
        ));
    }
}
