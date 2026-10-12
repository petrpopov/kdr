//! Разборщик документа уровня `Parser`: чтение записей, проверки, восстановление сеток.

use super::*;

pub(super) struct Parser<'a> {
    pub(super) cursor: Cursor<'a>,
    pub(super) version: (u32, u32),
    pub(super) shared_meshes: Vec<Mesh>,
    pub(super) static_meshes: Vec<Mesh>,
    pub(super) object_placements: Vec<ObjectPlacement>,
    pub(super) deferred_object_placements: Vec<usize>,
    pub(super) effect_placements: Vec<EffectPlacement>,
    pub(super) deferred_effect_placements: Vec<usize>,
    pub(super) sound_placements: Vec<SoundPlacement>,
    pub(super) deferred_sound_placements: Vec<usize>,
    pub(super) basis: Option<BasisGeometry>,
    pub(super) lightmap: Option<LightmapAtlas>,
    pub(super) sections: Vec<SectionRecord>,
    pub(super) registry: Registry,
    pub(super) budget: DocumentBudget,
    pub(super) saw_general: bool,
    pub(super) saw_shared: bool,
    pub(super) saw_mesh: bool,
    pub(super) saw_transient: bool,
    pub(super) saw_transient_floors: bool,
    /// Сколько детей у `root`: у формата 1.0 бывает и одна `general` (c_road44 «Власти Закона»).
    pub(super) root_children: u32,
}

impl<'a> Parser<'a> {
    pub(super) fn new(level: &'a str, bytes: &'a [u8]) -> Self {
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
            sound_placements: Vec::new(),
            deferred_sound_placements: Vec::new(),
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
            root_children: 0,
        }
    }

    pub(super) fn parse(mut self) -> Result<LevelDocument, LevelError> {
        let major = self.cursor.read_u32("root")?;
        let minor = self.cursor.read_u32("root")?;
        if !ARCHIVE_VERSIONS.contains(&(major, minor)) {
            return Err(self.cursor.error(
                "root",
                0,
                LevelErrorKind::UnsupportedVersion { major, minor },
            ));
        }
        self.version = (major, minor);
        // Форматное различие 1.0/1.1 (см. ARCHIVE_VERSIONS): `root/transient` — секция формата 1.0, у 1.1 её нет вовсе, статическая геометрия целиком в `general/basis`. Требование остаётся только у той версии, которой секция положена по формату; появись она у 1.1 — читается как раньше, встречного запрета нет.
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
        // `root/transient` требуется лишь у карты 1.0 с двумя детьми корня: c_road44 «Власти Закона»
        // — 1.0 с одной `general` (геометрия, как у 1.1, вся в `general/basis`).
        let transient_expected = self.version == (1, 0) && self.root_children == 2;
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
        if transient_expected && !self.saw_transient {
            return Err(self.cursor.error(
                "root",
                self.cursor.pos,
                LevelErrorKind::BadPath {
                    expected: "root/transient".into(),
                },
            ));
        }
        if transient_expected && (!self.saw_transient_floors || self.static_meshes.is_empty()) {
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
            sound_placements: self.sound_placements,
            deferred_sound_placements: self.deferred_sound_placements,
            basis: self.basis,
            lightmap: self.lightmap,
            routes: Vec::new(),
            sections: self.sections,
            consumed: self.cursor.pos,
        })
    }

    pub(super) fn ensure_possible_count(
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

    pub(super) fn read_entry(
        &mut self,
        parent: &str,
        expected_name: Option<&[u8]>,
        mesh_target: Option<MeshTarget>,
        depth: usize,
    ) -> Result<(), LevelError> {
        let (start, name_bytes, name, path) =
            self.read_entry_header(parent, expected_name, depth)?;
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
        self.collect_leaf_payload(&path, kind, child_count, payload_start, payload)?;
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

    /// Имя записи, проверка ожидаемого имени, лимиты и полный путь `родитель/имя`; возвращает
    /// `(начало записи, байты имени, имя, путь)`.
    fn read_entry_header(
        &mut self,
        parent: &str,
        expected_name: Option<&[u8]>,
        depth: usize,
    ) -> Result<(usize, Vec<u8>, String, String), LevelError> {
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
        Ok((start, name_bytes, name, path))
    }

    /// Лист без детей и вида `0` по своему пути: размещения объектов, звуков, эффектов, базис и
    /// карта освещения.
    fn collect_leaf_payload(
        &mut self,
        path: &str,
        kind: u32,
        child_count: u32,
        payload_start: usize,
        payload: &[u8],
    ) -> Result<(), LevelError> {
        if is_static_object_path(path) && kind == 0 && child_count == 0 {
            let allocation_error = |cursor: &Cursor| {
                cursor.error(
                    path,
                    payload_start,
                    LevelErrorKind::Allocation {
                        resource: "static object placements",
                    },
                )
            };
            match self.parse_static_object_placement(path, payload_start, payload)? {
                Ok(placement) => {
                    self.object_placements
                        .try_reserve(1)
                        .map_err(|_| allocation_error(&self.cursor))?;
                    self.object_placements.push(placement);
                }
                // Записывается, а не теряется молча: что поставочный корпус теряет таким путём — см. док поля.
                Err(remainder) => {
                    self.deferred_object_placements
                        .try_reserve(1)
                        .map_err(|_| allocation_error(&self.cursor))?;
                    self.deferred_object_placements.push(remainder);
                }
            }
        }
        if is_sound_path(path) && kind == 0 && child_count == 0 {
            let allocation_error = |cursor: &Cursor| {
                cursor.error(
                    path,
                    payload_start,
                    LevelErrorKind::Allocation {
                        resource: "sound placements",
                    },
                )
            };
            match self.parse_sound_placement(path, payload_start, payload)? {
                Ok(placement) => {
                    self.sound_placements
                        .try_reserve(1)
                        .map_err(|_| allocation_error(&self.cursor))?;
                    self.sound_placements.push(placement);
                }
                Err(remainder) => {
                    self.deferred_sound_placements
                        .try_reserve(1)
                        .map_err(|_| allocation_error(&self.cursor))?;
                    self.deferred_sound_placements.push(remainder);
                }
            }
        }
        if is_effect_path(path) && kind == 0 && child_count == 0 {
            let allocation_error = |cursor: &Cursor| {
                cursor.error(
                    path,
                    payload_start,
                    LevelErrorKind::Allocation {
                        resource: "effect placements",
                    },
                )
            };
            match self.parse_effect_placement(path, payload_start, payload)? {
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
            self.basis = Some(crate::data::level::basis::parse(
                self.cursor.level,
                path,
                payload_start,
                payload,
            )?);
        }
        if path == LIGHTMAP_PATH && kind == 0 && child_count == 0 && self.lightmap.is_none() {
            self.lightmap = Some(crate::data::level::lightmap::parse(
                self.cursor.level,
                path,
                payload_start,
                payload,
            )?);
        }
        Ok(())
    }

    pub(super) fn parse_static_object_placement(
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
        // Только лист, чьи хвостовые байты — ровно одна запись индекс+матрица, является рисуемым статичным размещением. Всё остальное (более крупная отложенная запись объекта или слишком мало байт на индекс+матрицу) потребляется как инертная секция, а не валит загрузку всего уровня.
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
        // Сразу за матрицей лежит инлайновая `KeyAnimation` детали ({ДАН}) — две счётчик-дорожки ключей. Хранятся ПОЛНЫЕ дорожки (`level::keyanim::KeyTracks`): интерполяция и матрица детали в кадре берут ключи отсюда. Что следует за дорожками, порт не читает.
        let anim = parse_key_animation(payload, &mut pos, self.cursor.level, path, payload_start)?;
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
        // Проверка структуры: несёт ли более широкая запись тот же префикс? У аффинной матрицы с векторами-строками последний столбец ровно (0,0,0,1), так что это дешёвая структурная проверка на настоящих данных.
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
            anim,
            properties,
        }))
    }

    /// Читает лист `general/floors/*/effect/*`.
    ///
    /// `Ok(Err(remainder))` — запись целая, но непригодная (нет свойства `Effect` или мало хвостовых байт на мировую матрицу); она считается, а не выбрасывается.
    pub(super) fn parse_effect_placement(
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
            // Ключи и значения ASCII в каждой поставочной записи; щадящее декодирование оставляет значение модифицированного CP1251 читаемым, а не валит загрузку.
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

    /// Читает лист `general/floors/*/sound/*` — источник звука уровня.
    ///
    /// `Ok(Err(остаток))` означает «запись целая, но непригодная»: у неё нет свойства `Type` или не хватает хвоста на матрицу. Такая запись СЧИТАЕТСЯ, а не выбрасывается молча.
    ///
    /// ОТСТУПЛЕНИЕ от оригинала: `{ПСК 0x429D60}` при отсутствии ключа бросает исключение `var_not_found`, то есть у оригинала карта без `Type` вовсе не грузится. `{ВЫВ}` Порт вместо падения считает запись непрочитанной — так же, как поступает с эффектом без свойства `Effect`: ронять загрузку карты из-за одного неозвученного ящика — цена, которой оригинал не платит только потому, что его данные делались вместе с ним. Это решение ПОРТА. `{ДАН}` На поставке ключ `Type` есть у всех 233 записей, так что развилка живая только для модификаций, и её счётчик виден в диагностике загрузки уровня (`level::scene`, строка `sound source(s) unreadable`).
    pub(super) fn parse_sound_placement(
        &self,
        path: &str,
        payload_start: usize,
        payload: &[u8],
    ) -> Result<Result<SoundPlacement, usize>, LevelError> {
        let mut pos = 0usize;
        let property_count =
            read_object_u32(payload, &mut pos, self.cursor.level, path, payload_start)? as usize;
        if property_count > MAX_OBJECT_PROPERTIES {
            return Err(LevelError {
                level: self.cursor.level.into(),
                section: path.into(),
                offset: payload_start,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "sound placement properties",
                    limit: MAX_OBJECT_PROPERTIES,
                },
            });
        }
        // `{ПСК 0x4387F0}` спрашивает имя ЧЕТЫРЬМЯ написаниями подряд и берёт первое найденное: `Sounds`, `Sound`, `sounds`, `sound`. Порядок держится этим массивом, а не порядком свойств в записи. `{ДАН}` Поставка пишет только `Sound` (217 записей) и `sound` (16).
        //
        // `{ВЫВ}` Что оригинал делает с ПОВТОРОМ одного ключа — не установлено, и адреса под это нет. Известно лишь, что обе его формы поиска идут через один помощник вида `lower_bound` (`{ПСК 0x429D60}` -> `sub_41AB70`, `{ПСК 0x421E30}` -> `sub_41B020`, дальше `_M_compare`), то есть до второго вхождения поиск не доходит по устройству поиска. Отсюда вывод «побеждает первое» — вывод, а не чтение. `{ДАН}` В поставке ни одна из 233 записей не повторяет ключ, так что развилка недостижима на шипнутых картах и сверить её не с чем.
        let mut spellings: [Option<String>; 4] = [None, None, None, None];
        let mut type_value = None;
        let mut frequency = None;
        let mut floor = None;
        for _ in 0..property_count {
            let key = read_object_cstr(payload, &mut pos, self.cursor.level, path, payload_start)?;
            let value =
                read_object_cstr(payload, &mut pos, self.cursor.level, path, payload_start)?;
            // Ключи и значения у всех записей поставки ASCII; на модификации с CP1251 щадящий разбор оставляет значение читаемым вместо падения загрузки — как у эффекта.
            let value = String::from_utf8_lossy(value);
            let slot = match key {
                b"Sounds" => Some(0),
                b"Sound" => Some(1),
                b"sounds" => Some(2),
                b"sound" => Some(3),
                _ => None,
            };
            if let Some(slot) = slot {
                // Побеждает первое вхождение ЭТОГО написания, а между написаниями порядок задаёт массив ниже, а не порядок свойств в записи.
                if spellings[slot].is_none() {
                    spellings[slot] = Some(value.into_owned());
                }
                continue;
            }
            match key {
                b"Type" if type_value.is_none() => type_value = Some(value.into_owned()),
                // `{ПСК 0x422090}` — `istringstream(значение) >> float`. При неразборчивой строке оригинал оставляет в поле мусор со стека; порт берёт умолчание `1.0`, как при отсутствующем ключе. `{ВЫВ}` Это решение ПОРТА, а не чтение оригинала: воспроизводить мусор со стека нечем и незачем.
                b"Frequency" if frequency.is_none() => frequency = value.trim().parse::<f32>().ok(),
                b"floor" if floor.is_none() => floor = value.parse::<u32>().ok(),
                _ => {}
            }
        }
        let remainder = payload.len().saturating_sub(pos);
        let Some(type_value) = type_value else {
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
        let source = spellings.into_iter().flatten().next().unwrap_or_default();
        // ОТРИЦАТЕЛЬНЫЙ период пропускается намеренно: у оригинала его никто не проверяет (по трём
        // местам: запись `{ДИЗ 0x438C4A}` `movss [edi+0x20], xmm0` без `maxss`/`andps`/`comiss`;
        // разброс старта `{ДИЗ 0x420C97 … 0x420CB5}` `mulss`/`mulss`/`addss`; порог тика `[ДИЗ
        // 0x421170 … 0x421180]` `sqrtps`/`mulss`/`comiss`). `{ВЫВ}` `Frequency -5` стреляет КАЖДЫЙ
        // кадр (срок в прошлом, порог неположителен, `+= период` уводит назад); порт повторяет.
        // `{ДАН}` в поставке 200 значений целые положительные (`1`..`166`): достижимо на
        // модификации. Отсекается ТОЛЬКО нечисло (решение порта: `parse::<f32>()` берёт
        // `nan`/`inf`, поток `sub_422090` не может; `{ВЫВ}` `NaN` в поле опаснее умолчания:
        // проходил бы сравнение тика иначе, чем `comiss`).
        let frequency = frequency.filter(|value| value.is_finite()).unwrap_or(1.0);
        Ok(Ok(SoundPlacement {
            path: path.into(),
            names: split_sound_names(&source),
            source,
            kind: sound_type_code(&type_value),
            frequency,
            floor,
            world,
        }))
    }

    pub(super) fn validate_canonical_count(
        &mut self,
        path: &str,
        count: u32,
        count_offset: usize,
    ) -> Result<(), LevelError> {
        // Канон у обеих версий разный там, где формат различается: корень 1.0 = [general, transient] (5/5 карт), 1.1 = [general] (12/12). Дети `general` у карт ВЗ варьируют 4..7 (hide_fact/hover/plaza несут Global Conditions/grass_seeds/path), поэтому канон «6» уместен только для КДР-формата 1.0.
        // У «Власти Закона» есть и 1.0 с одним ребёнком корня (c_road44): корень 1.0 — 1 или 2.
        if path == "root" {
            self.root_children = count;
            if self.version == (1, 0) && count == 1 {
                return Ok(());
            }
        }
        let expected = match path {
            "root" => Some(if self.version == (1, 0) { 2 } else { 1 }),
            "root/general" => (self.version == (1, 0) && self.root_children == 2).then_some(6),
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

    pub(super) fn validate_container(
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

    pub(super) fn restore_mesh_payload(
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
