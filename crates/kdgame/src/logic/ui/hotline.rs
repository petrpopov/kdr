//! `Scripts/interface/HotLine.txt`: подпись в строке состояния для элемента управления, по контексту экрана.
//!
//! Матрица, не список: заголовок называет 16 колонок, первая `name`, остальные 15 — КОНТЕКСТЫ: `default`, `news`, `database`, `database.outfit`, `database.tech`, `database.forces`, `database.people`, `journal`, `journal.newtheme`, `journal.deltheme`, `journal.newentry`, `journal.delentry`, `navigation`, `navigation.citymap`, `navigation.localmap`.
//! Каждая из 41 строки — элемент (`power`, `database`, `journal`, `navigation`, `up`, `down`, …), а каждая ячейка — буквальная подпись, пока элемент под курсором в этом контексте. Большинство ячеек пусты: `default` заполнен у каждой строки, остальные несут подпись ровно там, где контекст переопределяет её.
//!
//! Имена строк уникальны (41 из 41, измерено). Подписи — буквальная кириллица, 1225 символов на файл, без подстановок и без ключей `str_res`.
//!
//! Образ обращается к файлу литералом `scripts/interface/HotLine.txt`. Потребитель — строка подсказки `GameScreen`, для которой у порта пока нет движка виджетов, поэтому читатель объявлен в `crates/kdgame/oracle/UNWIRED_WAIVERS.md`.

use crate::data::table::{Table, TableError};
use crate::data::tables::LogicError;
use crate::data::Assets;
use std::collections::BTreeMap;

/// Логический путь, как пишет образ.
pub const HOTLINE_PATH: &str = "Scripts/interface/HotLine.txt";

/// Колонка, называющая элемент.
const NAME_COLUMN: &str = "name";

/// Контекст-запасной, который заполняет каждая строка.
pub const DEFAULT_CONTEXT: &str = "default";

/// Матрица подписей `name` × контекст.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HotLine {
    /// Имена контекстов в порядке заголовка, `name` исключено.
    contexts: Vec<String>,
    /// `control` → `context` → подпись, пустые подписи отброшены.
    rows: BTreeMap<String, BTreeMap<String, String>>,
}

impl HotLine {
    /// Прочитать матрицу.
    ///
    /// # Errors
    /// Всё, что отвергает [`Table::parse`], плюс [`crate::data::table::TableErrorKind::NoSuchColumn`], когда в заголовке нет колонки `name`.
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

    /// Прочитать файл через слой ассетов.
    ///
    /// # Errors
    /// [`LogicError::Read`], когда файла нет, [`LogicError::Parse`], когда он искажён.
    pub fn load(assets: &Assets) -> Result<HotLine, LogicError> {
        let path = assets.asset(HOTLINE_PATH);
        let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
        Ok(HotLine::parse("HotLine.txt", &bytes)?)
    }

    /// Подпись элемента в одном контексте с откатом на [`DEFAULT_CONTEXT`].
    ///
    /// Откат диктуют сами данные: каждая строка заполняет `default` и оставляет остальные 14 пустыми, кроме мест, где контекст и правда меняет формулировку, так что буквальное чтение пустой ячейки опустошило бы строку состояния на большинстве экранов.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn caption(&self, control: &str, context: &str) -> &str {
        let Some(captions) = self.rows.get(control) else {
            return "";
        };
        captions
            .get(context)
            .or_else(|| captions.get(DEFAULT_CONTEXT))
            .map_or("", String::as_str)
    }

    /// Подпись элемента в одном контексте БЕЗ отката: для проверки, считающей, какие ячейки авторские.
    #[must_use]
    pub fn exact(&self, control: &str, context: &str) -> Option<&str> {
        self.rows.get(control)?.get(context).map(String::as_str)
    }

    /// 15 имён контекстов в порядке заголовка.
    #[must_use]
    pub fn contexts(&self) -> &[String] {
        &self.contexts
    }

    /// Каждое имя элемента, отсортированное.
    #[must_use]
    pub fn controls(&self) -> Vec<&str> {
        self.rows.keys().map(String::as_str).collect()
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn len(&self) -> usize {
        self.rows.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::table::encode_cp1251;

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
        // `default` заполнен на каждой строке; буквальное чтение пустых опустошило бы строку состояния на 14 экранах из 15.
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
