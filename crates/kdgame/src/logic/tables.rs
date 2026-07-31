//! The `Scripts/Logic/` table set: where each table lives, how it is read, and what it holds.
//!
//! 18 files ship, and every subsystem above M3 is an interpreter of one or more of them. They are
//! all read by [`Table`] with the one exception recorded in [`TRANSPOSED`].

use super::table::{Table, TableError};
use crate::shell::Assets;
use std::error::Error;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

/// Every table shipped under `Scripts/Logic/`, without the `.txt`.
///
/// The list is fixed rather than discovered by directory scan so a corpus test can assert that
/// all 18 are present and readable — a missing table has to fail loudly, not shrink the gate.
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

/// Tables written with properties down the first column and one record per column.
///
/// `traders.txt` is the only one in the shipped corpus; it lists 165 properties (name, skin, then
/// one row per tradeable item) across 15 traders.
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
