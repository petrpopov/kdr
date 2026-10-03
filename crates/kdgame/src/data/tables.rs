//! Таблицы `Scripts/Logic/`: где лежат, как читаются.
//!
//! Всего 18 файлов; все читает `Table`, кроме перечисленных в `TRANSPOSED`.

use super::table::{Table, TableError};
use crate::data::Assets;
use std::error::Error;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

/// Все таблицы из `Scripts/Logic/` без `.txt`.
///
/// Список зафиксирован, а не берётся обходом каталога: пропавшая таблица должна ронять тест.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub const LOGIC_TABLES: [&str; 18] = [
    "alignment",
    "ammunition",
    "armors",
    "equipment",
    "forces",
    "grenades",
    "helper",
    "item_sets",
    "levelups",
    "logic_sounds",
    "news",
    "panic",
    "people",
    "str_res",
    "tech",
    "traders",
    "traits_desc",
    "weapons",
];

/// Таблицы со свойствами по первому столбцу и одной записью на столбец (в данных такая одна — `traders.txt`).
pub const TRANSPOSED: [&str; 1] = ["traders"];

/// Why a logic table could not be loaded.
#[derive(Debug)]
pub enum LogicError {
    Read { path: PathBuf, error: io::Error },
    Parse(TableError),
}

impl fmt::Display for LogicError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LogicError::Read { path, error } => {
                write!(formatter, "cannot read {}: {error}", path.display())
            }
            LogicError::Parse(error) => write!(formatter, "{error}"),
        }
    }
}

impl Error for LogicError {}

impl From<TableError> for LogicError {
    fn from(error: TableError) -> Self {
        LogicError::Parse(error)
    }
}

/// Logical archive path of a `Scripts/Logic/` table.
#[must_use]
pub fn logic_table_logical_path(name: &str) -> String {
    format!("Scripts/Logic/{name}.txt")
}

/// Read and parse one `Scripts/Logic/` table through the asset overlays.
pub fn load_logic_table(assets: &Assets, name: &str) -> Result<Table, LogicError> {
    load_table_file(&assets.asset(&logic_table_logical_path(name)), name)
}

/// Read and parse a table from an explicit path, applying the transposed rule by table name.
pub fn load_table_file(path: &Path, name: &str) -> Result<Table, LogicError> {
    let bytes = std::fs::read(path).map_err(|error| LogicError::Read {
        path: path.to_path_buf(),
        error,
    })?;
    let file = format!("{name}.txt");
    let table = if TRANSPOSED.contains(&name) {
        Table::parse_transposed(&file, &bytes)?
    } else {
        Table::parse(&file, &bytes)?
    };
    Ok(table)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_list_is_unique_and_sorted() {
        let mut sorted = LOGIC_TABLES;
        sorted.sort_unstable();
        assert_eq!(sorted, LOGIC_TABLES, "keep LOGIC_TABLES in sorted order");
        let mut deduped = sorted.to_vec();
        deduped.dedup();
        assert_eq!(deduped.len(), LOGIC_TABLES.len());
    }

    #[test]
    fn transposed_names_are_part_of_the_table_list() {
        for name in TRANSPOSED {
            assert!(LOGIC_TABLES.contains(&name), "{name} is not a logic table");
        }
    }

    #[test]
    fn logical_paths_use_the_scripts_logic_directory() {
        assert_eq!(
            logic_table_logical_path("weapons"),
            "Scripts/Logic/weapons.txt"
        );
    }
}
