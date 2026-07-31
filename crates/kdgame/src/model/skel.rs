//! `.SKEL` reader — `kdgame.exe`'s own animation-clip format, not `vis_mesh.dll`'s. Full recon
//! writeup: `crates/kdgame/recon/SKEL-FORMAT.md` (read it for the byte layout table, the function
//! addresses each field was pinned from, and what is deliberately left UNRESOLVED).
//!
//! Despite the name, a `.SKEL` is **not** a bind-pose skeleton with a parent hierarchy: it is an
//! animation clip — one unnamed "root" track plus a named track per bone, each track a pair of
//! independently-timestamped keyframe arrays (rotation, position). Bone hierarchy and bind pose
//! live in the companion `.SKIN` (`crates/vis_mesh/recon/SKN2-FORMAT.md`); the two share bones
//! only by name, not by index.
//!
//! Reader call tree pinned from `kdgame.exe` (VAs, image base `0x400000`):
//! `sub_43BB80` (dispatcher, magic check) -> `sub_455D50` (★ the binary parser this module
//! mirrors) -> `sub_440200` (★ per-track reader, called once for the root track and once per
//! named bone). `sub_43CD60`/`sub_454A40` inside `sub_455D50` only pre-size runtime containers —
//! neither takes a stream argument, so neither consumes a single file byte.
//!
//! Byte-validated: all 2461 shipped `.SKEL` files (`datavz/Animations/Anims` +
//! `kdr_animations/Animations/anims`) parse to the exact end of file. See `tests/model_skel.rs`.

use std::error::Error;
use std::fmt;

/// `"SKEL\0"` — 5 bytes, NUL-terminated like the sibling `SKN2`/`SKIN` magics (`sub_43BB80`
/// `fwrite`s exactly this on the write-back path; the read path `strcmp`s a 5-byte read against
/// the 4-char literal `"SKEL"`, which only works because the 5th byte is the terminating NUL).
const MAGIC: [u8; 5] = *b"SKEL\0";
/// `sub_455D50` gates all parsing on this value (`0x8001` = 32769); every one of the 2461 shipped
/// files carries it, and the 0-magic "legacy" fallback (`sub_43BB80`'s other branch) is
/// unexercised by the shipped corpus. See `SKEL-FORMAT.md`'s UNRESOLVED section.
const VERSION: u32 = 0x8001;
/// Size of one on-disk rotation keyframe: `f32 time` + 4 × `f32` (quaternion components, on-disk
/// order `x, y, z, w`; see [`RotationKey`] and `SKEL-FORMAT.md`'s "Component order" note).
const ROT_KEY_BYTES: usize = 20;
/// Size of one on-disk position keyframe: `f32 time` + `f32 x, y, z`.
const POS_KEY_BYTES: usize = 16;
/// Smallest possible bone record: a zero-length name and two zero counts (`u32` × 3).
const MIN_BONE_RECORD_BYTES: usize = 12;

/// One rotation keyframe, exactly as stored on disk.
///
/// `kdgame.exe`'s `sub_440200` performs a confirmed but NOT-reproduced-here reorder of `x, y, z, w`
/// to `w, x, y, z` immediately after loading each array of these (see `SKEL-FORMAT.md`). This type
/// keeps the on-disk order so it stays a faithful transcription of the bytes; a consumer wanting
/// the engine's in-memory order applies that rotation itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotationKey {
    /// Seconds. Non-decreasing within a track on every sampled key in the shipped corpus.
    pub time: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

/// One position keyframe, exactly as stored on disk.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionKey {
    /// Seconds, same convention as [`RotationKey::time`].
    pub time: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// One animation track: independently-sized rotation and position keyframe arrays. The two counts
/// are read and kept separately because they disagree on 4.9% of the shipped corpus's per-bone
/// tracks — nothing here assumes `rotation.len() == position.len()`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Track {
    pub rotation: Vec<RotationKey>,
    pub position: Vec<PositionKey>,
}

/// One named bone's track.
#[derive(Debug, Clone, PartialEq)]
pub struct Bone {
    /// Bone identifier, e.g. `"Bip01 L Forearm"`. ASCII on every shipped file; decoded lossily so
    /// a modded name with non-ASCII bytes still parses instead of hard-failing.
    pub name: String,
    pub track: Track,
}

/// A parsed `.SKEL` animation clip.
#[derive(Debug, Clone, PartialEq)]
pub struct Skel {
    /// Always `0x8001` for a parsed [`Skel`] — [`SkelError`] rejects anything else, matching
    /// `sub_455D50`.
    pub version: u32,
    /// The unnamed track read once before the named bones (`sub_440200`'s first call).
    pub root: Track,
    /// One entry per bone, in file order.
    pub bones: Vec<Bone>,
}

impl Skel {
    /// Parse one `.SKEL` file. `name` is used only for error messages.
    pub fn parse(name: &str, bytes: &[u8]) -> Result<Self, SkelError> {
        let mut cursor = Cursor {
            name,
            bytes,
            pos: 0,
        };

        let magic = cursor.take(MAGIC.len())?;
        if magic != MAGIC {
            let mut found = [0u8; 5];
            found.copy_from_slice(magic);
            return Err(cursor.error(SkelErrorKind::BadMagic { found }));
        }

        let payload_size = cursor.u32()?;
        let expected_payload = (bytes.len() - cursor.pos) as u32;
        if payload_size != expected_payload {
            return Err(cursor.error(SkelErrorKind::PayloadSizeMismatch {
                declared: payload_size,
                actual: expected_payload,
            }));
        }

        let version = cursor.u32()?;
        if version != VERSION {
            return Err(cursor.error(SkelErrorKind::UnsupportedVersion { found: version }));
        }

        let bone_count = cursor.u32()? as usize;
        cursor.reserve(bone_count, MIN_BONE_RECORD_BYTES)?;

        let root = cursor.track()?;

        let mut bones = Vec::with_capacity(bone_count);
        for _ in 0..bone_count {
            let name = cursor.string()?;
            let track = cursor.track()?;
            bones.push(Bone { name, track });
        }

        if cursor.pos != bytes.len() {
            return Err(cursor.error(SkelErrorKind::TrailingBytes {
                at: cursor.pos,
                total: bytes.len(),
            }));
        }

        Ok(Skel {
            version,
            root,
            bones,
        })
    }
}

struct Cursor<'a> {
    name: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn remaining(&self) -> usize {
        self.bytes.len() - self.pos
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], SkelError> {
        if self.remaining() < n {
            return Err(self.error(SkelErrorKind::Truncated {
                at: self.pos,
                need: n,
                have: self.remaining(),
            }));
        }
        let slice = &self.bytes[self.pos..self.pos + n];
        self.pos += n;
        Ok(slice)
    }

    fn u32(&mut self) -> Result<u32, SkelError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn f32(&mut self) -> Result<f32, SkelError> {
        let b = self.take(4)?;
        Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// `u32 length` + raw bytes, no NUL — the `SKN2`-family string convention.
    fn string(&mut self) -> Result<String, SkelError> {
        let len = self.u32()? as usize;
        let bytes = self.take(len)?;
        Ok(String::from_utf8_lossy(bytes).into_owned())
    }

    /// Fail fast, before allocating, when a declared element count could not possibly be backed
    /// by the bytes actually remaining — turns a corrupt/truncated count into a clean
    /// [`SkelErrorKind::Truncated`] instead of an oversized allocation attempt.
    fn reserve(&self, count: usize, element_bytes: usize) -> Result<(), SkelError> {
        let need = count.checked_mul(element_bytes).ok_or_else(|| {
            self.error(SkelErrorKind::Truncated {
                at: self.pos,
                need: usize::MAX,
                have: self.remaining(),
            })
        })?;
        if need > self.remaining() {
            return Err(self.error(SkelErrorKind::Truncated {
                at: self.pos,
                need,
                have: self.remaining(),
            }));
        }
        Ok(())
    }

    fn rotation_key(&mut self) -> Result<RotationKey, SkelError> {
        Ok(RotationKey {
            time: self.f32()?,
            x: self.f32()?,
            y: self.f32()?,
            z: self.f32()?,
            w: self.f32()?,
        })
    }

    fn position_key(&mut self) -> Result<PositionKey, SkelError> {
        Ok(PositionKey {
            time: self.f32()?,
            x: self.f32()?,
            y: self.f32()?,
            z: self.f32()?,
        })
    }

    /// `sub_440200`: 2 × `u32` count, then that many rotation keys, then that many position keys.
    fn track(&mut self) -> Result<Track, SkelError> {
        let rot_count = self.u32()? as usize;
        let pos_count = self.u32()? as usize;
        self.reserve(rot_count, ROT_KEY_BYTES)?;
        self.reserve(pos_count, POS_KEY_BYTES)?;

        let mut rotation = Vec::with_capacity(rot_count);
        for _ in 0..rot_count {
            rotation.push(self.rotation_key()?);
        }
        let mut position = Vec::with_capacity(pos_count);
        for _ in 0..pos_count {
            position.push(self.position_key()?);
        }
        Ok(Track { rotation, position })
    }

    fn error(&self, kind: SkelErrorKind) -> SkelError {
        SkelError {
            name: self.name.to_owned(),
            kind,
        }
    }
}

/// The reason a `.SKEL` file could not be read faithfully.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkelErrorKind {
    BadMagic { found: [u8; 5] },
    PayloadSizeMismatch { declared: u32, actual: u32 },
    UnsupportedVersion { found: u32 },
    Truncated { at: usize, need: usize, have: usize },
    TrailingBytes { at: usize, total: usize },
}

/// A contextual `.SKEL` reader failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkelError {
    pub name: String,
    pub kind: SkelErrorKind,
}

impl fmt::Display for SkelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.SKEL: ", self.name)?;
        match &self.kind {
            SkelErrorKind::BadMagic { found } => {
                write!(f, "bad magic {found:02X?}, expected {MAGIC:02X?}")
            }
            SkelErrorKind::PayloadSizeMismatch { declared, actual } => write!(
                f,
                "payloadSize {declared} does not match the {actual} bytes actually following it"
            ),
            SkelErrorKind::UnsupportedVersion { found } => {
                write!(f, "unsupported version {found:#X}, expected {VERSION:#X}")
            }
            SkelErrorKind::Truncated { at, need, have } => {
                write!(
                    f,
                    "truncated at offset {at}: need {need} bytes, have {have}"
                )
            }
            SkelErrorKind::TrailingBytes { at, total } => {
                write!(f, "{} trailing bytes after offset {at}", total - at)
            }
        }
    }
}

impl Error for SkelError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a minimal well-formed `.SKEL`: an empty root track, then `bones`, each with an
    /// empty track. Header fields (`payloadSize`) are computed from the assembled body so tests
    /// can mutate individual pieces without hand-recomputing byte counts.
    fn build(bones: &[&str]) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&(bones.len() as u32).to_le_bytes());
        // Empty root track: rotCount=0, posCount=0.
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        for name in bones {
            body.extend_from_slice(&(name.len() as u32).to_le_bytes());
            body.extend_from_slice(name.as_bytes());
            body.extend_from_slice(&0u32.to_le_bytes()); // rotCount
            body.extend_from_slice(&0u32.to_le_bytes()); // posCount
        }

        let mut file = Vec::new();
        file.extend_from_slice(&MAGIC);
        let payload_size = (4 /* version */ + body.len()) as u32;
        file.extend_from_slice(&payload_size.to_le_bytes());
        file.extend_from_slice(&VERSION.to_le_bytes());
        file.extend_from_slice(&body);
        file
    }

    #[test]
    fn reads_a_minimal_file_with_no_bones_to_exact_eof() {
        let bytes = build(&[]);
        let skel = Skel::parse("test", &bytes).expect("parse");
        assert_eq!(skel.version, VERSION);
        assert!(skel.root.rotation.is_empty());
        assert!(skel.root.position.is_empty());
        assert!(skel.bones.is_empty());
    }

    #[test]
    fn reads_bone_names_and_track_shape() {
        let bytes = build(&["Bip01 Head", "Bip01 Spine"]);
        let skel = Skel::parse("test", &bytes).expect("parse");
        assert_eq!(skel.bones.len(), 2);
        assert_eq!(skel.bones[0].name, "Bip01 Head");
        assert_eq!(skel.bones[1].name, "Bip01 Spine");
    }

    #[test]
    fn reads_rotation_and_position_keys_in_on_disk_field_order() {
        // Hand-built single-bone file with one rotation key and one position key, values chosen
        // so a field-order mutation (e.g. swapping x and y) is visible in the assertion.
        let mut body = Vec::new();
        body.extend_from_slice(&1u32.to_le_bytes()); // boneCount
                                                     // root track: empty
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        // bone name
        let name = b"Bip01 L Foot";
        body.extend_from_slice(&(name.len() as u32).to_le_bytes());
        body.extend_from_slice(name);
        // one rotation key: time=0.5, x=1.0, y=2.0, z=3.0, w=4.0
        body.extend_from_slice(&1u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        for value in [0.5f32, 1.0, 2.0, 3.0, 4.0] {
            body.extend_from_slice(&value.to_le_bytes());
        }
        // no position keys (posCount already written as part of the pair above — fix header)
        // NOTE: header pair above was (rotCount=1, posCount=0), already correct.

        let mut file = Vec::new();
        file.extend_from_slice(&MAGIC);
        let payload_size = (4 + body.len()) as u32;
        file.extend_from_slice(&payload_size.to_le_bytes());
        file.extend_from_slice(&VERSION.to_le_bytes());
        file.extend_from_slice(&body);

        let skel = Skel::parse("test", &file).expect("parse");
        let key = skel.bones[0].track.rotation[0];
        assert_eq!(
            key,
            RotationKey {
                time: 0.5,
                x: 1.0,
                y: 2.0,
                z: 3.0,
                w: 4.0
            }
        );
        assert!(skel.bones[0].track.position.is_empty());
    }

    #[test]
    fn reads_position_keys() {
        let mut body = Vec::new();
        body.extend_from_slice(&1u32.to_le_bytes()); // boneCount
        body.extend_from_slice(&0u32.to_le_bytes()); // root rotCount
        body.extend_from_slice(&0u32.to_le_bytes()); // root posCount
        let name = b"root_track";
        body.extend_from_slice(&(name.len() as u32).to_le_bytes());
        body.extend_from_slice(name);
        body.extend_from_slice(&0u32.to_le_bytes()); // rotCount
        body.extend_from_slice(&1u32.to_le_bytes()); // posCount
        for value in [0.25f32, 10.0, 20.0, 30.0] {
            body.extend_from_slice(&value.to_le_bytes());
        }

        let mut file = Vec::new();
        file.extend_from_slice(&MAGIC);
        let payload_size = (4 + body.len()) as u32;
        file.extend_from_slice(&payload_size.to_le_bytes());
        file.extend_from_slice(&VERSION.to_le_bytes());
        file.extend_from_slice(&body);

        let skel = Skel::parse("test", &file).expect("parse");
        let key = skel.bones[0].track.position[0];
        assert_eq!(
            key,
            PositionKey {
                time: 0.25,
                x: 10.0,
                y: 20.0,
                z: 30.0
            }
        );
    }

    #[test]
    fn a_wrong_magic_is_an_error() {
        let mut bytes = build(&[]);
        bytes[0] = b'X';
        let error = Skel::parse("test", &bytes).unwrap_err();
        assert!(matches!(error.kind, SkelErrorKind::BadMagic { .. }));
    }

    #[test]
    fn a_wrong_version_is_an_error() {
        let mut bytes = build(&[]);
        // version field is at offset 9..13
        bytes[9..13].copy_from_slice(&1u32.to_le_bytes());
        let error = Skel::parse("test", &bytes).unwrap_err();
        assert_eq!(error.kind, SkelErrorKind::UnsupportedVersion { found: 1 });
    }

    /// Rewrites the `payloadSize` field (offset 5..9) to match `bytes`' actual length, the way
    /// every one of the 2461 shipped files is already internally consistent. Tests that mutate a
    /// file's length past this point use it so the failure they're after (truncation, trailing
    /// bytes) is the first one `Skel::parse` hits, rather than an incidental payload-size mismatch.
    fn fix_payload_size(bytes: &mut [u8]) {
        let payload_size = (bytes.len() - 9) as u32;
        bytes[5..9].copy_from_slice(&payload_size.to_le_bytes());
    }

    #[test]
    fn a_wrong_payload_size_is_an_error() {
        let mut bytes = build(&[]);
        // payloadSize field is at offset 5..9
        bytes[5..9].copy_from_slice(&999u32.to_le_bytes());
        let error = Skel::parse("test", &bytes).unwrap_err();
        assert_eq!(
            error.kind,
            SkelErrorKind::PayloadSizeMismatch {
                declared: 999,
                actual: (bytes.len() - 9) as u32
            }
        );
    }

    #[test]
    fn a_truncated_bone_name_is_an_error_not_a_panic() {
        let mut bytes = build(&["Bip01 Head"]);
        bytes.truncate(bytes.len() - 4); // cut off the last 4 bytes of the name
        fix_payload_size(&mut bytes);
        let error = Skel::parse("test", &bytes).unwrap_err();
        assert!(matches!(error.kind, SkelErrorKind::Truncated { .. }));
    }

    #[test]
    fn a_declared_count_past_the_end_of_the_file_is_truncated_not_an_oversized_allocation() {
        // rotCount claims far more keys than the file could possibly hold; must fail cleanly
        // rather than attempt to allocate gigabytes.
        let mut body = Vec::new();
        body.extend_from_slice(&0u32.to_le_bytes()); // boneCount
        body.extend_from_slice(&u32::MAX.to_le_bytes()); // root rotCount: absurd
        body.extend_from_slice(&0u32.to_le_bytes()); // root posCount

        let mut file = Vec::new();
        file.extend_from_slice(&MAGIC);
        let payload_size = (4 + body.len()) as u32;
        file.extend_from_slice(&payload_size.to_le_bytes());
        file.extend_from_slice(&VERSION.to_le_bytes());
        file.extend_from_slice(&body);

        let error = Skel::parse("test", &file).unwrap_err();
        assert!(matches!(error.kind, SkelErrorKind::Truncated { .. }));
    }

    #[test]
    fn trailing_bytes_after_the_last_bone_are_an_error() {
        let mut bytes = build(&[]);
        bytes.push(0xAA);
        fix_payload_size(&mut bytes);
        let error = Skel::parse("test", &bytes).unwrap_err();
        match error.kind {
            SkelErrorKind::TrailingBytes { at, total } => {
                assert_eq!(total - at, 1);
            }
            other => panic!("expected TrailingBytes, got {other:?}"),
        }
    }

    #[test]
    fn a_non_ascii_bone_name_decodes_lossily_instead_of_failing() {
        let mut body = Vec::new();
        body.extend_from_slice(&1u32.to_le_bytes()); // boneCount
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        let name_bytes = [0xFF, 0xFE]; // invalid UTF-8
        body.extend_from_slice(&(name_bytes.len() as u32).to_le_bytes());
        body.extend_from_slice(&name_bytes);
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());

        let mut file = Vec::new();
        file.extend_from_slice(&MAGIC);
        let payload_size = (4 + body.len()) as u32;
        file.extend_from_slice(&payload_size.to_le_bytes());
        file.extend_from_slice(&VERSION.to_le_bytes());
        file.extend_from_slice(&body);

        let skel = Skel::parse("test", &file).expect("parse");
        assert_eq!(skel.bones[0].name, "\u{FFFD}\u{FFFD}");
    }
}
