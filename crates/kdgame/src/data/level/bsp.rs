//! Читатель карты доремастера `models/<карта>.bsp` («Код Доступа: Рай» 1.8.0, `game.exe`) в тот же
//! [`LevelDocument`], который строит `.mllev` ремастера: дальше уровень идёт по общему пути порта.
//!
//! Формат — контейнер MSAV `game.exe` (`sub_485500`/`sub_485A80`, чтение секции `sub_485EB0`),
//! секции `LVLBSP` (`sub_49DC20`), `LVLLMS` (`sub_4A39D0`), `LVLOBJ` (`sub_4A7900` → `sub_4B1610`),
//! `LVLEFF` (`sub_4A3710` → `sub_4B0530`), `LVLSND` (`sub_4B07A0`), `LVLSPL` (`sub_4A57D0`). Раскладка
//! и замеры по всем 28 картам — `docs/preremaster-1.8.md`.
//!
//! {ДАН} Ремастер получил свои `.mllev` перегонкой этих файлов: мировые координаты те же
//! (`h_house`: рамка мира, места дверей и ключи поворота совпадают до шестого знака), свойства
//! объектов те же (ключ `name` `.bsp` стал `Name`), кватернион `.bsp` записан `(x, y, z, w)`, а
//! `.mllev` — `(w, x, y, z)`.
//!
//! Чем перевод отличается от `.mllev` {ВЫВ ПОРТА}:
//! - лайтмапы `.bsp` — по картинке на материал (`id` = номер материала), а рендер порта знает один
//!   атлас: картинки складываются в атлас, UV1 вершин пересчитываются в него; вершина, общая для
//!   материалов, раздваивается;
//! - нормаль вершины на диске — копия позиции (все 28 карт), поэтому нормали считаются по граням;
//! - BSP-дерево (плоскости, узлы) порту не нужно: он рисует по материалам без обхода дерева;
//! - `LVLSPL` (пути поездов и машин) в документ не идёт: его читает [`routes`] отдельно; пустая
//!   `LVLMONORAIL` не читается никем (строки `LVLMONORAIL` в `game.exe` нет).

use super::basis::{BasisFace, BasisGeometry, BasisVertex};
use super::document::{
    EffectPlacement, LevelDocument, LevelError, LevelErrorKind, ObjectPlacement, SoundPlacement,
};
use super::keyanim::{AngleKey, KeyTracks, TransKey};
use super::lightmap::LightmapAtlas;
use mll_core::text::decode_cp1251;
use std::collections::HashMap;
use vis::algebra::{Matrix3, Point2, Point3, Quaternion, Vector3};
use vis::optionset::OptionSet;
use vis_mesh::mesh::{Mesh, MeshMaterial, MeshNode, RawPiece};

/// Магия контейнера (`"MSAV\0"`); `game.exe` её не проверяет, порт — да: по ней
/// [`LevelDocument::parse`] отличает `.bsp` от `.mllev`.
pub const MAGIC: &[u8; 4] = b"MSAV";

/// Бит флагов материала `LVLBSP`: у материала есть лайтмап (совпадает с записью `LVLLMS` с тем же
/// номером на всех 28 картах).
const MAT_HAS_LIGHTMAP: u32 = 0x10;

/// Поля вокруг картинки в атласе: повтор краевых текселей, чтобы билинейная выборка на краю UV не
/// цепляла соседа.
const ATLAS_PAD: u32 = 2;

/// Предел числа записей любой таблицы: самая большая на поставке — вершины `factory` (меньше
/// 100 тысяч); враждебный счётчик не должен вызвать огромное резервирование до проверки длины.
const MAX_ITEMS: usize = 4_000_000;

/// Есть ли у буфера магия контейнера MSAV.
#[must_use]
pub fn is_bsp(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

fn err(level: &str, section: &str, offset: usize, kind: LevelErrorKind) -> LevelError {
    LevelError {
        level: level.to_owned(),
        section: section.to_owned(),
        offset,
        kind,
    }
}

/// Курсор по секции; смещения в ошибках — от начала файла.
struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
    base: usize,
    level: &'a str,
    section: &'static str,
}

impl<'a> Reader<'a> {
    fn new(level: &'a str, section: &'static str, base: usize, bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            pos: 0,
            base,
            level,
            section,
        }
    }

    fn truncated(&self, needed: usize) -> LevelError {
        err(
            self.level,
            self.section,
            self.base + self.pos,
            LevelErrorKind::Truncated {
                needed,
                remaining: self.bytes.len() - self.pos,
            },
        )
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], LevelError> {
        let end = self
            .pos
            .checked_add(n)
            .filter(|end| *end <= self.bytes.len())
            .ok_or_else(|| self.truncated(n))?;
        let out = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(out)
    }

    fn u32(&mut self) -> Result<u32, LevelError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn f32(&mut self) -> Result<f32, LevelError> {
        Ok(f32::from_bits(self.u32()?))
    }

    fn f32s<const N: usize>(&mut self) -> Result<[f32; N], LevelError> {
        let mut out = [0.0; N];
        for value in &mut out {
            *value = self.f32()?;
        }
        Ok(out)
    }

    /// Счётчик таблицы с записями не короче `min_item` байт: проверяется по остатку секции.
    fn count(&mut self, min_item: usize) -> Result<usize, LevelError> {
        let n = self.u32()? as usize;
        if n > MAX_ITEMS || n.saturating_mul(min_item) > self.bytes.len() - self.pos {
            return Err(err(
                self.level,
                self.section,
                self.base + self.pos - 4,
                LevelErrorKind::ResourceLimit {
                    resource: "bsp table entries",
                    limit: MAX_ITEMS,
                },
            ));
        }
        Ok(n)
    }

    /// Строка с NUL на конце (`sub_4246E0`), CP1251.
    fn cstr(&mut self) -> Result<String, LevelError> {
        let rest = &self.bytes[self.pos..];
        let len = rest
            .iter()
            .position(|b| *b == 0)
            .ok_or_else(|| self.truncated(rest.len() + 1))?;
        let text = decode_cp1251(&rest[..len]);
        self.pos += len + 1;
        Ok(text)
    }

    /// Строка `u32 длина` + байты без NUL (блоб свойств объекта, `sub_4949C0`).
    fn lstr(&mut self) -> Result<String, LevelError> {
        let len = self.u32()? as usize;
        Ok(decode_cp1251(self.take(len)?))
    }

    fn finish(&self) -> Result<(), LevelError> {
        if self.pos == self.bytes.len() {
            Ok(())
        } else {
            Err(err(
                self.level,
                self.section,
                self.base + self.pos,
                LevelErrorKind::TrailingBytes {
                    remaining: self.bytes.len() - self.pos,
                },
            ))
        }
    }
}

/// Секции контейнера: имя → (смещение данных в файле, данные).
fn sections<'a>(
    level: &'a str,
    bytes: &'a [u8],
) -> Result<HashMap<String, (usize, &'a [u8])>, LevelError> {
    // Заголовок 24 байта: "MSAV\0" + 3 байта мусора, u32 0, u32 число секций, u32 смещение каталога, u32 0.
    let mut head = Reader::new(level, "MSAV", 0, bytes);
    head.take(12)?;
    let count = head.u32()? as usize;
    let dir = head.u32()? as usize;
    if dir > bytes.len() || count > 64 {
        return Err(err(
            level,
            "MSAV",
            16,
            LevelErrorKind::BadCount {
                expected: 7,
                got: count as u32,
            },
        ));
    }
    let mut table = Reader::new(level, "MSAV directory", dir, &bytes[dir..]);
    let mut out = HashMap::with_capacity(count);
    for _ in 0..count {
        let name = table.cstr()?;
        let offset = table.u32()? as usize;
        let mut cell = Reader::new(
            level,
            "MSAV section",
            offset,
            bytes.get(offset..).unwrap_or_default(),
        );
        let len = cell.u32()? as usize;
        let data = cell.take(len)?;
        out.insert(name, (offset + 4, data));
    }
    Ok(out)
}

fn section<'a>(
    level: &'a str,
    map: &HashMap<String, (usize, &'a [u8])>,
    name: &'static str,
) -> Option<Reader<'a>> {
    map.get(name)
        .map(|(base, data)| Reader::new(level, name, *base, data))
}

/// Вершина `LVLBSP` как на диске: позиция, UV0, UV1 (лайтмап своего материала).
struct BspVertex {
    position: [f32; 3],
    uv: [f32; 2],
    lightmap_uv: [f32; 2],
}

/// Геометрия `LVLBSP` без дерева.
struct BspGeometry {
    names: Vec<String>,
    material_flags: Vec<u32>,
    vertices: Vec<BspVertex>,
    faces: Vec<([u32; 3], u32, u32)>,
}

fn read_geometry(mut r: Reader<'_>) -> Result<BspGeometry, LevelError> {
    let _version = r.u32()?; // 512, `game.exe` не проверяет
    let n_mat = r.count(1)?;
    let names = (0..n_mat)
        .map(|_| r.cstr())
        .collect::<Result<Vec<_>, _>>()?;
    let material_flags = (0..n_mat).map(|_| r.u32()).collect::<Result<Vec<_>, _>>()?;
    let n_vert = r.count(44)?;
    let mut vertices = Vec::with_capacity(n_vert);
    for _ in 0..n_vert {
        let position = r.f32s::<3>()?;
        let uv = r.f32s::<2>()?;
        let lightmap_uv = r.f32s::<2>()?;
        // «Нормаль» (копия позиции на всех 28 картах) и u32 = 4: в рендер не идут (`sub_47FD10`).
        r.take(16)?;
        if position.iter().any(|v| !v.is_finite()) {
            return Err(err(
                r.level,
                r.section,
                r.base + r.pos,
                LevelErrorKind::NonFiniteBasisVertex,
            ));
        }
        vertices.push(BspVertex {
            position,
            uv: uv.map(|v| if v.is_finite() { v } else { 0.0 }),
            lightmap_uv: lightmap_uv.map(|v| if v.is_finite() { v } else { 0.0 }),
        });
    }
    let n_face = r.count(20)?;
    let mut indices = Vec::with_capacity(n_face);
    for _ in 0..n_face {
        let tri = [r.u32()?, r.u32()?, r.u32()?];
        if let Some(bad) = tri.iter().find(|i| **i as usize >= n_vert) {
            return Err(err(
                r.level,
                r.section,
                r.base + r.pos,
                LevelErrorKind::BasisIndexOutOfBounds {
                    index: *bad,
                    available: n_vert,
                },
            ));
        }
        indices.push(tri);
    }
    let flags = (0..n_face)
        .map(|_| r.u32())
        .collect::<Result<Vec<_>, _>>()?;
    let mut faces = Vec::with_capacity(n_face);
    for (tri, flag) in indices.into_iter().zip(flags) {
        let material = r.u32()?;
        if material as usize >= n_mat {
            return Err(err(
                r.level,
                r.section,
                r.base + r.pos,
                LevelErrorKind::BasisMaterialOutOfBounds {
                    index: material,
                    available: n_mat,
                },
            ));
        }
        faces.push((tri, flag, material));
    }
    // Плоскости (24 байта) и узлы (56 байт) BSP-дерева: порту не нужны, но длина сверяется.
    let n_plane = r.count(24)?;
    r.take(n_plane * 24)?;
    let n_node = r.count(56)?;
    r.take(n_node * 56)?;
    r.finish()?;
    Ok(BspGeometry {
        names,
        material_flags,
        vertices,
        faces,
    })
}

/// Лайтмап материала `LVLLMS`, уже RGBA сверху вниз (на диске DIB: BGR снизу вверх, как атлас `.mllev`).
struct MaterialLightmap {
    material: u32,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

fn read_lightmaps(mut r: Reader<'_>) -> Result<Vec<MaterialLightmap>, LevelError> {
    let n = r.count(20)?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let material = r.u32()?;
        let width = r.u32()?;
        let height = r.u32()?;
        let bpp = r.u32()?;
        let size = r.u32()? as usize;
        if bpp != 24 {
            return Err(err(
                r.level,
                r.section,
                r.base + r.pos,
                LevelErrorKind::UnsupportedLightmapDepth { bpp },
            ));
        }
        let pixels = (width as usize).saturating_mul(height as usize);
        if width == 0 || height == 0 || width > 4096 || height > 4096 || size < pixels * 3 {
            return Err(err(
                r.level,
                r.section,
                r.base + r.pos,
                LevelErrorKind::BadCount {
                    expected: (pixels * 3) as u32,
                    got: size as u32,
                },
            ));
        }
        let body = r.take(size)?;
        let row = width as usize * 3;
        let mut rgba = Vec::with_capacity(pixels * 4);
        for y in (0..height as usize).rev() {
            for t in body[y * row..(y + 1) * row].chunks_exact(3) {
                rgba.extend_from_slice(&[t[2], t[1], t[0], 255]);
            }
        }
        out.push(MaterialLightmap {
            material,
            width,
            height,
            rgba,
        });
    }
    r.finish()?;
    Ok(out)
}

/// Место картинки в атласе: левый верхний угол самой картинки (без полей) и её размер.
#[derive(Clone, Copy)]
struct Slot {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

impl Slot {
    /// Обратное к [`Self::map`]: атласные UV → исходные UV лайтмапа материала, `(scale.u, scale.v, offset.u, offset.v)`.
    fn unmap(self, atlas: (u32, u32)) -> [f32; 4] {
        let (w, h) = (self.w.max(1) as f32, self.h.max(1) as f32);
        [
            atlas.0 as f32 / w,
            atlas.1 as f32 / h,
            -(self.x as f32) / w,
            -(self.y as f32) / h,
        ]
    }

    fn map(self, uv: [f32; 2], atlas: (u32, u32)) -> [f32; 2] {
        [
            (self.x as f32 + uv[0] * self.w as f32) / atlas.0 as f32,
            (self.y as f32 + uv[1] * self.h as f32) / atlas.1 as f32,
        ]
    }
}

/// Складывает картинки полками (по убыванию высоты); последняя — белый квадрат для материалов без
/// лайтмапа, чтобы их стадия `$lightmap` (если шейдер её несёт) не темнила текстуру.
fn pack_atlas(maps: &[MaterialLightmap]) -> (LightmapAtlas, HashMap<u32, Slot>, Slot) {
    const WHITE: u32 = 4;
    let mut order: Vec<usize> = (0..maps.len()).collect();
    order.sort_by_key(|i| std::cmp::Reverse((maps[*i].height, maps[*i].width)));
    let area: u64 = maps
        .iter()
        .map(|m| u64::from(m.width + 2 * ATLAS_PAD) * u64::from(m.height + 2 * ATLAS_PAD))
        .sum();
    let width: u32 = if area > 2048 * 1800 { 4096 } else { 2048 };
    let sizes: Vec<(u32, u32)> = order
        .iter()
        .map(|i| (maps[*i].width, maps[*i].height))
        .chain(std::iter::once((WHITE, WHITE)))
        .collect();
    let (mut x, mut y, mut shelf) = (0u32, 0u32, 0u32);
    let mut placed = Vec::with_capacity(sizes.len());
    for (w, h) in sizes {
        let (cw, ch) = (w + 2 * ATLAS_PAD, h + 2 * ATLAS_PAD);
        if x + cw > width {
            x = 0;
            y += shelf;
            shelf = 0;
        }
        placed.push(Slot {
            x: x + ATLAS_PAD,
            y: y + ATLAS_PAD,
            w,
            h,
        });
        x += cw;
        shelf = shelf.max(ch);
    }
    let height = (y + shelf).max(1).next_power_of_two();
    let mut rgba = vec![255u8; width as usize * height as usize * 4];
    let put = |rgba: &mut [u8], slot: Slot, texel: &dyn Fn(u32, u32) -> [u8; 4]| {
        // Картинка и поля: тексель поля — ближайший краевой тексель картинки.
        let pad = ATLAS_PAD;
        for dy in 0..slot.h + 2 * pad {
            for dx in 0..slot.w + 2 * pad {
                let sx = dx.saturating_sub(pad).min(slot.w - 1);
                let sy = dy.saturating_sub(pad).min(slot.h - 1);
                let ax = (slot.x + dx - pad) as usize;
                let ay = (slot.y + dy - pad) as usize;
                let at = (ay * width as usize + ax) * 4;
                rgba[at..at + 4].copy_from_slice(&texel(sx, sy));
            }
        }
    };
    let mut slots = HashMap::with_capacity(maps.len());
    for (slot, i) in placed.iter().zip(&order) {
        let map = &maps[*i];
        put(&mut rgba, *slot, &|sx, sy| {
            let at = ((sy * map.width + sx) * 4) as usize;
            [
                map.rgba[at],
                map.rgba[at + 1],
                map.rgba[at + 2],
                map.rgba[at + 3],
            ]
        });
        slots.insert(map.material, *slot);
    }
    let white = *placed.last().expect("белый квадрат есть всегда");
    put(&mut rgba, white, &|_, _| [255, 255, 255, 255]);
    let white = Slot {
        x: white.x + white.w / 2,
        y: white.y + white.h / 2,
        w: 0,
        h: 0,
    };
    (
        LightmapAtlas {
            width,
            height,
            rgba,
            declared_size_mismatch: None,
        },
        slots,
        white,
    )
}

/// `LVLBSP` + `LVLLMS` → `general/basis` + атлас. Вершина делится по материалу: у каждого материала
/// свой лайтмап, а значит и своё место UV1 в атласе.
fn build_basis(
    geometry: BspGeometry,
    lightmaps: &[MaterialLightmap],
) -> (BasisGeometry, Option<LightmapAtlas>) {
    let (atlas, slots, white) = if lightmaps.is_empty() {
        (None, HashMap::new(), None)
    } else {
        let (atlas, slots, white) = pack_atlas(lightmaps);
        (Some(atlas), slots, Some(white))
    };
    let atlas_size = atlas.as_ref().map_or((1, 1), |a| (a.width, a.height));
    // Без лайтмапов (`LVLLMS` нет) UV1 обнуляется ниже, и вернуть исходные нечем: тождество.
    let lightmap_uv_to_file: Vec<[f32; 4]> = (0..geometry.names.len() as u32)
        .map(|material| {
            let lit = geometry
                .material_flags
                .get(material as usize)
                .is_some_and(|f| f & MAT_HAS_LIGHTMAP != 0);
            slots
                .get(&material)
                .copied()
                .filter(|_| lit)
                .or(white)
                .map_or([1.0, 1.0, 0.0, 0.0], |slot| slot.unmap(atlas_size))
        })
        .collect();
    let mut remap: HashMap<(u32, u32), u32> = HashMap::new();
    let mut vertices: Vec<BasisVertex> = Vec::with_capacity(geometry.vertices.len());
    let mut normal_sum: Vec<[f32; 3]> = Vec::with_capacity(geometry.vertices.len());
    let mut faces = Vec::with_capacity(geometry.faces.len());
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for (tri, flag, material) in &geometry.faces {
        let lit = geometry
            .material_flags
            .get(*material as usize)
            .is_some_and(|f| f & MAT_HAS_LIGHTMAP != 0);
        let slot = slots.get(material).copied().filter(|_| lit).or(white);
        let mut out = [0u32; 3];
        for (k, index) in tri.iter().enumerate() {
            out[k] = *remap.entry((*index, *material)).or_insert_with(|| {
                let source = &geometry.vertices[*index as usize];
                let lightmap_uv =
                    slot.map_or([0.0, 0.0], |s| s.map(source.lightmap_uv, atlas_size));
                vertices.push(BasisVertex {
                    position: source.position,
                    normal: [0.0; 3],
                    color: 0xFFFF_FFFF,
                    uv: source.uv,
                    lightmap_uv,
                });
                normal_sum.push([0.0; 3]);
                (vertices.len() - 1) as u32
            });
        }
        let [a, b, c] = out.map(|i| vertices[i as usize].position);
        let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        for i in out {
            let sum = &mut normal_sum[i as usize];
            for axis in 0..3 {
                sum[axis] += n[axis];
            }
        }
        for p in [a, b, c] {
            for axis in 0..3 {
                lo[axis] = lo[axis].min(p[axis]);
                hi[axis] = hi[axis].max(p[axis]);
            }
        }
        faces.push(BasisFace {
            indices: out,
            // Флаг грани 1 — «крыша» (`sub_4A1DD0`, переключатель уровня `+2208`): этаж 2 basis,
            // который прячет кнопка крыши; 0 — этаж 1. {ГИП} сильная, по коду рендера и луча.
            flags: 1 + u32::from(*flag != 0),
            material: *material,
        });
    }
    for (vertex, sum) in vertices.iter_mut().zip(normal_sum) {
        let len = (sum[0] * sum[0] + sum[1] * sum[1] + sum[2] * sum[2]).sqrt();
        vertex.normal = if len > 1e-12 {
            sum.map(|v| v / len)
        } else {
            [0.0, 0.0, 1.0]
        };
    }
    if faces.is_empty() {
        lo = [0.0; 3];
        hi = [0.0; 3];
    }
    (
        BasisGeometry {
            version: (0, 0),
            names: geometry.names,
            faces,
            vertices,
            bounds_min: lo,
            bounds_max: hi,
            trailer_bytes: 0,
            sanitized_uvs: 0,
            sanitized_lightmap_uvs: 0,
            lightmap_uv_to_file,
        },
        atlas,
    )
}

const IDENTITY: Matrix3 = Matrix3([
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
]);

/// Объект `LVLOBJ`: меш в локальных координатах → `shared_meshes`, место и ключи → размещение.
fn read_objects(
    mut r: Reader<'_>,
    level: &str,
) -> Result<(Vec<Mesh>, Vec<ObjectPlacement>), LevelError> {
    let n = r.count(16)?;
    let mut meshes = Vec::with_capacity(n);
    let mut placements = Vec::with_capacity(n);
    for index in 0..n {
        let blob_len = r.u32()? as usize;
        let blob = r.take(blob_len)?;
        let mut b = Reader::new(level, "LVLOBJ properties", r.base + r.pos - blob_len, blob);
        let n_prop = b.count(8)?;
        let mut raw = Vec::with_capacity(n_prop);
        for _ in 0..n_prop {
            raw.push((b.lstr()?, b.lstr()?));
        }
        b.finish()?;

        let n_mesh = r.count(9)?;
        let mut materials = Vec::with_capacity(n_mesh);
        let mut pieces = Vec::with_capacity(n_mesh);
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for piece in 0..n_mesh {
            let shader = r.cstr()?;
            let n_vert = r.count(32)?;
            let mut vertices = Vec::with_capacity(n_vert);
            let mut normals = Vec::with_capacity(n_vert);
            let mut tex_coords = Vec::with_capacity(n_vert);
            for _ in 0..n_vert {
                let p = r.f32s::<3>()?;
                let nrm = r.f32s::<3>()?;
                let uv = r.f32s::<2>()?;
                for axis in 0..3 {
                    lo[axis] = lo[axis].min(p[axis]);
                    hi[axis] = hi[axis].max(p[axis]);
                }
                let len = (nrm[0] * nrm[0] + nrm[1] * nrm[1] + nrm[2] * nrm[2]).sqrt();
                vertices.push(Point3(p));
                normals.push(Vector3(if len > 1e-12 {
                    nrm.map(|v| v / len)
                } else {
                    [0.0, 0.0, 1.0]
                }));
                tex_coords.push(Point2(uv.map(|v| if v.is_finite() { v } else { 0.0 })));
            }
            let n_idx = r.count(2)?;
            let idx = r.take(n_idx * 2)?;
            let indices: Vec<u16> = idx
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            if let Some(bad) = indices.iter().find(|i| usize::from(**i) >= n_vert) {
                return Err(err(
                    level,
                    "LVLOBJ",
                    r.base + r.pos,
                    LevelErrorKind::BasisIndexOutOfBounds {
                        index: u32::from(*bad),
                        available: n_vert,
                    },
                ));
            }
            materials.push(MeshMaterial {
                name: shader.clone(),
                options: OptionSet::new(),
            });
            pieces.push(RawPiece {
                name: shader,
                node_index: 0,
                material_index: piece as u32,
                vertices,
                normals,
                tex_coords,
                indices,
            });
        }

        // Ключи: поворот `{t, x, y, z, w}`, затем перенос `{t, x, y, z}` (`sub_5BE940`).
        let n_rot = r.count(20)?;
        let n_pos = r.count(0)?;
        let mut anim = KeyTracks::default();
        for _ in 0..n_rot {
            let t = r.f32()?;
            let [x, y, z, w] = r.f32s::<4>()?;
            anim.angles.push(AngleKey {
                t,
                rot: [w, x, y, z],
            });
        }
        for _ in 0..n_pos {
            let t = r.f32()?;
            anim.trans.push(TransKey {
                t,
                pos: r.f32s::<3>()?,
            });
        }
        // Место = ключ 0 — так `.mllev` ремастера пишет матрицу записи (замер `h_house`).
        let world = anim.sample_matrix(anim.angles.first().map_or(0.0, |k| k.t));
        if world.0.iter().any(|v| !v.is_finite()) {
            return Err(err(
                level,
                "LVLOBJ",
                r.base + r.pos,
                LevelErrorKind::NonFiniteObjectTransform,
            ));
        }

        // Нормали — в мировые оси поворотом размещения (позиции остаются в осях объекта). `{ДАН}`
        // так лежит тот же кусок в `.mllev` ремастера: `command` `HTCase07` (поворот 90° вокруг z)
        // — позиции совпадают с `.bsp` побайтно, нормаль лицевой стороны `comshelf_fshad` в `.bsp`
        // `(-1,0,0)`, в `.mllev` `(0,1,0)`. Порт выбирает лицевую сторону куска по мировым
        // нормалям (`winding::vote_front_face_polarity`, `c6b250a2`); без поворота у повёрнутых
        // шкафов кабинета Стрима отсекалась сторона с ящиками — оставались синие бока
        // («серверные стойки», замечание владельца).
        rotate_normals_to_world(&mut pieces, &world);
        let properties = translate_properties(raw, &world, (lo, hi), n_mesh > 0);
        meshes.push(Mesh {
            name: format!("DynObj_{index}"),
            nodes: vec![MeshNode {
                name: "root".to_owned(),
                parent: None,
                rest_rotation: Quaternion([0.0, 0.0, 0.0, 1.0]),
                rest_translation: Vector3([0.0; 3]),
                pre_rotate: IDENTITY,
                pre_translate: IDENTITY,
                post_transform: IDENTITY,
            }],
            materials,
            poly_groups: Vec::new(),
            raw_pieces: pieces,
        });
        placements.push(ObjectPlacement {
            path: format!("root/general/floors/floor1/object/bsp_{index}"),
            shared_mesh_index: index,
            world,
            anim,
            properties,
        });
    }
    r.finish()?;
    Ok((meshes, placements))
}

/// Нормали кусков объекта — частью 3×3 матрицы размещения (`m[k*4+axis]` — компонента `axis`
/// образа оси `k`, как в [`translate_properties`]), затем нормировка.
fn rotate_normals_to_world(pieces: &mut [RawPiece], world: &Matrix3) {
    let m = &world.0;
    for piece in pieces {
        for normal in &mut piece.normals {
            let n = normal.0;
            let mut out = [0.0f32; 3];
            for (axis, value) in out.iter_mut().enumerate() {
                *value = (0..3).map(|k| m[k * 4 + axis] * n[k]).sum();
            }
            let len = (out[0] * out[0] + out[1] * out[1] + out[2] * out[2]).sqrt();
            if len > 1e-12 {
                normal.0 = out.map(|v| v / len);
            }
        }
    }
}

/// Свойства `.bsp` в написании `.mllev`: `name` → `Name` (редакторское имя, на него ссылается
/// `.grid`); ремастер дописал каждому объекту `floor`, `object=dynamic` и `box_size` — габарит по
/// мировым осям, дописываются и здесь.
fn translate_properties(
    raw: Vec<(String, String)>,
    world: &Matrix3,
    local: ([f32; 3], [f32; 3]),
    has_mesh: bool,
) -> Vec<(String, String)> {
    let roof = raw
        .iter()
        .any(|(k, v)| k.eq_ignore_ascii_case("roof") && v.eq_ignore_ascii_case("yes"));
    let mut out: Vec<(String, String)> = raw
        .into_iter()
        .map(|(k, v)| {
            if k == "name" {
                ("Name".to_owned(), v)
            } else {
                (k, v)
            }
        })
        .collect();
    if has_mesh {
        let (lo, hi) = local;
        let m = &world.0;
        let mut size = [0.0f32; 3];
        for (axis, value) in size.iter_mut().enumerate() {
            // Габарит повёрнутой рамки по мировой оси: сумма |m[k][axis]| × размер рамки по k.
            *value = (0..3)
                .map(|k| m[k * 4 + axis].abs() * (hi[k] - lo[k]))
                .sum();
        }
        out.push((
            "box_size".to_owned(),
            format!("vector3({},{},{})", size[0], size[1], size[2]),
        ));
    }
    out.push(("floor".to_owned(), if roof { "2" } else { "1" }.to_owned()));
    out.push(("object".to_owned(), "dynamic".to_owned()));
    out
}

/// `LVLEFF`: `{имя; позиция; матрица 3×3; R, G, B (0..255)}`. Имя — система `3DEffects.txt` или
/// `light(яркость,радиус)`. Матрица размещения строится так, чтобы центр единичного ящика
/// ([`EffectPlacement::position`]) пришёлся на позицию записи.
fn read_effects(mut r: Reader<'_>) -> Result<Vec<EffectPlacement>, LevelError> {
    let n = r.count(61)?;
    let mut out = Vec::with_capacity(n);
    for index in 0..n {
        let system = r.cstr()?;
        let pos = r.f32s::<3>()?;
        let m = r.f32s::<9>()?;
        let rgb = r.f32s::<3>()?;
        // Центр = T + (0.5, 0.5, 0.5)·M по строкам: T = pos − половина суммы столбцов.
        let centre_offset = [
            (m[0] + m[3] + m[6]) * 0.5,
            (m[1] + m[4] + m[7]) * 0.5,
            (m[2] + m[5] + m[8]) * 0.5,
        ];
        out.push(EffectPlacement {
            path: format!("root/general/floors/floor1/effect/bsp_{index}"),
            system,
            floor: None,
            color: Some(rgb.map(|c| c / crate::core::consts::BYTE_CHANNEL_MAX)),
            world: Matrix3([
                m[0],
                m[1],
                m[2],
                0.0,
                m[3],
                m[4],
                m[5],
                0.0,
                m[6],
                m[7],
                m[8],
                0.0,
                pos[0] - centre_offset[0],
                pos[1] - centre_offset[1],
                pos[2] - centre_offset[2],
                1.0,
            ]),
        });
    }
    r.finish()?;
    Ok(out)
}

/// `LVLSND`: `{имя; u32 тип; f32 период; позиция; f32 0; u32 0x65C23268; u32 0}`. Тип — та же
/// битовая маска, что у `.mllev` (5 = фон по всей карте, 3 = случайный, 4 = зацикленный в точке)
/// {ГИП}; период переносится как частота `.mllev` без пересчёта {ГИП: единицы не сверены}.
fn read_sounds(mut r: Reader<'_>) -> Result<Vec<SoundPlacement>, LevelError> {
    let n = r.count(33)?;
    let mut out = Vec::with_capacity(n);
    for index in 0..n {
        let source = r.cstr()?;
        let kind = r.u32()?;
        let period = r.f32()?;
        let pos = r.f32s::<3>()?;
        r.take(12)?;
        out.push(SoundPlacement {
            path: format!("root/general/floors/floor1/sound/bsp_{index}"),
            names: if source.is_empty() {
                Vec::new()
            } else {
                vec![source.clone()]
            },
            source,
            kind,
            frequency: if period > 0.0 { period } else { 1.0 },
            floor: None,
            world: Matrix3([
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
                pos[0] - 0.5,
                pos[1] - 0.5,
                pos[2] - 0.5,
                1.0,
            ]),
        });
    }
    r.finish()?;
    Ok(out)
}

/// Разбирает `.bsp` доремастера в документ уровня порта.
///
/// # Errors
/// [`LevelError`] на усечённую или противоречивую секцию; отсутствие `LVLBSP` — ошибка, остальные
/// секции необязательны.
pub fn parse(level: &str, bytes: &[u8]) -> Result<LevelDocument, LevelError> {
    let map = sections(level, bytes)?;
    let geometry = read_geometry(section(level, &map, "LVLBSP").ok_or_else(|| {
        err(
            level,
            "LVLBSP",
            0,
            LevelErrorKind::BadPath {
                expected: "LVLBSP".to_owned(),
            },
        )
    })?)?;
    let lightmaps = match section(level, &map, "LVLLMS") {
        Some(r) => read_lightmaps(r)?,
        None => Vec::new(),
    };
    let (basis, lightmap) = build_basis(geometry, &lightmaps);
    let (shared_meshes, object_placements) = match section(level, &map, "LVLOBJ") {
        Some(r) => read_objects(r, level)?,
        None => (Vec::new(), Vec::new()),
    };
    let effect_placements = match section(level, &map, "LVLEFF") {
        Some(r) => read_effects(r)?,
        None => Vec::new(),
    };
    let sound_placements = match section(level, &map, "LVLSND") {
        Some(r) => read_sounds(r)?,
        None => Vec::new(),
    };
    let routes = match section(level, &map, "LVLSPL") {
        Some(r) => read_routes(r)?,
        None => Vec::new(),
    };
    Ok(LevelDocument {
        shared_meshes,
        static_meshes: Vec::new(),
        object_placements,
        effect_placements,
        deferred_effect_placements: Vec::new(),
        sound_placements,
        deferred_sound_placements: Vec::new(),
        deferred_object_placements: Vec::new(),
        basis: Some(basis),
        lightmap,
        routes,
        sections: Vec::new(),
        consumed: bytes.len(),
    })
}

/// Точка пути `LVLSPL`: место `(x, y, s)` — `x, y` мира, `s` от 0 до 1 (не высота); касательная;
/// флаг «конец куска».
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoutePoint {
    pub p: [f32; 3],
    pub t: [f32; 3],
    pub flag: u8,
}

/// Путь `LVLSPL`: имя, вид (`0` — маршрут автобуса, клетки по кускам; иначе — сплайн контрольных
/// точек), точки как на диске.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub name: String,
    pub kind: u32,
    pub points: Vec<RoutePoint>,
}

/// Секция `LVLSPL` ≙ `sub_4A57D0` (`game.exe`): `u32 n`, затем `n` раз `{ имя до NUL; u32 kind;
/// u32 npts; npts × { f32 p[3]; f32 t[3]; u8 flag } }` — точка 25 байт `{ДИЗ}` (семь чтений
/// `sub_485EB0` по 4, 4, 4, 4, 4, 4, 1 в цикле точек). Нет секции — пусто.
///
/// # Errors
/// [`LevelError`] на усечённую секцию или лишние байты.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn routes(level: &str, bytes: &[u8]) -> Result<Vec<Route>, LevelError> {
    let map = sections(level, bytes)?;
    match section(level, &map, "LVLSPL") {
        Some(r) => read_routes(r),
        None => Ok(Vec::new()),
    }
}

fn read_routes(mut r: Reader<'_>) -> Result<Vec<Route>, LevelError> {
    let count = r.count(9)?;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let name = r.cstr()?;
        let kind = r.u32()?;
        let npts = r.count(25)?;
        let mut points = Vec::with_capacity(npts);
        for _ in 0..npts {
            let p = r.f32s::<3>()?;
            let t = r.f32s::<3>()?;
            let flag = r.take(1)?[0];
            points.push(RoutePoint { p, t, flag });
        }
        out.push(Route { name, kind, points });
    }
    r.finish()?;
    Ok(out)
}

impl Route {
    /// Куски маршрута вида `0` в клетках сетки ≙ ветка `kind == 0` `sub_4A57D0` (`{ДИЗ}`
    /// `0x4A5AD0..0x4A5B8D`): точки читаются до точки с ненулевым флагом включительно (или до конца);
    /// кусок — отрезки от ПЕРВОЙ точки куска до последней прочитанной, а следующий кусок начинается с
    /// последней точки предыдущего (`v101 = прочитано − 1`). Каждый отрезок `a → b` проходится с
    /// шагом `s += 1 / (|b − a| · 4.0)` (`sub_4248E0` = `sqrt` от квадрата длины ПО ТРЁМ
    /// компонентам, `0x661528` = `4.0`) от `s = 0` пока `s < 1`, точка `b·s + a·(1 − s)` → клетка
    /// (`to_cell` ≙ `sub_4A0FA0`; у порта — `logic::world::hex::world_to_hex_coords`, те же
    /// константы — слой данных её не видит, поэтому функция передаётся); клетка,
    /// равная предыдущей в куске, не добавляется. Конец отрезка (`s = 1`) не берётся. У вида `!= 0`
    /// кусков нет — пусто.
    #[must_use]
    pub fn cells_by_chunk(&self, to_cell: impl Fn(f32, f32) -> (i32, i32)) -> Vec<Vec<(i32, i32)>> {
        if self.kind != 0 || self.points.is_empty() {
            return Vec::new();
        }
        let mut chunks = Vec::new();
        let mut read = 0_usize;
        let mut start = 0_usize;
        while read < self.points.len() {
            loop {
                let flag = self.points[read].flag;
                read += 1;
                if flag != 0 || read >= self.points.len() {
                    break;
                }
            }
            let mut cells: Vec<(i32, i32)> = Vec::new();
            for i in start..read.saturating_sub(1) {
                let a = self.points[i].p;
                let b = self.points[i + 1].p;
                let length =
                    ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
                let steps = length * 4.0;
                let mut s = 0.0_f32;
                while s < 1.0 {
                    let x = b[0] * s + (1.0 - s) * a[0];
                    let y = b[1] * s + a[1] * (1.0 - s);
                    let cell = to_cell(x, y);
                    if cells.last() != Some(&cell) {
                        cells.push(cell);
                    }
                    let step = 1.0 / steps;
                    if !step.is_finite() || step <= 0.0 {
                        break;
                    }
                    s += step;
                }
            }
            chunks.push(cells);
            start = read - 1;
        }
        chunks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u32s(out: &mut Vec<u8>, values: &[u32]) {
        for v in values {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }

    fn f32s(out: &mut Vec<u8>, values: &[f32]) {
        for v in values {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }

    fn cstr(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(s.as_bytes());
        out.push(0);
    }

    fn lstr(out: &mut Vec<u8>, s: &str) {
        u32s(out, &[s.len() as u32]);
        out.extend_from_slice(s.as_bytes());
    }

    /// Контейнер MSAV как пишет `game.exe`: заголовок, секции `{u32 длина, данные}`, каталог в конце.
    fn container(sections: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut out = b"MSAV\0\xCD\xCD\xCD".to_vec();
        u32s(&mut out, &[0, sections.len() as u32, 0, 0]);
        let mut offsets = Vec::new();
        for (_, data) in sections {
            offsets.push(out.len() as u32);
            u32s(&mut out, &[data.len() as u32]);
            out.extend_from_slice(data);
        }
        let dir = out.len() as u32;
        out[16..20].copy_from_slice(&dir.to_le_bytes());
        for ((name, _), offset) in sections.iter().zip(offsets) {
            cstr(&mut out, name);
            u32s(&mut out, &[offset]);
        }
        out
    }

    /// Секция `LVLSPL` как пишет `game.exe`: путь `train01` из четырёх точек с флагами `0110` (так
    /// у `china_town` и `police_dept` 1.8) и путь вида 1.
    fn spline_section() -> Vec<u8> {
        let mut spl = Vec::new();
        u32s(&mut spl, &[2]);
        cstr(&mut spl, "train01");
        u32s(&mut spl, &[0, 4]);
        for (x, flag) in [(0.0_f32, 0_u8), (2.0, 1), (4.0, 1), (6.0, 0)] {
            f32s(&mut spl, &[x, 0.5, 0.0, 1.0, 0.0, 0.0]);
            spl.push(flag);
        }
        cstr(&mut spl, "car04");
        u32s(&mut spl, &[1, 1]);
        f32s(&mut spl, &[1.0, 2.0, 0.0, 0.0, 0.0, 0.0]);
        spl.push(0);
        spl
    }

    #[test]
    fn lvlspl_points_are_25_bytes_and_flags_cut_the_route_into_three_chunks() {
        let bytes = container(&[("LVLBSP", Vec::new()), ("LVLSPL", spline_section())]);
        let routes = routes("t", &bytes).unwrap();
        assert_eq!(routes.len(), 2);
        assert_eq!(routes[0].name, "train01");
        assert_eq!(routes[0].points.len(), 4);
        assert_eq!(routes[0].points[1].flag, 1);
        assert_eq!(routes[1].kind, 1);
        // Клетка = целая часть мира: на отрезке длины 2 шаг 1/8, клетки 0 и 1.
        let chunks = routes[0].cells_by_chunk(|x, y| (x.floor() as i32, y.floor() as i32));
        assert_eq!(
            chunks,
            vec![
                vec![(0, 0), (1, 0)],
                vec![(2, 0), (3, 0)],
                vec![(4, 0), (5, 0)]
            ]
        );
        assert!(routes[1].cells_by_chunk(|_, _| (0, 0)).is_empty());
    }

    #[test]
    fn a_map_without_lvlspl_has_no_routes_and_a_cut_one_is_an_error() {
        let bytes = container(&[("LVLBSP", Vec::new())]);
        assert!(routes("t", &bytes).unwrap().is_empty());
        let mut cut = spline_section();
        cut.truncate(cut.len() - 3);
        let bytes = container(&[("LVLSPL", cut)]);
        assert!(routes("t", &bytes).is_err());
    }

    fn sample() -> Vec<u8> {
        let mut bsp = Vec::new();
        u32s(&mut bsp, &[512, 2]);
        cstr(&mut bsp, "walllit");
        cstr(&mut bsp, "glass");
        u32s(&mut bsp, &[0x36, 0x66]);
        u32s(&mut bsp, &[3]);
        for (p, uv1) in [
            ([0.0, 0.0, 0.0], [0.0, 0.0]),
            ([1.0, 0.0, 0.0], [1.0, 0.0]),
            ([0.0, 1.0, 0.0], [0.0, 1.0]),
        ] {
            f32s(&mut bsp, &p);
            f32s(&mut bsp, &[p[0] * 2.0, p[1] * 2.0]);
            f32s(&mut bsp, &uv1);
            f32s(&mut bsp, &p);
            u32s(&mut bsp, &[4]);
        }
        u32s(&mut bsp, &[2, 0, 1, 2, 0, 2, 1, 0, 1, 0, 1]);
        u32s(&mut bsp, &[0, 0]);

        let mut lms = Vec::new();
        u32s(&mut lms, &[1, 0, 2, 2, 24, 12]);
        // DIB снизу вверх, BGR: нижняя строка синяя, верхняя красная.
        lms.extend_from_slice(&[255, 0, 0, 255, 0, 0, 0, 0, 255, 0, 0, 255]);

        let mut obj = Vec::new();
        let mut blob = Vec::new();
        u32s(&mut blob, &[2]);
        lstr(&mut blob, "name");
        lstr(&mut blob, "Door4");
        lstr(&mut blob, "use");
        lstr(&mut blob, "uo_wooddoor");
        u32s(&mut obj, &[1, blob.len() as u32]);
        obj.extend_from_slice(&blob);
        u32s(&mut obj, &[1]);
        cstr(&mut obj, "doorshad");
        u32s(&mut obj, &[3]);
        for p in [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 2.0]] {
            f32s(&mut obj, &p);
            f32s(&mut obj, &[2.0, 0.0, 0.0]);
            f32s(&mut obj, &[0.0, 0.0]);
        }
        u32s(&mut obj, &[3]);
        obj.extend_from_slice(&[0, 0, 1, 0, 2, 0]);
        u32s(&mut obj, &[1, 1]);
        // Поворот на 90° вокруг Z, на диске (x, y, z, w).
        let h = std::f32::consts::FRAC_1_SQRT_2;
        f32s(&mut obj, &[0.0, 0.0, 0.0, h, h]);
        f32s(&mut obj, &[0.0, 10.0, 20.0, 1.0]);

        let mut eff = Vec::new();
        u32s(&mut eff, &[1]);
        cstr(&mut eff, "halo_middle");
        f32s(
            &mut eff,
            &[
                5.0, 6.0, 7.0, 0.5, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.5, 255.0, 128.0, 0.0,
            ],
        );

        let mut snd = Vec::new();
        u32s(&mut snd, &[1]);
        cstr(&mut snd, "ambient/downtown");
        u32s(&mut snd, &[5]);
        f32s(&mut snd, &[0.0, 1.0, 2.0, 3.0, 0.0]);
        u32s(&mut snd, &[0x65C2_3268, 0]);

        container(&[
            ("LVLBSP", bsp),
            ("LVLEFF", eff),
            ("LVLLMS", lms),
            ("LVLOBJ", obj),
            ("LVLSND", snd),
        ])
    }

    #[test]
    fn the_atlas_uv1_maps_back_to_the_materials_own_lightmap_uv() {
        // Слой, сложенный на вторую стадию, у `game.exe` читает исходный UV1 материала, а не
        // атласный: обратный пересчёт обязан вернуть ровно то, что лежало в файле.
        let doc = LevelDocument::parse("t", &sample()).expect("bsp разбирается");
        let basis = doc.basis.as_ref().expect("геометрия");
        let to_file = basis.lightmap_uv_to_file(0);
        for (vertex, source) in basis.vertices[..3]
            .iter()
            .zip([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]])
        {
            let [u, v] = vertex.lightmap_uv;
            let file = [u * to_file[0] + to_file[2], v * to_file[1] + to_file[3]];
            assert!(
                (file[0] - source[0]).abs() < 1e-5 && (file[1] - source[1]).abs() < 1e-5,
                "{file:?} != {source:?}"
            );
        }
        assert_eq!(basis.lightmap_uv_to_file.len(), basis.names.len());
    }

    #[test]
    fn a_bsp_becomes_the_same_document_an_mllev_gives() {
        let bytes = sample();
        assert!(is_bsp(&bytes));
        let doc = LevelDocument::parse("t", &bytes).expect("bsp разбирается");
        let basis = doc.basis.as_ref().expect("геометрия");
        assert_eq!(basis.names, ["walllit", "glass"]);
        // Вершина делится по материалу: 3 у первой грани + 3 у второй.
        assert_eq!(basis.vertices.len(), 6);
        assert_eq!(basis.faces[0].flags, 1, "флаг грани 0 — этаж 1");
        assert_eq!(basis.faces[1].flags, 2, "флаг грани 1 (крыша) — этаж 2");
        assert_eq!(basis.faces[1].material, 1);
        assert_eq!(basis.vertices[1].uv, [2.0, 0.0]);
        assert_eq!(basis.vertices[0].normal, [0.0, 0.0, 1.0]);

        let atlas = doc.lightmap.as_ref().expect("атлас");
        // UV1 (0,0) освещённого материала — левый верхний тексель его картинки: верхняя строка
        // DIB — последняя в файле, красная.
        let [u, v] = basis.vertices[0].lightmap_uv;
        let (x, y) = (
            (u * atlas.width as f32) as usize,
            (v * atlas.height as f32) as usize,
        );
        let at = (y * atlas.width as usize + x) * 4;
        assert_eq!(&atlas.rgba[at..at + 3], &[255, 0, 0]);
        // Материал без лайтмапа смотрит в белый квадрат.
        let [u, v] = basis.vertices[3].lightmap_uv;
        let (x, y) = (
            (u * atlas.width as f32) as usize,
            (v * atlas.height as f32) as usize,
        );
        let at = (y * atlas.width as usize + x) * 4;
        assert_eq!(&atlas.rgba[at..at + 3], &[255, 255, 255]);

        let door = &doc.object_placements[0];
        assert_eq!(door.name(), Some("Door4"));
        assert_eq!(door.property("use"), Some("uo_wooddoor"));
        assert_eq!(door.property("object"), Some("dynamic"));
        assert_eq!(
            door.anim.angles[0].rot,
            [h(), 0.0, 0.0, h()],
            "кватернион (w, x, y, z)"
        );
        let m = door.world.0;
        assert!(
            (m[4] - 1.0).abs() < 1e-6 && (m[1] + 1.0).abs() < 1e-6 && m[0].abs() < 1e-6,
            "поворот на 90° вокруг Z: строки матрицы — образы локальных осей, Y уходит в X"
        );
        assert_eq!(&m[12..15], &[10.0, 20.0, 1.0]);
        let size = door.property("box_size").expect("габарит");
        let parsed: Vec<f32> = size
            .trim_start_matches("vector3(")
            .trim_end_matches(')')
            .split(',')
            .map(|v| v.parse().unwrap())
            .collect();
        for (got, want) in parsed.iter().zip([1.0, 0.0, 2.0]) {
            assert!(
                (got - want).abs() < 1e-5,
                "рамка 0×1×2 после поворота лежит вдоль X: {size}"
            );
        }
        assert_eq!(doc.shared_meshes[0].raw_pieces[0].indices, [0, 1, 2]);
        // Нормали — в мировых осях, как у того же куска в `.mllev` ремастера (`command`
        // `HTCase07`: `.bsp` `(-1,0,0)` → `.mllev` `(0,1,0)` при том же повороте), позиции — нет.
        let piece = &doc.shared_meshes[0].raw_pieces[0];
        for normal in &piece.normals {
            let n = normal.0;
            assert!(
                n[0].abs() < 1e-6 && (n[1] + 1.0).abs() < 1e-6 && n[2].abs() < 1e-6,
                "нормаль (1,0,0) объекта, повёрнутого на 90° вокруг Z, в мире (0,-1,0): {n:?}"
            );
        }
        assert_eq!(
            piece.vertices[1].0,
            [0.0, 1.0, 0.0],
            "позиции в осях объекта"
        );

        let halo = &doc.effect_placements[0];
        assert_eq!(halo.system, "halo_middle");
        assert_eq!(halo.position(), [5.0, 6.0, 7.0]);
        assert_eq!(halo.color, Some([1.0, 128.0 / 255.0, 0.0]));

        let sound = &doc.sound_placements[0];
        assert_eq!(sound.names, ["ambient/downtown"]);
        assert_eq!(sound.kind, 5);
        assert_eq!(sound.position(), [1.0, 2.0, 3.0]);
    }

    fn h() -> f32 {
        std::f32::consts::FRAC_1_SQRT_2
    }

    #[test]
    fn a_truncated_section_is_an_error_not_a_panic() {
        let bytes = sample();
        for cut in [30, bytes.len() / 2, bytes.len() - 3] {
            let mut short = bytes[..cut].to_vec();
            short.resize(bytes.len(), 0xFF);
            // Испорченная середина при целой длине: только без паники.
            let _ = LevelDocument::parse("t", &short);
            // Обрезанный файл — ошибка, а не наполовину собранный уровень.
            assert!(
                LevelDocument::parse("t", &bytes[..cut]).is_err(),
                "обрезано до {cut} байт"
            );
        }
    }
}
