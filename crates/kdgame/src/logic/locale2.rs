//! `Scripts/pol/locale2.txt`: локализационный ОВЕРЛЕЙ поверх таблиц `Scripts/Logic/`.
//!
//! Это не вторая таблица строк рядом с [`super::str_res`], а текст, который ЗАМЕНЯЕТ колонки `name` / `description` / `initials` / `ammo_info` / `LevelName` / `news` / `desc` таблиц, которые порт уже читает. Ключ — `<table>.<sys_name>.<column>` (`weapons.amc4.name`, `people.loris.description`, `levels.h_house.levelname`),
//! и все 1201 поставляемых ключа имеют ровно такую форму, на 13 префиксах таблиц (`people` 317, `ammunition` 183, `tech` 167, `equipment` 150, `weapons` 147, `news` 64, `armors` 39, `levels` 31, `traders` 30, `grenades` 27, `forces` 24, `alignment` 14, `traits_desc` 8) и 7 суффиксах колонок.
//!
//! # Находка, из-за которой модуль меняет показываемое игрой
//!
//! **Собственная колонка таблицы мертва.** Каждый потребитель, прочитанный из образа, строит ключ и идёт в locale2 и ТОЛЬКО в него: возврата к одноимённой колонке нет:
//!
//! * `sub_58A6B0` открывает `scripts/logic/traits_desc.txt` лишь проверить, что `sys_name` существует, а текст берёт из `traits_desc.<x>.desc`;
//! * `sub_518FB0` читает `forces.<x>.name` / `forces.<x>.description`;
//! * `sub_524CC0` читает `helper.<x>.message`.
//!
//! И источники действительно расходятся: 5 из 8 строк `traits_desc` различаются в файле и оверлее (`accuracy` 413 байт против 464, `strength` 265 против 328, плюс `dexterity`, `intelligence`, `mechanics`), 101 из 147 отображаемых ячеек `weapons`, 210 из 316 `people`.
//! Порт, показывающий `weapons.txt::name`, показывает текст, которого оригинал не показывает. Поэтому [`super::items::ItemTables::load`], [`super::people::PeopleTables::load`] и [`super::levels::LevelTable::load`] пропускают отображаемые колонки через [`Locale2::field`] сразу при чтении:
//! оверлей применяется при загрузке, а не при отрисовке, так что в порту нет пути, который случайно достал бы мёртвую колонку.
//!
//! Следствие, воспроизведённое верно: где в оверлее нет ключа, текст **пустой**, а не значение таблицы. Так у четырёх поставляемых строк (`people.speaker`, `people.tom_1` и двух строк `tech` нет ключа `.name`), и оригинал показывает их пустыми.
//!
//! # Загрузка, `sub_5C2DC0` (0x5C2DC0)
//!
//! Две колонки, `sys_id` и `text`, по ИМЕНИ через `sub_5CC950`; обход с записи 1, заголовок пропущен. Ключ приводится `tolower` при вставке: это не косметика, а то, что делает поставляемое имя колонки `LevelName` достижимым из литерала образа `".levelname"`. Все поставляемые ключи чистый ASCII (измерено на всех 1201), поэтому `to_ascii_lowercase` воспроизводит `tolower` точно.
//! Сам поиск (`sub_5CB3B0`) — побайтовое сравнение хэша без собственного свёртывания регистра, поэтому [`Locale2::get`] по той же причине приводит запрос к нижнему регистру.
//!
//! Промах возвращает **пустую строку** (`sub_5C31A0` возвращает `this + 20`, пустую `std::string` его конструктора): тот же молчаливый пробел, что у [`super::str_res::StringTable::get`], и в отличие от [`super::locale::Locale`], печатающего промахи на экран.

use super::table::{Table, TableError};
use super::tables::LogicError;
use crate::shell::Assets;
use std::collections::BTreeMap;

/// Логический путь оверлея, как пишет `sub_5C2DC0` (`"scripts/pol/locale2.txt"`).
pub const LOCALE2_PATH: &str = "Scripts/pol/locale2.txt";

/// Колонка ключа.
const KEY_COLUMN: &str = "sys_id";
/// Колонка текста.
const TEXT_COLUMN: &str = "text";

/// ≙ карта синглтона `sub_5C31D0`: каждый ключ `<table>.<sys_name>.<column>` в нижнем регистре.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Locale2 {
    rows: BTreeMap<String, String>,
}

impl Locale2 {
    /// ≙ `sub_5C2DC0` (0x5C2DC0): прочитать `Scripts/pol/locale2.txt` в оверлей.
    ///
    /// # Errors
    /// Всё, что отвергает [`Table::parse`].
    pub fn parse(name: &str, bytes: &[u8]) -> Result<Locale2, TableError> {
        Ok(Locale2::from_table(&Table::parse(name, bytes)?))
    }

    /// То же поверх уже разобранной таблицы.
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

    /// Прочитать оверлей через слой ассетов, как конструктор синглтона оригинала.
    ///
    /// # Errors
    /// [`LogicError::Read`], когда файла нет, [`LogicError::Parse`], когда он искажён.
    pub fn load(assets: &Assets) -> Result<Locale2, LogicError> {
        let path = assets.asset(LOCALE2_PATH);
        let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
        Ok(Locale2::parse("locale2.txt", &bytes)?)
    }

    /// То же, но нечитаемый оверлей даёт ПУСТОЙ вместо ошибки.
    ///
    /// Для загрузчиков таблиц: у оригинала и здесь нет пути ошибки, отсутствие `locale2.txt` просто делает каждый поиск промахом, и каждое имя сущности в игре пустеет. Уровень, отказывающийся грузиться из-за отсутствия текстового файла, был бы выдумкой порта.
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

    /// ≙ `sub_5C31A0` (0x5C31A0): текст по целому ключу или **пустая строка** при промахе.
    #[must_use]
    pub fn get(&self, key: &str) -> &str {
        self.rows
            .get(&key.to_ascii_lowercase())
            .map_or("", String::as_str)
    }

    /// Ячейка оверлея для одной колонки одной строки таблицы: строит `<table>.<sys_name>.<column>` так, как строят `sub_58A6B0`/`sub_518FB0`/`sub_524CC0`, и зовёт [`Self::get`].
    ///
    /// Нижний регистр и делает так, что `field("levels", "h_house", "LevelName")` находит поставляемый ключ `levels.h_house.LevelName`: образ просит `.levelname`, а загрузчик привёл хранимый ключ к нему.
    #[must_use]
    pub fn field(&self, table: &str, sys_name: &str, column: &str) -> &str {
        self.get(&format!("{table}.{sys_name}.{column}"))
    }

    /// [`Self::field`] владеемой `String`, для читателей, хранящих показываемый текст.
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

    /// Все ключи одного префикса таблицы, отсортированные: для проверки корпуса, сверяющей поставляемую форму (13 префиксов, 1201 ключ), а не верящей счёту самого читателя.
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
        // Поставляемый файл пишет `LevelName`, образ просит `.levelname`; их сводит только цикл `tolower` в `sub_5C2DC0`.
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
        // `sub_5C31A0` возвращает собственную пустую `std::string` конструктора: тот же молчаливый пробел, что у `str_res`, и обратное экранной диагностике `locale.txt`.
        let overlay = overlay("sys_id\ttext\r\nweapons.amc4.name\tАМК-4\r\n");
        assert_eq!(overlay.field("weapons", "nosuch", "name"), "");
        assert_eq!(overlay.get("nonsense"), "");
    }

    #[test]
    fn a_key_with_no_text_cell_reads_as_empty_rather_than_being_dropped() {
        // `people.traveller_armchair.description` действительно поставляется записью из одного поля.
        let overlay = overlay("sys_id\ttext\r\npeople.x.description\r\n");
        assert_eq!(overlay.len(), 1);
        assert_eq!(overlay.field("people", "x", "description"), "");
    }

    #[test]
    fn a_multi_line_unquoted_cell_stays_one_record() {
        // `equipment.cyberegg.description` — поставляемый случай: голый LF вне кавычек.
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
