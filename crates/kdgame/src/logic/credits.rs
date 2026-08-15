//! `Scripts/credits.txt` — the credit roll, and a demonstration of why the TSV grammar matters.
//!
//! The whole file is **one quoted cell**: 3358 bytes, four quote characters, two CRLFs and 259
//! bare LFs, all of them inside the quotes. There is no header and there are no columns — the
//! credit roll is a single string with its own line breaks, and the reader's only job is to strip
//! the quoting.
//!
//! The file has one trailing record after the roll, a quoted cell holding a single space; it is a
//! spacer, not a second block of text, and [`Credits::text`] returns the roll alone.
//!
//! The image addresses it by the literal `Scripts/Credits.txt` (mixed case) and shows it on
//! `CreditsMenu` — [`crate::shell::credits_roll::CreditsRoll`] is what scrolls it.
//!
//! # Both files the credits screen reads, and why they share this reader
//!
//! `CreditsMenu`'s constructor (`sub_475270`, `0x475270`) loads TWO files through the same pair of
//! calls, `sub_4AAE60` (resolve) → `sub_4B7230` (parse into a record vector), and then indexes both
//! with `sub_4B73D0(record, field)` `[ДИЗ 0x47531C..0x475349, 0x475390, 0x475507]`:
//!
//! * `[0x6F28B0]` = `'Scripts/Interface/CreditsTiles.txt'` → [`CreditsTiles`], walked from record
//!   `0` to `(end - begin) / 12` and turned into one image apiece;
//! * `[0x6F28B4]` = `'Scripts/Credits.txt'` → [`Credits`], of which record `0` is the roll and
//!   record `1` the trailing spacer the tick swaps in when the roll runs out.
//!
//! (Both pointers dereferenced out of the shipped image `[ДАН]`.) ⇒ the tile list is **not** a
//! widget table with a header; it is the same record grammar the roll uses, so it goes through the
//! same [`split_records`].

use super::table::{split_records, TableError};
use super::tables::LogicError;
use crate::shell::Assets;

/// Logical path, spelled as the image spells it.
pub const CREDITS_PATH: &str = "Scripts/credits.txt";

/// Logical path of the tile list, spelled as the image spells it (`0x68777C` `[ДАН]`).
pub const CREDITS_TILES_PATH: &str = "Scripts/Interface/CreditsTiles.txt";

/// The credit roll: one string with embedded newlines.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Credits {
    text: String,
    spacer: String,
}

impl Credits {
    /// Read the single quoted cell. An empty file yields empty credits rather than an error —
    /// there is nothing here that can be malformed short of an unterminated quote.
    ///
    /// Record `1` is kept as [`Self::spacer`]: `sub_477230`'s end-of-roll branch swaps the textbox
    /// over to it (`sub_475270` stores it at `a1+29`, the tick's `slot164(a1+29)` reads it back)
    /// `[ВЫВ по псевдокоду sub_475270/sub_477230, обе строки берутся `sub_4B73D0(0|1, 0)` из
    /// контейнера `Scripts/Credits.txt` `[ДИЗ 0x475507..0x47550E]`]`.
    ///
    /// # Errors
    /// Whatever [`split_records`] rejects.
    pub fn parse(name: &str, bytes: &[u8]) -> Result<Credits, TableError> {
        let mut records = split_records(name, bytes)?.into_iter();
        let first = |records: &mut std::vec::IntoIter<Vec<String>>| {
            records
                .next()
                .and_then(|mut fields| (!fields.is_empty()).then(|| fields.swap_remove(0)))
                .unwrap_or_default()
        };
        let text = first(&mut records);
        let spacer = first(&mut records);
        Ok(Credits { text, spacer })
    }

    /// Read the file through the asset layer.
    ///
    /// # Errors
    /// [`LogicError::Read`] when the file is absent, [`LogicError::Parse`] when it is malformed.
    pub fn load(assets: &Assets) -> Result<Credits, LogicError> {
        let path = assets.asset(CREDITS_PATH);
        let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
        Ok(Credits::parse("credits.txt", &bytes)?)
    }

    /// The roll, with its own `\n` line breaks intact.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Record `1` — the shipped file's single space. What the end of the roll puts on screen.
    #[must_use]
    pub fn spacer(&self) -> &str {
        &self.spacer
    }

    /// The roll split on its embedded newlines — what a screen scrolls, line by line.
    #[must_use]
    pub fn lines(&self) -> Vec<&str> {
        self.text.split('\n').collect()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

/// The backdrop pictures the credit roll cycles through — one logical path per record.
///
/// ⚠️ **The shipped list repeats its first five entries, and that is DATA.** `newtile_01..05` each
/// appear TWICE in a row and `tile_01..14` once, so the list is **24 entries over 19 files**
/// `[ДАН]`. The original stores one image object per entry and steps them by index
/// (`sub_477230`: `tiles[++index]`), so a reader that deduplicated would shorten the roll by five
/// steps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreditsTiles {
    paths: Vec<String>,
}

impl CreditsTiles {
    /// Split the list the way the original's own loader does — record grammar, first field.
    ///
    /// Records whose first field is empty are dropped, mirroring the constructor's
    /// `if (size(entry) != 0)` guard before it builds an image `[ВЫВ по псевдокоду sub_475270]`.
    ///
    /// # Errors
    /// Whatever [`split_records`] rejects.
    pub fn parse(name: &str, bytes: &[u8]) -> Result<CreditsTiles, TableError> {
        let paths = split_records(name, bytes)?
            .into_iter()
            .filter_map(|mut fields| (!fields.is_empty()).then(|| fields.swap_remove(0)))
            .filter(|path| !path.is_empty())
            .collect();
        Ok(CreditsTiles { paths })
    }

    /// Read the file through the asset layer.
    ///
    /// # Errors
    /// [`LogicError::Read`] when the file is absent, [`LogicError::Parse`] when it is malformed.
    pub fn load(assets: &Assets) -> Result<CreditsTiles, LogicError> {
        let path = assets.asset(CREDITS_TILES_PATH);
        let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
        Ok(CreditsTiles::parse("CreditsTiles.txt", &bytes)?)
    }

    /// The entries in file order, repeats included.
    #[must_use]
    pub fn paths(&self) -> &[String] {
        &self.paths
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.paths.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::table::encode_cp1251;

    #[test]
    fn the_whole_roll_is_one_quoted_cell_with_its_own_line_breaks() {
        let credits = Credits::parse(
            "credits.txt",
            &encode_cp1251("\"Код доступа: РАЙ\n\nХУДРУК:\nНиколай Чесноков\"\r\n\" \"\r\n"),
        )
        .expect("parse");
        assert_eq!(
            credits.text(),
            "Код доступа: РАЙ\n\nХУДРУК:\nНиколай Чесноков"
        );
        assert_eq!(
            credits.lines(),
            ["Код доступа: РАЙ", "", "ХУДРУК:", "Николай Чесноков"]
        );
    }

    #[test]
    fn the_trailing_spacer_record_is_not_part_of_the_roll() {
        let credits =
            Credits::parse("credits.txt", &encode_cp1251("\"a\"\r\n\" \"\r\n")).expect("parse");
        assert_eq!(credits.text(), "a");
        // ...but it is not thrown away either: the end of the roll shows it.
        assert_eq!(credits.spacer(), " ");
    }

    /// The repeat is carried, not collapsed: two identical records stay two entries.
    #[test]
    fn the_tile_list_keeps_repeated_entries_and_drops_only_blank_records() {
        let tiles = CreditsTiles::parse(
            "CreditsTiles.txt",
            &encode_cp1251("a/one.tga\r\na/one.tga\r\n\r\na/two.tga\r\n"),
        )
        .expect("parse");
        assert_eq!(
            tiles.paths(),
            ["a/one.tga", "a/one.tga", "a/two.tga"],
            "the repeat survives and the blank record does not become a tile"
        );
        assert_eq!(tiles.len(), 3);
    }

    #[test]
    fn an_empty_tile_list_is_empty_not_an_error() {
        assert!(CreditsTiles::parse("CreditsTiles.txt", b"")
            .expect("parse")
            .is_empty());
    }

    #[test]
    fn an_empty_file_is_empty_credits_not_an_error() {
        assert!(Credits::parse("credits.txt", b"")
            .expect("parse")
            .is_empty());
    }
}
