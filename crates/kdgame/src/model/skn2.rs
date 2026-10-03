//! Читатель `.SKIN` (`SKN2`) — собственного бинарного формата скина kdgame. Это формат `kdgame.exe`, а не `vis_mesh.dll`: движок грузит меши как `MASCEV04` `Storage::Repository` (`/meshes/<name>.masce`, не шипнуты вовсе), а `.SKIN` игра разбирает сама до передачи геометрии движку. Полный вывод, побайтовая валидация и дерево вызовов (`sub_43BFEA` → `sub_455D00` → `sub_4B2140`/`sub_4B1E80`/`sub_455950`) — `crates/vis_mesh/recon/SKN2-FORMAT.md`; модуль — прямая транскрипция закреплённой раскладки.
//!
//! # Чего в файле НЕТ
//!
//! `.SKIN` не несёт преобразований костей и иерархии родителей — только различные имена костей из bind-записей вершин (`SKN2-FORMAT.md`, «Bone / node set»). Скелет (преобразования + иерархия) — в парном `.SKEL`, читаемом соседним модулем (`crates/kdgame/src/model/skel.rs`); преобразований здесь не выдумывать.
//!
//! # Диспетчер по magic
//!
//! `sub_43BF40` различает три формата по первым пяти байтам ([ДИЗ 0x43BF40, копия `/tmp/kdgame_kdr102.exe`): закреплённый `SKN2\0`, старый бинарный `SKIN\0` (`strcmp(buf, "SKIN")` — тот же заголовок и тот же читатель кусков `sub_4B2140`, другая секция скининга, читаемая `sub_456190`/`sub_456070` и транскодируемая в SKN2-форму `sub_454B60`) и текстовый `"Skin "` со своим третьим загрузчиком (`sub_458FB0`/`sub_459C30`), который этот читатель не реализует. Документ формата, ограниченный 203 шипнутыми файлами `datavz/**/Skins/`, нашёл ровно один файл со старым magic (`Vehicles/chmo.SKIN`, байты `"Skin "`). Обход ВСЕГО корпуса из 614 `.SKIN` дал 72 файла с `"SKIN\0"` (без пробела) в `kdr_animations/**` — восемь из них `item_model` выпадающих предметов (money, case, moneycase, notebook, old_key, old_weapon, sapper_armor, reactor_small) и запасной `What_is`; поэтому KDR-102 научил читатель старой бинарной раскладке: куски разбираются тем же кодом, секция скининга по записям транскодируется в ту же форму [`Skinning`] ([ДАН] byte-follower проверил раскладку на всех 72 файлах до точного EOF и закрепил семантику записей — цель `(piece, vertex)`, веса вершины в сумме 1.0 — по всему корпусу). Текстовый `"Skin "` остаётся [`SkinErrorKind::UnrecognizedMagic`].
//!
//! # Раскладка формата (little-endian, `SKN2-FORMAT.md`)
//!
//! ```text
//! magic "SKN2\0" (5B) | payloadSize:u32 | version:u32 (must be 0x8001) | pieceCount:u32
//! pieceCount × {
//!     nameLen:u32, name (nameLen B, no NUL)
//!     vertexCount:u32, vertexCount × { position:f32[3] normal:f32[3] uv:f32[2] }  (32B/vertex)
//!     indexCount:u32 (a multiple of 3), indexCount × u16 (every index < vertexCount)
//! }
//! bucketCounts:u32[5]   (# verts with 1..5 bone influences; Σ == bindCount)
//! blockB:u32[5]         (aux offset/stride table, not needed to parse — kept verbatim)
//! aux:u32                (sub_455950 v50, not needed to parse — kept verbatim)
//! for k in 0..5: bucketCounts[k] × (5*(k+1) raw f32)   ("5 floats per bone influence")
//! bindCount:u32          (== total vertex count across every piece)
//! bindCount × { boneSlot: STRING[5] (empty = unused), pad0:u32, pad1:u32 }
//! -- EOF: cursor must equal the byte length exactly --
//! ```
//!
//! Строки везде — `u32` длина + сырые байты БЕЗ NUL, в отличие от читателей архивов этого крейта (`level/document.rs`), читающих C-строки с NUL: конвенции не смешивать.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

/// Закреплённый тег `sub_43BFEA`: 4 буквы + явный NUL (`fwrites 5 bytes`), а не чтение C-строки с NUL.
const SKN2_MAGIC: [u8; 5] = *b"SKN2\0";
/// Старый бинарный тег: второй `strcmp` `sub_43BF40` сравнивает те же 5 прочитанных байт с `"SKIN"` (NUL делает её C-строкой). Заголовок и кусок как у `SKN2`, другая секция скининга ([`Skin::parse`]).
const LEGACY_MAGIC: [u8; 5] = *b"SKIN\0";
/// Единственная версия, для которой `sub_455D00` читает геометрию; все 540 шипнутых `SKN2` (оба дерева `.SKIN`) несут именно её.
const VERSION: u32 = 0x8001;
/// Байт на вершину на диске: `position:f32[3]` + `normal:f32[3]` + `uv:f32[2]`.
const VERTEX_BYTES: usize = 32;
/// Корзины числа влияний: вершины со скинингом на 1..5 костей.
const INFLUENCE_BUCKETS: usize = 5;
/// Слотов имён костей в bind-записи вершины.
const BONE_SLOTS: usize = 5;
/// Одна старая запись скининга: 7 dword — мусор экспортёра `u32`, `offset:f32[3]`, `weight:f32`, затем цель `(piece, vertex)` ([ДАН] замер по всему шипнутому старому корпусу).
const LEGACY_ENTRY_BYTES: usize = 28;
/// Где цель-кусок записи в 28-байтовой записи.
const LEGACY_ENTRY_PIECE_OFFSET: usize = 20;
/// Где цель-вершина записи в 28-байтовой записи.
const LEGACY_ENTRY_VERTEX_OFFSET: usize = 24;

/// Максимум корпуса — 18 кусков (`bik14.SKIN` один имеет 1); большой запас для модов, но битый счётчик не вызывает неограниченного резервирования до всякой валидации.
const MAX_PIECES: usize = 4_096;
/// Максимум корпуса — 14 779 вершин в куске.
const MAX_VERTICES_PER_PIECE: usize = 1_000_000;
/// Максимум корпуса — 55 575 индексов в куске (кратно 3, проверяется отдельно).
const MAX_INDICES_PER_PIECE: usize = 3_000_000;
/// Максимум корпуса для имени (куска-материала или кости) — 31 байт.
const MAX_NAME_BYTES: usize = 4 * 1024;
/// `bindCount` равен общему числу вершин по всем кускам; максимум корпуса 15 761.
const MAX_BIND_COUNT: usize = 1_000_000;

/// Одна вершина на диске: нейтральные к рендеру position/normal/uv как хранятся. Движок перенормирует `normal` при загрузке (`fsqrt`), читатель хранит как есть — по конвенции [`crate::model`]: читатель — верная транскрипция, а не частичная реализация движка.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkinVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

/// Кусок: геометрия `sub_4B1E80`. Имя куска — и имя материала: `SKN2` отдельного списка материалов не несёт (модуль, «Чего в файле НЕТ»).
#[derive(Debug, Clone, PartialEq)]
pub struct SkinPiece {
    pub name: String,
    /// Пусто у некоторых шипнутых кусков (`Vehicles/drone.SKIN`) — допустимые данные, не ошибка.
    pub vertices: Vec<SkinVertex>,
    /// Список треугольников; `len() % 3 == 0` и каждый индекс `< vertices.len()` — оба проверяются при чтении.
    pub indices: Vec<u16>,
}

/// Сырая запись весов вершины корзины `bucketCounts[k]`: `5 * (k + 1)` float, по 5 на влияние кости. `SKN2-FORMAT.md` документирует существование блока и ширину записи, но не смысл 5 float ВНУТРИ одного влияния («не нужно для разбора» относится лишь к `blockB`/`aux`; подструктура весов тоже нигде не закреплена) — поэтому группа хранится недифференцированной, а не разгадана по полям.
pub type SkinWeightEntry = Vec<f32>;

/// Bind-запись вершины: на какие кости (по имени) она заскинена. САМА веса не несёт: вес лежит в отдельной корзине, куда число влияний вершины её помещает (`Skinning::weight_blocks`); запись — чистый поиск по имени.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoneBind {
    /// До 5 слотов имён костей; пустая строка — неиспользуемый слот (влияний меньше 5).
    pub bone_slots: [String; BONE_SLOTS],
    pub pad0: u32,
    pub pad1: u32,
}

/// Секция скининга (`sub_455950`), один раз на файл, после всех кусков.
#[derive(Debug, Clone, PartialEq)]
pub struct Skinning {
    /// `bucket_counts[k]` — число вершин на `k + 1` костей; `Σ == bind_count`.
    pub bucket_counts: [u32; INFLUENCE_BUCKETS],
    /// Вспомогательная таблица смещений/шагов, которую `sub_455950` пересобирает в рантайме; хранится как есть, без истолкования (формат: «не нужно для разбора»).
    pub block_b: [u32; INFLUENCE_BUCKETS],
    /// Локальная `v50` из `sub_455950`; как есть, без истолкования.
    pub aux: u32,
    /// `weight_blocks[k]` — `bucket_counts[k]` записей, по одной на вершину корзины.
    pub weight_blocks: [Vec<SkinWeightEntry>; INFLUENCE_BUCKETS],
    /// По записи на вершину всего файла (`bind_count`, она же `Σ bucket_counts`).
    pub binds: Vec<BoneBind>,
}

/// Целиком разобранный `.SKIN`.
#[derive(Debug, Clone, PartialEq)]
pub struct Skin {
    /// `fileSize - 9` из файла, сверяется с настоящей оставшейся длиной.
    pub payload_size: u32,
    pub version: u32,
    pub pieces: Vec<SkinPiece>,
    pub skinning: Skinning,
}

impl Skin {
    /// Разбирает один целый буфер `.SKIN`; `name` — подпись вызывающего (путь или stem) в каждой ошибке ради контекста (как [`crate::logic::grid::Grid::parse`]). Читаются оба шипнутых бинарных формата: закреплённый `SKN2\0` и старый `SKIN\0`, куски которого разбираются так же, а секция по записям транскодируется в [`Skinning`] («Диспетчер по magic»). Текстовый `"Skin "` — третий загрузчик оригинала ([ДИЗ 0x43BF40], ветка `sub_458FB0`/`sub_459C30`) — остаётся [`SkinErrorKind::UnrecognizedMagic`].
    pub fn parse(name: &str, bytes: &[u8]) -> Result<Self, SkinError> {
        // Короче собственных 5 байт magic — усечение при любом формате: читатель SKN2 всегда отвергал его через `Cursor::take`, на этом исходе держатся оба корпусных гейта для обрезаний короче magic.
        if bytes.len() < SKN2_MAGIC.len() {
            return Err(Parser {
                cursor: Cursor::new(name, bytes),
            }
            .cursor
            .error(
                0,
                SkinErrorKind::Truncated {
                    field: "magic",
                    needed: SKN2_MAGIC.len(),
                    remaining: bytes.len(),
                },
            ));
        }
        let parser = Parser {
            cursor: Cursor::new(name, bytes),
        };
        if bytes.starts_with(&SKN2_MAGIC) {
            parser.parse_skn2()
        } else if bytes.starts_with(&LEGACY_MAGIC) {
            parser.parse_legacy()
        } else {
            let mut got = [0u8; 5];
            got.copy_from_slice(&bytes[..5]);
            Err(parser
                .cursor
                .error(0, SkinErrorKind::UnrecognizedMagic { got }))
        }
    }

    /// Сумма вершин всех кусков — чему обязаны равняться `bind_count` скининга и сумма счётчиков корзин, проверяется при разборе.
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.pieces.iter().map(|piece| piece.vertices.len()).sum()
    }

    /// Различные непустые имена костей из bind-записей — «набор узлов» формата. Преобразований и родителей по одному `.SKIN` НЕ известно (модуль).
    #[must_use]
    pub fn bone_names(&self) -> BTreeSet<&str> {
        self.skinning
            .binds
            .iter()
            .flat_map(|bind| bind.bone_slots.iter())
            .filter(|slot| !slot.is_empty())
            .map(String::as_str)
            .collect()
    }
}

/// Ошибка контекстного читателя `.SKIN`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkinError {
    pub name: String,
    pub offset: usize,
    pub kind: SkinErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkinErrorKind {
    /// Осталось меньше байт, чем нужно названному полю.
    Truncated {
        field: &'static str,
        needed: usize,
        remaining: usize,
    },
    /// Первые 5 байт — не закреплённый `SKN2\0` и не старый бинарный `SKIN\0`. Оставшийся шипнутый формат — текстовый `"Skin "`, 2 файла — имеет в оригинале третий загрузчик ([ДИЗ 0x43BF40]) и остаётся различимой `Err`, а не догадкой.
    UnrecognizedMagic { got: [u8; 5] },
    /// `sub_455D00` читает геометрию только при `version == 0x8001`; все шипнутые `SKN2` несут его, любое иное — неподдерживаемое, а не молча пустое.
    UnsupportedVersion { got: u32 },
    /// `payloadSize` (по смещению `0x05`) обязан равняться `fileSize - 9`.
    PayloadSizeMismatch { expected: usize, got: u32 },
    /// `indexCount` куска не кратен 3 (не список треугольников).
    IndexCountNotAMultipleOfThree { piece: usize, got: u32 },
    /// Индекс куска адресует вершину, которой у куска нет.
    IndexOutOfRange {
        piece: usize,
        index: u16,
        vertex_count: u32,
    },
    /// Старая запись скининга целит в несуществующий `(piece, vertex)`. Оригинал бросает `std::out_of_range` там же ([ДИЗ 0x452450], `__stl_throw_out_of_range("vector")`); битый файл отвергается, а не приближается.
    InfluenceTargetOutOfRange {
        piece: u32,
        vertex: u32,
        piece_count: usize,
        vertex_count: u32,
    },
    /// `bindCount` обязан равняться `Σ bucketCounts` (и транзитивно общему числу вершин, [`Skin::vertex_count`]).
    BindCountMismatch { bucket_sum: u32, got: u32 },
    /// Остались байты после всех документированных полей — сильнейшее свидетельство, что формат понят точно, а не приблизительно: корпусный гейт требует нуля везде, где файл принят.
    TrailingBytes { remaining: usize },
    /// Объявленный счётчик превышает разумный потолок читателя; отвергается до выделения памяти (размеры потолков — `MAX_*` по замерам корпуса).
    ResourceLimit {
        resource: &'static str,
        limit: usize,
    },
}

impl fmt::Display for SkinError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} (offset 0x{:X}): ", self.name, self.offset)?;
        match &self.kind {
            SkinErrorKind::Truncated {
                field,
                needed,
                remaining,
            } => write!(
                formatter,
                "truncated reading {field}: need {needed} bytes, have {remaining}"
            ),
            SkinErrorKind::UnrecognizedMagic { got } => {
                write!(formatter, "not the SKN2 binary format (magic {got:02X?})")
            }
            SkinErrorKind::UnsupportedVersion { got } => {
                write!(formatter, "unsupported version 0x{got:X} (expected 0x8001)")
            }
            SkinErrorKind::PayloadSizeMismatch { expected, got } => write!(
                formatter,
                "payloadSize declares {got} bytes but the file holds {expected}"
            ),
            SkinErrorKind::IndexCountNotAMultipleOfThree { piece, got } => write!(
                formatter,
                "piece {piece}: indexCount {got} is not a multiple of 3"
            ),
            SkinErrorKind::IndexOutOfRange {
                piece,
                index,
                vertex_count,
            } => write!(
                formatter,
                "piece {piece}: index {index} outside {vertex_count} vertices"
            ),
            SkinErrorKind::InfluenceTargetOutOfRange {
                piece,
                vertex,
                piece_count,
                vertex_count,
            } => write!(
                formatter,
                "skinning entry targets vertex {vertex} of piece {piece} outside {piece_count} \
                 pieces / {vertex_count} vertices"
            ),
            SkinErrorKind::BindCountMismatch { bucket_sum, got } => write!(
                formatter,
                "bindCount {got} disagrees with the bucket counts' sum {bucket_sum}"
            ),
            SkinErrorKind::TrailingBytes { remaining } => {
                write!(formatter, "{remaining} trailing bytes")
            }
            SkinErrorKind::ResourceLimit { resource, limit } => {
                write!(formatter, "{resource} exceeds reader limit {limit}")
            }
        }
    }
}

impl Error for SkinError {}

struct Cursor<'a> {
    name: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(name: &'a str, bytes: &'a [u8]) -> Self {
        Self {
            name,
            bytes,
            pos: 0,
        }
    }

    fn remaining(&self) -> usize {
        self.bytes.len() - self.pos
    }

    fn error(&self, offset: usize, kind: SkinErrorKind) -> SkinError {
        SkinError {
            name: self.name.to_owned(),
            offset,
            kind,
        }
    }

    fn take(&mut self, field: &'static str, len: usize) -> Result<&'a [u8], SkinError> {
        let start = self.pos;
        let remaining = self.remaining();
        if remaining < len {
            return Err(self.error(
                start,
                SkinErrorKind::Truncated {
                    field,
                    needed: len,
                    remaining,
                },
            ));
        }
        self.pos = start + len;
        Ok(&self.bytes[start..self.pos])
    }

    fn read_u32(&mut self, field: &'static str) -> Result<u32, SkinError> {
        let bytes = self.take(field, 4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_u16(&mut self, field: &'static str) -> Result<u16, SkinError> {
        let bytes = self.take(field, 2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn read_f32(&mut self, field: &'static str) -> Result<f32, SkinError> {
        let bytes = self.take(field, 4)?;
        Ok(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// `u32` длина + сырые байты, без NUL — строковая конвенция формата (в отличие от C-строк с NUL читателей архивов).
    fn read_string(&mut self, field: &'static str) -> Result<String, SkinError> {
        let start = self.pos;
        let len = self.read_u32(field)? as usize;
        if len > MAX_NAME_BYTES {
            return Err(self.error(
                start,
                SkinErrorKind::ResourceLimit {
                    resource: field,
                    limit: MAX_NAME_BYTES,
                },
            ));
        }
        let bytes = self.take(field, len)?;
        // Шипнутые имена — ASCII (имена материалов, идентификаторы костей Biped); lossy UTF-8 оставляет читаемым не-ASCII имя мода вместо отказа всего файла.
        Ok(String::from_utf8_lossy(bytes).into_owned())
    }
}

struct Parser<'a> {
    cursor: Cursor<'a>,
}

/// Одна старая 28-байтовая запись скининга после разбора: кость — из записи-хозяина, цель `(piece, vertex)` и вес — из самой записи; первый dword (мусор указателя кучи экспортёра, оригинал его не читает) отбрасывается при разборе.
struct LegacyInfluence {
    bone: String,
    offset: [f32; 3],
    weight: f32,
}

impl Parser<'_> {
    /// Путь SKN2: magic уже разобран, читается закреплённая раскладка ([`Skin::parse`], поведение без изменений).
    fn parse_skn2(mut self) -> Result<Skin, SkinError> {
        self.cursor.take("magic", 5)?;
        let (payload_size, version) = self.parse_header()?;
        let pieces = self.parse_pieces()?;
        let skinning = self.parse_skinning(&pieces)?;
        self.finish(payload_size, version, pieces, skinning)
    }

    /// Путь старого бинарного: заголовок и раскладка кусков те же — оригинал читает куски ТЕМ ЖЕ вызовом `sub_4B2140` в обеих ветках ([ДИЗ 0x456280]), затем секция скининга по записям транскодируется в SKN2-форму, как собственный транскод оригинала ([ПСК 0x454B60] + [ДИЗ 0x452450..0x452CD0]).
    fn parse_legacy(mut self) -> Result<Skin, SkinError> {
        self.cursor.take("magic", 5)?;
        let (payload_size, version) = self.parse_header()?;
        let pieces = self.parse_pieces()?;
        let skinning = self.parse_legacy_skinning(&pieces)?;
        self.finish(payload_size, version, pieces, skinning)
    }

    /// Два поля, общие для форматов после magic: `payloadSize` (сверяется с реальной оставшейся длиной) и версия, по которой оба читателя гейтят геометрию.
    fn parse_header(&mut self) -> Result<(u32, u32), SkinError> {
        let payload_size_offset = self.cursor.pos;
        let payload_size = self.cursor.read_u32("payloadSize")?;
        let expected_payload_size = self.cursor.bytes.len() - self.cursor.pos;
        if payload_size as usize != expected_payload_size {
            return Err(self.cursor.error(
                payload_size_offset,
                SkinErrorKind::PayloadSizeMismatch {
                    expected: expected_payload_size,
                    got: payload_size,
                },
            ));
        }

        let version_offset = self.cursor.pos;
        let version = self.cursor.read_u32("version")?;
        if version != VERSION {
            return Err(self.cursor.error(
                version_offset,
                SkinErrorKind::UnsupportedVersion { got: version },
            ));
        }
        Ok((payload_size, version))
    }

    /// Секция кусков обоих форматов: цикл `sub_4B2140`, на диске байт-в-байт одинаков.
    fn parse_pieces(&mut self) -> Result<Vec<SkinPiece>, SkinError> {
        let piece_count = self.read_bounded_count("pieceCount", MAX_PIECES)?;
        let mut pieces = Vec::with_capacity(piece_count);
        for index in 0..piece_count {
            pieces.push(self.parse_piece(index)?);
        }
        Ok(pieces)
    }

    /// Общий хвост: точность EOF, затем собранный [`Skin`].
    fn finish(
        self,
        payload_size: u32,
        version: u32,
        pieces: Vec<SkinPiece>,
        skinning: Skinning,
    ) -> Result<Skin, SkinError> {
        if self.cursor.remaining() != 0 {
            let offset = self.cursor.pos;
            return Err(self.cursor.error(
                offset,
                SkinErrorKind::TrailingBytes {
                    remaining: self.cursor.remaining(),
                },
            ));
        }
        Ok(Skin {
            payload_size,
            version,
            pieces,
            skinning,
        })
    }

    /// Старая секция скининга (`sub_456190`/`sub_456070`): `u32 recordCount`, затем записи из имени кости и сырых 28-байтовых записей. Каждая запись несёт СВОЮ цель `(piece, vertex)` ([ДАН]: веса вершины в сумме 1.0 по всему шипнутому старому корпусу), поэтому транскодированный [`Skinning`] группирует записи по вершине в один bind с числом слотов, равным числу влияний вершины, в порядке файла — как построители корзин оригинала ([ПСК 0x454B60], [ДИЗ 0x452450..0x452CD0]).
    ///
    /// Два замеренных факта корпуса закреплены как поведение, не ошибка: вершина с БОЛЕЕ чем пятью влияниями не получает bind вовсе (у оригинала построители корзин только для k = 1..5, такие вершины остаются непривязанными и рисуются в origin — единственная в корпусе одна вершина `businesswoman.SKIN`); `blockB` выходит таблицей смещений корзин (исключающие префиксные суммы счётчиков), которую транскод пишет рядом со счётчиками; `aux` источника в старом формате не имеет и остаётся нулём; оба поля дальше не истолковываются. Первый dword 28-байтовой записи — мусор экспортёра (указатели кучи в шипнутых файлах), оригинал его не читает, он отбрасывается.
    fn parse_legacy_skinning(&mut self, pieces: &[SkinPiece]) -> Result<Skinning, SkinError> {
        let record_count = self.read_bounded_count("legacy.recordCount", MAX_BIND_COUNT)?;
        // BTreeMap: транскодированные bind выходят детерминированно по возрастанию (piece, vertex). Порядок оригинала иной (по корзинам, внутри — порядок файла); рендер копит каждую вершину независимо, порядок поведения не несёт ([ВЫВ]: `SkinMesh::build` отображает каждый bind на свою вершину).
        let mut grouped: BTreeMap<(u32, u32), Vec<LegacyInfluence>> = BTreeMap::new();
        for _ in 0..record_count {
            let bone = self.cursor.read_string("legacy.bone")?;
            let entry_count = self.read_bounded_count("legacy.entryCount", MAX_BIND_COUNT)?;
            for _ in 0..entry_count {
                let bytes = self.cursor.take("legacy.entry", LEGACY_ENTRY_BYTES)?;
                let read_u32 = |at: usize| {
                    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
                };
                let read_f32 = |at: usize| {
                    f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
                };
                let piece = read_u32(LEGACY_ENTRY_PIECE_OFFSET);
                let vertex = read_u32(LEGACY_ENTRY_VERTEX_OFFSET);
                let vertex_count = pieces.get(piece as usize).map_or(
                    // Цель-кусок, которого нет, не имеет числа вершин для отчёта; через ту же ошибку выводится сам индекс куска.
                    0,
                    |piece| piece.vertices.len(),
                );
                if piece as usize >= pieces.len() || vertex as usize >= vertex_count {
                    return Err(self.cursor.error(
                        self.cursor.pos,
                        SkinErrorKind::InfluenceTargetOutOfRange {
                            piece,
                            vertex,
                            piece_count: pieces.len(),
                            vertex_count: vertex_count as u32,
                        },
                    ));
                }
                grouped
                    .entry((piece, vertex))
                    .or_default()
                    .push(LegacyInfluence {
                        bone: bone.clone(),
                        offset: [read_f32(4), read_f32(8), read_f32(12)],
                        weight: read_f32(16),
                    });
            }
        }

        let mut bucket_counts = [0u32; INFLUENCE_BUCKETS];
        let mut weight_blocks: [Vec<SkinWeightEntry>; INFLUENCE_BUCKETS] = Default::default();
        let mut binds = Vec::new();
        for ((piece, vertex), influences) in grouped {
            let influence_count = influences.len();
            // `SkinMesh::build` читает слоты костей префиксом: k заполненных слотов выбирают корзину весов k-влияний. У транскода оригинала построители только для k = 1..5, вершины сверх остаются непривязанными — воспроизведено пропуском.
            if influence_count == 0 || influence_count > INFLUENCE_BUCKETS {
                continue;
            }
            bucket_counts[influence_count - 1] += 1;
            let mut bone_slots: [String; BONE_SLOTS] = Default::default();
            let mut entry = Vec::with_capacity(5 * influence_count);
            for (slot_index, influence) in influences.into_iter().enumerate() {
                bone_slots[slot_index] = influence.bone;
                entry.extend_from_slice(&[
                    influence.offset[0],
                    influence.offset[1],
                    influence.offset[2],
                    influence.weight,
                    // Пятый float: построитель оригинала пишет явный ноль ([ДИЗ 0x452450] `*(a5 + 4*v20 + 16) = 0`), и на всём шипнутом корпусе SKN2 он тоже побитово ноль.
                    0.0,
                ]);
            }
            weight_blocks[influence_count - 1].push(entry);
            binds.push(BoneBind {
                bone_slots,
                pad0: piece,
                pad1: vertex,
            });
        }

        // `blockB`, как строит транскод: бегущие смещения перед каждой корзиной ([ПСК 0x454B60] пишет кумулятивные суммы вслед за счётчиками корзин).
        let mut block_b = [0u32; INFLUENCE_BUCKETS];
        let mut running_total = 0u32;
        for (slot, count) in block_b.iter_mut().zip(bucket_counts) {
            *slot = running_total;
            running_total += count;
        }

        Ok(Skinning {
            bucket_counts,
            block_b,
            // В `aux` не идёт ни одно поле старого формата; дальше его никто не читает.
            aux: 0,
            weight_blocks,
            binds,
        })
    }

    /// Читает `u32`-счётчик и отвергает его (до любого выделения памяти), если он выше `limit`.
    fn read_bounded_count(
        &mut self,
        field: &'static str,
        limit: usize,
    ) -> Result<usize, SkinError> {
        let offset = self.cursor.pos;
        let count = self.cursor.read_u32(field)? as usize;
        if count > limit {
            return Err(self.cursor.error(
                offset,
                SkinErrorKind::ResourceLimit {
                    resource: field,
                    limit,
                },
            ));
        }
        Ok(count)
    }

    fn parse_piece(&mut self, piece_index: usize) -> Result<SkinPiece, SkinError> {
        let name = self.cursor.read_string("piece.name")?;

        let vertex_count = self.read_bounded_count("piece.vertexCount", MAX_VERTICES_PER_PIECE)?;
        let mut vertices = Vec::with_capacity(vertex_count);
        for _ in 0..vertex_count {
            let bytes = self.cursor.take("piece.vertex", VERTEX_BYTES)?;
            let f = |at: usize| -> f32 {
                f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
            };
            vertices.push(SkinVertex {
                position: [f(0), f(4), f(8)],
                normal: [f(12), f(16), f(20)],
                uv: [f(24), f(28)],
            });
        }

        let index_count_offset = self.cursor.pos;
        let index_count = self.read_bounded_count("piece.indexCount", MAX_INDICES_PER_PIECE)?;
        if index_count % 3 != 0 {
            return Err(self.cursor.error(
                index_count_offset,
                SkinErrorKind::IndexCountNotAMultipleOfThree {
                    piece: piece_index,
                    got: index_count as u32,
                },
            ));
        }
        let mut indices = Vec::with_capacity(index_count);
        for _ in 0..index_count {
            let offset = self.cursor.pos;
            let index = self.cursor.read_u16("piece.index")?;
            if u32::from(index) >= vertex_count as u32 {
                return Err(self.cursor.error(
                    offset,
                    SkinErrorKind::IndexOutOfRange {
                        piece: piece_index,
                        index,
                        vertex_count: vertex_count as u32,
                    },
                ));
            }
            indices.push(index);
        }

        Ok(SkinPiece {
            name,
            vertices,
            indices,
        })
    }

    fn parse_skinning(&mut self, pieces: &[SkinPiece]) -> Result<Skinning, SkinError> {
        let mut bucket_counts = [0u32; INFLUENCE_BUCKETS];
        for slot in &mut bucket_counts {
            *slot = self.cursor.read_u32("skinning.bucketCounts")?;
        }
        let mut block_b = [0u32; INFLUENCE_BUCKETS];
        for slot in &mut block_b {
            *slot = self.cursor.read_u32("skinning.blockB")?;
        }
        let aux = self.cursor.read_u32("skinning.aux")?;

        // `Default::default()` для массива `Vec` нужен ручной сборкой (`Vec` не `Copy`).
        let mut weight_blocks: [Vec<SkinWeightEntry>; INFLUENCE_BUCKETS] = Default::default();
        for (influence_index, block) in weight_blocks.iter_mut().enumerate() {
            let count = bucket_counts[influence_index] as usize;
            if count > MAX_BIND_COUNT {
                return Err(self.cursor.error(
                    self.cursor.pos,
                    SkinErrorKind::ResourceLimit {
                        resource: "skinning.bucketCounts",
                        limit: MAX_BIND_COUNT,
                    },
                ));
            }
            let floats_per_entry = 5 * (influence_index + 1);
            let mut entries = Vec::with_capacity(count);
            for _ in 0..count {
                let mut entry = Vec::with_capacity(floats_per_entry);
                for _ in 0..floats_per_entry {
                    entry.push(self.cursor.read_f32("skinning.weightBlock")?);
                }
                entries.push(entry);
            }
            *block = entries;
        }

        // `SKN2-FORMAT.md` закрепляет ДВА равенства, которые замер корпуса (все 540 шипнутых `SKN2`, включая 241 с более чем одним куском) нашёл выполняющимися вместе: `bindCount == Σ bucketCounts` и оба `==` общему числу вершин по всем кускам. Проверка — одним условием: на реальных данных правые части сами всегда равны, и раздельные проверки позволили бы сломанной проверке одной стороны скрыться за другой, ловящей тот же плохой вход.
        let bind_count_offset = self.cursor.pos;
        let bind_count = self.read_bounded_count("skinning.bindCount", MAX_BIND_COUNT)?;
        let bucket_sum: u32 = bucket_counts.iter().sum();
        let total_piece_vertices: usize = pieces.iter().map(|piece| piece.vertices.len()).sum();
        if bind_count as u32 != bucket_sum || bind_count != total_piece_vertices {
            return Err(self.cursor.error(
                bind_count_offset,
                SkinErrorKind::BindCountMismatch {
                    bucket_sum,
                    got: bind_count as u32,
                },
            ));
        }

        let mut binds = Vec::with_capacity(bind_count);
        for _ in 0..bind_count {
            let mut bone_slots: [String; BONE_SLOTS] = Default::default();
            for slot in &mut bone_slots {
                *slot = self.cursor.read_string("skinning.boneSlot")?;
            }
            let pad0 = self.cursor.read_u32("skinning.pad0")?;
            let pad1 = self.cursor.read_u32("skinning.pad1")?;
            binds.push(BoneBind {
                bone_slots,
                pad0,
                pad1,
            });
        }

        Ok(Skinning {
            bucket_counts,
            block_b,
            aux,
            weight_blocks,
            binds,
        })
    }
}
