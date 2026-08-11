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
//! `CreditsMenu`; the port has no such screen yet, so this reader is declared in
//! `crates/kdgame/oracle/UNWIRED_WAIVERS.md`.

use super::table::{split_records, TableError};
use super::tables::LogicError;
use crate::shell::Assets;

/// Logical path, spelled as the image spells it.
pub const CREDITS_PATH: &str = "Scripts/credits.txt";

/// The credit roll: one string with embedded newlines.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Credits {
    text: String,
}

impl Credits {
    /// Read the single quoted cell. An empty file yields empty credits rather than an error —
    /// there is nothing here that can be malformed short of an unterminated quote.
    ///
    /// # Errors
    /// Whatever [`split_records`] rejects.
    pub fn parse(name: &str, bytes: &[u8]) -> Result<Credits, TableError> {
        let records = split_records(name, bytes)?;
        let text = records
            .into_iter()
            .next()
            .and_then(|mut fields| (!fields.is_empty()).then(|| fields.swap_remove(0)))
            .unwrap_or_default();
        Ok(Credits { text })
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
    }

    #[test]
    fn an_empty_file_is_empty_credits_not_an_error() {
        assert!(Credits::parse("credits.txt", b"")
            .expect("parse")
            .is_empty());
    }
}
