//! `Scripts/interface/Flags.txt` — the markers on the episode maps and the text behind each one.
//!
//! Six columns: `level`, `color`, `xy`, `hint`, `image`, `description`. 95 shipped rows over 24
//! levels (`china_town` 9, `cityhall` 8, `h_house` 7, `freezone` 7 …), five colours
//! (`red` 60, `white` 17, `yellow` 9, `black` 7, `green` 2), and `xy` is a `left,top` pair in the
//! map picture's own pixels.
//!
//! ⚠️ **`hint` and `description` are LITERAL text here, not keys.** That is worth stating because
//! the neighbouring `tip` column of the `Scripts/interface/*.txt` screen files is a `str_res` key
//! in 46 of its 74 shipped values. In `Flags.txt` neither column is ever a key: all 95 rows carry
//! Cyrillic prose in both, 19 361 characters in total, and neither is empty on a single row.
//! Ten of the cells are multi-line, all of them inside quotes.
//!
//! The image addresses the file by the literal `scripts/interface/Flags.txt`. The screen that
//! shows it is `FlagDescScreen` / the episode map, neither of which the port has, so this reader is
//! declared in `crates/kdgame/oracle/UNWIRED_WAIVERS.md`.

use super::table::{Table, TableError};
use super::tables::LogicError;
use crate::shell::Assets;

/// Logical path, spelled as the image spells it.
pub const FLAGS_PATH: &str = "Scripts/interface/Flags.txt";

/// One marker on one episode map.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Flag {
    /// `level`: the map this marker belongs to, matching `levels.txt`'s `level` column.
    pub level: String,
    /// `color`: `red` / `white` / `yellow` / `black` / `green`, kept as text — nothing here
    /// interprets it, and the palette behind the five names has not been read.
    pub color: String,
    /// `xy` split on the comma: pixel position on the episode map picture.
    pub x: i32,
    pub y: i32,
    /// `hint`: the short label, literal Cyrillic.
    pub hint: String,
    /// `image`: the marker's own picture, e.g. `hh_00`.
    pub image: String,
    /// `description`: the long text, literal Cyrillic, sometimes several lines.
    pub description: String,
}

/// All of `Flags.txt`, in file order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Flags {
    flags: Vec<Flag>,
}

impl Flags {
    /// Read the table.
    ///
    /// # Errors
    /// Whatever [`Table::parse`] rejects, plus [`super::table::TableErrorKind::NotANumber`] when
    /// `xy` is not a `left,top` pair of integers.
    pub fn parse(name: &str, bytes: &[u8]) -> Result<Flags, TableError> {
        let table = Table::parse(name, bytes)?;
        let mut flags = Vec::with_capacity(table.len());
        for row in table.rows() {
            let raw = row.required("xy")?;
            let (x, y) = parse_xy(raw).ok_or_else(|| TableError {
                table: name.to_owned(),
                record: Some(row.number()),
                kind: super::table::TableErrorKind::NotANumber {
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

    /// Read the file through the asset layer.
    ///
    /// # Errors
    /// [`LogicError::Read`] when the file is absent, [`LogicError::Parse`] when it is malformed.
    pub fn load(assets: &Assets) -> Result<Flags, LogicError> {
        let path = assets.asset(FLAGS_PATH);
        let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
        Ok(Flags::parse("Flags.txt", &bytes)?)
    }

    /// Every marker of one level, compared case-insensitively the way level names are compared
    /// everywhere else in this crate (`Cityhall.grid` vs `cityhall`).
    #[must_use]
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
    pub fn len(&self) -> usize {
        self.flags.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.flags.is_empty()
    }
}

/// `"378,254"` → `(378, 254)`, or `None` when it is not a pair of integers.
fn parse_xy(raw: &str) -> Option<(i32, i32)> {
    let (left, top) = raw.split_once(',')?;
    Some((left.trim().parse().ok()?, top.trim().parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::table::encode_cp1251;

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
        // The shipped `h_house` row 2 really is `"Выход в Квартал ""красных фонарей""."`.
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
            super::super::table::TableErrorKind::NotANumber {
                column: "xy".to_owned(),
                value: "nope".to_owned()
            }
        );
    }
}
