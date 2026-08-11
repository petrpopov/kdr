//! `Scripts/pol/locale2.txt` — the localization OVERLAY over the `Scripts/Logic/` tables.
//!
//! This is not a second string table beside [`super::str_res`]; it is the text that REPLACES the
//! `name` / `description` / `initials` / `ammo_info` / `LevelName` / `news` / `desc` columns of the
//! tables the port already reads. A key is `<table>.<sys_name>.<column>` — `weapons.amc4.name`,
//! `people.loris.description`, `levels.h_house.levelname` — and all 1201 shipped keys have exactly
//! that shape, over 13 table prefixes (`people` 317, `ammunition` 183, `tech` 167, `equipment` 150,
//! `weapons` 147, `news` 64, `armors` 39, `levels` 31, `traders` 30, `grenades` 27, `forces` 24,
//! `alignment` 14, `traits_desc` 8) and 7 column suffixes.
//!
//! # The finding that makes this module change what the game shows
//!
//! **The table's own column is dead.** Every consumer read out of the image builds the key and goes
//! to locale2 and ONLY to locale2 — there is no fallback to the column of the same name:
//!
//! * `sub_58A6B0` opens `scripts/logic/traits_desc.txt` purely to check that the `sys_name` exists,
//!   then takes its text from `traits_desc.<x>.desc`;
//! * `sub_518FB0` reads `forces.<x>.name` / `forces.<x>.description`;
//! * `sub_524CC0` reads `helper.<x>.message`.
//!
//! And the two sources really do disagree: 5 of the 8 `traits_desc` rows differ between file and
//! overlay (`accuracy` 413 bytes vs 464, `strength` 265 vs 328, plus `dexterity`, `intelligence`,
//! `mechanics`), 101 of 147 `weapons` display cells differ, 210 of 316 `people` ones. A port that
//! shows `weapons.txt::name` is therefore showing text the original never shows. That is why
//! [`super::items::ItemTables::load`], [`super::people::PeopleTables::load`] and
//! [`super::levels::LevelTable::load`] hand their display columns through [`Locale2::field`] the
//! moment they are read — the overlay is applied at load, not at draw, so there is no code path in
//! this port that can reach the dead column by accident.
//!
//! Consequence, faithfully reproduced: where the overlay has no key the text is **empty**, not the
//! table's value. Four shipped rows land there (`people.speaker`, `people.tom_1` and two `tech`
//! rows have no `.name` key), and the original shows them blank.
//!
//! # Loading, `sub_5C2DC0` (0x5C2DC0)
//!
//! Two columns, `sys_id` and `text`, read by NAME through `sub_5CC950`; iteration starts at record
//! 1, so the header is skipped. The key is lower-cased with `tolower` as it goes in — that is not
//! cosmetic, it is what makes the shipped column name `LevelName` reachable from the image's own
//! literal `".levelname"`. Every shipped key is pure ASCII (measured on all 1201), so
//! `to_ascii_lowercase` reproduces `tolower` exactly here. The lookup itself (`sub_5CB3B0`) is a
//! byte-for-byte hash compare with no case folding of its own, so [`Locale2::get`] lower-cases the
//! query for the same reason.
//!
//! A miss returns **the empty string** (`sub_5C31A0` returns `this + 20`, the empty `std::string`
//! its constructor built) — the same silent blank [`super::str_res::StringTable::get`] produces,
//! and unlike [`super::locale::Locale`], which prints its misses on the screen.

use super::table::{Table, TableError};
use super::tables::LogicError;
use crate::shell::Assets;
use std::collections::BTreeMap;

/// Logical path of the overlay, as `sub_5C2DC0` spells it (`"scripts/pol/locale2.txt"`).
pub const LOCALE2_PATH: &str = "Scripts/pol/locale2.txt";

/// The key column.
const KEY_COLUMN: &str = "sys_id";
/// The text column.
const TEXT_COLUMN: &str = "text";

/// ≙ the `sub_5C31D0` singleton's map: every `<table>.<sys_name>.<column>` key, lower-cased.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Locale2 {
    rows: BTreeMap<String, String>,
}

impl Locale2 {
    /// ≙ `sub_5C2DC0` (0x5C2DC0): read `Scripts/pol/locale2.txt` into the overlay.
    ///
    /// # Errors
    /// Whatever [`Table::parse`] rejects.
    pub fn parse(name: &str, bytes: &[u8]) -> Result<Locale2, TableError> {
        Ok(Locale2::from_table(&Table::parse(name, bytes)?))
    }

    /// The same over an already-parsed table.
    #[must_use]
    pub fn from_table(table: &Table) -> Locale2 {
        let mut rows = BTreeMap::new();
        for row in table.rows() {
            let Some(key) = row.get(KEY_COLUMN).map(str::trim) else {
                continue;
            };
            if key.is_empty() {
                continue;
            }
            rows.insert(
                key.to_ascii_lowercase(),
                row.get(TEXT_COLUMN).unwrap_or_default().to_owned(),
            );
        }
        Locale2 { rows }
    }

    /// Read the overlay through the asset layer, the way the original's singleton constructor does.
    ///
    /// # Errors
    /// [`LogicError::Read`] when the file is absent, [`LogicError::Parse`] when it is malformed.
    pub fn load(assets: &Assets) -> Result<Locale2, LogicError> {
        let path = assets.asset(LOCALE2_PATH);
        let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
        Ok(Locale2::parse("locale2.txt", &bytes)?)
    }

    /// The same, but an unreadable overlay yields an EMPTY one instead of an error.
    ///
    /// Used by the table loaders: the original has no error path here either — a missing
    /// `locale2.txt` simply makes every lookup miss, and every entity name in the game goes blank.
    /// A level that refuses to load because a text file is absent would be this port's invention.
    #[must_use]
    pub fn load_or_empty(assets: &Assets) -> Locale2 {
        match Locale2::load(assets) {
            Ok(overlay) => overlay,
            Err(error) => {
                eprintln!("kdr: no {LOCALE2_PATH}, every localized name will be blank: {error}");
                Locale2::default()
            }
        }
    }

    /// ≙ `sub_5C31A0` (0x5C31A0): the text for a whole key, or **the empty string** on a miss.
    #[must_use]
    pub fn get(&self, key: &str) -> &str {
        self.rows
            .get(&key.to_ascii_lowercase())
            .map_or("", String::as_str)
    }

    /// The overlay cell for one column of one table row: builds `<table>.<sys_name>.<column>` the
    /// way `sub_58A6B0`/`sub_518FB0`/`sub_524CC0` build it and calls [`Self::get`].
    ///
    /// Lower-casing is what makes `field("levels", "h_house", "LevelName")` find the shipped key
    /// `levels.h_house.LevelName` — the image asks for `.levelname`, and the loader lower-cased
    /// the stored key to match.
    #[must_use]
    pub fn field(&self, table: &str, sys_name: &str, column: &str) -> &str {
        self.get(&format!("{table}.{sys_name}.{column}"))
    }

    /// [`Self::field`] as an owned `String`, for the readers that store their display text.
    #[must_use]
    pub fn field_owned(&self, table: &str, sys_name: &str, column: &str) -> String {
        self.field(table, sys_name, column).to_owned()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Every key of one table prefix, sorted — for the corpus gate, which checks the shipped shape
    /// (13 prefixes, 1201 keys) rather than trusting this reader's own count.
    #[must_use]
    pub fn keys_with_prefix(&self, prefix: &str) -> Vec<&str> {
        let prefix = format!("{}.", prefix.to_ascii_lowercase());
        self.rows
            .keys()
            .filter(|key| key.starts_with(&prefix))
            .map(String::as_str)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::logic::table::encode_cp1251;

    fn overlay(text: &str) -> Locale2 {
        Locale2::parse("locale2.txt", &encode_cp1251(text)).expect("parse")
    }

    #[test]
    fn a_key_is_table_dot_sysname_dot_column() {
        let overlay = overlay("sys_id\ttext\r\nweapons.amc4.name\tАМК-4\r\n");
        assert_eq!(overlay.field("weapons", "amc4", "name"), "АМК-4");
        assert_eq!(overlay.get("weapons.amc4.name"), "АМК-4");
    }

    #[test]
    fn the_key_is_lowercased_on_the_way_in_and_on_the_way_out() {
        // The shipped file spells `LevelName`; the image asks for `.levelname`. `sub_5C2DC0`'s
        // `tolower` loop is the only thing that makes the two meet.
        let overlay = overlay("sys_id\ttext\r\nlevels.h_house.LevelName\tЖилая зона\r\n");
        assert_eq!(
            overlay.field("levels", "h_house", "levelname"),
            "Жилая зона"
        );
        assert_eq!(
            overlay.field("levels", "H_House", "LevelName"),
            "Жилая зона"
        );
    }

    #[test]
    fn a_miss_is_the_empty_string_not_the_key() {
        // `sub_5C31A0` returns the constructor's own empty `std::string` -- the same silent blank
        // `str_res` produces, and the opposite of `locale.txt`'s on-screen diagnostic.
        let overlay = overlay("sys_id\ttext\r\nweapons.amc4.name\tАМК-4\r\n");
        assert_eq!(overlay.field("weapons", "nosuch", "name"), "");
        assert_eq!(overlay.get("nonsense"), "");
    }

    #[test]
    fn a_key_with_no_text_cell_reads_as_empty_rather_than_being_dropped() {
        // `people.traveller_armchair.description` really ships as a one-field record.
        let overlay = overlay("sys_id\ttext\r\npeople.x.description\r\n");
        assert_eq!(overlay.len(), 1);
        assert_eq!(overlay.field("people", "x", "description"), "");
    }

    #[test]
    fn a_multi_line_unquoted_cell_stays_one_record() {
        // `equipment.cyberegg.description` is the shipped case: a bare LF outside quotes.
        let overlay = overlay("sys_id\ttext\r\nequipment.x.description\tодин\nдва\r\n");
        assert_eq!(overlay.len(), 1);
        assert_eq!(overlay.field("equipment", "x", "description"), "один\nдва");
    }

    #[test]
    fn keys_can_be_listed_by_table_prefix() {
        let overlay = overlay(
            "sys_id\ttext\r\nweapons.a.name\tA\r\nweapons.b.name\tB\r\npeople.c.name\tC\r\n",
        );
        assert_eq!(
            overlay.keys_with_prefix("weapons"),
            ["weapons.a.name", "weapons.b.name"]
        );
        assert_eq!(overlay.keys_with_prefix("people").len(), 1);
    }
}
