//! `Scripts/interface/Tips.txt` — подсказки окна «совет дня».
//!
//! Единственный файл `Scripts/` без строки заголовка: одна запись = один совет в одном поле, табуляций нет.
//! Образ обращается к нему как `Scripts/Interface/Tips.txt` (именно в такой записи регистра).
//!
//! Не путать: `Scripts/interface/TipOfTheDay.txt` — это ЭКРАН; какой совет в нём показать, решает слот 17
//! `OptionsScreen::TipOfTheDay` (`sub_480E70`, не прочитан), поэтому селектора «совета дня» здесь нет.
//! `crates/startup/src/tips.rs` читает другой файл (`locale/tips.txt` из ресурсов `StartUp.exe`).

use crate::data::table::{split_records, TableError};
use crate::data::tables::LogicError;
use crate::data::Assets;

/// Logical path, spelled as the image spells it.
pub const TIPS_PATH: &str = "Scripts/interface/Tips.txt";

/// The shipped hints, in file order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tips {
    tips: Vec<String>,
}

impl Tips {
    /// Читает файл без заголовка: каждая непустая запись — один совет; правила ячеек те же (`""` в
    /// кавычках — одна кавычка, грамматика TSV одна, [`split_records`]).
    ///
    /// # Errors
    /// То, что отвергает [`split_records`].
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
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn all(&self) -> &[String] {
        &self.tips
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn len(&self) -> usize {
        self.tips.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::table::encode_cp1251;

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
        // Первая строка — СОВЕТ, а не имя столбца; пропуск молча потерял бы один.
        let tips = Tips::parse("Tips.txt", &encode_cp1251("Первый совет\r\n")).expect("parse");
        assert_eq!(tips.all(), ["Первый совет"]);
    }

    #[test]
    fn blank_records_are_dropped() {
        let tips = Tips::parse("Tips.txt", &encode_cp1251("a\r\n\r\nb\r\n")).expect("parse");
        assert_eq!(tips.len(), 2);
    }
}
