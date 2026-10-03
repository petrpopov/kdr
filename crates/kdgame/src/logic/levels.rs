//! `Scripts/levels.txt`: таблица уровней кампании и граф переходов, плюс `Scripts/startlevel.txt`, однострочное имя уровня, с которого начинается новая игра.
//!
//! Таблица — обычный TSV ([`super::table`]) с 23 колонками: `level`, `episode`, восемь пар `exit_N`/`entry_N`, `Longshot` (шейдер неба), `left`/`top`, строка `step sounds` и отображаемое `LevelName`.
//!
//! Что установлено:
//!
//! * поставляется 58 строк, но только 32 карты `.mllev`. Лишние строки называют уровни непоставляемой кампании *Power of Law: Missions*; их отделяет [`LevelTable::playable`].
//! * `exit_N` — имя уровня-НАЗНАЧЕНИЯ (или `none`), а `entry_N` — имя уровня-ИСТОЧНИКА. Это не два написания одного: `hall_temp` выходит в `hall` через слот 1, а его `entry_1` читает `police_dept`. Так что «уход из A в B» использует `exit_i` у A, а «приход в B из A» — `entry_j` у B: два независимых поиска.
//!
//! Что НЕ установлено и нарочно не угадано: ГДЕ на карте назначения появляется отряд. Ни одна зона `.grid` и ни один объект `.mllev` не называются `exit_N`/`entry_N`, а поля `PlaceInfo`/`BirthFlags`, которые могли бы это нести, равны `0x0` на всех 6256 блоках свойств корпуса. Открытая зацепка — поле `Joint` в `.grid`,
//! битовая маска ровно со значениями `0x1..0x20`: на 16 из 31 карт число РАЗЛИЧНЫХ значений `Joint` равно числу не-`none` записей `exit_N` (`h_house` 3/3, `gigamarket` 6/6, `crossroad` 5/5), что читается как «бит N-1 отмечает гексы выхода N». На остальных 15 картах различных значений больше, чем выходов,
//! так что это зацепка, а не факт; акты тоже ссылаются на `exit_1`/`exit_2` как на цели камеры (`camfocus(exit_1)`), что движок как-то должен разрешать.

use super::locale2::Locale2;
use super::table::{Table, TableError};
use super::tables::LogicError;
use crate::shell::Assets;
use std::collections::BTreeMap;

/// Сколько слотов выхода/входа у строки уровня.
pub const SLOTS: usize = 8;

/// Одна строка `levels.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelEntry {
    /// Имя карты, совпадает с `<name>.mllev` и `<name>.grid` (без учёта регистра: две сетки поставляются как `Cityhall.grid`/`Freezone.grid`).
    pub name: String,
    /// Эпизод кампании, которому принадлежит уровень.
    pub episode: i32,
    /// `exit_N`: уровень назначения слота N, `None`, где таблица говорит `none`.
    pub exits: [Option<String>; SLOTS],
    /// `entry_N`: уровень-источник, чьи приходы используют слот N, `None`, где таблица говорит `none`.
    pub entries: [Option<String>; SLOTS],
    /// `Longshot`: шейдер неба/фона, который рисует уровень.
    pub longshot: String,
    /// `left`/`top`: позиция уровня на стратегической карте города.
    pub left: i32,
    pub top: i32,
    /// `step sounds`: `"walk:steps/x=100%; run:steps/y=100%"`, хранится сырым, пока шагам не понадобится.
    pub step_sounds: String,
    /// `LevelName`: локализованное имя для игрока. ⚠️ После [`LevelTable::load`] это `levels.<level>.LevelName` из `Scripts/pol/locale2.txt`, а не собственная колонка таблицы ([`LevelTable::localize`]).
    pub display_name: String,
}

/// Весь `levels.txt` в порядке файла.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelTable {
    pub levels: Vec<LevelEntry>,
}

impl LevelTable {
    /// Разобрать байты `levels.txt`.
    pub fn parse(bytes: &[u8]) -> Result<Self, TableError> {
        let table = Table::parse("levels.txt", bytes)?;
        let mut levels = Vec::with_capacity(table.len());
        for row in table.rows() {
            let slot = |prefix: &str| -> Result<[Option<String>; SLOTS], TableError> {
                let mut slots: [Option<String>; SLOTS] = Default::default();
                for (index, slot) in slots.iter_mut().enumerate() {
                    let value = row.required(&format!("{prefix}_{}", index + 1))?.trim();
                    *slot = (!value.is_empty() && value != "none").then(|| value.to_owned());
                }
                Ok(slots)
            };
            levels.push(LevelEntry {
                name: row.required("level")?.trim().to_owned(),
                episode: row.i32("episode")?,
                exits: slot("exit")?,
                entries: slot("entry")?,
                longshot: row.required("Longshot")?.trim().to_owned(),
                left: row.i32("left")?,
                top: row.i32("top")?,
                step_sounds: row.required("step sounds")?.to_owned(),
                display_name: row.required("LevelName")?.trim().to_owned(),
            });
        }
        Ok(LevelTable { levels })
    }

    /// Прочитать `levels.txt` через оверлеи ассетов, затем заменить каждое [`LevelEntry::display_name`] ячейкой `Scripts/pol/locale2.txt` ([`Self::localize`]).
    pub fn load(assets: &Assets) -> Result<Self, LogicError> {
        let path = assets.asset("Scripts/levels.txt");
        let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
        let mut table = Self::parse(&bytes)?;
        table.localize(&Locale2::load_or_empty(assets));
        Ok(table)
    }

    /// Заменить каждое [`LevelEntry::display_name`] на `levels.<level>.LevelName` из `Scripts/pol/locale2.txt`.
    ///
    /// Эта строка оверлея ДОКАЗЫВАЕТ, что ключ приводится к нижнему регистру при загрузке: поставляемый ключ пишется `levels.h_house.LevelName`, а литерал образа — `.levelname`.
    ///
    /// В оверлее 31 ключ `levelname`, ровно 31 играбельный уровень, а в `levels.txt` 58 строк. 27 строк без ключа — непоставляемая кампания *Power of Law: Missions*, которую [`Self::playable`] и так отфильтровывает; их отображаемое имя пустеет, и оригинал показал бы для них то же.
    pub fn localize(&mut self, locale2: &Locale2) {
        for level in &mut self.levels {
            level.display_name = locale2.field_owned("levels", &level.name, "LevelName");
        }
    }

    /// Строка по имени уровня, без учёта регистра (поставляемые `.grid` расходятся с таблицей по регистру `Cityhall`/`Freezone`).
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&LevelEntry> {
        self.levels
            .iter()
            .find(|level| level.name.eq_ignore_ascii_case(name))
    }

    /// Строки, чья карта действительно поставляется, по набору доступных имён карт.
    #[must_use]
    pub fn playable<'a>(&'a self, available: &'a [String]) -> Vec<&'a LevelEntry> {
        self.levels
            .iter()
            .filter(|level| {
                available
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(&level.name))
            })
            .collect()
    }

    /// `уровень → назначения` по каждому не-`none` `exit_N`.
    #[must_use]
    pub fn exit_graph(&self) -> BTreeMap<&str, Vec<&str>> {
        self.levels
            .iter()
            .map(|level| {
                let destinations = level
                    .exits
                    .iter()
                    .flatten()
                    .map(String::as_str)
                    .collect::<Vec<_>>();
                (level.name.as_str(), destinations)
            })
            .collect()
    }
}

/// Прочитать `Scripts/startlevel.txt`: уровень, с которого начинается новая игра (`h_house` в поставке).
pub fn load_start_level(assets: &Assets) -> Result<String, LogicError> {
    let path = assets.asset("Scripts/startlevel.txt");
    let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
    Ok(mll_core::text::decode_cp1251(&bytes).trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "level\tepisode\texit_1\tentry_1\texit_2\tentry_2\texit_3\tentry_3\t\
exit_4\tentry_4\texit_5\tentry_5\texit_6\tentry_6\texit_7\tentry_7\texit_8\tentry_8\t\
Longshot\tleft\ttop\tstep sounds\tLevelName";

    fn table(rows: &[&str]) -> LevelTable {
        let text = format!("{HEADER}\r\n{}\r\n", rows.join("\r\n"));
        LevelTable::parse(text.as_bytes()).expect("parse")
    }

    fn row(name: &str, exits: [&str; 3], entries: [&str; 3]) -> String {
        format!(
            "{name}\t0\t{}\t{}\t{}\t{}\t{}\t{}\tnone\tnone\tnone\tnone\tnone\tnone\tnone\tnone\t\
none\tnone\tshaders.sys/sky\t4\t7\t\"walk:steps/a=100%\"\tGorod",
            exits[0], entries[0], exits[1], entries[1], exits[2], entries[2]
        )
    }

    #[test]
    fn reads_a_level_row() {
        let table = table(&[&row(
            "h_house",
            ["china_town", "freezone", "redhot"],
            ["china_town", "freezone", "redhot"],
        )]);
        let level = table.get("h_house").expect("h_house");
        assert_eq!(level.episode, 0);
        assert_eq!(level.longshot, "shaders.sys/sky");
        assert_eq!((level.left, level.top), (4, 7));
        assert_eq!(level.display_name, "Gorod");
        assert_eq!(level.step_sounds, "walk:steps/a=100%");
    }

    #[test]
    fn none_slots_read_as_absent() {
        let table = table(&[&row(
            "suburbia",
            ["stone_park", "none", "none"],
            ["none"; 3],
        )]);
        let level = table.get("suburbia").expect("row");
        assert_eq!(level.exits[0].as_deref(), Some("stone_park"));
        assert_eq!(level.exits[1], None);
        assert!(level.entries.iter().all(Option::is_none));
    }

    #[test]
    fn exits_and_entries_are_independent_slots() {
        // hall_temp действительно выходит в `hall` через слот 1, а его entry_1 называет police_dept.
        let table = table(&[&row(
            "hall_temp",
            ["hall", "hall", "none"],
            ["police_dept", "gigamarket", "none"],
        )]);
        let level = table.get("hall_temp").expect("row");
        assert_eq!(level.exits[0].as_deref(), Some("hall"));
        assert_eq!(level.entries[0].as_deref(), Some("police_dept"));
        assert_eq!(level.entries[1].as_deref(), Some("gigamarket"));
    }

    #[test]
    fn level_lookup_ignores_case_like_the_shipped_grid_names() {
        let table = table(&[&row("cityhall", ["none"; 3], ["none"; 3])]);
        assert!(table.get("Cityhall").is_some());
    }

    #[test]
    fn playable_keeps_only_rows_whose_map_ships() {
        let table = table(&[
            &row("h_house", ["none"; 3], ["none"; 3]),
            &row("mutant_city", ["none"; 3], ["none"; 3]),
        ]);
        let available = vec!["h_house".to_owned()];
        let playable = table.playable(&available);
        assert_eq!(playable.len(), 1);
        assert_eq!(playable[0].name, "h_house");
    }

    #[test]
    fn the_exit_graph_lists_destinations_per_level() {
        let table = table(&[&row(
            "h_house",
            ["china_town", "freezone", "none"],
            ["none"; 3],
        )]);
        let graph = table.exit_graph();
        assert_eq!(graph.get("h_house"), Some(&vec!["china_town", "freezone"]));
    }

    #[test]
    fn a_missing_column_fails_instead_of_reading_as_none() {
        let error = LevelTable::parse(b"level\tepisode\r\nh_house\t0\r\n").unwrap_err();
        assert!(matches!(
            error.kind,
            super::super::table::TableErrorKind::NoSuchColumn { .. }
        ));
    }
}
