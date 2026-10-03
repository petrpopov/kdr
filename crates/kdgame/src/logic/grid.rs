//! Читатель `Models/<level>.grid`: тактическая гекс-сетка с зашитой ценой движения. Файл — простой текст CP1251, и перестраивать построитель сетки оригинала не нужно: редактор уровней уже решил проходимость и записал ответ. Форма (проверена на всех 31 сетках):
//!
//! ```text
//! Size:57 77                                     <- width height, in hexes
//! HexSize:1.000000
//! {(x y z) (c0 c1 c2 c3 c4 c5) p}                <- one line per hex, width*height of them
//! ...
//! PropsNum=220
//! ---                                            <- one block per property record
//! RegionName:player
//! Joint:0x0
//! DynHeight:0
//! HeightObjName:
//! DynamicManeuverability:0
//! ManObjName:MSGlass_8
//! DynamicManeuverability:0
//! PlaceInfo:0x0
//! SideName:
//! BirthFlags:0x0
//! SubjName:                                      <- five of these, all empty in the whole corpus
//! ```
//!
//! Измерено на всех 31 файлах: число гексов ровно `width * height`; число блоков свойств равно `PropsNum`; у каждого блока те же 15 полей в том же порядке, `DynamicManeuverability` дважды (после `HeightObjName` и после `ManObjName`), `SubjName` пять раз.
//!
//! **Гексы идут в порядке X-MAJOR, не по строкам**: индекс файла `n` — `x * height + y` (вся колонка 0 сверху вниз, затем колонка 1, …), а НЕ `y * width + x` ([`Grid::index`], на чём это держится). Топология (какой гекс чей сосед, что значит цена ребра, перевод гекс↔мир) в [`super::hex`], намеренно вне читателя.
//!
//! **Завершающее число гекса — индекс в блоки свойств, `-1` значит «нет».** Ни один гекс ни на одной карте не ссылается на индекс `>= PropsNum`. Три карты (`h_house`, `reactor`, `science`) вовсе без `-1` и указывают пустое место на индекс 0, поэтому [`Hex::property`] возвращает индекс, а не разрешённый блок, и ничто здесь не считает «индекс 0» особым ([`GridErrorKind::PropertyIndexOutOfRange`]).
//! `ManObjName`/`HeightObjName` называют размещение объекта `.mllev` по его свойству `Name` (`ManObjName:Door4` ↔ `Name=Door4`): так гекс знает, какая дверь его блокирует. `RegionName` называет зону спавна, которую адресуют таблицы `Scripts/Spawn/<level>.txt`.

use mll_core::text::decode_cp1251;
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

/// Направления хранятся на гекс шестью ценами рёбер; сколько их.
pub const EDGES: usize = 6;
/// Каждый блок свойств несёт столько слотов `SubjName` (все пусты в данных).
pub const SUBJECT_SLOTS: usize = 5;

/// Один тактический гекс: где он, что стоит выход в каждую сторону и какой блок свойств к нему относится (если есть).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hex {
    /// Центр гекса в мировом пространстве, том же, что у геометрии уровня.
    pub center: [f32; 3],
    /// Цена движения через каждое из шести рёбер, `0..=100`. **`0` свободный проход, `100` стена**: измерено по дизассемблеру (`sub_55C3F0`/`sub_55AC80`, *знаковое* `cmp …, 50h; jge reject`: ребро блокировано, когда цена достигает десятичных 80) и по самому корпусу (гексы зон спавна кучкуются на `0`, внешняя кромка каждой карты сплошь `100`).
    /// Модуль несёт только сырые числа; интерпретация в [`super::hex`] (применяются два РАЗНЫХ порога в разное время; см. его док). Прежняя запись этого комментария и `docs/inventory-game-data.md` утверждала обратное (`100` = «нормально»): неверно.
    pub costs: [i32; EDGES],
    /// Индекс в [`Grid::properties`] или `None` для маркера `-1` («свойств нет»).
    pub property: Option<usize>,
}

/// Один блок свойств: что стоит на гексах, которые на него ссылаются.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HexProperty {
    /// Имя зоны спавна, адресуемой `Scripts/Spawn/<level>.txt`; пусто, если блок её не называет.
    pub region_name: String,
    /// `Joint:0x…`: сырой, порт пока не читает.
    pub joint: u32,
    /// Флаг `DynHeight` и объект, чья высота меняется вместе с ним (пол лифта: `lift1`).
    pub dynamic_height: bool,
    /// В нижнем регистре, как у оригинала: `sub_532750` гонит `tolower` по каждому символу этого поля и [`Self::maneuver_object_name`] сразу после чтения, так что поиск объекта по построению нечувствителен к регистру.
    pub height_object_name: String,
    /// `DynamicManeuverability`, следующий за `HeightObjName`.
    pub height_dynamic_maneuverability: i32,
    /// Размещение объекта `.mllev` (по его свойству `Name`), которое управляет проходом по этим гексам; в нижнем регистре по той же причине, что [`Self::height_object_name`].
    pub maneuver_object_name: String,
    /// `DynamicManeuverability`, следующий за `ManObjName`: ставится, когда объект может открыться или иначе поменять то, что блокирует (дверь: `1`).
    pub maneuver_dynamic_maneuverability: i32,
    pub place_info: u32,
    pub side_name: String,
    pub birth_flags: u32,
    /// Пять слотов `SubjName`; пусты везде в данных.
    pub subject_names: [String; SUBJECT_SLOTS],
}

/// Разобранный файл `.grid`.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub level: String,
    pub width: usize,
    pub height: usize,
    /// `HexSize`: шаг гекса сетки, `1.0` на каждой карте.
    pub hex_size: f32,
    /// `width * height` гексов в порядке файла.
    pub hexes: Vec<Hex>,
    pub properties: Vec<HexProperty>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridError {
    pub level: String,
    /// 1-based физическая строка, когда ошибка относится к одной.
    pub line: Option<usize>,
    pub kind: GridErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GridErrorKind {
    MissingHeader { expected: &'static str },
    Malformed { what: &'static str },
    HexCountMismatch { expected: usize, found: usize },
    PropertyCountMismatch { expected: usize, found: usize },
    PropertyIndexOutOfRange { index: i32, properties: usize },
    UnknownPropertyField { field: String },
}

impl fmt::Display for GridError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.grid", self.level)?;
        if let Some(line) = self.line {
            write!(formatter, " line {line}")?;
        }
        write!(formatter, ": ")?;
        match &self.kind {
            GridErrorKind::MissingHeader { expected } => write!(formatter, "expected {expected}"),
            GridErrorKind::Malformed { what } => write!(formatter, "malformed {what}"),
            GridErrorKind::HexCountMismatch { expected, found } => write!(
                formatter,
                "Size declares {expected} hexes but the file holds {found}"
            ),
            GridErrorKind::PropertyCountMismatch { expected, found } => write!(
                formatter,
                "PropsNum declares {expected} property blocks but the file holds {found}"
            ),
            GridErrorKind::PropertyIndexOutOfRange { index, properties } => {
                write!(formatter, "hex references property {index} of {properties}")
            }
            GridErrorKind::UnknownPropertyField { field } => {
                write!(formatter, "unknown property field {field:?}")
            }
        }
    }
}

impl Error for GridError {}

impl Grid {
    /// Разобрать один файл `.grid`.
    pub fn parse(level: &str, bytes: &[u8]) -> Result<Self, GridError> {
        Parser {
            level,
            line: 0,
            lines: decode_cp1251(bytes)
                .split('\n')
                .map(|line| line.trim_end_matches('\r').to_owned())
                .collect(),
        }
        .parse()
    }

    /// Индекс файла для координат сетки `(x, y)`, или `None`, когда любая вне диапазона.
    ///
    /// **Файл X-MAJOR, не по строкам**: `n = x * height + y`. Измерено прямо, а не предположено: в `h_house.grid` (`Size:57 77`) запись файла 77 (`{(1.0 0.0 …`) начинает новую колонку сразу за записью 76 (`{(0.0 65.8 …`, ПОСЛЕДНИЙ гекс колонки 0), что осмысленно, только если все 77 (`= height`) записей одной колонки идут до начала следующей.
    /// Прежняя версия метода предполагала `y*width+x` и молча ошибалась на каждой сетке с `width != height` (тест ниже на 57×77 и `logic_hex.rs` на всём корпусе). Оригинал держит копию в памяти иначе, `index = x + y*width` (`sub_532750`), но это важно только для побайтного воспроизведения памяти загрузчика, а не для формата файла.
    #[must_use]
    pub fn index(&self, x: usize, y: usize) -> Option<usize> {
        (x < self.width && y < self.height).then(|| x * self.height + y)
    }

    /// Гекс по координатам сетки `(x, y)` ([`Self::index`]: порядок файла).
    #[must_use]
    pub fn hex(&self, x: usize, y: usize) -> Option<&Hex> {
        self.index(x, y).map(|at| &self.hexes[at])
    }

    /// Обратное к [`Self::index`]: координаты сетки индекса файла `n`. `None`, когда `n` за концом [`Self::hexes`] (или защитно при `height` равном `0`, чего в данных нет).
    #[must_use]
    pub fn coords(&self, index: usize) -> Option<(usize, usize)> {
        (self.height != 0 && index < self.hexes.len())
            .then(|| (index / self.height, index % self.height))
    }

    /// Блок свойств, на который указывает гекс, если есть.
    #[must_use]
    pub fn property_of(&self, hex: &Hex) -> Option<&HexProperty> {
        hex.property.map(|index| &self.properties[index])
    }

    /// Именованные зоны спавна → гексы каждой, ИНДЕКСАМИ ФАЙЛА [`Self::hexes`] (в порядке файла, не пространственном); координаты `(x, y)` вернёт [`Self::coords`]. Одно имя зоны могут нести НЕСКОЛЬКО блоков свойств (у `h_house` два блока `player`), поэтому сбор идёт по имени, а не «блок на зону».
    #[must_use]
    pub fn regions(&self) -> BTreeMap<&str, Vec<usize>> {
        let mut regions: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (at, hex) in self.hexes.iter().enumerate() {
            let Some(property) = self.property_of(hex) else {
                continue;
            };
            if property.region_name.is_empty() {
                continue;
            }
            regions
                .entry(property.region_name.as_str())
                .or_default()
                .push(at);
        }
        regions
    }

    /// Координаты сетки, которые имеет в виду СКРИПТ, пишущий имя вместо пары чисел: `runz(player,hacker_leave)`, `walkz(max,max_stepaside)`.
    ///
    /// `[ПСК]` `sub_633720`, собственный резолвер зон `PoL::MovePersonAct`, обходит массив клеток уровня от `grid[20]` до `grid[24]` шагом 56 байт, берёт имя каждой клетки из 48-байтных записей свойств (`*(grid+32) + 48 * cell[+16]`), сравнивает со строкой акта и на первом совпадении расщепляет порядковый номер клетки:
    ///
    /// ```text
    /// v9 = (cell - begin);  a2[1] = v9 / 56 / width;  *a2 = v9 / 56 % width;
    /// ```
    ///
    /// то есть `y = index / width`, `x = index % width`: массив, который сканирует оригинал, лежит `x + y*width` (`[ПСК]` цикл чтения `sub_532750` кладёт каждую запись по `base + 56 * (v23 + v141 * width)`, `v23` внешний индекс по `width`, `v141` внутренний по `height`). **Первое совпадение — с наименьшим `y`, среди них с наименьшим `x`.**
    ///
    /// ФАЙЛ `.grid` пишется НЕ в этом порядке: он x-major (запись `n` — `(x, y) = (n / height, n % height)`, [`Self::index`]), так что обход [`Self::hexes`] в своём порядке с первым попаданием ответил бы другой клеткой той же зоны, когда зона занимает больше одной колонки. `[ДАН]` на `h_house.grid`: `hacker_leave` покрывает две клетки и порядки согласны, `cyberspider` покрывает 22, и они расходятся.
    /// Здесь идёт порядок ОРИГИНАЛА, строка за строкой. Сравнение точное и с учётом регистра, как `char_traits<char>::compare` после равного `size()`; `None` — собственное «имя не найдено» оригинала (`return 0`), на котором акт кончается, никого не двигая и без диагностики.
    #[must_use]
    pub fn named_cell(&self, name: &str) -> Option<(usize, usize)> {
        (0..self.height).find_map(|y| {
            (0..self.width)
                .find(|&x| {
                    self.hex(x, y)
                        .and_then(|hex| self.property_of(hex))
                        .is_some_and(|property| property.region_name == name)
                })
                .map(|x| (x, y))
        })
    }
}

struct Parser<'a> {
    level: &'a str,
    lines: Vec<String>,
    line: usize,
}

impl Parser<'_> {
    fn parse(mut self) -> Result<Grid, GridError> {
        let (width, height) = self.header_size()?;
        let hex_size = self.header_hex_size()?;
        let hexes = self.hexes()?;
        if hexes.len() != width * height {
            return Err(self.error(
                None,
                GridErrorKind::HexCountMismatch {
                    expected: width * height,
                    found: hexes.len(),
                },
            ));
        }
        let properties = self.properties()?;
        let mut grid = Grid {
            level: self.level.to_owned(),
            width,
            height,
            hex_size,
            hexes,
            properties,
        };
        // Разрешение после чтения обеих половин: индекс осмыслен только против настоящего числа блоков, а вне диапазона — жёсткая ошибка, а не молча потерянный гекс.
        for (at, hex) in grid.hexes.iter_mut().enumerate() {
            let raw = hex.property.map_or(-1, |value| value as i32);
            if raw < 0 {
                hex.property = None;
            } else if (raw as usize) < grid.properties.len() {
                hex.property = Some(raw as usize);
            } else {
                return Err(GridError {
                    level: self.level.to_owned(),
                    line: Some(at + 3),
                    kind: GridErrorKind::PropertyIndexOutOfRange {
                        index: raw,
                        properties: grid.properties.len(),
                    },
                });
            }
        }
        Ok(grid)
    }

    fn header_size(&mut self) -> Result<(usize, usize), GridError> {
        let line = self.next_line().ok_or_else(|| {
            self.error(
                None,
                GridErrorKind::MissingHeader {
                    expected: "Size:W H",
                },
            )
        })?;
        let rest = line.strip_prefix("Size:").ok_or_else(|| {
            self.error(
                Some(self.line),
                GridErrorKind::MissingHeader {
                    expected: "Size:W H",
                },
            )
        })?;
        let mut parts = rest.split_whitespace();
        let width = parts.next().and_then(|value| value.parse().ok());
        let height = parts.next().and_then(|value| value.parse().ok());
        match (width, height) {
            (Some(width), Some(height)) => Ok((width, height)),
            _ => Err(self.error(
                Some(self.line),
                GridErrorKind::Malformed {
                    what: "Size header",
                },
            )),
        }
    }

    fn header_hex_size(&mut self) -> Result<f32, GridError> {
        let line = self.next_line().ok_or_else(|| {
            self.error(
                None,
                GridErrorKind::MissingHeader {
                    expected: "HexSize:<f>",
                },
            )
        })?;
        line.strip_prefix("HexSize:")
            .and_then(|value| value.trim().parse().ok())
            .ok_or_else(|| {
                self.error(
                    Some(self.line),
                    GridErrorKind::Malformed {
                        what: "HexSize header",
                    },
                )
            })
    }

    /// Читает строки `{(x y z) (c0 … c5) p}`, пока не появится что-то другое.
    fn hexes(&mut self) -> Result<Vec<Hex>, GridError> {
        let mut hexes = Vec::new();
        while self
            .lines
            .get(self.line)
            .is_some_and(|line| line.starts_with('{'))
        {
            let line = self.next_line().unwrap_or_default();
            hexes.push(self.parse_hex(&line)?);
        }
        Ok(hexes)
    }

    fn parse_hex(&self, line: &str) -> Result<Hex, GridError> {
        let malformed = || {
            self.error(
                Some(self.line),
                GridErrorKind::Malformed { what: "hex record" },
            )
        };
        let body = line
            .trim()
            .strip_prefix('{')
            .and_then(|rest| rest.strip_suffix('}'))
            .ok_or_else(malformed)?;
        let (centre, rest) = split_parens(body).ok_or_else(malformed)?;
        let (costs, rest) = split_parens(rest).ok_or_else(malformed)?;

        let mut center = [0.0f32; 3];
        let mut values = centre.split_whitespace();
        for slot in &mut center {
            *slot = values
                .next()
                .and_then(|value| value.parse().ok())
                .ok_or_else(malformed)?;
        }
        if values.next().is_some() {
            return Err(malformed());
        }

        let mut edge_costs = [0i32; EDGES];
        let mut values = costs.split_whitespace();
        for slot in &mut edge_costs {
            *slot = values
                .next()
                .and_then(|value| value.parse().ok())
                .ok_or_else(malformed)?;
        }
        if values.next().is_some() {
            return Err(malformed());
        }

        let index: i32 = rest.trim().parse().map_err(|_| malformed())?;
        Ok(Hex {
            center,
            costs: edge_costs,
            // Хранится как есть; `parse` разрешает против настоящего числа блоков ниже.
            property: (index >= 0).then_some(index as usize),
        })
    }

    fn properties(&mut self) -> Result<Vec<HexProperty>, GridError> {
        let line = self.next_line().ok_or_else(|| {
            self.error(
                None,
                GridErrorKind::MissingHeader {
                    expected: "PropsNum=<n>",
                },
            )
        })?;
        let declared: usize = line
            .strip_prefix("PropsNum=")
            .and_then(|value| value.trim().parse().ok())
            .ok_or_else(|| {
                self.error(
                    Some(self.line),
                    GridErrorKind::Malformed {
                        what: "PropsNum header",
                    },
                )
            })?;

        let mut properties = Vec::with_capacity(declared);
        let mut current: Option<HexProperty> = None;
        let mut maneuverability_seen = 0usize;
        let mut subjects_seen = 0usize;
        while let Some(line) = self.next_line() {
            let line = line.trim().to_owned();
            if line.is_empty() {
                continue;
            }
            if line == "---" {
                if let Some(property) = current.take() {
                    properties.push(property);
                }
                current = Some(HexProperty::default());
                maneuverability_seen = 0;
                subjects_seen = 0;
                continue;
            }
            let Some(property) = current.as_mut() else {
                continue; // text before the first separator: nothing in the corpus, ignore
            };
            let (field, value) = line.split_once(':').ok_or_else(|| {
                self.error(
                    Some(self.line),
                    GridErrorKind::Malformed {
                        what: "property field",
                    },
                )
            })?;
            let value = value.trim();
            match field {
                "RegionName" => property.region_name = value.to_owned(),
                "Joint" => property.joint = parse_hex_u32(value),
                "DynHeight" => property.dynamic_height = value != "0",
                // Оба имени объектов приводятся к нижнему регистру при чтении, как `tolower`-цикл `sub_532750` (C-locale, поэтому только ASCII).
                "HeightObjName" => property.height_object_name = value.to_ascii_lowercase(),
                "ManObjName" => property.maneuver_object_name = value.to_ascii_lowercase(),
                // Два поля `DynamicManeuverability` различаются позицией: первое у HeightObjName, второе у ManObjName; в каждом блоке данных оба, в этом порядке.
                "DynamicManeuverability" => {
                    let parsed = value.parse().unwrap_or(0);
                    if maneuverability_seen == 0 {
                        property.height_dynamic_maneuverability = parsed;
                    } else {
                        property.maneuver_dynamic_maneuverability = parsed;
                    }
                    maneuverability_seen += 1;
                }
                "PlaceInfo" => property.place_info = parse_hex_u32(value),
                "SideName" => property.side_name = value.to_owned(),
                "BirthFlags" => property.birth_flags = parse_hex_u32(value),
                "SubjName" => {
                    if subjects_seen < SUBJECT_SLOTS {
                        property.subject_names[subjects_seen] = value.to_owned();
                    }
                    subjects_seen += 1;
                }
                other => {
                    return Err(self.error(
                        Some(self.line),
                        GridErrorKind::UnknownPropertyField {
                            field: other.to_owned(),
                        },
                    ))
                }
            }
        }
        if let Some(property) = current.take() {
            properties.push(property);
        }
        if properties.len() != declared {
            return Err(self.error(
                None,
                GridErrorKind::PropertyCountMismatch {
                    expected: declared,
                    found: properties.len(),
                },
            ));
        }
        Ok(properties)
    }

    fn next_line(&mut self) -> Option<String> {
        let line = self.lines.get(self.line)?.clone();
        self.line += 1;
        Some(line)
    }

    fn error(&self, line: Option<usize>, kind: GridErrorKind) -> GridError {
        GridError {
            level: self.level.to_owned(),
            line,
            kind,
        }
    }
}

/// `"(a b c) rest"` → `("a b c", "rest")`.
fn split_parens(text: &str) -> Option<(&str, &str)> {
    let start = text.find('(')?;
    let end = text[start..].find(')')? + start;
    Some((&text[start + 1..end], &text[end + 1..]))
}

/// `0x1F` / `31` → 31; иное → 0, как C `strtoul`, не находящий цифр.
fn parse_hex_u32(value: &str) -> u32 {
    let value = value.trim();
    value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
        .map_or_else(
            || value.parse().unwrap_or(0),
            |digits| u32::from_str_radix(digits, 16).unwrap_or(0),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCK: &str = "\
---\r
RegionName:player\r
Joint:0x2\r
DynHeight:1\r
HeightObjName:lift1\r
DynamicManeuverability:3\r
ManObjName:Door4\r
DynamicManeuverability:1\r
PlaceInfo:0x10\r
SideName:enemy\r
BirthFlags:0x4\r
SubjName:\r
SubjName:\r
SubjName:\r
SubjName:\r
SubjName:\r
";

    fn grid(text: &str) -> Grid {
        Grid::parse("test", text.as_bytes()).expect("parse")
    }

    fn minimal() -> String {
        format!(
            "Size:2 1\r\n\
             HexSize:1.000000\r\n\
             {{(0.000000 0.000000 0.000000) (100 100 100 100 100 100) 0}}\r\n\
             {{(0.500000 0.866025 0.149963) (100 90 80 70 60 50) -1}}\r\n\
             PropsNum=1\r\n{BLOCK}"
        )
    }

    #[test]
    fn reads_the_header_hexes_and_properties() {
        let grid = grid(&minimal());
        assert_eq!((grid.width, grid.height), (2, 1));
        assert_eq!(grid.hex_size, 1.0);
        assert_eq!(grid.hexes.len(), 2);
        assert_eq!(grid.properties.len(), 1);
        let first = grid.hex(0, 0).expect("hex");
        assert_eq!(first.center, [0.0, 0.0, 0.0]);
        assert_eq!(first.costs, [100; EDGES]);
        assert_eq!(first.property, Some(0));
        let second = grid.hex(1, 0).expect("hex");
        assert_eq!(second.costs, [100, 90, 80, 70, 60, 50]);
        assert_eq!(second.property, None, "-1 means no property block");
    }

    #[test]
    fn reads_every_field_of_a_property_block() {
        let grid = grid(&minimal());
        let property = &grid.properties[0];
        assert_eq!(property.region_name, "player");
        assert_eq!(property.joint, 2);
        assert!(property.dynamic_height);
        assert_eq!(property.height_object_name, "lift1");
        // В нижнем регистре при чтении, как `tolower`-цикл `sub_532750`.
        assert_eq!(property.maneuver_object_name, "door4");
        assert_eq!(property.place_info, 0x10);
        assert_eq!(property.side_name, "enemy");
        assert_eq!(property.birth_flags, 4);
        assert!(property.subject_names.iter().all(String::is_empty));
    }

    #[test]
    fn the_two_dynamic_maneuverability_fields_are_told_apart_by_position() {
        // Первое у HeightObjName, второе у ManObjName; слить их значило бы выдать лифт за дверь и наоборот.
        let grid = grid(&minimal());
        let property = &grid.properties[0];
        assert_eq!(property.height_dynamic_maneuverability, 3);
        assert_eq!(property.maneuver_dynamic_maneuverability, 1);
    }

    #[test]
    fn a_hex_count_that_disagrees_with_the_size_header_is_an_error() {
        let text = "Size:3 1\r\nHexSize:1.0\r\n{(0 0 0) (1 1 1 1 1 1) -1}\r\nPropsNum=0\r\n";
        let error = Grid::parse("test", text.as_bytes()).unwrap_err();
        assert_eq!(
            error.kind,
            GridErrorKind::HexCountMismatch {
                expected: 3,
                found: 1
            }
        );
    }

    #[test]
    fn a_property_count_that_disagrees_with_propsnum_is_an_error() {
        let text = format!(
            "Size:1 1\r\nHexSize:1.0\r\n{{(0 0 0) (1 1 1 1 1 1) -1}}\r\nPropsNum=2\r\n{BLOCK}"
        );
        let error = Grid::parse("test", text.as_bytes()).unwrap_err();
        assert_eq!(
            error.kind,
            GridErrorKind::PropertyCountMismatch {
                expected: 2,
                found: 1
            }
        );
    }

    #[test]
    fn a_hex_pointing_past_the_property_blocks_is_an_error() {
        let text = "Size:1 1\r\nHexSize:1.0\r\n{(0 0 0) (1 1 1 1 1 1) 7}\r\nPropsNum=0\r\n";
        let error = Grid::parse("test", text.as_bytes()).unwrap_err();
        assert_eq!(
            error.kind,
            GridErrorKind::PropertyIndexOutOfRange {
                index: 7,
                properties: 0
            }
        );
    }

    #[test]
    fn an_unknown_property_field_is_an_error_not_a_shrug() {
        let text = "Size:1 1\r\nHexSize:1.0\r\n{(0 0 0) (1 1 1 1 1 1) -1}\r\nPropsNum=1\r\n\
                    ---\r\nRegionName:x\r\nSomethingElse:1\r\n";
        let error = Grid::parse("test", text.as_bytes()).unwrap_err();
        assert_eq!(
            error.kind,
            GridErrorKind::UnknownPropertyField {
                field: "SomethingElse".to_owned()
            }
        );
    }

    #[test]
    fn regions_collect_every_hex_of_a_zone_across_several_blocks() {
        // `h_house` действительно несёт два отдельных блока `player`.
        let text = format!(
            "Size:3 1\r\nHexSize:1.0\r\n\
             {{(0 0 0) (1 1 1 1 1 1) 0}}\r\n\
             {{(1 0 0) (1 1 1 1 1 1) 1}}\r\n\
             {{(2 0 0) (1 1 1 1 1 1) -1}}\r\n\
             PropsNum=2\r\n{BLOCK}{BLOCK}"
        );
        let grid = grid(&text);
        let regions = grid.regions();
        assert_eq!(regions.get("player"), Some(&vec![0, 1]));
        assert_eq!(regions.len(), 1, "unnamed blocks are not zones");
    }

    /// `sub_633720` берёт первую клетку в порядке хранения ОРИГИНАЛА (`x + y*width`), а на x-major ФАЙЛЕ это не первая запись файла. Сетка 2 на 2, зона покрывает `(1, 0)` и `(0, 1)`: в порядке файла (по колонкам) `(0, 1)` первая (запись 1 против записи 2), в порядке оригинала первая `(1, 0)` (у неё меньше `y`). Ответ должен быть `(1, 0)`.
    #[test]
    fn a_named_cell_is_the_first_in_the_originals_row_major_order() {
        let text = format!(
            "Size:2 2\r\nHexSize:1.0\r\n\
             {{(0 0 0) (1 1 1 1 1 1) -1}}\r\n\
             {{(0 1 0) (1 1 1 1 1 1) 0}}\r\n\
             {{(1 0 0) (1 1 1 1 1 1) 0}}\r\n\
             {{(1 1 0) (1 1 1 1 1 1) -1}}\r\n\
             PropsNum=1\r\n{BLOCK}"
        );
        let grid = grid(&text);
        assert_eq!(
            grid.regions().get("player"),
            Some(&vec![1, 2]),
            "the FILE order is x-major: record 1 is (0,1) and record 2 is (1,0)"
        );
        assert_eq!(
            grid.named_cell("player"),
            Some((1, 0)),
            "sub_633720 scans `x + y*width`, so the smaller y wins over the smaller x"
        );
        assert_eq!(
            grid.named_cell("nobody"),
            None,
            "an unknown name resolves to nothing"
        );
    }

    #[test]
    fn a_malformed_hex_line_is_an_error() {
        let text = "Size:1 1\r\nHexSize:1.0\r\n{(0 0) (1 1 1 1 1 1) -1}\r\nPropsNum=0\r\n";
        let error = Grid::parse("test", text.as_bytes()).unwrap_err();
        assert_eq!(error.kind, GridErrorKind::Malformed { what: "hex record" });
    }

    #[test]
    fn cp1251_region_names_decode() {
        let bytes: Vec<u8> = {
            let head = b"Size:1 1\r\nHexSize:1.0\r\n{(0 0 0) (1 1 1 1 1 1) 0}\r\nPropsNum=1\r\n---\r\nRegionName:".to_vec();
            let mut bytes = head;
            bytes.extend_from_slice(&[0xC7, 0xEE, 0xED, 0xE0]); // "Зона"
            bytes.extend_from_slice(b"\r\n");
            bytes
        };
        let grid = Grid::parse("test", &bytes).expect("parse");
        assert_eq!(grid.properties[0].region_name, "Зона");
    }
}
