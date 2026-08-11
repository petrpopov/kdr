//! Reader for the tab-separated tables under `Scripts/Logic/` (and the same format elsewhere in
//! `Scripts/`).
//!
//! Every shipped table is CP1251, tab-separated, with a header record naming the columns. The
//! rules below are not guesses: each one was measured across all 18 shipped `Scripts/Logic/*.txt`
//! files before being written down.
//!
//! * **Records end at CRLF and ONLY at CRLF. A bare LF is a DATA character**, inside quotes and
//!   outside them alike. This is the engine's own grammar, not a tolerance: `sub_405820` (the
//!   unquoted-cell reader) accumulates bytes until it sees `9` (`\t`) or `13` (`\r`) and nothing
//!   else, and `sub_4059F0` then demands a `10` right after that `13` (`"wrong format of txt: no
//!   \n after \r"`) or throws `mll::utils::wrong_format`. Byte `10` is never tested for.
//!
//!   Until 2026-08-10 this reader ALSO ended a record at a bare LF, which was measured only over
//!   `Scripts/Logic/` — where no bare LF exists outside quotes at all, so nothing showed. Over
//!   `Scripts/pol/` it shredded real records: `locale.txt` came out as **1031** records instead of
//!   **966** and `locale2.txt` as **1225** instead of **1220**. The damage is concentrated: only
//!   **5** records of `locale.txt` and **1** of `locale2.txt` carry a bare LF OUTSIDE quotes (65
//!   and 5 of them respectively), and they became 70 phantom records between them —
//!   `bartolomiu_talk` alone split into five, the first of which said `"Э-э-э, "` and had lost its
//!   `.wav`. Quoted multi-line cells (296 bare LFs in `locale2.txt`, 400 in `locale.txt`) were
//!   already handled correctly, which is why the totals are 1031/1225 and not 1366/1516.
//!
//!   One deliberate divergence remains: a lone `\r` with no `\n` after it is accepted here as a
//!   record end, where the original throws. No shipped file under `Scripts/` contains a lone `\r`
//!   (measured across both overlays), so this only affects hand-edited data.
//! * **A field is quoted only when the quote is its FIRST character**, and `""` inside a quoted
//!   field is one literal quote — plain CSV escaping. 415 fields across the corpus carry quotes
//!   (`weapons.txt` barrel/shell offsets `"0.127;0.017;0.066"`, weapon names like
//!   `"А.Г. ""Клевер"""`); zero of them place a quote anywhere but at the field start, so a quote
//!   mid-field is data, not syntax.
//! * **A record whose fields are ALL blank is a section separator, not a row.** `people.txt` has
//!   4 and `tech.txt` 2 — rows of nothing but tabs, used to group the table visually.
//! * **A record may be SHORTER than the header** (trailing columns simply absent — `item_sets.txt`,
//!   `str_res.txt`, `helper.txt`); missing fields read as empty. No record under `Scripts/Logic/`
//!   is LONGER than its header, so that case is a hard error rather than a silent truncation.
//!
//!   ⚠️ That measurement covers `Scripts/Logic/` only, and **one shipped file outside it breaks the
//!   rule**: `Scripts/interface/MapEpisode2.txt` names 14 columns and writes up to 27 fields, so
//!   [`Table::parse`] rejects it (found 2026-08-10, pinned in `tests/logic_localization.rs`). The
//!   original does not care — `sub_5CC950` resolves a column by NAME and the reader indexes the
//!   record, so trailing fields are simply never looked at. Nothing in the port reads that file
//!   yet; the block that starts reading `Scripts/interface/` has to decide whether to relax this.
//!
//! `traders.txt` is transposed — property names run down the first column and each trader is a
//! column — so it gets [`Table::parse_transposed`]. Its property names are NOT unique
//! (`fiery_grenade` appears twice), which is why columns are a `Vec` looked up by first match
//! rather than a map.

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

    /// Parse a transposed table: the first column names the properties, every other column is one
    /// record. Used by `traders.txt`, the only shipped table written this way.
    ///
    /// The transposed header is the first field of every source record, and record `n` is built
    /// from field `n` of each. Source records are read verbatim here — a blank one is a real
    /// (empty-named) property in this layout, not a separator, and dropping it would shift every
    /// later property.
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

/// Split CP1251 bytes into records of raw fields — the engine's whole TSV grammar.
///
/// ≙ `sub_406E40` (0x406E40, the record loop) over `sub_4059F0` (0x4059F0, one cell), which
/// dispatches to `sub_4055D0` (0x4055D0, quoted) or `sub_405820` (0x405820, unquoted). Public
/// because two shipped files have NO header record and so cannot go through [`Table::parse`]:
/// `Scripts/interface/Tips.txt` (one tip per record) and `Scripts/credits.txt` (the whole credit
/// roll as a single quoted cell).
///
/// # Errors
/// [`TableErrorKind::UnterminatedQuote`] when a quoted cell never closes.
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
    // A final record without a trailing newline still counts; a trailing newline does not invent
    // an empty one.
    if !field.is_empty() || !fields.is_empty() {
        fields.push(field);
        records.push(fields);
    }
    Ok(records)
}

/// Inverse of the decoder, for tests that want to feed Cyrillic through the real byte path.
///
/// Shared by every `Scripts/` reader's own tests: a table fixture typed as Rust source is UTF-8,
/// and the readers take CP1251 bytes, so a test that skipped this would be testing a path the game
/// never walks.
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
        // helper.txt writes multi-line tips this way: CRLF ends the record, the inner LF does not.
        let table = table("sys_name\tmessage\r\nnew_hero\t\"first\nsecond\"\r\n");
        assert_eq!(table.len(), 1);
        assert_eq!(
            table.row(0).expect("row").get("message"),
            Some("first\nsecond")
        );
    }

    #[test]
    fn a_bare_lf_outside_quotes_is_data_and_does_not_end_the_record() {
        // `sub_405820` accumulates until 9 or 13; byte 10 is never tested for. This is the shape
        // of `locale.txt`'s `bartolomiu_talk`, which used to shred into five phantom records and
        // lose its `.wav`.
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
        // people.txt/tech.txt group their rows with records of nothing but tabs.
        let table = table("a\tb\r\n1\t2\r\n\t\r\n3\t4\r\n");
        assert_eq!(table.len(), 2);
        assert_eq!(table.row(1).expect("row").get("a"), Some("3"));
    }

    #[test]
    fn a_short_record_pads_with_empty_fields() {
        // item_sets.txt/str_res.txt drop trailing columns entirely.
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
        // traders.txt shape: property names down the first column, one column per trader.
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
        // `fiery_grenade` really is listed twice in the shipped traders.txt.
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
        // traders.txt's `properties` row has no values; dropping it would shift every later
        // property name onto the wrong data.
        let table = Table::parse_transposed(
            "traders.txt",
            &encode_cp1251("sys_name\tdoshi\r\nproperties\t\r\nname\tДоши\r\n"),
        )
        .expect("parse");
        assert_eq!(table.columns(), ["sys_name", "properties", "name"]);
        assert_eq!(table.row(0).expect("row").get("name"), Some("Доши"));
    }
}
