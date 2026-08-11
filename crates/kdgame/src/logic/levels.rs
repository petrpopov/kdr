//! `Scripts/levels.txt` — the campaign's level table and transition graph, plus
//! `Scripts/startlevel.txt`, the one-line name of the level a new game begins on.
//!
//! The table is an ordinary tab-separated file (see [`super::table`]) with 23 columns: `level`,
//! `episode`, eight `exit_N`/`entry_N` pairs, `Longshot` (the sky shader), `left`/`top`, the
//! `step sounds` string and the displayed `LevelName`.
//!
//! What is established:
//!
//! * 58 rows ship, but only 32 `.mllev` maps do. The surplus rows name levels of the unshipped
//!   *Power of Law: Missions* campaign; [`LevelTable::playable`] is what separates them.
//! * `exit_N` is a DESTINATION level name (or `none`), and `entry_N` is a SOURCE level name. They
//!   are not two spellings of the same thing: `hall_temp` exits to `hall` through slot 1 while its
//!   `entry_1` reads `police_dept`. So "leaving A for B" uses A's `exit_i`, and "arriving in B
//!   from A" uses B's `entry_j` — two independent lookups.
//!
//! What is NOT yet established, and deliberately not guessed at here: WHERE on the destination map
//! the party appears. No `.grid` zone and no `.mllev` object is named `exit_N`/`entry_N`, and the
//! `PlaceInfo`/`BirthFlags` fields that might have carried it are `0x0` on all 6256 property
//! blocks of the corpus. The open lead is `.grid`'s `Joint` field, a bitmask taking exactly the
//! values `0x1..0x20`: on 16 of 31 maps the number of DISTINCT `Joint` values equals the number of
//! non-`none` `exit_N` entries (`h_house` 3/3, `gigamarket` 6/6, `crossroad` 5/5), which reads
//! like "bit N-1 marks the hexes of exit N". The remaining 15 maps have more distinct values than
//! exits, so this is a lead, not a fact — the acts also reference `exit_1`/`exit_2` as camera
//! targets (`camfocus(exit_1)`), which the engine must resolve somehow.

use super::locale2::Locale2;
use super::table::{Table, TableError};
use super::tables::LogicError;
use crate::shell::Assets;
use std::collections::BTreeMap;

/// How many exit/entry slots a level row has.
pub const SLOTS: usize = 8;

/// One row of `levels.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelEntry {
    /// Map name, matching `<name>.mllev` and `<name>.grid` (case-insensitively: two grids ship as
    /// `Cityhall.grid`/`Freezone.grid`).
    pub name: String,
    /// Campaign episode this level belongs to.
    pub episode: i32,
    /// `exit_N`: destination level of slot N, `None` where the table says `none`.
    pub exits: [Option<String>; SLOTS],
    /// `entry_N`: source level whose arrivals use slot N, `None` where the table says `none`.
    pub entries: [Option<String>; SLOTS],
    /// `Longshot`: the sky/backdrop shader this level renders.
    pub longshot: String,
    /// `left`/`top`: the level's position on the strategic city map.
    pub left: i32,
    pub top: i32,
    /// `step sounds`: `"walk:steps/x=100%; run:steps/y=100%"`, kept raw until M4 needs footsteps.
    pub step_sounds: String,
    /// `LevelName`: the localized name shown to the player. ⚠️ After [`LevelTable::load`] this is
    /// `levels.<level>.LevelName` from `Scripts/pol/locale2.txt`, not the table's own column — see
    /// [`LevelTable::localize`].
    pub display_name: String,
}

/// All of `levels.txt`, in file order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelTable {
    pub levels: Vec<LevelEntry>,
}

impl LevelTable {
    /// Parse `levels.txt` bytes.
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

    /// Read `levels.txt` through the asset overlays, then replace every [`LevelEntry::display_name`]
    /// with its `Scripts/pol/locale2.txt` cell — see [`Self::localize`].
    pub fn load(assets: &Assets) -> Result<Self, LogicError> {
        let path = assets.asset("Scripts/levels.txt");
        let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
        let mut table = Self::parse(&bytes)?;
        table.localize(&Locale2::load_or_empty(assets));
        Ok(table)
    }

    /// Replace every [`LevelEntry::display_name`] with `levels.<level>.LevelName` from
    /// `Scripts/pol/locale2.txt`.
    ///
    /// This row of the overlay is the one that PROVES the key is lower-cased on load: the shipped
    /// key is spelled `levels.h_house.LevelName`, and the image's own literal is `.levelname`.
    ///
    /// The overlay has 31 `levelname` keys — exactly the 31 playable levels — while `levels.txt`
    /// has 58 rows. The 27 rows without a key are the unshipped *Power of Law: Missions* campaign,
    /// which [`Self::playable`] filters out anyway; their display name goes blank, which is what
    /// the original would show for them too.
    pub fn localize(&mut self, locale2: &Locale2) {
        for level in &mut self.levels {
            level.display_name = locale2.field_owned("levels", &level.name, "LevelName");
        }
    }

    /// Row for a level name, compared case-insensitively (the shipped `.grid` files disagree with
    /// the table on the case of `Cityhall`/`Freezone`).
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&LevelEntry> {
        self.levels
            .iter()
            .find(|level| level.name.eq_ignore_ascii_case(name))
    }

    /// Rows whose map actually ships, given the set of available map names.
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

    /// `level → destinations` over every non-`none` `exit_N`.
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

/// Read `Scripts/startlevel.txt` — the level a new game starts on (`h_house` as shipped).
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
        // hall_temp really does exit to `hall` through slot 1 while its entry_1 names police_dept.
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
