//! Читатель `root/general/basis/dat` — основной геометрии рендера уровня.
//!
//! Седьмой шаг загрузки потребляет эту секцию через `sub_418890`; из неё оригинал рисует мир, и это единственное место, где есть второй (лайтмап) набор UV. Репозитории `MASCEV04` `transient/floors/*/basis/mesh` несут ровно по одному `TexCoord2` на `[Vis.Shape]` во всём поставочном корпусе, поэтому UV лайтмапа дать не могут.
//!
//! Раскладка и корпусные данные — `crates/kdgame/recon/LEVEL-FORMAT.md`; сырые дампы — `recon/raw/sub_418890.c`, `sub_40EF70.c`, `sub_418330.c`, `sub_4182C0.c`, `sub_419C30.c`, `sub_40C280.c`, `sub_40CBF0.c`.
//!
//! Единственная тонкость раскладки: `sub_419C30` изменяет размер вектора **24-байтовых** элементов грани, но `sub_4182C0` читает из потока лишь **5 dword (20 байт)** на грань, а шестой dword в памяти ставит в `-1`. Шаг на диске поэтому 20, а не 24.

use super::document::{LevelError, LevelErrorKind};

/// Байт на дисковую запись грани (5 dword; шестой dword в памяти — рантаймовое `-1`).
const FACE_BYTES: usize = 20;
/// Байт на запись вершины, `sub_40EF70` читает её по полям как `12 + 12 + 4 + 8 + 8`.
const VERTEX_BYTES: usize = 44;
/// Имён в поставочном корпусе не больше 82 на карту; 64 Ki оставляют запас для модов, не давая враждебному счётчику вызвать неограниченное резервирование до проверки границ нагрузки.
const MAX_NAMES: usize = 64 * 1024;
/// Наибольшее имя материала в корпусе коротко; совпадает с собственным бюджетом имён внешнего архива.
const MAX_NAME_BYTES: usize = 4 * 1024;

/// Одна вершина геометрии рендера уровня (44 байта на диске).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BasisVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// Упакованный цвет / скаляр по `+24`; переносится как есть, не интерпретируется.
    pub color: u32,
    /// `UV0` — UV базовой текстуры. В поставочном корпусе тайлится далеко за `[0,1]`.
    pub uv: [f32; 2],
    /// `UV1` — UV лайтмапа. В поставочном корпусе ограничен атласом.
    pub lightmap_uv: [f32; 2],
}

/// Один треугольник (20 байт на диске).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BasisFace {
    pub indices: [u32; 3],
    /// Индекс этажа грани (`crates/kdgame/recon/ROOFS-AND-FLOORS.md`). Реальный диапазон во всём поставочном корпусе — `{1, 2}` (никогда не `0`): контейнер `root/general/floors` каждой карты имеет ровно двух именованных детей, `floor1`/`floor2`, и это поле метит грани `general/basis` одним из них — `2` лежит этажом выше `1` на каждой карте. Собственный `sub_41DB40` оригинала (зовётся на `ld_loadlevelend`) читает его напрямую: `if (face[+12] > 1) flags |= 4`, помечая подмножество верхних этажей, которое прячет кнопка «крыша» в HUD.
    pub flags: u32,
    /// Индекс в [`BasisGeometry::names`]. `max` равен `names.len() - 1` на каждой поставочной карте.
    pub material: u32,
}

/// Декодированная секция `general/basis`.
#[derive(Debug, Clone, PartialEq)]
pub struct BasisGeometry {
    /// `{major, minor}`, когда нагрузка открывается явным маркером версии `-1`, иначе `(0, 0)`. Каждая поставочная карта — `(0, 0)`.
    pub version: (u32, u32),
    /// Имена материалов/шейдеров; грани индексируют эту таблицу.
    pub names: Vec<String>,
    pub faces: Vec<BasisFace>,
    pub vertices: Vec<BasisVertex>,
    /// AABB, выведенный так, как делает `sub_418890` при `major <= 1`: расширение по трём вершинам каждой грани (`sub_40CBF0`). Оба угла нулевые, когда граней нет.
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    /// Размер хвостового октодерева `load_helper`, которое ничему рисуемому не нужно. Записывается, не разбирается.
    pub trailer_bytes: usize,
    /// Вершины, чьё базовое UV имело нечисловую компоненту и было обнулено. Ноль на каждой поставочной карте.
    pub sanitized_uvs: usize,
    /// Вершины, чьё UV лайтмапа имело нечисловую компоненту и было обнулено. **Ненулевое на 26 из 32 поставочных карт** (от 3 до 354 компонент на карту из десятков тысяч), так что это обычные поставочные данные, а не порча: такие вершины просто не несут назначения лайтмапа. Оригинал эти поля никогда не проверяет, поэтому отказ загружать уровень сделал бы порт строго слабее движка; обнуление держит NaN вне вершинного буфера.
    pub sanitized_lightmap_uvs: usize,
    /// Пересчёт второго набора UV вершины обратно в координаты ФАЙЛА уровня, по материалу (индекс — как у [`Self::names`]): `(scale.u, scale.v, offset.u, offset.v)`, `file = uv · scale + offset`. Пусто у `.mllev`: там второй набор вершины и есть файловый (атлас лежит в файле целиком). У `.bsp` доремастера у каждого материала свой лайтмап, порт сложил их в один атлас и пересчитал UV1 ([`super::bsp`]); слой, который движок читает по второму набору UV (сложенный на вторую текстурную стадию), должен видеть исходные координаты, а не атласные.
    pub lightmap_uv_to_file: Vec<[f32; 4]>,
}

impl BasisGeometry {
    /// [`Self::lightmap_uv_to_file`] материала; без записи — тождество.
    #[must_use]
    pub fn lightmap_uv_to_file(&self, material: u32) -> [f32; 4] {
        self.lightmap_uv_to_file
            .get(material as usize)
            .copied()
            .unwrap_or([1.0, 1.0, 0.0, 0.0])
    }

    /// Имя материала/шейдера, к которому привязана грань.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn material_name(&self, face: &BasisFace) -> Option<&str> {
        self.names.get(face.material as usize).map(String::as_str)
    }
}

/// Курсор по нагрузке, сообщающий смещения в координатах внешнего документа.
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
    /// Отвергает заявленное число элементов, не помещающееся в нагрузку, ДО резервирования под него, так что враждебный счётчик даёт ошибку `Truncated`, а не многогигабайтную аллокацию.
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

/// Декодирует нагрузку `root/general/basis/dat`.
///
/// # Errors
/// Структурированная [`LevelError`] — паники никогда — на усечённую нагрузку, счётчик, выходящий за неё, индекс грани вне таблицы вершин (на что `sub_418890` бросает `out_of_range`), материал грани вне таблицы имён или нечисловую позицию вершины.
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

    // Поле 1: `i32 v`. `-1` вводит явный {major, minor}; иначе `v` И ЕСТЬ число имён, а версия неявно 0.0 (каждая поставочная карта идёт этой веткой).
    let first = reader.u32()? as i32;
    let (version, name_count) = if first == -1 {
        let major = reader.u32()?;
        let minor = reader.u32()?;
        ((major, minor), reader.u32()?)
    } else {
        ((0, 0), first as u32)
    };

    // Поле 2: таблица имён материалов/шейдеров. `sub_40C280` изменяет размер до `name_count`, затем `sub_418330` читает по одной NUL-терминированной строке на слот.
    if name_count as usize > MAX_NAMES {
        return Err(reader.error(LevelErrorKind::ResourceLimit {
            resource: "basis material names",
            limit: MAX_NAMES,
        }));
    }
    // Каждое имя стоит минимум своего NUL, так что счётчик не может превышать оставшиеся байты.
    let name_count = reader.checked_count(name_count, 1)?;
    let mut names: Vec<String> = Vec::new();
    reader.reserve(&mut names, name_count, "basis material names")?;
    for _ in 0..name_count {
        names.push(reader.cstr()?);
    }

    // Поля 3-4: таблица граней, 20 байт на запись на диске.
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

    // Поля 5-6: таблица вершин, 44 байта на запись (`sub_40EF70`).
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
        // Нечисловая ПОЗИЦИЯ отравила бы выведенный AABB и вершинный буфер, а ни на одной поставочной карте её нет, поэтому остаётся жёсткой ошибкой. Нечисловые UV — другое дело: они встречаются в настоящих поставочных UV лайтмапа (см. `sanitized_lightmap_uvs`), поэтому обнуляются, а не отвергаются.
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

    // Поле 7: октодерево `load_helper`. Записывается, не разбирается — рисуемому оно не нужно.
    let trailer_bytes = reader.remaining();

    // Проверка перекрёстных ссылок, на которые опирается оригинал. `sub_418890` бросает `out_of_range` на индекс грани за таблицей вершин; индекс материала там не проверяется, но порт индексирует им `names`, и корпус показывает, что он всегда в диапазоне.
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

    // Границы ровно так, как их выводит `sub_418890` при `major <= 1`: расширение по трём вершинам каждой грани. Вершины, на которые не ссылается ни одна грань, вклада не дают.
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
        lightmap_uv_to_file: Vec::new(),
    })
}
