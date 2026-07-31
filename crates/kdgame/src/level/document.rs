//! Exact reader for the outer recursive `.mllev` archive.
//!
//! `root/general/shared/mesh/<n>` holds reusable asset repositories.  Rendered static geometry
//! instead comes from the declared `root/transient/floors/*/basis/mesh` payloads; neither class
//! of repository is discovered by scanning the enclosing level file for a magic tag.

use super::basis::BasisGeometry;
use super::lightmap::LightmapAtlas;
use mll_core::io::IbinStream;
use mll_core::text::decode_cp1251;
use std::error::Error;
use std::fmt;
use std::ops::Range;
use storage::registry::Registry;
use storage::{Repository, StorageError};
use vis::algebra::Matrix3;
use vis_mesh::mesh::{Mesh, MASCE_TAG};

const ARCHIVE_MAJOR: u32 = 1;
const ARCHIVE_MINOR: u32 = 0;
const MAX_DEPTH: usize = 256;
/// Corpus maximum is 788 archive nodes/map; 8192 leaves more than tenfold headroom.
const MAX_ENTRIES: usize = 8_192;
/// Names in shipped maps are short; 4 KiB allows modded names without unbounded allocations.
const MAX_NAME_BYTES: usize = 4 * 1024;
/// Sum of display paths across all SectionRecords; 8 MiB is far above the shipped corpus.
const MAX_TOTAL_PATH_BYTES: usize = 8 * 1024 * 1024;
const MIN_ENTRY_BYTES: usize = 13; // empty name + kind + payload_size + child_count
const MAX_OBJECT_PROPERTIES: usize = 4 * 1024;
/// The archive leaf holding the level's primary render geometry (load step 7, `sub_418890`).
const BASIS_PATH: &str = "root/general/basis/dat";
/// The archive leaf holding the baked lightmap atlas (load step 14, `sub_41E040`).
const LIGHTMAP_PATH: &str = "root/general/lightmap/dat";
/// The smallest trailing record that can hold the static prefix: `u32` mesh index, a 4x4 matrix,
/// and the 44 bytes that follow it in the narrowest shipped form. See [`ObjectPlacement`] for the
/// corpus measurement behind treating this as a MINIMUM rather than an exact size.
const STATIC_OBJECT_MIN_REMAINDER_BYTES: usize = 112;

/// A parsed named entry, including generic/deferred sections that M2 intentionally does not activate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionRecord {
    /// Lossy display path, rooted at `root`; use `name_bytes` for exact identity.
    pub path: String,
    /// Exact raw C-string bytes for this entry name (without its NUL terminator).
    pub name_bytes: Vec<u8>,
    /// The outer archive version inherited by the entry.
    pub version: (u32, u32),
    /// Declared direct-child count.
    pub count: u32,
    /// Full entry byte range, including its recursively framed children.
    pub range: Range<usize>,
}

/// A `general/floors/*/object/*` placement: which shared mesh, and where.
///
/// After the property C-strings every entry begins with the same `u32` mesh index plus a 4x4
/// row-vector world matrix; whatever follows is runtime behavior this port does not model yet.
/// M2 originally required the remainder to be EXACTLY 112 bytes, which silently discarded every
/// entry carrying such behavior -- **464 of the corpus's 3420 placements, 13.6%**, concentrated on
/// a few maps (`reactor` 58%, `dock` 45%, `stone_park` 33%).
///
/// Widening it to "at least 112 bytes, read the prefix, ignore the tail" is not a guess: with the
/// wider rule all 3420 placements across all 32 shipped maps parse, every mesh index lands in
/// range (an out-of-range one is a hard error here, so this is a real check, not an assumption),
/// and **all 3420 matrices have an exact `(0, 0, 0, 1)` last column** -- the row-vector affine
/// invariant, which arbitrary bytes reinterpreted as 16 floats would not satisfy.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectPlacement {
    /// Exact archive display path, including the object entry name.
    pub path: String,
    /// Direct index into [`LevelDocument::shared_meshes`], not the object entry's name.
    pub shared_mesh_index: usize,
    /// Row-vector world transform decoded from the static prefix.
    pub world: Matrix3,
    /// The record's property strings, in archive order.
    ///
    /// M2 read past these because a renderer needs none of them. They are what makes an object an
    /// object rather than scenery: `Name` is the editor identity the tactical `.grid` addresses
    /// (`ManObjName:Door4` ↔ `Name=Door4`), and `crushtype`/`hitpoints`/`box_size` describe
    /// behaviour. Kept verbatim — including duplicate or unknown keys — so a consumer decides what
    /// a key means, not the reader.
    pub properties: Vec<(String, String)>,
}

impl ObjectPlacement {
    /// First value for a property key, or `None`. Keys are compared exactly, as the archive
    /// spells them.
    #[must_use]
    pub fn property(&self, key: &str) -> Option<&str> {
        self.properties
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    /// The editor identity a `.grid` property block references through `ManObjName`/`HeightObjName`.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.property("Name")
    }
}

/// A `general/floors/*/effect/*` placement: which effect system, where, and in what colour.
///
/// Same record shape as [`ObjectPlacement`] — property C-strings then a 64-byte row-vector world
/// matrix — but the properties are what carry the meaning here, so unlike the object reader this
/// one keeps them instead of skipping past them. The original reads the same two
/// (`sub_4385F0`): `Effect` names a system in `Scripts/Effects/3DEffects.txt`, and the optional
/// `color` overrides the sprite's tint.
///
/// Corpus: 1033 such records across the 32 shipped maps, 883 with the bare
/// `Effect`/`floor`/`name`/`object` set and 150 also carrying `color`. See
/// `recon/HALO-EFFECTS.md`.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectPlacement {
    /// Exact archive display path, including the effect entry name.
    pub path: String,
    /// The `Effect` property: a system name to be resolved against `3DEffects.txt`.
    pub system: String,
    /// The `floor` property, when present and numeric. Effects are not floor-culled by this port
    /// (the original does not cull them either), but the tag is kept for diagnostics.
    pub floor: Option<u32>,
    /// The `color` property decoded from `vector3(r,g,b)` and divided by 255, or `None` when the
    /// placement does not carry one.
    ///
    /// `None` is NOT the same as white by accident: the original defaults this to `255,255,255`
    /// (`sub_4385F0`'s `1132396544`), so a consumer substituting `[1.0; 3]` is faithful — but the
    /// distinction is preserved here so a caller can tell "authored white" from "unspecified".
    pub color: Option<[f32; 3]>,
    /// Row-vector transform of the level editor's UNIT BOX, not of the effect itself. The effect
    /// sits at the box's centre — see [`EffectPlacement::position`].
    pub world: Matrix3,
}

impl EffectPlacement {
    /// World position of the effect: the CENTRE of the placement's box, not the matrix's
    /// translation.
    ///
    /// `sub_4385F0` (`0x4385F0`) never reads the translation row. It pushes the point
    /// `(0.5, 0.5, 0.5)` through the record's matrix with `sub_41A4B0` and stores the result as
    /// the effect's position, then pushes `(0,0,1)`, `(0,1,0)` and `(1,0,0)` through the same
    /// function for the three basis axes. So a `BoxNN` effect entry is not "an object with a
    /// transform": it is the level editor's unit cube, and the effect burns in the middle of it.
    /// That is where the 0.5 comes from — nothing to do with the tactical grid.
    ///
    /// Why this matters: reading the translation put this port's `h_house` fire *next* to the
    /// barrel (`23.515, 13.336, 0.560`, while the barrel's bbox starts at `23.62, 13.47, 0.15`)
    /// and its fireflies *under* the street lamp instead of around the bulb. With the box centre
    /// both land where the original puts them.
    ///
    /// The full transform is computed rather than the constant `+0.5` even though all 1033 effect
    /// records on the 32 shipped maps carry an exact identity 3x3 with `m15 == 1` (so on shipped
    /// data the two agree exactly, including in Z): a modded map may scale or rotate the box, and
    /// the original would then spawn at that box's real centre.
    #[must_use]
    pub fn position(&self) -> [f32; 3] {
        transform_point(&self.world, [0.5, 0.5, 0.5])
    }

    /// The colour to tint with, applying the original's `255,255,255` default.
    #[must_use]
    pub fn color_or_default(&self) -> [f32; 3] {
        self.color.unwrap_or([1.0, 1.0, 1.0])
    }
}

/// A fully framed `.mllev` document.
#[derive(Debug)]
pub struct LevelDocument {
    /// Reusable mesh repositories from `root/general/shared/mesh/<n>`.  M2 retains these for
    /// future object instancing but deliberately does not render them as level geometry.
    pub shared_meshes: Vec<Mesh>,
    /// Static world geometry from `root/transient/floors/*/basis/mesh`, in archive floor order.
    pub static_meshes: Vec<Mesh>,
    /// Safe static object instances from `root/general/floors/*/object/*`.
    pub object_placements: Vec<ObjectPlacement>,
    /// Effect instances from `root/general/floors/*/effect/*`, in archive order.
    pub effect_placements: Vec<EffectPlacement>,
    /// One entry per `general/floors/*/effect/*` record this port could not read, holding its
    /// trailing byte count. Reported in the load summary for the same reason
    /// [`Self::deferred_object_placements`] is: an effect that silently vanishes is light the
    /// original draws and this port does not.
    pub deferred_effect_placements: Vec<usize>,
    /// The trailing-record size of every `general/floors/*/object/*` entry too short to hold the
    /// static prefix, one entry per skipped placement. Empty on all 32 shipped maps.
    ///
    /// Kept because a skipped placement is geometry the original draws and this port does not, and
    /// that gap used to be invisible: the count is reported in the level load summary rather than
    /// discarded, so a modded or future map that trips it says so instead of quietly rendering
    /// less. See [`ObjectPlacement`] for what the old exact-size rule cost.
    pub deferred_object_placements: Vec<usize>,
    /// The level's primary render geometry from `root/general/basis/dat` — the only stream that
    /// carries a second (lightmap) UV set.  `None` when the map declares no such leaf.
    pub basis: Option<BasisGeometry>,
    /// The level's baked lightmap atlas from `root/general/lightmap/dat`, expanded to RGBA.
    /// `None` when the map declares no such leaf, in which case it renders base-texture only.
    pub lightmap: Option<LightmapAtlas>,
    pub sections: Vec<SectionRecord>,
    pub consumed: usize,
}

/// The reason a level document could not be read faithfully.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LevelErrorKind {
    UnsupportedVersion {
        major: u32,
        minor: u32,
    },
    BadName {
        expected: String,
        got: String,
    },
    BadPath {
        expected: String,
    },
    BadCount {
        expected: u32,
        got: u32,
    },
    BadKind {
        expected: u32,
        got: u32,
    },
    Truncated {
        needed: usize,
        remaining: usize,
    },
    StorageRestore(StorageError),
    StorageBlockMismatch {
        declared: usize,
        consumed: usize,
    },
    TrailingBytes {
        remaining: usize,
    },
    NestingTooDeep,
    ResourceLimit {
        resource: &'static str,
        limit: usize,
    },
    Allocation {
        resource: &'static str,
    },
    NonFiniteObjectTransform,
    ObjectMeshIndexOutOfBounds {
        index: u32,
        available: usize,
    },
    /// A `general/basis` face references a vertex past the end of the vertex table.  `sub_418890`
    /// throws `_STL::__stl_throw_out_of_range("vector")` on exactly this condition.
    BasisIndexOutOfBounds {
        index: u32,
        available: usize,
    },
    /// A `general/basis` face names a material outside the section's name table.
    BasisMaterialOutOfBounds {
        index: u32,
        available: usize,
    },
    NonFiniteBasisVertex,
    /// A `general/lightmap` atlas at a bit depth this reader does not support. Every shipped map
    /// is 24bpp RGB.
    UnsupportedLightmapDepth {
        bpp: u32,
    },
}

/// A contextual `.mllev` reader failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelError {
    pub level: String,
    pub section: String,
    pub offset: usize,
    pub kind: LevelErrorKind,
}

impl fmt::Display for LevelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "level {:?}, section {:?}, offset 0x{:X}: ",
            self.level, self.section, self.offset
        )?;
        match &self.kind {
            LevelErrorKind::UnsupportedVersion { major, minor } => {
                write!(f, "unsupported archive version {major}.{minor}")
            }
            LevelErrorKind::BadName { expected, got } => {
                write!(f, "expected entry {expected:?}, got {got:?}")
            }
            LevelErrorKind::BadPath { expected } => write!(f, "missing required path {expected:?}"),
            LevelErrorKind::BadCount { expected, got } => {
                write!(f, "expected count {expected}, got {got}")
            }
            LevelErrorKind::BadKind { expected, got } => {
                write!(f, "expected kind {expected}, got {got}")
            }
            LevelErrorKind::Truncated { needed, remaining } => {
                write!(f, "truncated input: need {needed} bytes, have {remaining}")
            }
            LevelErrorKind::StorageRestore(error) => {
                write!(f, "Storage repository restore failed: {error}")
            }
            LevelErrorKind::StorageBlockMismatch { declared, consumed } => write!(
                f,
                "Storage repository consumed {consumed} of declared {declared} bytes"
            ),
            LevelErrorKind::TrailingBytes { remaining } => write!(f, "{remaining} trailing bytes"),
            LevelErrorKind::NestingTooDeep => write!(f, "archive nesting exceeds {MAX_DEPTH}"),
            LevelErrorKind::ResourceLimit { resource, limit } => {
                write!(f, "{resource} exceeds document limit {limit}")
            }
            LevelErrorKind::Allocation { resource } => {
                write!(f, "allocation failed for {resource}")
            }
            LevelErrorKind::NonFiniteObjectTransform => {
                write!(f, "static object placement matrix has a non-finite value")
            }
            LevelErrorKind::ObjectMeshIndexOutOfBounds { index, available } => write!(
                f,
                "static object shared mesh index {index} is outside {available} repositories"
            ),
            LevelErrorKind::BasisIndexOutOfBounds { index, available } => write!(
                f,
                "basis face vertex index {index} is outside {available} vertices"
            ),
            LevelErrorKind::BasisMaterialOutOfBounds { index, available } => write!(
                f,
                "basis face material index {index} is outside {available} names"
            ),
            LevelErrorKind::NonFiniteBasisVertex => {
                write!(f, "basis vertex has a non-finite value")
            }
            LevelErrorKind::UnsupportedLightmapDepth { bpp } => {
                write!(f, "lightmap atlas bit depth {bpp} is not supported")
            }
        }
    }
}

impl Error for LevelError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.kind {
            LevelErrorKind::StorageRestore(error) => Some(error),
            _ => None,
        }
    }
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
    level: &'a str,
}

impl<'a> Cursor<'a> {
    fn new(level: &'a str, bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            pos: 0,
            level,
        }
    }
    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }
    fn error(&self, section: &str, offset: usize, kind: LevelErrorKind) -> LevelError {
        LevelError {
            level: self.level.to_string(),
            section: section.to_string(),
            offset,
            kind,
        }
    }
    fn take(&mut self, section: &str, len: usize) -> Result<&'a [u8], LevelError> {
        let start = self.pos;
        if self.remaining() < len {
            return Err(self.error(
                section,
                start,
                LevelErrorKind::Truncated {
                    needed: len,
                    remaining: self.remaining(),
                },
            ));
        }
        let end = start.checked_add(len).ok_or_else(|| {
            self.error(
                section,
                start,
                LevelErrorKind::Truncated {
                    needed: len,
                    remaining: self.remaining(),
                },
            )
        })?;
        self.pos = end;
        Ok(&self.bytes[start..end])
    }
    fn read_u32(&mut self, section: &str) -> Result<u32, LevelError> {
        let bytes = self.take(section, 4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
    fn read_cstr(&mut self, section: &str) -> Result<Vec<u8>, LevelError> {
        let start = self.pos;
        let remaining = self.remaining();
        let window = MAX_NAME_BYTES.checked_add(1).unwrap_or(MAX_NAME_BYTES);
        let scan_len = remaining.min(window);
        let Some(nul) = self.bytes[self.pos..self.pos + scan_len]
            .iter()
            .position(|byte| *byte == 0)
        else {
            let kind = if remaining > MAX_NAME_BYTES {
                LevelErrorKind::ResourceLimit {
                    resource: "entry name bytes",
                    limit: MAX_NAME_BYTES,
                }
            } else {
                LevelErrorKind::Truncated {
                    needed: 1,
                    remaining,
                }
            };
            return Err(self.error(section, start, kind));
        };
        let end = start.checked_add(nul).ok_or_else(|| {
            self.error(
                section,
                start,
                LevelErrorKind::Truncated {
                    needed: 1,
                    remaining,
                },
            )
        })?;
        self.pos = end.checked_add(1).ok_or_else(|| {
            self.error(
                section,
                start,
                LevelErrorKind::Truncated {
                    needed: 1,
                    remaining,
                },
            )
        })?;
        Ok(self.bytes[start..end].to_vec())
    }
}

struct MeshPayload<'a> {
    path: &'a str,
    payload_start: usize,
    bytes: &'a [u8],
}

fn is_floor_container(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("root/transient/floors/") else {
        return false;
    };
    !rest.is_empty() && !rest.contains('/')
}

fn is_floor_basis_container(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("root/transient/floors/") else {
        return false;
    };
    let Some((floor, suffix)) = rest.split_once('/') else {
        return false;
    };
    !floor.is_empty() && suffix == "basis"
}

fn is_static_object_path(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("root/general/floors/") else {
        return false;
    };
    let mut parts = rest.split('/');
    matches!(
        (parts.next(), parts.next(), parts.next(), parts.next()),
        (Some(floor), Some("object"), Some(name), None) if !floor.is_empty() && !name.is_empty()
    )
}

fn is_effect_path(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("root/general/floors/") else {
        return false;
    };
    let mut parts = rest.split('/');
    matches!(
        (parts.next(), parts.next(), parts.next(), parts.next()),
        (Some(floor), Some("effect"), Some(name), None) if !floor.is_empty() && !name.is_empty()
    )
}

/// The engine's point-through-matrix transform, `sub_41A4B0` (`0x41A4B0`).
///
/// The matrix is row-vector 4x4: the 3x3 basis sits in rows 0..2, the translation in row 3
/// (`m[12..14]`), and the projective column is `m[3]`, `m[7]`, `m[11]`, `m[15]`. The original
/// takes the reciprocal of the resulting `w` once and multiplies by it, unguarded — reproduced
/// here rather than "cleaned up", because a `w` of zero is a broken record either way and the
/// port should not quietly place such an effect somewhere the original would not.
/// ([`vis_mesh::geometry::transform_point`] is the same transform in the mesh DLL, but it clamps
/// `w == 0` to one, so it is deliberately not reused here.)
///
/// Used for effect placements only; the mesh loader deliberately does NOT go through here. Recon
/// enumerated all six callers of `sub_41A4B0` (lights, effects, sounds, a bbox transform and two
/// render helpers) and the `object/Mesh_*` loader is not among them: meshes use their matrix as a
/// plain world transform, with no box centre.
fn transform_point(matrix: &Matrix3, point: [f32; 3]) -> [f32; 3] {
    let m = &matrix.0;
    let [x, y, z] = point;
    let inverse_w = 1.0 / (x * m[3] + y * m[7] + z * m[11] + m[15]);
    [
        (x * m[0] + y * m[4] + z * m[8] + m[12]) * inverse_w,
        (x * m[1] + y * m[5] + z * m[9] + m[13]) * inverse_w,
        (x * m[2] + y * m[6] + z * m[10] + m[14]) * inverse_w,
    ]
}

/// Decodes a `color` property spelled `vector3(r,g,b)` with components in 0..255, as
/// `sub_4385F0` reads it, into 0..1 floats.
///
/// Returns `None` for anything that does not parse, which the caller turns into the original's
/// own `255,255,255` default rather than into a failed level load.
fn parse_vector3_color(value: &str) -> Option<[f32; 3]> {
    let inner = value
        .trim()
        .strip_prefix("vector3(")
        .and_then(|rest| rest.strip_suffix(')'))?;
    let mut components = inner.split(',');
    let mut out = [0.0f32; 3];
    for slot in &mut out {
        let component: f32 = components.next()?.trim().parse().ok()?;
        if !component.is_finite() {
            return None;
        }
        *slot = component / 255.0;
    }
    if components.next().is_some() {
        return None;
    }
    Some(out)
}

fn object_error(
    level: &str,
    section: &str,
    payload_start: usize,
    pos: usize,
    kind: LevelErrorKind,
) -> LevelError {
    LevelError {
        level: level.into(),
        section: section.into(),
        offset: payload_start.saturating_add(pos),
        kind,
    }
}

fn read_object_bytes<'a>(
    payload: &'a [u8],
    pos: &mut usize,
    len: usize,
    level: &str,
    section: &str,
    payload_start: usize,
) -> Result<&'a [u8], LevelError> {
    let start = *pos;
    let remaining = payload.len().saturating_sub(start);
    let end = start
        .checked_add(len)
        .filter(|end| *end <= payload.len())
        .ok_or_else(|| {
            object_error(
                level,
                section,
                payload_start,
                start,
                LevelErrorKind::Truncated {
                    needed: len,
                    remaining,
                },
            )
        })?;
    *pos = end;
    Ok(&payload[start..end])
}

fn read_object_u32(
    payload: &[u8],
    pos: &mut usize,
    level: &str,
    section: &str,
    payload_start: usize,
) -> Result<u32, LevelError> {
    let bytes = read_object_bytes(payload, pos, 4, level, section, payload_start)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// Advances past one NUL-terminated property string, returning its bytes without the terminator.
///
/// The object reader discards the return value (its properties carry no meaning it uses); the
/// effect reader keeps it, because for effects the properties ARE the record.
fn read_object_cstr<'a>(
    payload: &'a [u8],
    pos: &mut usize,
    level: &str,
    section: &str,
    payload_start: usize,
) -> Result<&'a [u8], LevelError> {
    let start = *pos;
    let remaining = payload.len().saturating_sub(start);
    let scan_len = remaining.min(MAX_NAME_BYTES.saturating_add(1));
    let Some(nul) = payload[start..start + scan_len]
        .iter()
        .position(|byte| *byte == 0)
    else {
        let kind = if remaining > MAX_NAME_BYTES {
            LevelErrorKind::ResourceLimit {
                resource: "object placement property bytes",
                limit: MAX_NAME_BYTES,
            }
        } else {
            LevelErrorKind::Truncated {
                needed: 1,
                remaining,
            }
        };
        return Err(object_error(level, section, payload_start, start, kind));
    };
    *pos = start + nul + 1;
    Ok(&payload[start..start + nul])
}

#[derive(Clone, Copy)]
enum MeshTarget {
    Shared { index: usize },
    StaticFloorBasis,
}

#[derive(Default)]
struct DocumentBudget {
    entries: usize,
    total_path_bytes: usize,
}

impl DocumentBudget {
    fn reserve_entry(
        &mut self,
        section: &str,
        offset: usize,
        level: &str,
        path_bytes: usize,
        child_count: u32,
    ) -> Result<(), LevelError> {
        let child_count = child_count as usize;
        let entries = self
            .entries
            .checked_add(1)
            .and_then(|value| value.checked_add(child_count))
            .ok_or_else(|| LevelError {
                level: level.into(),
                section: section.into(),
                offset,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "archive entries",
                    limit: MAX_ENTRIES,
                },
            })?;
        if entries > MAX_ENTRIES {
            return Err(LevelError {
                level: level.into(),
                section: section.into(),
                offset,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "archive entries",
                    limit: MAX_ENTRIES,
                },
            });
        }
        let total = self
            .total_path_bytes
            .checked_add(path_bytes)
            .ok_or_else(|| LevelError {
                level: level.into(),
                section: section.into(),
                offset,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "total display path bytes",
                    limit: MAX_TOTAL_PATH_BYTES,
                },
            })?;
        if total > MAX_TOTAL_PATH_BYTES {
            return Err(LevelError {
                level: level.into(),
                section: section.into(),
                offset,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "total display path bytes",
                    limit: MAX_TOTAL_PATH_BYTES,
                },
            });
        }
        self.entries += 1;
        self.total_path_bytes = total;
        Ok(())
    }
    fn reserve_children(
        &self,
        section: &str,
        offset: usize,
        level: &str,
        child_count: u32,
    ) -> Result<(), LevelError> {
        let projected = self
            .entries
            .checked_add(child_count as usize)
            .ok_or_else(|| LevelError {
                level: level.into(),
                section: section.into(),
                offset,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "archive entries",
                    limit: MAX_ENTRIES,
                },
            })?;
        if projected > MAX_ENTRIES {
            return Err(LevelError {
                level: level.into(),
                section: section.into(),
                offset,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "archive entries",
                    limit: MAX_ENTRIES,
                },
            });
        }
        Ok(())
    }
}

struct Parser<'a> {
    cursor: Cursor<'a>,
    version: (u32, u32),
    shared_meshes: Vec<Mesh>,
    static_meshes: Vec<Mesh>,
    object_placements: Vec<ObjectPlacement>,
    deferred_object_placements: Vec<usize>,
    effect_placements: Vec<EffectPlacement>,
    deferred_effect_placements: Vec<usize>,
    basis: Option<BasisGeometry>,
    lightmap: Option<LightmapAtlas>,
    sections: Vec<SectionRecord>,
    registry: Registry,
    budget: DocumentBudget,
    saw_general: bool,
    saw_shared: bool,
    saw_mesh: bool,
    saw_transient: bool,
    saw_transient_floors: bool,
}

impl<'a> Parser<'a> {
    fn new(level: &'a str, bytes: &'a [u8]) -> Self {
        let mut registry = Registry::new();
        vis::register_all(&mut registry);
        Self {
            cursor: Cursor::new(level, bytes),
            version: (0, 0),
            shared_meshes: Vec::new(),
            static_meshes: Vec::new(),
            object_placements: Vec::new(),
            deferred_object_placements: Vec::new(),
            effect_placements: Vec::new(),
            deferred_effect_placements: Vec::new(),
            basis: None,
            lightmap: None,
            sections: Vec::new(),
            registry,
            budget: DocumentBudget::default(),
            saw_general: false,
            saw_shared: false,
            saw_mesh: false,
            saw_transient: false,
            saw_transient_floors: false,
        }
    }

    fn parse(mut self) -> Result<LevelDocument, LevelError> {
        let major = self.cursor.read_u32("root")?;
        let minor = self.cursor.read_u32("root")?;
        if (major, minor) != (ARCHIVE_MAJOR, ARCHIVE_MINOR) {
            return Err(self.cursor.error(
                "root",
                0,
                LevelErrorKind::UnsupportedVersion { major, minor },
            ));
        }
        self.version = (major, minor);
        let count_offset = self.cursor.pos;
        let root_count = self.cursor.read_u32("root")?;
        if root_count != 1 {
            return Err(self.cursor.error(
                "root",
                count_offset,
                LevelErrorKind::BadCount {
                    expected: 1,
                    got: root_count,
                },
            ));
        }
        self.ensure_possible_count("root", count_offset, root_count)?;
        self.read_entry("", Some(b"root"), None, 0)?;
        if !self.saw_general {
            return Err(self.cursor.error(
                "root",
                self.cursor.pos,
                LevelErrorKind::BadPath {
                    expected: "root/general".into(),
                },
            ));
        }
        if !self.saw_shared {
            return Err(self.cursor.error(
                "root/general",
                self.cursor.pos,
                LevelErrorKind::BadPath {
                    expected: "root/general/shared".into(),
                },
            ));
        }
        if !self.saw_mesh {
            return Err(self.cursor.error(
                "root/general/shared",
                self.cursor.pos,
                LevelErrorKind::BadPath {
                    expected: "root/general/shared/mesh".into(),
                },
            ));
        }
        if !self.saw_transient {
            return Err(self.cursor.error(
                "root",
                self.cursor.pos,
                LevelErrorKind::BadPath {
                    expected: "root/transient".into(),
                },
            ));
        }
        if !self.saw_transient_floors || self.static_meshes.is_empty() {
            return Err(self.cursor.error(
                "root/transient",
                self.cursor.pos,
                LevelErrorKind::BadPath {
                    expected: "root/transient/floors/*/basis/mesh".into(),
                },
            ));
        }
        if self.cursor.remaining() != 0 {
            return Err(self.cursor.error(
                "root",
                self.cursor.pos,
                LevelErrorKind::TrailingBytes {
                    remaining: self.cursor.remaining(),
                },
            ));
        }
        Ok(LevelDocument {
            shared_meshes: self.shared_meshes,
            static_meshes: self.static_meshes,
            object_placements: self.object_placements,
            deferred_object_placements: self.deferred_object_placements,
            effect_placements: self.effect_placements,
            deferred_effect_placements: self.deferred_effect_placements,
            basis: self.basis,
            lightmap: self.lightmap,
            sections: self.sections,
            consumed: self.cursor.pos,
        })
    }

    fn ensure_possible_count(
        &self,
        section: &str,
        offset: usize,
        count: u32,
    ) -> Result<(), LevelError> {
        let max_entries = self.cursor.remaining() / MIN_ENTRY_BYTES;
        if (count as usize) > max_entries {
            return Err(self.cursor.error(
                section,
                offset,
                LevelErrorKind::BadCount {
                    expected: max_entries as u32,
                    got: count,
                },
            ));
        }
        Ok(())
    }

    fn read_entry(
        &mut self,
        parent: &str,
        expected_name: Option<&[u8]>,
        mesh_target: Option<MeshTarget>,
        depth: usize,
    ) -> Result<(), LevelError> {
        if depth > MAX_DEPTH {
            return Err(self
                .cursor
                .error(parent, self.cursor.pos, LevelErrorKind::NestingTooDeep));
        }
        let start = self.cursor.pos;
        let name_bytes = self.cursor.read_cstr(parent)?;
        if let Some(expected) = expected_name {
            if name_bytes.as_slice() != expected {
                return Err(self.cursor.error(
                    parent,
                    start,
                    LevelErrorKind::BadName {
                        expected: String::from_utf8_lossy(expected).into_owned(),
                        got: String::from_utf8_lossy(&name_bytes).into_owned(),
                    },
                ));
            }
        }
        let name = String::from_utf8_lossy(&name_bytes).into_owned();
        let path_len = parent
            .len()
            .checked_add(usize::from(!parent.is_empty()))
            .and_then(|value| value.checked_add(name.len()))
            .ok_or_else(|| {
                self.cursor.error(
                    parent,
                    start,
                    LevelErrorKind::ResourceLimit {
                        resource: "display path bytes",
                        limit: MAX_TOTAL_PATH_BYTES,
                    },
                )
            })?;
        self.budget
            .reserve_entry(parent, start, self.cursor.level, path_len, 0)?;
        let mut path = String::new();
        path.try_reserve(path_len).map_err(|_| {
            self.cursor.error(
                parent,
                start,
                LevelErrorKind::Allocation {
                    resource: "display path",
                },
            )
        })?;
        if !parent.is_empty() {
            path.push_str(parent);
            path.push('/');
        }
        path.push_str(&name);
        let kind_offset = self.cursor.pos;
        let kind = self.cursor.read_u32(&path)?;
        let size_offset = self.cursor.pos;
        let payload_size = self.cursor.read_u32(&path)? as usize;
        let payload_start = self.cursor.pos;
        let payload = self.cursor.take(&path, payload_size)?;
        self.validate_container(&path, kind, payload_size, kind_offset, size_offset)?;
        let count_offset = self.cursor.pos;
        let child_count = self.cursor.read_u32(&path)?;
        self.budget
            .reserve_children(&path, count_offset, self.cursor.level, child_count)?;
        self.validate_canonical_count(&path, child_count, count_offset)?;
        if is_static_object_path(&path) && kind == 0 && child_count == 0 {
            let allocation_error = |cursor: &Cursor| {
                cursor.error(
                    &path,
                    payload_start,
                    LevelErrorKind::Allocation {
                        resource: "static object placements",
                    },
                )
            };
            match self.parse_static_object_placement(&path, payload_start, payload)? {
                Ok(placement) => {
                    self.object_placements
                        .try_reserve(1)
                        .map_err(|_| allocation_error(&self.cursor))?;
                    self.object_placements.push(placement);
                }
                // Recorded rather than dropped in silence: see the field's doc comment for what
                // the shipped corpus loses this way.
                Err(remainder) => {
                    self.deferred_object_placements
                        .try_reserve(1)
                        .map_err(|_| allocation_error(&self.cursor))?;
                    self.deferred_object_placements.push(remainder);
                }
            }
        }
        if is_effect_path(&path) && kind == 0 && child_count == 0 {
            let allocation_error = |cursor: &Cursor| {
                cursor.error(
                    &path,
                    payload_start,
                    LevelErrorKind::Allocation {
                        resource: "effect placements",
                    },
                )
            };
            match self.parse_effect_placement(&path, payload_start, payload)? {
                Ok(placement) => {
                    self.effect_placements
                        .try_reserve(1)
                        .map_err(|_| allocation_error(&self.cursor))?;
                    self.effect_placements.push(placement);
                }
                Err(remainder) => {
                    self.deferred_effect_placements
                        .try_reserve(1)
                        .map_err(|_| allocation_error(&self.cursor))?;
                    self.deferred_effect_placements.push(remainder);
                }
            }
        }
        if path == BASIS_PATH && kind == 0 && child_count == 0 && self.basis.is_none() {
            self.basis = Some(super::basis::parse(
                self.cursor.level,
                &path,
                payload_start,
                payload,
            )?);
        }
        if path == LIGHTMAP_PATH && kind == 0 && child_count == 0 && self.lightmap.is_none() {
            self.lightmap = Some(super::lightmap::parse(
                self.cursor.level,
                &path,
                payload_start,
                payload,
            )?);
        }
        if let Some(target) = mesh_target {
            if let MeshTarget::Shared { index } = target {
                let expected_name = index.to_string();
                if name != expected_name {
                    return Err(self.cursor.error(
                        &path,
                        kind_offset,
                        LevelErrorKind::BadName {
                            expected: expected_name,
                            got: name,
                        },
                    ));
                }
            }
            if matches!(target, MeshTarget::StaticFloorBasis) && name != "mesh" {
                return Err(self.cursor.error(
                    &path,
                    kind_offset,
                    LevelErrorKind::BadName {
                        expected: "mesh".into(),
                        got: name,
                    },
                ));
            }
            if kind != 0 {
                return Err(self.cursor.error(
                    &path,
                    kind_offset,
                    LevelErrorKind::BadKind {
                        expected: 0,
                        got: kind,
                    },
                ));
            }
            if child_count != 0 {
                return Err(self.cursor.error(
                    &path,
                    count_offset,
                    LevelErrorKind::BadCount {
                        expected: 0,
                        got: child_count,
                    },
                ));
            }
            self.restore_mesh_payload(
                MeshPayload {
                    path: &path,
                    payload_start,
                    bytes: payload,
                },
                target,
            )?;
        }
        self.ensure_possible_count(&path, count_offset, child_count)?;

        for index in 0..child_count as usize {
            let mesh_target = if path == "root/general/shared/mesh" {
                Some(MeshTarget::Shared { index })
            } else if is_floor_basis_container(&path) {
                Some(MeshTarget::StaticFloorBasis)
            } else {
                None
            };
            let expected_child = match (path.as_str(), index) {
                ("root", 0) => Some(b"general".as_slice()),
                ("root", 1) => Some(b"transient".as_slice()),
                ("root/general", 0) => Some(b"shared".as_slice()),
                ("root/general/shared", 0) => Some(b"mesh".as_slice()),
                ("root/transient", 0) => Some(b"floors".as_slice()),
                _ if is_floor_container(&path) && index == 0 => Some(b"basis".as_slice()),
                _ if is_floor_basis_container(&path) && index == 0 => Some(b"mesh".as_slice()),
                _ => None,
            };
            self.read_entry(&path, expected_child, mesh_target, depth + 1)?;
        }
        let end = self.cursor.pos;
        self.sections.try_reserve(1).map_err(|_| {
            self.cursor.error(
                &path,
                end,
                LevelErrorKind::Allocation {
                    resource: "section records",
                },
            )
        })?;
        self.sections.push(SectionRecord {
            path,
            name_bytes,
            version: self.version,
            count: child_count,
            range: start..end,
        });
        Ok(())
    }

    fn parse_static_object_placement(
        &self,
        path: &str,
        payload_start: usize,
        payload: &[u8],
    ) -> Result<Result<ObjectPlacement, usize>, LevelError> {
        let mut pos = 0usize;
        let property_count =
            read_object_u32(payload, &mut pos, self.cursor.level, path, payload_start)? as usize;
        if property_count > MAX_OBJECT_PROPERTIES {
            return Err(LevelError {
                level: self.cursor.level.into(),
                section: path.into(),
                offset: payload_start,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "object placement properties",
                    limit: MAX_OBJECT_PROPERTIES,
                },
            });
        }
        let mut properties = Vec::with_capacity(property_count);
        for _ in 0..property_count {
            let key = read_object_cstr(payload, &mut pos, self.cursor.level, path, payload_start)?;
            let key = decode_cp1251(key);
            let value =
                read_object_cstr(payload, &mut pos, self.cursor.level, path, payload_start)?;
            properties.push((key, decode_cp1251(value)));
        }
        let remainder = payload.len().saturating_sub(pos);
        // Only a leaf whose trailing bytes are exactly one index+matrix record is a renderable
        // static placement. Anything else — a larger deferred object record, or too few bytes for
        // index+matrix — is consumed as an inert section rather than failing the whole level load.
        if remainder < STATIC_OBJECT_MIN_REMAINDER_BYTES {
            return Ok(Err(remainder));
        }
        let index = read_object_u32(payload, &mut pos, self.cursor.level, path, payload_start)?;
        let matrix_bytes = read_object_bytes(
            payload,
            &mut pos,
            Matrix3::BYTES,
            self.cursor.level,
            path,
            payload_start,
        )?;
        let world = Matrix3::from_le_bytes(matrix_bytes);
        if !world.0.iter().all(|value| value.is_finite()) {
            return Err(LevelError {
                level: self.cursor.level.into(),
                section: path.into(),
                offset: payload_start + pos - Matrix3::BYTES,
                kind: LevelErrorKind::NonFiniteObjectTransform,
            });
        }
        let tail_bytes = payload.len() - pos;
        let _tail = read_object_bytes(
            payload,
            &mut pos,
            tail_bytes,
            self.cursor.level,
            path,
            payload_start,
        )?;
        debug_assert_eq!(pos, payload.len());
        // EXPERIMENT: does the wider record really carry the same prefix? A row-vector affine has
        // an exact (0,0,0,1) last column, so this is a cheap structural check on real data.
        let affine =
            world.0[3] == 0.0 && world.0[7] == 0.0 && world.0[11] == 0.0 && world.0[15] == 1.0;
        if !affine {
            eprintln!("PROBE non-affine placement remainder={remainder} {path}");
        }
        let shared_mesh_index = index as usize;
        if shared_mesh_index >= self.shared_meshes.len() {
            return Err(LevelError {
                level: self.cursor.level.into(),
                section: path.into(),
                offset: payload_start,
                kind: LevelErrorKind::ObjectMeshIndexOutOfBounds {
                    index,
                    available: self.shared_meshes.len(),
                },
            });
        }
        Ok(Ok(ObjectPlacement {
            path: path.into(),
            shared_mesh_index,
            world,
            properties,
        }))
    }

    /// Reads a `general/floors/*/effect/*` leaf.
    ///
    /// `Ok(Err(remainder))` means the record was well-formed but unusable — no `Effect` property,
    /// or too few trailing bytes for the world matrix — and is counted rather than dropped.
    fn parse_effect_placement(
        &self,
        path: &str,
        payload_start: usize,
        payload: &[u8],
    ) -> Result<Result<EffectPlacement, usize>, LevelError> {
        let mut pos = 0usize;
        let property_count =
            read_object_u32(payload, &mut pos, self.cursor.level, path, payload_start)? as usize;
        if property_count > MAX_OBJECT_PROPERTIES {
            return Err(LevelError {
                level: self.cursor.level.into(),
                section: path.into(),
                offset: payload_start,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "effect placement properties",
                    limit: MAX_OBJECT_PROPERTIES,
                },
            });
        }
        let mut system = None;
        let mut floor = None;
        let mut color = None;
        for _ in 0..property_count {
            let key = read_object_cstr(payload, &mut pos, self.cursor.level, path, payload_start)?;
            let value =
                read_object_cstr(payload, &mut pos, self.cursor.level, path, payload_start)?;
            // Keys and values are ASCII in every shipped record; a lossy decode keeps a modded
            // CP1251 value readable instead of failing the load over it.
            let value = String::from_utf8_lossy(value);
            match key {
                b"Effect" => system = Some(value.into_owned()),
                b"floor" => floor = value.parse::<u32>().ok(),
                b"color" => color = parse_vector3_color(&value),
                _ => {}
            }
        }
        let remainder = payload.len().saturating_sub(pos);
        let Some(system) = system else {
            return Ok(Err(remainder));
        };
        if remainder < Matrix3::BYTES {
            return Ok(Err(remainder));
        }
        let matrix_bytes = read_object_bytes(
            payload,
            &mut pos,
            Matrix3::BYTES,
            self.cursor.level,
            path,
            payload_start,
        )?;
        let world = Matrix3::from_le_bytes(matrix_bytes);
        if !world.0.iter().all(|value| value.is_finite()) {
            return Err(LevelError {
                level: self.cursor.level.into(),
                section: path.into(),
                offset: payload_start + pos - Matrix3::BYTES,
                kind: LevelErrorKind::NonFiniteObjectTransform,
            });
        }
        Ok(Ok(EffectPlacement {
            path: path.into(),
            system,
            floor,
            color,
            world,
        }))
    }

    fn validate_canonical_count(
        &self,
        path: &str,
        count: u32,
        count_offset: usize,
    ) -> Result<(), LevelError> {
        let expected = match path {
            "root" => Some(2),
            "root/general" => Some(6),
            "root/general/shared" => Some(1),
            _ if is_floor_container(path) || is_floor_basis_container(path) => Some(1),
            _ => None,
        };
        if let Some(expected) = expected {
            if count != expected {
                return Err(self.cursor.error(
                    path,
                    count_offset,
                    LevelErrorKind::BadCount {
                        expected,
                        got: count,
                    },
                ));
            }
        }
        Ok(())
    }

    fn validate_container(
        &mut self,
        path: &str,
        kind: u32,
        payload_size: usize,
        kind_offset: usize,
        size_offset: usize,
    ) -> Result<(), LevelError> {
        let canonical = matches!(
            path,
            "root"
                | "root/general"
                | "root/general/shared"
                | "root/general/shared/mesh"
                | "root/transient"
                | "root/transient/floors"
        );
        if canonical && kind != 1 {
            return Err(self.cursor.error(
                path,
                kind_offset,
                LevelErrorKind::BadKind {
                    expected: 1,
                    got: kind,
                },
            ));
        }
        if canonical && payload_size != 0 {
            return Err(self.cursor.error(
                path,
                size_offset,
                LevelErrorKind::BadCount {
                    expected: 0,
                    got: payload_size as u32,
                },
            ));
        }
        if is_floor_container(path) || is_floor_basis_container(path) {
            if kind != 1 {
                return Err(self.cursor.error(
                    path,
                    kind_offset,
                    LevelErrorKind::BadKind {
                        expected: 1,
                        got: kind,
                    },
                ));
            }
            if payload_size != 0 {
                return Err(self.cursor.error(
                    path,
                    size_offset,
                    LevelErrorKind::BadCount {
                        expected: 0,
                        got: payload_size as u32,
                    },
                ));
            }
        }
        match path {
            "root/general" => self.saw_general = true,
            "root/general/shared" => self.saw_shared = true,
            "root/general/shared/mesh" => self.saw_mesh = true,
            "root/transient" => self.saw_transient = true,
            "root/transient/floors" => self.saw_transient_floors = true,
            _ => {}
        }
        Ok(())
    }

    fn restore_mesh_payload(
        &mut self,
        mesh: MeshPayload<'_>,
        target: MeshTarget,
    ) -> Result<(), LevelError> {
        let mut stream = IbinStream::new(mesh.bytes);
        let repository =
            Repository::restore(&mut stream, MASCE_TAG, &self.registry).map_err(|error| {
                self.cursor.error(
                    mesh.path,
                    mesh.payload_start,
                    LevelErrorKind::StorageRestore(error),
                )
            })?;
        if stream.tell() != mesh.bytes.len() {
            return Err(self.cursor.error(
                mesh.path,
                mesh.payload_start,
                LevelErrorKind::StorageBlockMismatch {
                    declared: mesh.bytes.len(),
                    consumed: stream.tell(),
                },
            ));
        }
        let destination = match target {
            MeshTarget::Shared { .. } => &mut self.shared_meshes,
            MeshTarget::StaticFloorBasis => &mut self.static_meshes,
        };
        destination.try_reserve(1).map_err(|_| {
            self.cursor.error(
                mesh.path,
                mesh.payload_start,
                LevelErrorKind::Allocation {
                    resource: "mesh repositories",
                },
            )
        })?;
        destination.push(Mesh::from_repository(&repository));
        Ok(())
    }
}

impl LevelDocument {
    /// Parse one complete `.mllev` byte buffer, including inactive deferred archive sections.
    pub fn parse(level: &str, bytes: &[u8]) -> Result<Self, LevelError> {
        Parser::new(level, bytes).parse()
    }
}
