//! `Scripts/interface/Flags.txt`: маркеры на картах эпизодов и текст за каждым.
//!
//! Шесть колонок: `level`, `color`, `xy`, `hint`, `image`, `description`. 95 поставляемых строк на 24 уровня (`china_town` 9, `cityhall` 8, `h_house` 7, `freezone` 7 …), пять цветов (`red` 60, `white` 17, `yellow` 9, `black` 7, `green` 2), `xy` — пара `left,top` в пикселях самой картинки карты.
//!
//! ⚠️ **`hint` и `description` здесь БУКВАЛЬНЫЙ текст, не ключи.** Стоит сказать, потому что соседняя колонка `tip` экранных файлов `Scripts/interface/*.txt` — ключ `str_res` в 46 из 74 поставляемых значений. В `Flags.txt` ни одна колонка не ключ: все 95 строк несут кириллическую прозу в обеих, всего 19 361 символ, и ни одна не пуста ни на одной строке.
//! Десять ячеек многострочные, все внутри кавычек.
//!
//! Образ обращается к файлу литералом `scripts/interface/Flags.txt`. Экран, который его показывает, — `FlagDescScreen` / карта эпизода, ни одного из которых у порта нет, поэтому читатель объявлен в `crates/kdgame/oracle/UNWIRED_WAIVERS.md`.

use crate::data::table::{Table, TableError};
use crate::data::tables::LogicError;
use crate::data::Assets;

/// Логический путь, как пишет образ.
pub const FLAGS_PATH: &str = "Scripts/interface/Flags.txt";

/// Один маркер на одной карте эпизода.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Flag {
    /// `level`: карта, которой принадлежит маркер, совпадает с колонкой `level` в `levels.txt`.
    pub level: String,
    /// `color`: `red` / `white` / `yellow` / `black` / `green`, как текст: ничто здесь его не трактует, а палитра за пятью именами не прочитана.
    pub color: String,
    /// `xy`, разрезанное по запятой: позиция в пикселях на картинке карты эпизода.
    pub x: i32,
    pub y: i32,
    /// `hint`: короткая подпись, буквальная кириллица.
    pub hint: String,
    /// `image`: собственная картинка маркера, например `hh_00`.
    pub image: String,
    /// `description`: длинный текст, буквальная кириллица, иногда несколько строк.
    pub description: String,
}

/// Весь `Flags.txt` в порядке файла.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Flags {
    flags: Vec<Flag>,
}

impl Flags {
    /// Прочитать таблицу.
    ///
    /// # Errors
    /// Всё, что отвергает [`Table::parse`], плюс [`crate::data::table::TableErrorKind::NotANumber`], когда `xy` не пара целых `left,top`.
    pub fn parse(name: &str, bytes: &[u8]) -> Result<Flags, TableError> {
        let table = Table::parse(name, bytes)?;
        let mut flags = Vec::with_capacity(table.len());
        for row in table.rows() {
            let raw = row.required("xy")?;
            let (x, y) = parse_xy(raw).ok_or_else(|| TableError {
                table: name.to_owned(),
                record: Some(row.number()),
                kind: crate::data::table::TableErrorKind::NotANumber {
                    column: "xy".to_owned(),
                    value: raw.to_owned(),
                },
            })?;
            flags.push(Flag {
                level: row.required("level")?.trim().to_owned(),
                color: row.required("color")?.trim().to_owned(),
                x,
                y,
                hint: row.required("hint")?.to_owned(),
                image: row.required("image")?.trim().to_owned(),
                description: row.required("description")?.to_owned(),
            });
        }
        Ok(Flags { flags })
    }

    /// Прочитать файл через слой ассетов.
    ///
    /// # Errors
    /// [`LogicError::Read`], когда файла нет, [`LogicError::Parse`], когда он искажён.
    pub fn load(assets: &Assets) -> Result<Flags, LogicError> {
        let path = assets.asset(FLAGS_PATH);
        let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
        Ok(Flags::parse("Flags.txt", &bytes)?)
    }

    /// Каждый маркер одного уровня, без учёта регистра, как имена уровней сравниваются везде в крейте (`Cityhall.grid` против `cityhall`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn for_level<'a>(&'a self, level: &str) -> Vec<&'a Flag> {
        self.flags
            .iter()
            .filter(|flag| flag.level.eq_ignore_ascii_case(level))
            .collect()
    }

    #[must_use]
    pub fn all(&self) -> &[Flag] {
        &self.flags
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn len(&self) -> usize {
        self.flags.len()
    }
}

/// `"378,254"` → `(378, 254)`, или `None`, когда это не пара целых.
fn parse_xy(raw: &str) -> Option<(i32, i32)> {
    let (left, top) = raw.split_once(',')?;
    Some((left.trim().parse().ok()?, top.trim().parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::table::encode_cp1251;

    const HEADER: &str = "level\tcolor\txy\thint\timage\tdescription\r\n";

    #[test]
    fn a_row_is_a_marker_with_a_pixel_position_and_two_literal_texts() {
        let flags = Flags::parse(
            "Flags.txt",
            &encode_cp1251(&format!(
                "{HEADER}h_house\tred\t378,254\tВыход в Китайский квартал.\thh_00\tНад зоной висит бот.\r\n"
            )),
        )
        .expect("parse");
        let flag = &flags.all()[0];
        assert_eq!(flag.level, "h_house");
        assert_eq!(flag.color, "red");
        assert_eq!((flag.x, flag.y), (378, 254));
        assert_eq!(flag.hint, "Выход в Китайский квартал.");
        assert_eq!(flag.image, "hh_00");
        assert_eq!(flag.description, "Над зоной висит бот.");
    }

    #[test]
    fn a_quoted_hint_keeps_its_doubled_quotes_and_its_line_breaks() {
        // Поставляемая строка 2 `h_house` действительно `"Выход в Квартал ""красных фонарей""."`.
        let flags = Flags::parse(
            "Flags.txt",
            &encode_cp1251(&format!(
                "{HEADER}h_house\tred\t153,101\t\"Квартал \"\"фонарей\"\".\"\thh_01\t\"одна\nдве\"\r\n"
            )),
        )
        .expect("parse");
        assert_eq!(flags.all()[0].hint, "Квартал \"фонарей\".");
        assert_eq!(flags.all()[0].description, "одна\nдве");
    }

    #[test]
    fn markers_are_addressable_by_level() {
        let flags = Flags::parse(
            "Flags.txt",
            &encode_cp1251(&format!(
                "{HEADER}h_house\tred\t1,2\ta\ti\td\r\ncityhall\twhite\t3,4\tb\tj\te\r\n"
            )),
        )
        .expect("parse");
        assert_eq!(flags.for_level("H_House").len(), 1);
        assert_eq!(flags.for_level("cityhall")[0].color, "white");
        assert!(flags.for_level("nowhere").is_empty());
    }

    #[test]
    fn a_malformed_xy_is_an_error_not_a_zero() {
        let error = Flags::parse(
            "Flags.txt",
            &encode_cp1251(&format!("{HEADER}h_house\tred\tnope\ta\ti\td\r\n")),
        )
        .unwrap_err();
        assert_eq!(
            error.kind,
            crate::data::table::TableErrorKind::NotANumber {
                column: "xy".to_owned(),
                value: "nope".to_owned()
            }
        );
    }
}
