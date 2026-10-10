//! `Scripts/Spawn/*.txt` и `ai.txt` — кто где стоит. **Таблиц по уровням 31, а не 32:** у
//! `suburbia_night` есть `.mllev`, но нет `Spawn/*.txt` (и `.grid`) — недоделанная карта; вместе с
//! `ai.txt` получается 32 файла в `Scripts/Spawn/`.
//!
//! # Колонки
//!
//! Каждая таблица уровня делит один 15-колоночный заголовок, и весь корпус вписывается в диалект
//! TSV [`crate::data::table`] без правок (нет кавычек, одиночный LF, обычное добивание коротких строк):
//!
//! ```text
//! people  phase  zone  quantity  label  direction  team  hands  implants  backpack  body  head
//! knee_left  knee_right  dont.spawn.if.no_space
//! ```
//!
//! * `people` — `sys_name`, разрешаемый по разной таблице в зависимости от [`Section`] (ниже).
//! * `phase` — список фаз кампании через точку, в которых запись активна (`"0.1.2.3"`, `"3"`), или
//!   пусто. 94 из 725 строк пусты; что это значит, данные не говорят, поэтому [`SpawnEntry::phase`]
//!   хранит (возможно пустой) список, а толкование оставляет потребителю (как
//!   `grid::HexProperty::joint`).
//! * `zone` — `RegionName` из `.grid` ТОГО ЖЕ уровня (`logic::grid::Grid::regions`).
//! * `quantity` — сколько ставить; целое положительное (все 725 строк как `u32`, 1..=9).
//! * `label` — строка `ai.txt` (ниже): поведение ИИ и фракция.
//! * `direction` — циферблат (`1`..`12`): значения, диапазоны, списки (`"12-1, 4-6"`); хранится
//!   строкой — придумывать структуру значило бы подгонять код под данные, которых никто не читает.
//! * `team` — `enemy`/`civilian`/`player`/`none` или пусто; пусто ТОЛЬКО на 15 строках
//!   [`Section::Traders`] (у торговцев своей принадлежности нет).
//! * `hands`/`implants`/`backpack`/`body`/`head`/`knee_left`/`knee_right` — [`ItemCell`]; непусты
//!   ТОЛЬКО у [`Section::People`] (3983 строки): снаряжение техники в `tech.txt`, запас торговца в
//!   `traders.txt`.
//! * `dont.spawn.if.no_space` — `"yes"` или пусто.
//!
//! # Три секции, а не одна таблица
//!
//! Каждый из 31 файлов — три подряд группы: `people` (без маркера, файл начинается с неё), затем
//! `vehicles`, затем `traders`, разделённые строкой-ЭХОМ заголовка: её ячейки
//! `phase`/`zone`/`quantity`/`label`/`direction` читаются буквальными строками, а ячейка `people`
//! несёт имя секции:
//!
//! ```text
//! vehicles  phase  zone  quantity  label  direction  team
//! traders   phase  zone  quantity  label  direction
//! ```
//!
//! РОВНО две такие строки на файл (62 на 31 файле), всегда в этом порядке; `people` у
//! `Section::People` НИКОГДА не найден в `tech.txt`, у `Section::Vehicles` — в `people.txt`, у
//! `Section::Traders` — среди колонок торговцев `traders.txt`: три пространства имён делятся чисто
//! по границе секций. Поэтому снисходительность вроде `resolve_exit` («`people.txt` ИЛИ
//! `tech.txt`») не нужна: секция говорит, какую таблицу проверять (`tests/logic_spawn.rs`). Правило
//! `Table::parse` «пустая запись — разделитель» уже отбрасывает по-настоящему пустые строки,
//! которыми некоторые файлы группируют записи (`service.txt`), остаётся узнавать строки-эхо.
//!
//! # Микроязык предметов
//!
//! Ячейка предмета — одна из четырёх форм, без вложенности (ни одна ячейка корпуса не вкладывает
//! `(...)` в `(...)`):
//! * пусто или `-` — в слоте ничего ([`ItemCell::Empty`]);
//! * голое имя — ровно этот набор ([`ItemCell::Fixed`]);
//! * `(~ a b c)` — выбрать ОДИН случайно ([`ItemCell::Choice`]); вариантом МОЖЕТ быть `none`
//!   («ничего» как исход, `bar.txt`: `(~ none money15 money18 money23)`); `none` НИКОГДА не стоит
//!   внутри `(+ …)`;
//! * `(+ a b c)` — взять ВСЕ ([`ItemCell::All`]). После символа оператора пробел может быть, а
//!   может не быть (`(~ mac15c_normal eagle6_normal)` и `(~mac15c_normal eagle6_normal)`), поэтому
//!   парсер читает один символ оператора, остальное делит по пробелам. **Разбор детерминирован,
//!   выбор — нет, и случайность принадлежит вызывающему.** [`ItemCell::parse`] кубик не бросает;
//!   [`ItemCell::resolve`] — единственное место, где `Choice` становится ответом, и индекс он берёт
//!   аргументом (`pick: impl FnMut(usize) -> usize`), а не глобальным ГСЧ, чтобы тест или
//!   воспроизведение сейва получали повторяемый ответ.
//!
//! # `ai.txt` — реестр `label`
//!
//! `label` в таблице уровня — `sys_name` в `ai.txt` с трёхколоночной формой (`label`, `type`,
//! `subteam`); она НЕ одна из 18 таблиц [`crate::data::tables::LOGIC_TABLES`] (лежит в `Scripts/Spawn/`,
//! а не `Scripts/Logic/`). 64 метки, без повторов. `type` хранится сырым ([`AiLabel::kind`]): в
//! основном виды узлов ИИ (`fixed`/`patrol`/`assault` и `tech`-варианты), но есть и вызовы —
//! `randomNPC(4)`, `bus(train01)` — осмысленные лишь для построителя узлов ИИ, а не читателя
//! таблицы.

use crate::data::table::{Row, Table, TableError};
use crate::data::tables::{load_table_file, LogicError};
use crate::data::Assets;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::io;
use std::path::PathBuf;

/// 15 колонок, общих для каждого `Scripts/Spawn/<level>.txt`, в порядке файла.
pub const SPAWN_COLUMNS: [&str; 15] = [
    "people",
    "phase",
    "zone",
    "quantity",
    "label",
    "direction",
    "team",
    "hands",
    "implants",
    "backpack",
    "body",
    "head",
    "knee_left",
    "knee_right",
    "dont.spawn.if.no_space",
];

/// Какой из трёх групп принадлежит [`SpawnEntry`], а значит в какую таблицу его `people` —
/// `sys_name` (модульный док «Три секции»).
/// Serde — кусок `logic_entities` сейва несёт тела целиком (`crate::level::scene::PopulationPlacement`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Section {
    /// `people.txt`. Секция по умолчанию — записи до первого маркера.
    People,
    /// `tech.txt`.
    Vehicles,
    /// Колонки торговцев `traders.txt` (транспонированная таблица: торговец — ИМЯ КОЛОНКИ, а не
    /// `sys_name` строки; `crate::data::table::Table::parse_transposed`).
    Traders,
}

/// Одна ячейка предметной колонки микроязыка из модульного дока.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemCell {
    /// Empty or `-`.
    Empty,
    /// A bare `sys_name` — exactly this item set.
    Fixed(String),
    /// `(~ a b c)`. Вариант — `Some(sys_name)` или `None` для ключевого слова `none` (допустимо
    /// только здесь, не внутри `(+ …)`).
    /// Никогда не пусто: [`ItemCell::parse`] отвергает `(~)`.
    Choice(Vec<Option<String>>),
    /// `(+ a b c)`. Никогда не пусто ([`ItemCell::parse`] отвергает `(+)`).
    /// `none` в шипнутых `(+ …)` нет (замер по корпусу), поэтому, в отличие от
    /// [`ItemCell::Choice`], слота для него нет: будущий `(+ … none …)` всплывёт настоящей ссылкой
    /// на набор «none», а не исчезнет молча.
    All(Vec<String>),
}

/// Почему текст ячейки не лёг в микроязык.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemCellErrorKind {
    /// `(` без парной `)`.
    Unterminated,
    /// `(<op>)` или `(<op> )` — оператор вовсе без вариантов.
    NoOptions,
    /// Символ сразу после `(` — не `~` и не `+`.
    UnknownOperator(char),
}

impl fmt::Display for ItemCellErrorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ItemCellErrorKind::Unterminated => write!(formatter, "unterminated '('"),
            ItemCellErrorKind::NoOptions => write!(formatter, "operator with no options"),
            ItemCellErrorKind::UnknownOperator(character) => {
                write!(formatter, "unknown operator {character:?}")
            }
        }
    }
}

impl ItemCell {
    /// Разобрать ячейку. Чисто и детерминированно: почему выбор отдельно — модульный док.
    pub fn parse(cell: &str) -> Result<Self, ItemCellErrorKind> {
        let cell = cell.trim();
        if cell.is_empty() || cell == "-" {
            return Ok(ItemCell::Empty);
        }
        let Some(unclosed) = cell.strip_prefix('(') else {
            return Ok(ItemCell::Fixed(cell.to_owned()));
        };
        let inner = unclosed
            .strip_suffix(')')
            .ok_or(ItemCellErrorKind::Unterminated)?
            .trim();
        let mut characters = inner.chars();
        // Ровно один символ оператора; пробел после него в корпусе необязателен (шипнуты и `(~ a
        // b)`, и `(~a b)`), поэтому читается один `char`, а не делится сначала по пробелам.
        let operator = characters.next().ok_or(ItemCellErrorKind::NoOptions)?;
        let options: Vec<&str> = characters.as_str().split_whitespace().collect();
        if options.is_empty() {
            return Err(ItemCellErrorKind::NoOptions);
        }
        match operator {
            '~' => Ok(ItemCell::Choice(
                options
                    .into_iter()
                    .map(|token| (token != "none").then(|| token.to_owned()))
                    .collect(),
            )),
            '+' => Ok(ItemCell::All(
                options.into_iter().map(str::to_owned).collect(),
            )),
            other => Err(ItemCellErrorKind::UnknownOperator(other)),
        }
    }

    /// Превратить ячейку в имена наборов (0, 1 или несколько), разрешив [`ItemCell::Choice`] через
    /// `pick` вызывающего.
    /// `pick(len)` обязан вернуть индекс в `0..len`; это ЕДИНСТВЕННЫЙ источник случайности модуля,
    /// и для других вариантов `pick` не зовётся.
    #[must_use]
    pub fn resolve(&self, pick: &mut impl FnMut(usize) -> usize) -> Vec<String> {
        match self {
            ItemCell::Empty => Vec::new(),
            ItemCell::Fixed(name) => vec![name.clone()],
            ItemCell::All(names) => names.clone(),
            ItemCell::Choice(options) => {
                let index = pick(options.len());
                match options.get(index).cloned().flatten() {
                    Some(name) => vec![name],
                    None => Vec::new(),
                }
            }
        }
    }
}

/// Одна строка `Scripts/Spawn/<level>.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnEntry {
    pub section: Section,
    /// `sys_name` в `people.txt`/`tech.txt`/`traders.txt` по [`Self::section`].
    pub people: String,
    /// Фазы кампании через точку; пусто при пустой колонке. Здесь не толкуются (модульный док).
    pub phase: Vec<u32>,
    /// `RegionName` из `.grid` того же уровня.
    pub zone: String,
    pub quantity: u32,
    /// `sys_name` в `ai.txt`.
    pub label: String,
    /// Сырой циферблат, как поставлен.
    pub direction: String,
    /// `enemy`/`civilian`/`player`/`none` или пусто (для [`Section::Traders`] всегда пусто).
    pub team: String,
    pub hands: ItemCell,
    pub implants: ItemCell,
    pub backpack: ItemCell,
    pub body: ItemCell,
    pub head: ItemCell,
    pub knee_left: ItemCell,
    pub knee_right: ItemCell,
    pub dont_spawn_if_no_space: bool,
    /// Номер записи в исходной таблице с 1 — для сообщений об ошибках, указывающих на файл.
    pub record: usize,
}

/// Разобранный `Scripts/Spawn/<level>.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnTable {
    pub level: String,
    pub entries: Vec<SpawnEntry>,
}

/// Почему строку `Scripts/Spawn/<level>.txt` не удалось превратить в [`SpawnEntry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnError {
    pub level: String,
    /// Номер записи с 1, как [`crate::data::table::Row::number`].
    pub record: usize,
    pub kind: SpawnErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpawnErrorKind {
    Table(TableError),
    /// Строка-эхо заголовка, но её `people` называет не `"vehicles"` и не `"traders"` — НЕИЗВЕСТНАЯ
    /// третья секция.
    /// В корпусе не встречалась; жёсткая ошибка, а не молчаливая свалка в `Section::People`,
    /// которая перепутала бы все строки после неё.
    UnknownSectionMarker(String),
    BadPhase(String),
    BadQuantity(String),
    BadItemCell {
        column: &'static str,
        value: String,
        error: ItemCellErrorKind,
    },
}

impl fmt::Display for SpawnError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.txt record {}: ", self.level, self.record)?;
        match &self.kind {
            SpawnErrorKind::Table(error) => write!(formatter, "{error}"),
            SpawnErrorKind::UnknownSectionMarker(value) => {
                write!(formatter, "unrecognised section marker {value:?}")
            }
            SpawnErrorKind::BadPhase(value) => write!(formatter, "malformed phase {value:?}"),
            SpawnErrorKind::BadQuantity(value) => write!(formatter, "malformed quantity {value:?}"),
            SpawnErrorKind::BadItemCell {
                column,
                value,
                error,
            } => write!(formatter, "column {column:?} cell {value:?}: {error}"),
        }
    }
}

impl Error for SpawnError {}

impl SpawnTable {
    /// Разобрать один `Scripts/Spawn/<level>.txt`.
    pub fn parse(level: &str, bytes: &[u8]) -> Result<Self, SpawnError> {
        let table = Table::parse(&format!("{level}.txt"), bytes).map_err(|error| SpawnError {
            level: level.to_owned(),
            record: error.record.unwrap_or(0),
            kind: SpawnErrorKind::Table(error),
        })?;
        let mut entries = Vec::with_capacity(table.len());
        let mut section = Section::People;
        for row in table.rows() {
            match section_marker(&row) {
                Some(Ok(next)) => {
                    section = next;
                    continue;
                }
                Some(Err(value)) => {
                    return Err(SpawnError {
                        level: level.to_owned(),
                        record: row.number(),
                        kind: SpawnErrorKind::UnknownSectionMarker(value),
                    })
                }
                None => {}
            }
            entries.push(parse_entry(level, section, row)?);
        }
        Ok(SpawnTable {
            level: level.to_owned(),
            entries,
        })
    }
}

/// Логический путь архива `Scripts/Spawn/<level>.txt`.
#[must_use]
pub fn spawn_table_logical_path(level: &str) -> String {
    format!("Scripts/Spawn/{level}.txt")
}

/// Прочитать и разобрать таблицу спавна уровня через оверлеи ресурсов.
pub fn load_spawn_table(assets: &Assets, level: &str) -> Result<SpawnTable, SpawnFileError> {
    let path = assets.asset(&spawn_table_logical_path(level));
    let bytes = std::fs::read(&path).map_err(|error| SpawnFileError::Read {
        path: path.clone(),
        error,
    })?;
    Ok(SpawnTable::parse(level, &bytes)?)
}

/// Почему загрузка таблицы спавна не удалась, включая границу дискового ввода-вывода, которой
/// [`SpawnError`] не покрывает — то же разделение, что у `crate::data::tables::LogicError` для таблиц
/// `Scripts/Logic/`.
#[derive(Debug)]
pub enum SpawnFileError {
    Read { path: PathBuf, error: io::Error },
    Parse(SpawnError),
}

impl fmt::Display for SpawnFileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpawnFileError::Read { path, error } => {
                write!(formatter, "cannot read {}: {error}", path.display())
            }
            SpawnFileError::Parse(error) => write!(formatter, "{error}"),
        }
    }
}

impl Error for SpawnFileError {}

impl From<SpawnError> for SpawnFileError {
    fn from(error: SpawnError) -> Self {
        SpawnFileError::Parse(error)
    }
}

/// Строка, чьи ячейки `phase`/`zone`/`quantity`/`label`/`direction` повторяют заголовок, — маркер
/// секции, а не запись спавна (модульный док).
/// `Some(Ok(section))` — маркер известной секции, `Some(Err(value))` — неизвестной, `None` —
/// обычные данные.
fn section_marker(row: &Row) -> Option<Result<Section, String>> {
    const ECHOED: [&str; 5] = ["phase", "zone", "quantity", "label", "direction"];
    let echoes = ECHOED.iter().all(|column| row.get(column) == Some(*column));
    if !echoes {
        return None;
    }
    Some(match row.get("people").unwrap_or_default().trim() {
        "vehicles" => Ok(Section::Vehicles),
        "traders" => Ok(Section::Traders),
        other => Err(other.to_owned()),
    })
}

fn parse_entry(level: &str, section: Section, row: Row) -> Result<SpawnEntry, SpawnError> {
    let table_error = |error: TableError| SpawnError {
        level: level.to_owned(),
        record: row.number(),
        kind: SpawnErrorKind::Table(error),
    };
    let people = row
        .required("people")
        .map_err(table_error)?
        .trim()
        .to_owned();
    let phase = parse_phase(
        row.required("phase").map_err(table_error)?,
        level,
        row.number(),
    )?;
    let zone = row.required("zone").map_err(table_error)?.trim().to_owned();
    let quantity = parse_quantity(
        row.required("quantity").map_err(table_error)?,
        level,
        row.number(),
    )?;
    let label = row
        .required("label")
        .map_err(table_error)?
        .trim()
        .to_owned();
    let direction = row
        .required("direction")
        .map_err(table_error)?
        .trim()
        .to_owned();
    let team = row.required("team").map_err(table_error)?.trim().to_owned();
    let item_cell = |column: &'static str| -> Result<ItemCell, SpawnError> {
        let value = row.required(column).map_err(table_error)?;
        ItemCell::parse(value).map_err(|error| SpawnError {
            level: level.to_owned(),
            record: row.number(),
            kind: SpawnErrorKind::BadItemCell {
                column,
                value: value.to_owned(),
                error,
            },
        })
    };
    Ok(SpawnEntry {
        section,
        people,
        phase,
        zone,
        quantity,
        label,
        direction,
        team,
        hands: item_cell("hands")?,
        implants: item_cell("implants")?,
        backpack: item_cell("backpack")?,
        body: item_cell("body")?,
        head: item_cell("head")?,
        knee_left: item_cell("knee_left")?,
        knee_right: item_cell("knee_right")?,
        // {ДИЗ 0x54C566..0x54C5E9}: ячейка приводится `tolower` по байту (0x6812A8) и сравнивается с `"yes"` (0x683530) по длине и содержимому, БЕЗ обрезки пробелов; `Yes`/`YES` — тоже «да».
        // Колонка НЕОБЯЗАТЕЛЬНА: `sub_54C000` ищет её по имени, не нашёл — индекс `-1`
        // (`v140`), и обе проверки флага уходят в ветку «не yes» (запись в `spawnerr.log`). У
        // «Власти Закона» (`Scripts/spawn/*.txt`) этой колонки нет вовсе — 14 колонок вместо 15.
        dont_spawn_if_no_space: row
            .get("dont.spawn.if.no_space")
            .is_some_and(|value| value.eq_ignore_ascii_case("yes")),
        record: row.number(),
    })
}

fn parse_phase(value: &str, level: &str, record: usize) -> Result<Vec<u32>, SpawnError> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(Vec::new());
    }
    value
        .split('.')
        .map(|part| {
            part.parse().map_err(|_| SpawnError {
                level: level.to_owned(),
                record,
                kind: SpawnErrorKind::BadPhase(value.to_owned()),
            })
        })
        .collect()
}

fn parse_quantity(value: &str, level: &str, record: usize) -> Result<u32, SpawnError> {
    value.trim().parse().map_err(|_| SpawnError {
        level: level.to_owned(),
        record,
        kind: SpawnErrorKind::BadQuantity(value.to_owned()),
    })
}

/// Одна строка `Scripts/Spawn/ai.txt` — что значит [`SpawnEntry::label`] для поведения.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub struct AiLabel {
    pub label: String,
    /// Вид узла ИИ (`fixed`/`patrol`/`assault`, …) или вызов (`randomNPC(4)`, `bus(train01)`).
    /// Хранится сырым: толкование — дело слоя ИИ, а не читателя.
    pub kind: String,
    /// Группа фракции (`police`, `army`, …) или `none`.
    pub subteam: String,
}

/// Весь `Scripts/Spawn/ai.txt`.
#[derive(Debug, Clone, Default)]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub struct AiTable {
    labels: BTreeMap<String, AiLabel>,
}

impl AiTable {
    /// Построить из уже разобранной `ai.txt`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn from_table(table: &Table) -> Self {
        let mut labels = BTreeMap::new();
        for row in table.rows() {
            let Some(label) = row.get("label") else {
                continue;
            };
            labels.insert(
                label.to_owned(),
                AiLabel {
                    label: label.to_owned(),
                    kind: row.get("type").unwrap_or_default().to_owned(),
                    subteam: row.get("subteam").unwrap_or_default().to_owned(),
                },
            );
        }
        AiTable { labels }
    }

    /// Прочитать и разобрать поставляемую таблицу.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn load(assets: &Assets) -> Result<Self, LogicError> {
        let table = load_table_file(&assets.asset("Scripts/Spawn/ai.txt"), "ai")?;
        Ok(Self::from_table(&table))
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn get(&self, label: &str) -> Option<&AiLabel> {
        self.labels.get(label)
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn len(&self) -> usize {
        self.labels.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "people\tphase\tzone\tquantity\tlabel\tdirection\tteam\thands\timplants\t\
backpack\tbody\thead\tknee_left\tknee_right\tdont.spawn.if.no_space";

    fn table(rows: &str) -> String {
        format!("{HEADER}\r\n{rows}")
    }

    #[test]
    fn item_cell_parses_the_four_shapes() {
        assert_eq!(ItemCell::parse("").unwrap(), ItemCell::Empty);
        assert_eq!(ItemCell::parse("-").unwrap(), ItemCell::Empty);
        assert_eq!(
            ItemCell::parse("armor_1").unwrap(),
            ItemCell::Fixed("armor_1".to_owned())
        );
        assert_eq!(
            ItemCell::parse("(~ a b none)").unwrap(),
            ItemCell::Choice(vec![Some("a".to_owned()), Some("b".to_owned()), None])
        );
        assert_eq!(
            ItemCell::parse("(+ a b c)").unwrap(),
            ItemCell::All(vec!["a".to_owned(), "b".to_owned(), "c".to_owned()])
        );
    }

    #[test]
    fn item_cell_reads_the_operator_with_no_space_after_it() {
        // Шипнутая форма: `(~mac15c_normal eagle6_normal)`, без пробела после `~`.
        assert_eq!(
            ItemCell::parse("(~mac15c_normal eagle6_normal)").unwrap(),
            ItemCell::Choice(vec![
                Some("mac15c_normal".to_owned()),
                Some("eagle6_normal".to_owned())
            ])
        );
    }

    #[test]
    fn a_table_without_the_dont_spawn_column_parses_with_the_flag_off() {
        // Заголовок спавна «Власти Закона» (`Scripts/spawn/pd_5floor.txt`): 14 колонок.
        let bytes = "people\tphase\tzone\tquantity\tlabel\tdirection\tteam\thands\timplants\t\
backpack\tbody\thead\tknee_left\tknee_right\r\n\
beyker\t0.1.2\tbeyker\t1\tp_f\t1-12\tenemy\t-\tmetabolism_accelerator\trhino_base\t-\t-\t-\t-\r\n";
        let table = SpawnTable::parse("pd_5floor", bytes.as_bytes()).expect("parse");
        assert_eq!(table.entries.len(), 1);
        assert!(!table.entries[0].dont_spawn_if_no_space);
    }

    #[test]
    fn item_cell_handles_degenerate_single_option_lists() {
        // Шипнутая форма: `(+ add_10_ultra)`, ровно один предмет после `+`.
        assert_eq!(
            ItemCell::parse("(+ add_10_ultra)").unwrap(),
            ItemCell::All(vec!["add_10_ultra".to_owned()])
        );
        assert_eq!(
            ItemCell::parse("(~ only_option)").unwrap(),
            ItemCell::Choice(vec![Some("only_option".to_owned())])
        );
    }

    #[test]
    fn item_cell_rejects_an_unterminated_paren() {
        assert_eq!(
            ItemCell::parse("(~ a b"),
            Err(ItemCellErrorKind::Unterminated)
        );
    }

    #[test]
    fn item_cell_rejects_an_operator_with_no_options() {
        assert_eq!(ItemCell::parse("(~)"), Err(ItemCellErrorKind::NoOptions));
        assert_eq!(ItemCell::parse("(~ )"), Err(ItemCellErrorKind::NoOptions));
    }

    #[test]
    fn item_cell_rejects_an_unknown_operator() {
        assert_eq!(
            ItemCell::parse("(? a b)"),
            Err(ItemCellErrorKind::UnknownOperator('?'))
        );
    }

    #[test]
    fn resolve_is_a_pure_function_of_the_cell_and_the_injected_pick() {
        let fixed = ItemCell::Fixed("armor_1".to_owned());
        assert_eq!(
            fixed.resolve(&mut |_| panic!("Fixed must never call pick")),
            ["armor_1"]
        );

        let all = ItemCell::All(vec!["a".to_owned(), "b".to_owned()]);
        assert_eq!(
            all.resolve(&mut |_| panic!("All must never call pick")),
            ["a", "b"]
        );

        let choice = ItemCell::Choice(vec![Some("a".to_owned()), Some("b".to_owned()), None]);
        assert_eq!(
            choice.resolve(&mut |len| {
                assert_eq!(len, 3);
                0
            }),
            ["a"]
        );
        assert_eq!(choice.resolve(&mut |_| 1), ["b"]);
        // Индекс 2 — ветка `none`: разрешение даёт пустоту, а не ошибку.
        assert_eq!(choice.resolve(&mut |_| 2), Vec::<String>::new());

        assert_eq!(
            ItemCell::Empty.resolve(&mut |_| panic!("Empty must never call pick")),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_people_section_row_parses_every_column() {
        let text = table(
            "loris\t\tloris1\t1\tss_p\t12\tenemy\tmag31_normal\tauto_medikit\tadd_06_ultra\t\
armor_4\thead_set_2\t-\tgrenade_3\r\n",
        );
        let spawned = SpawnTable::parse("h_house", text.as_bytes()).expect("parse");
        assert_eq!(spawned.entries.len(), 1);
        let entry = &spawned.entries[0];
        assert_eq!(entry.section, Section::People);
        assert_eq!(entry.people, "loris");
        assert_eq!(
            entry.phase,
            Vec::<u32>::new(),
            "blank phase is an empty list"
        );
        assert_eq!(entry.zone, "loris1");
        assert_eq!(entry.quantity, 1);
        assert_eq!(entry.label, "ss_p");
        assert_eq!(entry.direction, "12");
        assert_eq!(entry.team, "enemy");
        assert_eq!(entry.hands, ItemCell::Fixed("mag31_normal".to_owned()));
        assert_eq!(entry.knee_left, ItemCell::Empty);
        assert_eq!(entry.knee_right, ItemCell::Fixed("grenade_3".to_owned()));
        assert!(!entry.dont_spawn_if_no_space);
    }

    #[test]
    fn a_dotted_phase_list_parses_in_order() {
        let text = table(
            "controller\t0.1.2\tlight_controller\t1\tp_p\t1-12\tenemy\t-\t-\t-\t-\t-\t-\t-\r\n",
        );
        let spawned = SpawnTable::parse("h_house", text.as_bytes()).expect("parse");
        assert_eq!(spawned.entries[0].phase, [0, 1, 2]);
    }

    #[test]
    fn dont_spawn_if_no_space_is_true_only_for_the_literal_yes() {
        let text = table(
            "mercenaries\t2.3\tmercenaries\t4\tm_p\t1-12\tenemy\t-\t-\t-\t-\t-\t-\t-\tyes\r\n",
        );
        let spawned = SpawnTable::parse("h_house", text.as_bytes()).expect("parse");
        assert!(spawned.entries[0].dont_spawn_if_no_space);
    }

    /// {ДИЗ 0x54C59A/0x54C73A}: `tolower` по каждому байту, затем точное сравнение с `yes` — регистр не важен, лишние пробелы не прощаются.
    #[test]
    fn dont_spawn_if_no_space_ignores_case_but_not_spaces() {
        for (cell, expected) in [
            ("Yes", true),
            ("YES", true),
            ("yes", true),
            ("no", false),
            ("yess", false),
            ("", false),
        ] {
            let text = table(&format!(
                "mercenaries\t2.3\tmercenaries\t4\tm_p\t1-12\tenemy\t-\t-\t-\t-\t-\t-\t-\t{cell}\r\n"
            ));
            let spawned = SpawnTable::parse("h_house", text.as_bytes()).expect("parse");
            assert_eq!(
                spawned.entries[0].dont_spawn_if_no_space, expected,
                "{cell:?}"
            );
        }
    }

    #[test]
    fn a_vehicles_marker_switches_the_section_for_the_rows_after_it() {
        let text = table(
            "player\t0\tplayer\t1\tsome_label\t3\tplayer\t-\t-\t-\t-\t-\t-\t-\r\n\
vehicles\tphase\tzone\tquantity\tlabel\tdirection\tteam\t\t\t\t\t\t\t\t\r\n\
patrol_drone\t0.1.2\tpatroldrone\t2\tpt_p\t1-12\tenemy\t\t\t\t\t\t\t\t\r\n",
        );
        let spawned = SpawnTable::parse("h_house", text.as_bytes()).expect("parse");
        // Сама строка-маркер записью не становится: две строки до неё — две записи, плюс одна после маркера.
        assert_eq!(spawned.entries.len(), 2);
        assert_eq!(spawned.entries[0].section, Section::People);
        assert_eq!(spawned.entries[1].section, Section::Vehicles);
        assert_eq!(spawned.entries[1].people, "patrol_drone");
    }

    #[test]
    fn a_traders_marker_after_a_vehicles_marker_switches_again() {
        let text = table(
            "vehicles\tphase\tzone\tquantity\tlabel\tdirection\tteam\t\t\t\t\t\t\t\t\r\n\
traders\tphase\tzone\tquantity\tlabel\tdirection\t\t\t\t\t\t\t\t\t\r\n\
samlee\t0.1.2.3\tsamlee\t1\tsamlee\t9\t\t\t\t\t\t\t\t\t\r\n",
        );
        let spawned = SpawnTable::parse("china_town", text.as_bytes()).expect("parse");
        assert_eq!(spawned.entries.len(), 1);
        assert_eq!(spawned.entries[0].section, Section::Traders);
        assert_eq!(spawned.entries[0].people, "samlee");
        assert_eq!(spawned.entries[0].team, "", "traders never carry a team");
    }

    #[test]
    fn an_unrecognised_section_marker_is_a_hard_error() {
        let text =
            table("mercenaries\tphase\tzone\tquantity\tlabel\tdirection\tteam\t\t\t\t\t\t\t\t\r\n");
        let error = SpawnTable::parse("h_house", text.as_bytes()).unwrap_err();
        assert_eq!(
            error.kind,
            SpawnErrorKind::UnknownSectionMarker("mercenaries".to_owned())
        );
    }

    #[test]
    fn a_row_that_only_partially_echoes_the_header_is_ordinary_data() {
        // `zone` оказалась настоящим именем зоны, НЕ буквальным «zone»: маркером её не считать лишь
        // потому, что `phase` тоже читается как «phase» — совпадение.
        let text = table("phase\t3\tzone\t1\tlabel\tdirection\tenemy\t-\t-\t-\t-\t-\t-\t-\r\n");
        let spawned = SpawnTable::parse("h_house", text.as_bytes()).expect("parse");
        assert_eq!(spawned.entries.len(), 1);
        assert_eq!(spawned.entries[0].people, "phase");
    }

    #[test]
    fn a_malformed_item_cell_is_a_spawn_error_naming_its_column() {
        let text = table("loris\t\tloris1\t1\tss_p\t12\tenemy\t(? a b)\t-\t-\t-\t-\t-\t-\r\n");
        let error = SpawnTable::parse("h_house", text.as_bytes()).unwrap_err();
        assert_eq!(
            error.kind,
            SpawnErrorKind::BadItemCell {
                column: "hands",
                value: "(? a b)".to_owned(),
                error: ItemCellErrorKind::UnknownOperator('?'),
            }
        );
    }

    #[test]
    fn a_malformed_phase_is_a_spawn_error() {
        let text = table("loris\tabc\tloris1\t1\tss_p\t12\tenemy\t-\t-\t-\t-\t-\t-\t-\r\n");
        let error = SpawnTable::parse("h_house", text.as_bytes()).unwrap_err();
        assert_eq!(error.kind, SpawnErrorKind::BadPhase("abc".to_owned()));
    }

    #[test]
    fn ai_table_reads_label_type_and_subteam() {
        let table = Table::parse(
            "ai.txt",
            "label\ttype\tsubteam\r\np_p\tpatrol\tpolice\r\nc4\trandomNPC(4)\tnone\r\n".as_bytes(),
        )
        .expect("parse");
        let ai = AiTable::from_table(&table);
        assert_eq!(ai.len(), 2);
        let entry = ai.get("p_p").expect("p_p");
        assert_eq!(entry.kind, "patrol");
        assert_eq!(entry.subteam, "police");
        assert_eq!(ai.get("c4").unwrap().kind, "randomNPC(4)");
        assert!(ai.get("missing").is_none());
    }
}
