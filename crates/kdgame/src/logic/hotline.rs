//! `Scripts/interface/HotLine.txt` — the status-line caption for a control, per screen context.
//!
//! A matrix, not a list: the header names 16 columns, the first of which is `name` and the other
//! 15 are CONTEXTS — `default`, `news`, `database`, `database.outfit`, `database.tech`,
//! `database.forces`, `database.people`, `journal`, `journal.newtheme`, `journal.deltheme`,
//! `journal.newentry`, `journal.delentry`, `navigation`, `navigation.citymap`,
//! `navigation.localmap`. Each of the 41 rows is a control (`power`, `database`, `journal`,
//! `navigation`, `up`, `down`, …) and each cell is the literal caption to show while that control
//! is under the cursor in that context. Most cells are empty: only `default` is filled for every
//! row, the rest carry a caption exactly where the context overrides it.
//!
//! Row names are unique (41 of 41, measured). Captions are literal Cyrillic, 1225 characters over
//! the file, with no placeholders and no `str_res` keys.
//!
//! The image addresses the file by the literal `scripts/interface/HotLine.txt`. Its consumer is
//! `GameScreen`'s hint line, which the port has no widget engine for yet, so this reader is
//! declared in `crates/kdgame/oracle/UNWIRED_WAIVERS.md`.

use super::table::{Table, TableError};
use super::tables::LogicError;
use crate::shell::Assets;
use std::collections::BTreeMap;

/// Logical path, spelled as the image spells it.
pub const HOTLINE_PATH: &str = "Scripts/interface/HotLine.txt";

/// The column naming the control.
const NAME_COLUMN: &str = "name";

/// The fallback context every row fills in.
pub const DEFAULT_CONTEXT: &str = "default";

/// The `name` × context caption matrix.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HotLine {
    /// Context names, in header order, `name` excluded.
    contexts: Vec<String>,
    /// `control` → `context` → caption, empty captions dropped.
    rows: BTreeMap<String, BTreeMap<String, String>>,
}

impl HotLine {
    /// Read the matrix.
    ///
    /// # Errors
    /// Whatever [`Table::parse`] rejects, plus
    /// [`super::table::TableErrorKind::NoSuchColumn`] when the header has no `name` column.
    pub fn parse(name: &str, bytes: &[u8]) -> Result<HotLine, TableError> {
        let table = Table::parse(name, bytes)?;
        let contexts: Vec<String> = table
            .columns()
            .iter()
            .filter(|column| column.as_str() != NAME_COLUMN)
            .cloned()
            .collect();
        let mut rows: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for row in table.rows() {
            let control = row.required(NAME_COLUMN)?.trim().to_owned();
            if control.is_empty() {
                continue;
            }
            let mut captions = BTreeMap::new();
            for context in &contexts {
                let caption = row.get(context).unwrap_or_default();
                if !caption.trim().is_empty() {
                    captions.insert(context.clone(), caption.to_owned());
                }
            }
            rows.insert(control, captions);
        }
        Ok(HotLine { contexts, rows })
    }

    /// Read the file through the asset layer.
    ///
    /// # Errors
    /// [`LogicError::Read`] when the file is absent, [`LogicError::Parse`] when it is malformed.
    pub fn load(assets: &Assets) -> Result<HotLine, LogicError> {
        let path = assets.asset(HOTLINE_PATH);
        let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
        Ok(HotLine::parse("HotLine.txt", &bytes)?)
    }

    /// The caption for a control in one context, falling back to [`DEFAULT_CONTEXT`].
    ///
    /// The fallback is what the data itself dictates: every row fills `default` and leaves the
    /// other 14 blank except where the context really does change the wording, so reading a blank
    /// cell literally would blank the status line on most screens.
    #[must_use]
    pub fn caption(&self, control: &str, context: &str) -> &str {
        let Some(captions) = self.rows.get(control) else {
            return "";
        };
        captions
            .get(context)
            .or_else(|| captions.get(DEFAULT_CONTEXT))
            .map_or("", String::as_str)
    }

    /// The caption for a control in one context with NO fallback — for a gate that wants to count
    /// which cells are authored.
    #[must_use]
    pub fn exact(&self, control: &str, context: &str) -> Option<&str> {
        self.rows.get(control)?.get(context).map(String::as_str)
    }

    /// The 15 context names, in header order.
    #[must_use]
    pub fn contexts(&self) -> &[String] {
        &self.contexts
    }

    /// Every control name, sorted.
    #[must_use]
    pub fn controls(&self) -> Vec<&str> {
        self.rows.keys().map(String::as_str).collect()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::table::encode_cp1251;

    fn hotline() -> HotLine {
        HotLine::parse(
            "HotLine.txt",
            &encode_cp1251(
                "name\tdefault\tnews\tjournal\r\n\
                 power\tЗакрыть журнал\t\t\r\n\
                 database\tОтобразить Базу Данных\tОтобразить Новости\t\r\n",
            ),
        )
        .expect("parse")
    }

    #[test]
    fn a_cell_is_the_caption_for_one_control_in_one_context() {
        let hotline = hotline();
        assert_eq!(hotline.contexts(), ["default", "news", "journal"]);
        assert_eq!(hotline.controls(), ["database", "power"]);
        assert_eq!(hotline.caption("database", "news"), "Отобразить Новости");
    }

    #[test]
    fn a_blank_cell_falls_back_to_the_default_column() {
        // Only `default` is filled on every row; taking the blanks literally would empty the
        // status line on 14 screens out of 15.
        let hotline = hotline();
        assert_eq!(hotline.caption("power", "news"), "Закрыть журнал");
        assert_eq!(hotline.exact("power", "news"), None);
        assert_eq!(hotline.exact("power", "default"), Some("Закрыть журнал"));
    }

    #[test]
    fn an_unknown_control_has_no_caption_at_all() {
        assert_eq!(hotline().caption("nosuch", "default"), "");
    }
}
