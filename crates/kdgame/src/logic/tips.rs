//! `Scripts/interface/Tips.txt` — the hints the "tip of the day" box shows.
//!
//! The odd one out among the `Scripts/` text files: it has **no header record**. One record is one
//! whole tip, in one field, and there is not a single tab in the file. The image addresses it by
//! the literal `Scripts/Interface/Tips.txt` — with that exact mixed case, which is why a
//! lower-case grep for it never found anything.
//!
//! Shipped shape, measured: 22 records, 22 tips, 0 blank, 2603 Cyrillic characters, no quotes and
//! no placeholders. The stock game (`PowerOfLawMissions`) ships 12 tips with a **zero** overlap —
//! KDR rewrote them.
//!
//! ⚠️ Not to be confused with two neighbours:
//! * `Scripts/interface/TipOfTheDay.txt` is the SCREEN (2 widgets, window `55,78,417,366`, a `text`
//!   widget named `tip` whose `text_text` is the placeholder `tip of the day`). Which tip goes into
//!   it is decided by `OptionsScreen::TipOfTheDay` slot 17 (`sub_480E70`, 775 bytes), which has not
//!   been read — so this module deliberately offers no "tip of the day" selector.
//! * `crates/startup/src/tips.rs` reads `locale/tips.txt` out of the `StartUp.exe` launcher's own
//!   resources. Different file, different format, different binary.

use super::table::{split_records, TableError};
use super::tables::LogicError;
use crate::shell::Assets;

/// Logical path, spelled as the image spells it.
pub const TIPS_PATH: &str = "Scripts/interface/Tips.txt";

/// The shipped hints, in file order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tips {
    tips: Vec<String>,
}

impl Tips {
    /// Read the headerless file: every non-blank record is one tip.
    ///
    /// The cell rules still apply (`""` inside a quoted cell is one literal quote) because the
    /// engine has exactly one TSV grammar — see [`split_records`] — even though no shipped tip
    /// uses a quote.
    ///
    /// # Errors
    /// Whatever [`split_records`] rejects.
    pub fn parse(name: &str, bytes: &[u8]) -> Result<Tips, TableError> {
        let tips = split_records(name, bytes)?
            .into_iter()
            .filter_map(|mut fields| {
                let tip = if fields.is_empty() {
                    String::new()
                } else {
                    fields.swap_remove(0)
                };
                (!tip.trim().is_empty()).then_some(tip)
            })
            .collect();
        Ok(Tips { tips })
    }

    /// Read the file through the asset layer.
    ///
    /// # Errors
    /// [`LogicError::Read`] when the file is absent, [`LogicError::Parse`] when it is malformed.
    pub fn load(assets: &Assets) -> Result<Tips, LogicError> {
        let path = assets.asset(TIPS_PATH);
        let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
        Ok(Tips::parse("Tips.txt", &bytes)?)
    }

    #[must_use]
    pub fn get(&self, index: usize) -> Option<&str> {
        self.tips.get(index).map(String::as_str)
    }

    #[must_use]
    pub fn all(&self) -> &[String] {
        &self.tips
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.tips.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tips.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::table::encode_cp1251;

    #[test]
    fn one_record_is_one_whole_tip() {
        let tips = Tips::parse(
            "Tips.txt",
            &encode_cp1251("Присядьте.\r\nНе бегайте.\r\nСнайперы бьют издалека.\r\n"),
        )
        .expect("parse");
        assert_eq!(tips.len(), 3);
        assert_eq!(tips.get(0), Some("Присядьте."));
        assert_eq!(tips.get(2), Some("Снайперы бьют издалека."));
        assert_eq!(tips.get(3), None);
    }

    #[test]
    fn there_is_no_header_record_to_skip() {
        // The first line is a TIP, not a column name. Skipping it would silently drop one.
        let tips = Tips::parse("Tips.txt", &encode_cp1251("Первый совет\r\n")).expect("parse");
        assert_eq!(tips.all(), ["Первый совет"]);
    }

    #[test]
    fn blank_records_are_dropped() {
        let tips = Tips::parse("Tips.txt", &encode_cp1251("a\r\n\r\nb\r\n")).expect("parse");
        assert_eq!(tips.len(), 2);
    }
}
