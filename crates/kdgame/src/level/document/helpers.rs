//! Чтение полей документа: курсор, пути контейнеров, векторы, ключевая анимация, ошибки объектов.

use super::*;

pub(super) struct Cursor<'a> {
    pub(super) bytes: &'a [u8],
    pub(super) pos: usize,
    pub(super) level: &'a str,
}

impl<'a> Cursor<'a> {
    pub(super) fn new(level: &'a str, bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            pos: 0,
            level,
        }
    }
    pub(super) fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }
    pub(super) fn error(&self, section: &str, offset: usize, kind: LevelErrorKind) -> LevelError {
        LevelError {
            level: self.level.to_string(),
            section: section.to_string(),
            offset,
            kind,
        }
    }
    pub(super) fn take(&mut self, section: &str, len: usize) -> Result<&'a [u8], LevelError> {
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
    pub(super) fn read_u32(&mut self, section: &str) -> Result<u32, LevelError> {
        let bytes = self.take(section, 4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
    pub(super) fn read_cstr(&mut self, section: &str) -> Result<Vec<u8>, LevelError> {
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

pub(super) struct MeshPayload<'a> {
    pub(super) path: &'a str,
    pub(super) payload_start: usize,
    pub(super) bytes: &'a [u8],
}

pub(super) fn is_floor_container(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("root/transient/floors/") else {
        return false;
    };
    !rest.is_empty() && !rest.contains('/')
}

pub(super) fn is_floor_basis_container(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("root/transient/floors/") else {
        return false;
    };
    let Some((floor, suffix)) = rest.split_once('/') else {
        return false;
    };
    !floor.is_empty() && suffix == "basis"
}

pub(super) fn is_static_object_path(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("root/general/floors/") else {
        return false;
    };
    let mut parts = rest.split('/');
    matches!(
        (parts.next(), parts.next(), parts.next(), parts.next()),
        (Some(floor), Some("object"), Some(name), None) if !floor.is_empty() && !name.is_empty()
    )
}

/// Узел источника звука: `root/general/floors/<этаж>/sound/<имя>`. Брат [`is_effect_path`] —
/// `[ПСК 0x41FED0]` ищет в дереве узел `general` -> `floors`, затем у каждого этажа `sound`.
pub(super) fn is_sound_path(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("root/general/floors/") else {
        return false;
    };
    let mut parts = rest.split('/');
    matches!(
        (parts.next(), parts.next(), parts.next(), parts.next()),
        (Some(floor), Some("sound"), Some(name), None) if !floor.is_empty() && !name.is_empty()
    )
}

pub(super) fn is_effect_path(path: &str) -> bool {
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
pub(super) fn transform_point(matrix: &Matrix3, point: [f32; 3]) -> [f32; 3] {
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
pub(super) fn parse_vector3_color(value: &str) -> Option<[f32; 3]> {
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

pub(super) fn object_error(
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

pub(super) fn read_object_bytes<'a>(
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

pub(super) fn read_object_u32(
    payload: &[u8],
    pos: &mut usize,
    level: &str,
    section: &str,
    payload_start: usize,
) -> Result<u32, LevelError> {
    let bytes = read_object_bytes(payload, pos, 4, level, section, payload_start)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// Инлайновая `KeyAnimation` записи объекта — ПОЛНЫЕ дорожки ключей.
/// Формат снят с шипнутых `.mllev` ([ДАН], прибавка 2026-09-05 в
/// `docs/audit/recon-door-animation.md`); СНАЧАЛА идёт дорожка перемещения, у каждой
/// дорожки свой счётчик:
///
/// ```text
/// u32 nTrans;   nTrans × { f32 t; f32 x, y, z; }      // TransKey, 16 байт
/// u32 nAngles;  nAngles × { f32 t; f32 w, x, y, z; }  // AngleKey,  20 байт
/// ```
///
/// (`sub_426800` ctor `DynObject`: вектор TransKey по 2172/2176, AngleKey по 2184/2188 —
/// те же векторы, которые читают `sub_426BD0`/`sub_427EE0`.) Значения `t` вне диапазона
/// конечных чисел — порча данных, ошибка.
pub(super) fn parse_key_animation(
    payload: &[u8],
    pos: &mut usize,
    level: &str,
    section: &str,
    payload_start: usize,
) -> Result<crate::level::keyanim::KeyTracks, LevelError> {
    use crate::level::keyanim::{AngleKey, KeyTracks, TransKey};
    // Самый слабый корректный расклад — два нулевых счётчика (8 байт); меньший хвост
    // значит, что перед нами не KeyAnimation, и разбирать нечего.
    let mut tracks = KeyTracks::default();
    if payload.len().saturating_sub(*pos) < 8 {
        return Ok(tracks);
    }
    let read_key = |pos: &mut usize, len: usize| -> Result<Vec<f32>, LevelError> {
        let bytes = read_object_bytes(payload, pos, len, level, section, payload_start)?;
        let mut values = [0.0_f32; 5];
        for (slot, chunk) in values.iter_mut().zip(bytes.chunks_exact(4)) {
            *slot = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        if !values[0].is_finite() {
            return Err(LevelError {
                level: level.into(),
                section: section.into(),
                offset: payload_start,
                kind: LevelErrorKind::NonFiniteObjectTransform,
            });
        }
        Ok(values[..len / 4].to_vec())
    };
    let read_track = |pos: &mut usize, key_len: usize| -> Result<Vec<Vec<f32>>, LevelError> {
        let count = read_object_u32(payload, pos, level, section, payload_start)?;
        // Счётчик обязан помещаться в остаток записи: инлайновая дорожка не может
        // ссылаться дальше собственного хвоста.
        if count as usize > (payload.len().saturating_sub(*pos)) / key_len {
            return Err(LevelError {
                level: level.into(),
                section: section.into(),
                offset: payload_start,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "object key animation track",
                    limit: (payload.len().saturating_sub(*pos)) / key_len,
                },
            });
        }
        let mut keys = Vec::with_capacity(count as usize);
        for _ in 0..count {
            keys.push(read_key(pos, key_len)?);
        }
        Ok(keys)
    };
    tracks.trans = read_track(pos, 16)?
        .into_iter()
        .map(|values| TransKey {
            t: values[0],
            pos: [values[1], values[2], values[3]],
        })
        .collect();
    tracks.angles = read_track(pos, 20)?
        .into_iter()
        .map(|values| AngleKey {
            t: values[0],
            rot: [values[1], values[2], values[3], values[4]],
        })
        .collect();
    Ok(tracks)
}

/// Advances past one NUL-terminated property string, returning its bytes without the terminator.
///
/// The object reader discards the return value (its properties carry no meaning it uses); the
/// effect reader keeps it, because for effects the properties ARE the record.
pub(super) fn read_object_cstr<'a>(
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
