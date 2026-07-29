//! Reader for `root/general/basis/dat` — the level's primary render geometry.
//!
//! Load step 7 consumes this section with `sub_418890`; it is what the original renders the world
//! from, and it is the only place a second (lightmap) UV set exists. The `MASCEV04`
//! `transient/floors/*/basis/mesh` repositories that M2 rendered carry exactly one `TexCoord2` per
//! `[Vis.Shape]` across the whole shipped corpus, so they cannot supply a lightmap UV.
//!
//! Layout and corpus evidence: `crates/kdgame/recon/LEVEL-FORMAT.md`; raw dumps
//! `recon/raw/sub_418890.c`, `sub_40EF70.c`, `sub_418330.c`, `sub_4182C0.c`, `sub_419C30.c`,
//! `sub_40C280.c`, `sub_40CBF0.c`.
//!
//! The one layout subtlety worth restating: `sub_419C30` resizes a vector of **24-byte** face
//! elements, but `sub_4182C0` reads only **5 dwords (20 bytes)** per face off the stream and sets
//! the sixth in-memory dword to `-1`. The on-disk stride is therefore 20, not 24.

use super::document::{LevelError, LevelErrorKind};

/// Bytes per on-disk face record (5 dwords; the sixth in-memory dword is a runtime `-1`).
const FACE_BYTES: usize = 20;
/// Bytes per vertex record, read field-by-field by `sub_40EF70` as `12 + 12 + 4 + 8 + 8`.
const VERTEX_BYTES: usize = 44;
/// Names in the shipped corpus top out at 82 per map; 64 Ki leaves room for mods without letting a
/// hostile count drive an unbounded reservation before the payload-bounds check.
const MAX_NAMES: usize = 64 * 1024;
/// Corpus maximum material name is short; matches the outer archive's own name budget.
const MAX_NAME_BYTES: usize = 4 * 1024;

/// One vertex of the level render geometry (44 bytes on disk).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BasisVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// Packed color / scalar at `+24`; carried verbatim, not interpreted in M2.1.
    pub color: u32,
    /// `UV0` — the base texture UV. Tiles far outside `[0,1]` in the shipped corpus.
    pub uv: [f32; 2],
    /// `UV1` — the lightmap UV. Bounded to the atlas in the shipped corpus.
    pub lightmap_uv: [f32; 2],
}

/// One triangle (20 bytes on disk).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BasisFace {
    pub indices: [u32; 3],
    /// The face's floor index (M2.4 recon, `crates/kdgame/recon/ROOFS-AND-FLOORS.md`). Real range
    /// is `{1, 2}` across the whole shipped corpus (never `0`): every map's `root/general/floors`
    /// container has exactly two named children, `floor1`/`floor2`, and this field is how
    /// `general/basis` faces are tagged to one of them -- `2` sits a storey above `1` on every
    /// map. The original's `sub_41DB40` (called at `ld_loadlevelend`) reads it directly:
    /// `if (face[+12] > 1) flags |= 4`, marking the upper-floor subset the "roof" HUD toggle hides.
    pub flags: u32,
    /// Index into [`BasisGeometry::names`]. `max` equals `names.len() - 1` on every shipped map.
    pub material: u32,
}

/// The decoded `general/basis` section.
#[derive(Debug, Clone, PartialEq)]
pub struct BasisGeometry {
    /// `{major, minor}` when the payload opens with the explicit `-1` version marker, else `(0, 0)`.
    /// Every shipped map is `(0, 0)`.
    pub version: (u32, u32),
    /// Material/shader names; faces index into this table.
    pub names: Vec<String>,
    pub faces: Vec<BasisFace>,
    pub vertices: Vec<BasisVertex>,
    /// AABB derived the way `sub_418890` does when `major <= 1`: expand over every face's three
    /// vertices (`sub_40CBF0`). Both corners are zero when there are no faces.
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    /// Size of the trailing `load_helper` octree, which nothing rendered needs. Recorded, not parsed.
    pub trailer_bytes: usize,
    /// Vertices whose base UV had a non-finite component and was zeroed. Zero on every shipped map.
    pub sanitized_uvs: usize,
    /// Vertices whose lightmap UV had a non-finite component and was zeroed.  **Non-zero on 26 of
    /// the 32 shipped maps** (3 to 354 components per map, out of tens of thousands), so this is
    /// normal shipped data, not corruption: those vertices simply carry no lightmap assignment.
    /// The original never validates these fields, so refusing the level would make the port
    /// strictly weaker than the engine; zeroing keeps NaN out of the vertex buffer instead.
    pub sanitized_lightmap_uvs: usize,
}

impl BasisGeometry {
    /// The material/shader name a face binds to.
    #[must_use]
    pub fn material_name(&self, face: &BasisFace) -> Option<&str> {
        self.names.get(face.material as usize).map(String::as_str)
    }
}

/// Payload-local cursor that reports offsets in outer-document coordinates.
struct Reader<'a> {
    payload: &'a [u8],
    pos: usize,
    level: &'a str,
    section: &'a str,
    payload_start: usize,
}

impl<'a> Reader<'a> {
    fn error(&self, kind: LevelErrorKind) -> LevelError {
        LevelError {
            level: self.level.to_string(),
            section: self.section.to_string(),
            offset: self.payload_start.saturating_add(self.pos),
            kind,
        }
    }
    fn remaining(&self) -> usize {
        self.payload.len().saturating_sub(self.pos)
    }
    fn take(&mut self, len: usize) -> Result<&'a [u8], LevelError> {
        let end = self
            .pos
            .checked_add(len)
            .filter(|end| *end <= self.payload.len())
            .ok_or_else(|| {
                self.error(LevelErrorKind::Truncated {
                    needed: len,
                    remaining: self.remaining(),
                })
            })?;
        let start = self.pos;
        self.pos = end;
        Ok(&self.payload[start..end])
    }
    fn u32(&mut self) -> Result<u32, LevelError> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
    fn cstr(&mut self) -> Result<String, LevelError> {
        let start = self.pos;
        let remaining = self.remaining();
        let scan = remaining.min(MAX_NAME_BYTES.saturating_add(1));
        let Some(nul) = self.payload[start..start + scan]
            .iter()
            .position(|byte| *byte == 0)
        else {
            let kind = if remaining > MAX_NAME_BYTES {
                LevelErrorKind::ResourceLimit {
                    resource: "basis material name bytes",
                    limit: MAX_NAME_BYTES,
                }
            } else {
                LevelErrorKind::Truncated {
                    needed: 1,
                    remaining,
                }
            };
            return Err(self.error(kind));
        };
        self.pos = start + nul + 1;
        Ok(String::from_utf8_lossy(&self.payload[start..start + nul]).into_owned())
    }
    /// Reject a declared element count that cannot fit in the payload BEFORE reserving for it, so a
    /// hostile count is a `Truncated` error rather than a multi-gigabyte allocation.
    fn checked_count(&self, count: u32, stride: usize) -> Result<usize, LevelError> {
        let count = count as usize;
        let needed = count.checked_mul(stride).ok_or_else(|| {
            self.error(LevelErrorKind::Truncated {
                needed: usize::MAX,
                remaining: self.remaining(),
            })
        })?;
        if needed > self.remaining() {
            return Err(self.error(LevelErrorKind::Truncated {
                needed,
                remaining: self.remaining(),
            }));
        }
        Ok(count)
    }
    fn reserve<T>(
        &self,
        target: &mut Vec<T>,
        n: usize,
        resource: &'static str,
    ) -> Result<(), LevelError> {
        target
            .try_reserve(n)
            .map_err(|_| self.error(LevelErrorKind::Allocation { resource }))
    }
    fn f32s<const N: usize>(&mut self) -> Result<[f32; N], LevelError> {
        let bytes = self.take(4 * N)?;
        let mut out = [0.0f32; N];
        for (index, value) in out.iter_mut().enumerate() {
            let at = index * 4;
            *value = f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        }
        Ok(out)
    }
}

/// Decode a `root/general/basis/dat` payload.
///
/// # Errors
/// Returns a structured [`LevelError`] — never panics — for a truncated payload, a count that
/// overruns it, a face index outside the vertex table (which `sub_418890` throws `out_of_range`
/// on), a face material outside the name table, or a non-finite vertex position.
pub fn parse(
    level: &str,
    section: &str,
    payload_start: usize,
    payload: &[u8],
) -> Result<BasisGeometry, LevelError> {
    let mut reader = Reader {
        payload,
        pos: 0,
        level,
        section,
        payload_start,
    };

    // Field 1: `i32 v`. `-1` introduces an explicit {major, minor}; otherwise `v` IS the name count
    // and the version is implicitly 0.0 (every shipped map takes this branch).
    let first = reader.u32()? as i32;
    let (version, name_count) = if first == -1 {
        let major = reader.u32()?;
        let minor = reader.u32()?;
        ((major, minor), reader.u32()?)
    } else {
        ((0, 0), first as u32)
    };

    // Field 2: the material/shader name table. `sub_40C280` resizes to `name_count`, then
    // `sub_418330` reads one NUL-terminated string per slot.
    if name_count as usize > MAX_NAMES {
        return Err(reader.error(LevelErrorKind::ResourceLimit {
            resource: "basis material names",
            limit: MAX_NAMES,
        }));
    }
    // Each name costs at least its NUL, so the count cannot exceed the bytes left.
    let name_count = reader.checked_count(name_count, 1)?;
    let mut names: Vec<String> = Vec::new();
    reader.reserve(&mut names, name_count, "basis material names")?;
    for _ in 0..name_count {
        names.push(reader.cstr()?);
    }

    // Fields 3-4: the face table, 20 bytes on disk per record.
    let declared_faces = reader.u32()?;
    let face_count = reader.checked_count(declared_faces, FACE_BYTES)?;
    let mut faces: Vec<BasisFace> = Vec::new();
    reader.reserve(&mut faces, face_count, "basis faces")?;
    for _ in 0..face_count {
        let indices = [reader.u32()?, reader.u32()?, reader.u32()?];
        let flags = reader.u32()?;
        let material = reader.u32()?;
        faces.push(BasisFace {
            indices,
            flags,
            material,
        });
    }

    // Fields 5-6: the vertex table, 44 bytes per record (`sub_40EF70`).
    let declared_vertices = reader.u32()?;
    let vertex_count = reader.checked_count(declared_vertices, VERTEX_BYTES)?;
    let mut vertices: Vec<BasisVertex> = Vec::new();
    reader.reserve(&mut vertices, vertex_count, "basis vertices")?;
    let mut sanitized_uvs = 0usize;
    let mut sanitized_lightmap_uvs = 0usize;
    for _ in 0..vertex_count {
        let position: [f32; 3] = reader.f32s()?;
        let normal: [f32; 3] = reader.f32s()?;
        let color = reader.u32()?;
        let mut uv: [f32; 2] = reader.f32s()?;
        let mut lightmap_uv: [f32; 2] = reader.f32s()?;
        // A non-finite POSITION would poison the derived AABB and the vertex buffer, and no shipped
        // map has one, so it stays a hard error.  Non-finite UVs are a different matter: they occur
        // in real shipped lightmap UVs (see `sanitized_lightmap_uvs`), so they are zeroed rather
        // than rejected.
        if !position.iter().all(|value| value.is_finite()) {
            return Err(reader.error(LevelErrorKind::NonFiniteBasisVertex));
        }
        if !uv.iter().all(|value| value.is_finite()) {
            uv = [0.0, 0.0];
            sanitized_uvs += 1;
        }
        if !lightmap_uv.iter().all(|value| value.is_finite()) {
            lightmap_uv = [0.0, 0.0];
            sanitized_lightmap_uvs += 1;
        }
        vertices.push(BasisVertex {
            position,
            normal,
            color,
            uv,
            lightmap_uv,
        });
    }

    // Field 7: the `load_helper` octree. Recorded, not parsed — nothing rendered needs it.
    let trailer_bytes = reader.remaining();

    // Validate the cross-references the original relies on. `sub_418890` throws `out_of_range` on
    // a face index past the vertex table; the material index is not checked there, but the port
    // indexes `names` with it, and the corpus shows it is always in range.
    for face in &faces {
        for index in face.indices {
            if index as usize >= vertices.len() {
                return Err(reader.error(LevelErrorKind::BasisIndexOutOfBounds {
                    index,
                    available: vertices.len(),
                }));
            }
        }
        if face.material as usize >= names.len() {
            return Err(reader.error(LevelErrorKind::BasisMaterialOutOfBounds {
                index: face.material,
                available: names.len(),
            }));
        }
    }

    // Bounds exactly as `sub_418890` derives them for `major <= 1`: expand over each face's three
    // vertices. Vertices no face references do not contribute.
    let mut bounds_min = [0.0f32; 3];
    let mut bounds_max = [0.0f32; 3];
    let mut seen = false;
    for face in &faces {
        for index in face.indices {
            let position = vertices[index as usize].position;
            if !seen {
                bounds_min = position;
                bounds_max = position;
                seen = true;
                continue;
            }
            for axis in 0..3 {
                bounds_min[axis] = bounds_min[axis].min(position[axis]);
                bounds_max[axis] = bounds_max[axis].max(position[axis]);
            }
        }
    }

    Ok(BasisGeometry {
        version,
        names,
        faces,
        vertices,
        bounds_min,
        bounds_max,
        trailer_bytes,
        sanitized_uvs,
        sanitized_lightmap_uvs,
    })
}
