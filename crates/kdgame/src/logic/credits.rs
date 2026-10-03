//! `Scripts/credits.txt`: титры, и демонстрация, почему грамматика TSV важна.
//!
//! Весь файл — **одна квотированная ячейка**: 3358 байт, четыре символа кавычки, два CRLF и 259 голых LF, все внутри кавычек. Ни заголовка, ни колонок: титры — одна строка со своими переводами строк, и единственное дело читателя — снять квотирование.
//!
//! После титров в файле одна хвостовая запись: квотированная ячейка из одного пробела; это распорка, а не второй блок текста, и [`Credits::text`] отдаёт одни титры.
//!
//! Образ обращается к нему литералом `Scripts/Credits.txt` (смешанный регистр) и показывает на `CreditsMenu`; прокручивает [`crate::shell::credits_roll::CreditsRoll`].
//!
//! # Оба файла экрана титров и почему они делят читателя
//!
//! Конструктор `CreditsMenu` (`sub_475270`, `0x475270`) грузит ДВА файла одной парой вызовов, `sub_4AAE60` (разрешить) → `sub_4B7230` (разобрать в вектор записей), и индексирует оба через `sub_4B73D0(record, field)` `[ДИЗ 0x47531C..0x475349, 0x475390, 0x475507]`:
//!
//! * `[0x6F28B0]` = `'Scripts/Interface/CreditsTiles.txt'` → [`CreditsTiles`], обход от записи `0` до `(end - begin) / 12`, на каждую одна картинка;
//! * `[0x6F28B4]` = `'Scripts/Credits.txt'` → [`Credits`]: запись `0` — титры, запись `1` — хвостовая распорка, которую тик подменяет, когда титры кончились.
//!
//! (Оба указателя разыменованы из поставляемого образа `[ДАН]`.) ⇒ список плиток **не** таблица виджетов с заголовком, а та же грамматика записей, что у титров, поэтому идёт через тот же [`split_records`].

use super::table::{split_records, TableError};
use super::tables::LogicError;
use crate::shell::Assets;

/// Логический путь, как пишет образ.
pub const CREDITS_PATH: &str = "Scripts/credits.txt";

/// Логический путь списка плиток, как пишет образ (`0x68777C` `[ДАН]`).
pub const CREDITS_TILES_PATH: &str = "Scripts/Interface/CreditsTiles.txt";

/// Титры: одна строка со встроенными переводами строк.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Credits {
    text: String,
    spacer: String,
}

impl Credits {
    /// Прочитать единственную квотированную ячейку. Пустой файл даёт пустые титры, а не ошибку: искажённым здесь может быть только незакрытая кавычка.
    ///
    /// Запись `1` хранится как [`Self::spacer`]: ветка конца титров `sub_477230` подменяет на неё текстбокс (`sub_475270` кладёт её в `a1+29`, `slot164(a1+29)` тика читает обратно) `[ВЫВ по псевдокоду sub_475270/sub_477230, обе строки берутся `sub_4B73D0(0|1, 0)` из контейнера `Scripts/Credits.txt` `[ДИЗ 0x475507..0x47550E]`]`.
    ///
    /// # Errors
    /// Всё, что отвергает [`split_records`].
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

    /// Прочитать файл через слой ассетов.
    ///
    /// # Errors
    /// [`LogicError::Read`], когда файла нет, [`LogicError::Parse`], когда он искажён.
    pub fn load(assets: &Assets) -> Result<Credits, LogicError> {
        let path = assets.asset(CREDITS_PATH);
        let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
        Ok(Credits::parse("credits.txt", &bytes)?)
    }

    /// Титры со своими `\n` нетронутыми.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Запись `1`: единственный пробел поставляемого файла. Что выводит конец титров на экран.
    #[must_use]
    pub fn spacer(&self) -> &str {
        &self.spacer
    }

    /// Титры, разрезанные по встроенным переводам строк: то, что экран прокручивает построчно.
    #[must_use]
    pub fn lines(&self) -> Vec<&str> {
        self.text.split('\n').collect()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

/// Фоновые картинки, по которым циклятся титры: один логический путь на запись.
///
/// ⚠️ **Поставляемый список повторяет первые пять записей, и это ДАННЫЕ.** `newtile_01..05` идут каждая ДВАЖДЫ подряд, `tile_01..14` по разу, так что список — **24 записи на 19 файлов** `[ДАН]`. Оригинал хранит по объекту-картинке на запись и шагает по индексу (`sub_477230`: `tiles[++index]`),
/// поэтому читатель с дедупликацией сократил бы титры на пять шагов.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreditsTiles {
    paths: Vec<String>,
}

impl CreditsTiles {
    /// Разрезать список так, как делает собственный загрузчик оригинала: грамматика записей, первое поле.
    ///
    /// Записи с пустым первым полем отбрасываются, как проверка `if (size(entry) != 0)` конструктора перед построением картинки `[ВЫВ по псевдокоду sub_475270]`.
    ///
    /// # Errors
    /// Всё, что отвергает [`split_records`].
    pub fn parse(name: &str, bytes: &[u8]) -> Result<CreditsTiles, TableError> {
        let paths = split_records(name, bytes)?
            .into_iter()
            .filter_map(|mut fields| (!fields.is_empty()).then(|| fields.swap_remove(0)))
            .filter(|path| !path.is_empty())
            .collect();
        Ok(CreditsTiles { paths })
    }

    /// Прочитать файл через слой ассетов.
    ///
    /// # Errors
    /// [`LogicError::Read`], когда файла нет, [`LogicError::Parse`], когда он искажён.
    pub fn load(assets: &Assets) -> Result<CreditsTiles, LogicError> {
        let path = assets.asset(CREDITS_TILES_PATH);
        let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
        Ok(CreditsTiles::parse("CreditsTiles.txt", &bytes)?)
    }

    /// Записи в порядке файла, повторы включены.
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
        // ...но и не выбрасывается: конец титров его показывает.
        assert_eq!(credits.spacer(), " ");
    }

    /// Повтор несётся, а не схлопывается: две одинаковые записи остаются двумя.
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
