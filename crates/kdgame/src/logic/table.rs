//! Читатель таблиц с табуляцией из `Scripts/Logic/` (и того же формата в остальном `Scripts/`).
//! Каждая шипнутая таблица — CP1251, с табуляцией, с заголовочной записью имён колонок. Правила
//! ниже — не догадки: каждое измерено по всем 18 шипнутым `Scripts/Logic/*.txt`.
//! * **Записи кончаются на CRLF и ТОЛЬКО на CRLF. Одиночный LF — СИМВОЛ ДАННЫХ**, и в кавычках, и
//!   вне них. Это грамматика самого движка, а не терпимость: `sub_405820` (читатель ячейки без
//!   кавычек) копит байты, пока не встретит `9` (`\t`) или `13` (`\r`), и `sub_4059F0` после этого
//!   требует `10` сразу за `13` (`"wrong format of txt: no \n after \r"`), иначе бросает
//!   `mll::utils::wrong_format`. Байт `10` не проверяется нигде.
//!   Раньше читатель ТОЖЕ кончал запись на одиночном LF, измерено лишь по `Scripts/Logic/`, где
//!   одиночных LF вне кавычек нет, поэтому не проявлялось. На `Scripts/pol/` он крошил настоящие
//!   записи: `locale.txt` давал **1031** записей вместо **966**, `locale2.txt` — **1225** вместо
//!   **1220**. Урон сосредоточен: одиночный LF ВНЕ кавычек несут лишь **5** записей `locale.txt`
//!   и **1** `locale2.txt` (65 и 5 LF), давшие 70 фантомных записей — `bartolomiu_talk`
//!   раскололась на пять, первая гласила `"Э-э-э, "` и потеряла `.wav`. Многострочные ячейки в
//!   кавычках (296 LF в `locale2.txt`, 400 в `locale.txt`) обрабатывались верно, поэтому итог
//!   1031/1225, а не 1366/1516.
//!   ОТСТУПЛЕНИЕ: одиночный `\r` без `\n` после него принимается здесь концом записи, а оригинал
//!   бросает исключение; ни один шипнутый файл `Scripts/` одиночного `\r` не содержит (замер по
//!   обоим оверлеям), так что касается лишь ручных правок.
//! * **Поле в кавычках, только если кавычка — его ПЕРВЫЙ символ**, а `""` внутри — одна кавычка
//!   (обычное экранирование CSV). 415 полей корпуса несут кавычки (смещения ствола/гильзы
//!   `weapons.txt` `"0.127;0.017;0.066"`, имена вроде `"А.Г. ""Клевер"""`); ни одно не ставит
//!   кавычку не в начале поля, поэтому кавычка посреди поля — данные, а не синтаксис.
//! * **Запись из одних пустых полей — разделитель секций, а не строка.** В `people.txt` их 4, в
//!   `tech.txt` 2 — строки из одних табуляций, группирующие таблицу визуально.
//! * **Запись может быть КОРОЧЕ заголовка** (хвостовые колонки отсутствуют — `item_sets.txt`,
//!   `str_res.txt`, `helper.txt`); недостающие поля читаются пустыми. ДЛИННЕЕ заголовка в
//!   `Scripts/Logic/` нет ни одной записи, поэтому такой случай — жёсткая ошибка, а не молчаливое
//!   усечение.
//!   ⚠️ Замер покрывает только `Scripts/Logic/`, и **один шипнутый файл вне него правило
//!   ломает**: `Scripts/interface/MapEpisode2.txt` называет 14 колонок и пишет до 27 полей, так
//!   что [`Table::parse`] его отвергает (закреплено в `tests/logic_localization.rs`). Оригиналу
//!   всё равно: `sub_5CC950` разрешает колонку по ИМЕНИ, читатель индексирует запись, и хвостовые
//!   поля просто не просматриваются. Порт этот файл пока не читает; блок, который начнёт читать
//!   `Scripts/interface/`, обязан решить, ослаблять ли правило.
//! `traders.txt` транспонирован — имена свойств идут вниз по первой колонке, каждый торговец —
//! колонка, — поэтому у него [`Table::parse_transposed`]. Имена свойств там НЕ уникальны
//! (`fiery_grenade` дважды), потому колонки — `Vec` с поиском по первому совпадению, а не карта.

use mll_core::text::decode_cp1251;
use std::error::Error;
use std::fmt;

/// A parsed logic table: named columns plus records, each padded to the column count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    name: String,
    columns: Vec<String>,
    records: Vec<Vec<String>>,
}

/// One record, borrowed together with the table that names its columns.
#[derive(Debug, Clone, Copy)]
pub struct Row<'a> {
    table: &'a Table,
    index: usize,
}

/// Why a table could not be read, or a field could not be interpreted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableError {
    /// Table file name, for a message that says which file is at fault.
    pub table: String,
    /// 1-based record number (the header is record 0), when the fault is inside a record.
    pub record: Option<usize>,
    pub kind: TableErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableErrorKind {
    /// The file holds no header record at all.
    Empty,
    /// A record carries more fields than the header names columns.
    TooManyFields { columns: usize, fields: usize },
    /// A quoted field never closed before end of file.
    UnterminatedQuote,
    /// A caller asked for a column this table does not have.
    NoSuchColumn { column: String },
    /// A field did not parse as the requested number.
    NotANumber { column: String, value: String },
}

impl fmt::Display for TableError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.table)?;
        if let Some(record) = self.record {
            write!(formatter, " record {record}")?;
        }
        write!(formatter, ": ")?;
        match &self.kind {
            TableErrorKind::Empty => write!(formatter, "no header record"),
            TableErrorKind::TooManyFields { columns, fields } => write!(
                formatter,
                "{fields} fields but the header names only {columns} columns"
            ),
            TableErrorKind::UnterminatedQuote => write!(formatter, "unterminated quoted field"),
            TableErrorKind::NoSuchColumn { column } => write!(formatter, "no column {column:?}"),
            TableErrorKind::NotANumber { column, value } => {
                write!(formatter, "column {column:?} is not a number: {value:?}")
            }
        }
    }
}

impl Error for TableError {}

impl Table {
    /// Parse a table whose first record names the columns.
    pub fn parse(name: &str, bytes: &[u8]) -> Result<Self, TableError> {
        let records = split_records(name, bytes)?;
        let mut records = records.into_iter();
        let Some(columns) = records.next() else {
            return Err(TableError {
                table: name.to_owned(),
                record: None,
                kind: TableErrorKind::Empty,
            });
        };
        let mut table = Table {
            name: name.to_owned(),
            columns,
            records: Vec::new(),
        };
        for (offset, fields) in records.enumerate() {
            table.push_record(offset + 1, fields)?;
        }
        Ok(table)
    }

    /// Разобрать транспонированную таблицу: первая колонка называет свойства, каждая другая — одна запись.
    /// Используется `traders.txt`, единственной так записанной шипнутой таблицей.
    /// Заголовок транспонированной — первое поле каждой исходной записи, а запись `n` строится из
    /// поля `n` каждой. Исходные записи читаются дословно: пустая здесь — настоящее свойство с
    /// пустым именем, а не разделитель, и её удаление сдвинуло бы все последующие свойства.
    pub fn parse_transposed(name: &str, bytes: &[u8]) -> Result<Self, TableError> {
        let source = split_records(name, bytes)?;
        if source.is_empty() {
            return Err(TableError {
                table: name.to_owned(),
                record: None,
                kind: TableErrorKind::Empty,
            });
        }
        let width = source.iter().map(Vec::len).max().unwrap_or(0);
        let columns: Vec<String> = source
            .iter()
            .map(|fields| fields.first().cloned().unwrap_or_default())
            .collect();
        let records = (1..width)
            .map(|column| {
                source
                    .iter()
                    .map(|fields| fields.get(column).cloned().unwrap_or_default())
                    .collect()
            })
            .collect();
        Ok(Table {
            name: name.to_owned(),
            columns,
            records,
        })
    }

    fn push_record(&mut self, number: usize, mut fields: Vec<String>) -> Result<(), TableError> {
        if fields.iter().all(|field| field.trim().is_empty()) {
            return Ok(()); // section separator, see the module docs
        }
        if fields.len() > self.columns.len() {
            return Err(TableError {
                table: self.name.clone(),
                record: Some(number),
                kind: TableErrorKind::TooManyFields {
                    columns: self.columns.len(),
                    fields: fields.len(),
                },
            });
        }
        fields.resize(self.columns.len(), String::new());
        self.records.push(fields);
        Ok(())
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn columns(&self) -> &[String] {
        &self.columns
    }

    /// Index of the FIRST column with this name; `traders.txt` proves names can repeat.
    #[must_use]
    pub fn column_index(&self, column: &str) -> Option<usize> {
        self.columns.iter().position(|name| name == column)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.records.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub fn rows(&self) -> impl ExactSizeIterator<Item = Row<'_>> + '_ {
        (0..self.records.len()).map(|index| Row { table: self, index })
    }

    #[must_use]
    pub fn row(&self, index: usize) -> Option<Row<'_>> {
        (index < self.records.len()).then_some(Row { table: self, index })
    }
}

impl<'a> Row<'a> {
    /// 1-based record number among the table's non-separator records.
    #[must_use]
    pub fn number(&self) -> usize {
        self.index + 1
    }

    /// Field by column position.
    #[must_use]
    pub fn field(&self, index: usize) -> Option<&'a str> {
        self.table.records[self.index]
            .get(index)
            .map(String::as_str)
    }

    /// Field by column name, or `None` when the table has no such column.
    #[must_use]
    pub fn get(&self, column: &str) -> Option<&'a str> {
        self.table
            .column_index(column)
            .and_then(|at| self.field(at))
    }

    /// Field by column name, erroring when the column is absent — for required columns, so a
    /// renamed or missing column fails loudly instead of reading as empty.
    pub fn required(&self, column: &str) -> Result<&'a str, TableError> {
        self.get(column).ok_or_else(|| self.error(column, None))
    }

    /// Required field parsed as `f32`.
    pub fn f32(&self, column: &str) -> Result<f32, TableError> {
        let value = self.required(column)?;
        value
            .trim()
            .parse()
            .map_err(|_| self.error(column, Some(value)))
    }

    /// Required field parsed as `i32`.
    pub fn i32(&self, column: &str) -> Result<i32, TableError> {
        let value = self.required(column)?;
        value
            .trim()
            .parse()
            .map_err(|_| self.error(column, Some(value)))
    }

    fn error(&self, column: &str, value: Option<&str>) -> TableError {
        TableError {
            table: self.table.name.clone(),
            record: Some(self.number()),
            kind: match value {
                Some(value) => TableErrorKind::NotANumber {
                    column: column.to_owned(),
                    value: value.to_owned(),
                },
                None => TableErrorKind::NoSuchColumn {
                    column: column.to_owned(),
                },
            },
        }
    }
}

/// Разбить байты CP1251 на записи сырых полей — вся грамматика TSV движка. ≙ `sub_406E40`
/// (0x406E40, цикл записей) над `sub_4059F0` (0x4059F0, одна ячейка), направляющей в `sub_4055D0`
/// (0x4055D0, в кавычках) или `sub_405820` (0x405820, без кавычек). Публично, потому что два
/// шипнутых файла БЕЗ заголовка не могут идти через [`Table::parse`]: `Scripts/interface/Tips.txt`
/// (по подсказке на запись) и `Scripts/credits.txt` (все титры одной ячейкой в кавычках).
///
/// # Errors
/// [`TableErrorKind::UnterminatedQuote`] — ячейка в кавычках не закрылась.
pub fn split_records(name: &str, bytes: &[u8]) -> Result<Vec<Vec<String>>, TableError> {
    let text = decode_cp1251(bytes);
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut fields: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut at_field_start = true;
    let mut characters = text.chars().peekable();

    while let Some(character) = characters.next() {
        if quoted {
            if character == '"' {
                if characters.peek() == Some(&'"') {
                    characters.next();
                    field.push('"');
                } else {
                    quoted = false;
                }
            } else {
                field.push(character);
            }
            continue;
        }
        match character {
            '"' if at_field_start => quoted = true,
            '\t' => {
                fields.push(std::mem::take(&mut field));
                at_field_start = true;
            }
            '\r' => {
                if characters.peek() == Some(&'\n') {
                    characters.next();
                }
                fields.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut fields));
                at_field_start = true;
            }
            _ => {
                field.push(character);
                at_field_start = false;
            }
        }
    }
    if quoted {
        return Err(TableError {
            table: name.to_owned(),
            record: Some(records.len() + 1),
            kind: TableErrorKind::UnterminatedQuote,
        });
    }
    // Последняя запись без завершающего перевода строки считается; завершающий перевод строки
    // пустую не порождает.
    if !field.is_empty() || !fields.is_empty() {
        fields.push(field);
        records.push(fields);
    }
    Ok(records)
}

/// Обратное декодеру — для тестов, подающих кириллицу по настоящему байтовому пути.
/// Общий для тестов всех читателей `Scripts/`: фикстура-таблица в Rust — UTF-8, а читатели берут
/// байты CP1251, и тест без этого проверял бы путь, которым игра не ходит.
#[cfg(test)]
pub(crate) fn encode_cp1251(text: &str) -> Vec<u8> {
    text.chars()
        .map(|character| match character {
            '\u{0}'..='\u{7F}' => character as u8,
            'А'..='я' => (character as u32 - 0x0410 + 0xC0) as u8,
            'Ё' => 0xA8,
            'ё' => 0xB8,
            '«' => 0xAB,
            '»' => 0xBB,
            '—' => 0x97,
            '…' => 0x85,
            other => panic!("no CP1251 byte for {other:?}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(text: &str) -> Table {
        Table::parse("test.txt", &encode_cp1251(text)).expect("parse")
    }

    #[test]
    fn reads_header_and_records() {
        let table = table("sys_name\tname\tcost\r\namc4\tAMC\t200\r\ndu\tDU\t450\r\n");
        assert_eq!(table.columns(), ["sys_name", "name", "cost"]);
        assert_eq!(table.len(), 2);
        let row = table.row(0).expect("first row");
        assert_eq!(row.get("sys_name"), Some("amc4"));
        assert_eq!(row.i32("cost"), Ok(200));
        assert_eq!(table.row(1).expect("second row").get("name"), Some("DU"));
    }

    #[test]
    fn a_bare_lf_inside_a_quoted_field_stays_in_the_value() {
        // `helper.txt` пишет многострочные подсказки так: CRLF кончает запись, внутренний LF — нет.
        let table = table("sys_name\tmessage\r\nnew_hero\t\"first\nsecond\"\r\n");
        assert_eq!(table.len(), 1);
        assert_eq!(
            table.row(0).expect("row").get("message"),
            Some("first\nsecond")
        );
    }

    #[test]
    fn a_bare_lf_outside_quotes_is_data_and_does_not_end_the_record() {
        // `sub_405820` копит до 9 или 13; байт 10 не проверяется нигде. Такова форма
        // `bartolomiu_talk` из `locale.txt`, которая раньше крошилась на пять фантомных записей и
        // теряла `.wav`.
        let table = table("sys_id\ttext\tsound\r\ntalk\tЭ-э-э, \nвот\tq/rm_04.wav\r\n");
        assert_eq!(table.len(), 1);
        let row = table.row(0).expect("row");
        assert_eq!(row.get("text"), Some("Э-э-э, \nвот"));
        assert_eq!(row.get("sound"), Some("q/rm_04.wav"));
    }

    #[test]
    fn doubled_quotes_inside_a_quoted_field_are_one_literal_quote() {
        let table = table("sys_name\tname\r\nag\t\"А.Г. \"\"Клевер\"\"\"\r\n");
        assert_eq!(
            table.row(0).expect("row").get("name"),
            Some("А.Г. \"Клевер\"")
        );
    }

    #[test]
    fn a_quote_after_the_first_character_is_data() {
        let table = table("sys_name\tname\r\nx\t12\"34\r\n");
        assert_eq!(table.row(0).expect("row").get("name"), Some("12\"34"));
    }

    #[test]
    fn an_all_blank_record_is_a_separator_and_not_a_row() {
        // `people.txt`/`tech.txt` группируют строки записями из одних табуляций.
        let table = table("a\tb\r\n1\t2\r\n\t\r\n3\t4\r\n");
        assert_eq!(table.len(), 2);
        assert_eq!(table.row(1).expect("row").get("a"), Some("3"));
    }

    #[test]
    fn a_short_record_pads_with_empty_fields() {
        // `item_sets.txt`/`str_res.txt` вовсе опускают хвостовые колонки.
        let table = table("sys_name\tcontent\tcaliber\tdescription\r\nset_body\tarmor(x)\r\n");
        let row = table.row(0).expect("row");
        assert_eq!(row.get("caliber"), Some(""));
        assert_eq!(row.get("description"), Some(""));
    }

    #[test]
    fn a_record_longer_than_the_header_is_an_error() {
        let error = Table::parse("test.txt", &encode_cp1251("a\tb\r\n1\t2\t3\r\n")).unwrap_err();
        assert_eq!(
            error.kind,
            TableErrorKind::TooManyFields {
                columns: 2,
                fields: 3
            }
        );
        assert_eq!(error.record, Some(1));
    }

    #[test]
    fn an_unterminated_quote_is_an_error() {
        let error = Table::parse("test.txt", &encode_cp1251("a\r\n\"open")).unwrap_err();
        assert_eq!(error.kind, TableErrorKind::UnterminatedQuote);
    }

    #[test]
    fn a_missing_column_is_an_error_not_an_empty_field() {
        let table = table("a\r\n1\r\n");
        let row = table.row(0).expect("row");
        assert_eq!(row.get("b"), None);
        assert_eq!(
            row.required("b").unwrap_err().kind,
            TableErrorKind::NoSuchColumn {
                column: "b".to_owned()
            }
        );
    }

    #[test]
    fn a_non_numeric_field_reports_its_column_and_value() {
        let table = table("a\tcost\r\nx\t-\r\n");
        assert_eq!(
            table.row(0).expect("row").i32("cost").unwrap_err().kind,
            TableErrorKind::NotANumber {
                column: "cost".to_owned(),
                value: "-".to_owned()
            }
        );
    }

    #[test]
    fn cp1251_bytes_decode_into_the_fields() {
        let table = table("sys_name\tname\r\ndu\tДамский угодник\r\n");
        assert_eq!(
            table.row(0).expect("row").get("name"),
            Some("Дамский угодник")
        );
    }

    #[test]
    fn a_final_record_without_a_trailing_newline_still_counts() {
        let table = table("a\tb\r\n1\t2");
        assert_eq!(table.len(), 1);
        assert_eq!(table.row(0).expect("row").get("b"), Some("2"));
    }

    #[test]
    fn transposed_tables_read_the_first_column_as_property_names() {
        // Форма `traders.txt`: имена свойств вниз по первой колонке, по колонке на торговца.
        let table = Table::parse_transposed(
            "traders.txt",
            &encode_cp1251("sys_name\tdoshi\tsamlee\r\nname\tДоши\tСам Ли\r\namc4\t1\t0\r\n"),
        )
        .expect("parse");
        assert_eq!(table.columns(), ["sys_name", "name", "amc4"]);
        assert_eq!(table.len(), 2);
        let doshi = table.row(0).expect("first trader");
        assert_eq!(doshi.get("sys_name"), Some("doshi"));
        assert_eq!(doshi.get("name"), Some("Доши"));
        assert_eq!(doshi.get("amc4"), Some("1"));
        assert_eq!(
            table.row(1).expect("second trader").get("sys_name"),
            Some("samlee")
        );
    }

    #[test]
    fn transposed_tables_keep_duplicate_property_names_addressable_by_index() {
        // `fiery_grenade` в шипнутом `traders.txt` действительно записана дважды.
        let table = Table::parse_transposed(
            "traders.txt",
            &encode_cp1251("sys_name\tdoshi\r\nfiery_grenade\t1\r\nfiery_grenade\t2\r\n"),
        )
        .expect("parse");
        assert_eq!(
            table.columns(),
            ["sys_name", "fiery_grenade", "fiery_grenade"]
        );
        let row = table.row(0).expect("row");
        assert_eq!(row.get("fiery_grenade"), Some("1"));
        assert_eq!(row.field(2), Some("2"));
    }

    #[test]
    fn transposed_tables_keep_a_blank_property_row_as_a_column() {
        // Строка `properties` в `traders.txt` значений не несёт; её удаление сдвинуло бы все
        // последующие имена свойств на чужие данные.
        let table = Table::parse_transposed(
            "traders.txt",
            &encode_cp1251("sys_name\tdoshi\r\nproperties\t\r\nname\tДоши\r\n"),
        )
        .expect("parse");
        assert_eq!(table.columns(), ["sys_name", "properties", "name"]);
        assert_eq!(table.row(0).expect("row").get("name"), Some("Доши"));
    }
}
