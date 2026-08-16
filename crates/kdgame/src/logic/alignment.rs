//! M7.5: factions -- `Scripts/Logic/alignment.txt` and the "is this one my enemy?" question.
//!
//! # Two files that look alike and are not
//!
//! `alignment.txt` (14 rows: `subteam`, `enemies`, `friends`, `name`, `description`) is the COMBAT
//! graph. Its `subteam` keys are the same ones `Scripts/Spawn/ai.txt` puts in its own `subteam`
//! column, which is how a spawned body joins a faction ([`super::ai_table`]).
//!
//! `forces.txt` (13 rows: `sys_name`, `name`, `type`, `description`) is NOT this table under
//! another name -- it is the in-game journal's own faction handbook (`JournalDetail::ForceInfo`,
//! read by `sub_518FB0`). Measured: only `syndicate`, `army`, `trade_coalition`, `player` and
//! `new_order` spell the same in both; `police`/`htpd`, `s_service`/`securityservice`,
//! `crusader`/`crusaders`, `mercenaries`/`freehunters` are different strings. Nothing here reads
//! it.
//!
//! # What the engine builds, and what it asks
//!
//! `sub_576C80` (RTTI type `EnemyDetector`) reads `alignment.<subteam>.name/.enemies/.friends`,
//! splits the two list columns on spaces, treats the literal `none` as an empty list, and keeps
//! enemies and friends in two separate containers.
//!
//! `sub_5767A0` is the question: it resolves both entities to their subteam nodes and answers true
//! only when the second appears in the FIRST's own enemies list. So **a differing `human_type`
//! (`player`/`enemy`/`civilian`) is necessary but not sufficient** -- hostility is decided by this
//! graph, not by the side code.
//!
//! ⚠️ The `friends` column is parsed by the original and then read by nothing recon could find. It
//! is carried here for the same reason: so the data is not silently dropped.
//!
//! # The relation codes
//!
//! `GameLogicDetail::PrintForceRelationChange` (`sub_510CB0`) names them, and it is the only place
//! in the binary that does: `0` neutral, `1` enemy, `2` friend. That function only logs -- what
//! changes a relation at runtime is unresolved (`PoL::AlignmentAct` is a lead, not a fact).

use std::collections::BTreeMap;

use super::table::{Table, TableError};

/// The one faction the engine looks up BY NAME: `sub_576A80` builds its whole answer out of
/// `enemies[ id["player"] ]`, and the literal `"player"` is pushed right there in the function
/// body ([ДИЗ] `0x576A80`, string in `EnemyDetector::sub_575330` too).
///
/// ⭐ It is the FIRST row of the shipped `alignment.txt`, and that is why the id counter matters:
/// [ДИЗ] `0x576360` is `mov dword ptr [ecx+0x40], 1` before the loader runs, so ids start at ONE.
/// Had they started at zero, `player` would have got `0` and `sub_576A80`'s own `pid == 0` guard
/// would have switched combat mode off for the whole game.
pub const PLAYER_FACTION: &str = "player";

/// The relation codes the original names in its own log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    Neutral,
    Enemy,
    Friend,
}

impl Relation {
    /// The code the original prints this relation under: neutral `0`, enemy `1`, friend `2`.
    #[must_use]
    pub const fn code(self) -> i32 {
        match self {
            Relation::Neutral => 0,
            Relation::Enemy => 1,
            Relation::Friend => 2,
        }
    }

    /// The inverse of [`Self::code`]; `None` for a code the original does not name.
    #[must_use]
    pub const fn from_code(code: i32) -> Option<Relation> {
        match code {
            0 => Some(Relation::Neutral),
            1 => Some(Relation::Enemy),
            2 => Some(Relation::Friend),
            _ => None,
        }
    }
}

/// One row: a subteam and the two lists it declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Faction {
    pub subteam: String,
    /// Split on spaces; the literal `none` yields an EMPTY list, not a one-element one.
    pub enemies: Vec<String>,
    /// Parsed because the original parses it. Nothing reads it -- see the module doc.
    pub friends: Vec<String>,
    /// The localized display name, verbatim.
    pub name: String,
}

/// The whole graph.
#[derive(Debug, Clone, Default)]
pub struct Alignment {
    factions: Vec<Faction>,
    by_subteam: BTreeMap<String, usize>,
}

impl Alignment {
    /// Parse `alignment.txt` out of raw file bytes.
    pub fn parse(bytes: &[u8]) -> Result<Self, TableError> {
        let table = Table::parse("alignment.txt", bytes)?;
        let mut factions = Vec::new();
        let mut by_subteam = BTreeMap::new();
        for row in table.rows() {
            let subteam = row.required("subteam")?.to_owned();
            let enemies = split_list(row.required("enemies")?);
            let friends = split_list(row.required("friends")?);
            let name = row.required("name")?.to_owned();
            let index = factions.len();
            // First row wins, the way `super::ai_table` resolves its own duplicate keys. The
            // original builds a `std::map` node per row, and a `std::map` insert keeps whichever
            // key arrived first -- but no shipped row repeats a subteam, so nothing in the game
            // exercises either reading.
            by_subteam.entry(subteam.clone()).or_insert(index);
            factions.push(Faction {
                subteam,
                enemies,
                friends,
                name,
            });
        }
        Ok(Alignment {
            factions,
            by_subteam,
        })
    }

    /// The row for a subteam name, or `None` when the file has no such faction.
    #[must_use]
    pub fn get(&self, subteam: &str) -> Option<&Faction> {
        self.by_subteam.get(subteam).map(|&i| &self.factions[i])
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.factions.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.factions.is_empty()
    }

    /// Does `subject` list `other` among its own enemies? `false` when `subject` is not a known
    /// faction at all -- an unknown name declares no enemies.
    #[must_use]
    pub fn is_enemy(&self, subject: &str, other: &str) -> bool {
        self.get(subject)
            .is_some_and(|f| f.enemies.iter().any(|e| e == other))
    }

    /// The same lookup expressed as a [`Relation`]: [`Relation::Enemy`] when `subject` lists
    /// `other` as an enemy, [`Relation::Friend`] when it lists it as a friend, and
    /// [`Relation::Neutral`] otherwise. The FRIEND arm is this port's own reading -- the
    /// original's own `is enemy` query never consults the friends list.
    #[must_use]
    pub fn relation(&self, subject: &str, other: &str) -> Relation {
        let Some(faction) = self.get(subject) else {
            return Relation::Neutral;
        };
        if faction.enemies.iter().any(|e| e == other) {
            return Relation::Enemy;
        }
        if faction.friends.iter().any(|f| f == other) {
            return Relation::Friend;
        }
        Relation::Neutral
    }
}

/// Split one `enemies`/`friends` cell. The literal `none` is the empty list; extra spaces produce
/// no empty entries.
#[must_use]
pub fn split_list(cell: &str) -> Vec<String> {
    if cell == "none" {
        return Vec::new();
    }
    cell.split_whitespace().map(|s| s.to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_list_normal_case() {
        let v = split_list("a b c");
        assert_eq!(v, vec!["a", "b", "c"]);
    }

    #[test]
    fn split_list_none_is_empty() {
        let v = split_list("none");
        assert!(v.is_empty());
        assert_ne!(v, vec!["none".to_owned()]);
    }

    #[test]
    fn split_list_double_space() {
        let v = split_list("a  b");
        assert_eq!(v, vec!["a", "b"]);
    }

    #[test]
    fn split_list_empty() {
        let v = split_list("");
        assert!(v.is_empty());
    }

    fn sample_table() -> Alignment {
        let bytes = b"subteam\tenemies\tfriends\tname\tdescription\r\nplayer\tpolice mercenaries army s_service crusader\tnone\t\xc8\xb3\xf2\xee\xea\t...\r\npolice\tplayer syndicate\tarmy s_service mercenaries trade_coalition pub_security rich_guard bar_guard\t\xcf\xee\xeb\xee\xf6\xe8\xff\t...\r\nsyndicate\tpolice trade_coalition\tbar_guard\t\xd1\xe8\xed\xe4\xe8\xea\xe0\xf2\t...\r\nbar_guard\tpub_security\tsyndicate police\t\xce\xf5\xf0\xe0\xed\xe0 \xe1\xe0\xf0\xe0\t...\r\n";
        Alignment::parse(bytes).expect("parse")
    }

    #[test]
    fn parses_four_rows() {
        let a = sample_table();
        assert_eq!(a.len(), 4);
    }

    #[test]
    fn player_enemies_are_exact() {
        let a = sample_table();
        assert_eq!(
            a.get("player").unwrap().enemies,
            vec!["police", "mercenaries", "army", "s_service", "crusader"]
        );
    }

    #[test]
    fn player_friends_are_empty() {
        let a = sample_table();
        assert!(a.get("player").unwrap().friends.is_empty());
    }

    #[test]
    fn syndicate_friends_are_bar_guard() {
        let a = sample_table();
        assert_eq!(a.get("syndicate").unwrap().friends, vec!["bar_guard"]);
    }

    /// The lookup is ONE-WAY: it reads the SUBJECT's own enemies list and nothing else.
    ///
    /// The shipped data carries a genuinely asymmetric pair, and it is the whole point of this
    /// test: `syndicate` names `trade_coalition` as an enemy, and `trade_coalition` has no row
    /// here at all. A symmetric implementation -- `enemies(a).contains(b) || enemies(b).contains(a)`
    /// -- passes every mutual pair below and fails only on this one.
    #[test]
    fn is_enemy_reads_only_the_subjects_own_list() {
        let a = sample_table();
        assert!(
            a.is_enemy("syndicate", "trade_coalition"),
            "syndicate names trade_coalition"
        );
        assert!(
            !a.is_enemy("trade_coalition", "syndicate"),
            "and trade_coalition does not name syndicate back"
        );
        assert_ne!(
            a.is_enemy("syndicate", "trade_coalition"),
            a.is_enemy("trade_coalition", "syndicate"),
            "the relation must NOT be symmetrised"
        );
        // Mutual pairs still hold, in both directions.
        assert!(a.is_enemy("player", "police"));
        assert!(a.is_enemy("police", "player"));
        // And a friendship is not an enmity in either direction.
        assert!(!a.is_enemy("syndicate", "bar_guard"));
        assert!(!a.is_enemy("bar_guard", "syndicate"));
        assert_eq!(a.relation("bar_guard", "syndicate"), Relation::Friend);
    }

    #[test]
    fn unknown_faction() {
        let a = sample_table();
        assert!(!a.is_enemy("net takoy", "police"));
        assert!(a.get("net takoy").is_none());
        assert_eq!(a.relation("net takoy", "police"), Relation::Neutral);
    }

    #[test]
    fn relation_covers_three_outcomes() {
        let a = sample_table();
        assert_eq!(a.relation("player", "police"), Relation::Enemy);
        assert_eq!(a.relation("bar_guard", "police"), Relation::Friend);
        assert_eq!(a.relation("player", "samlee"), Relation::Neutral);
    }

    #[test]
    fn relation_codes_round_trip() {
        for r in [Relation::Neutral, Relation::Enemy, Relation::Friend] {
            assert_eq!(Relation::from_code(r.code()), Some(r));
        }
        assert_eq!(Relation::from_code(3), None);
        assert_eq!(Relation::from_code(-1), None);
    }

    #[test]
    fn enemies_beat_friends() {
        let raw = b"subteam\tenemies\tfriends\tname\tdescription\r\nx\ty\ty\tX\t...\r\n";
        let a = Alignment::parse(raw).expect("parse");
        assert_eq!(a.relation("x", "y"), Relation::Enemy);
        assert_ne!(a.relation("x", "y"), Relation::Friend);
    }
}
