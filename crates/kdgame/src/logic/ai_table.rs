//! M7.2: `Scripts/Spawn/ai.txt` -- which behaviour a spawned body gets, and which subteam it
//! fights in.
//!
//! The join is already established (recon, 2026-08-06): the spawn table's own `label` column is the
//! key into this table. Measured on the shipped corpus: of the 52 distinct `label` values across all
//! `Scripts/Spawn/*.txt`, **51 are present here**; the single miss is the literal string `label`, a
//! header line re-pasted inside a data file.
//!
//! # Two node factories, two different string rules
//!
//! `sub_552FF0` and `sub_5526E0` turn the `type` string into an `AINode`. For enemies the comparison
//! is EXACT. For civilians the string is **tokenized**, so `randomNPC(4)` and `bus(train01)` are a
//! name plus an argument. An unknown string creates no node **silently** -- nothing reaches
//! `spawnerr.log`. The engine also knows a seventh type, `seeker_<name>`, that no shipped KDR row
//! uses.
//!
//! This module only READS the table and classifies the strings; it builds no nodes and decides no
//! behaviour. The behaviour tree itself is the next task.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::table::{Table, TableError, TableErrorKind};

// ---------------------------------------------------------------------------
// Behaviour -- one classified `type` cell
// ---------------------------------------------------------------------------

/// One `type` cell, already classified. The tokenized forms carry their argument.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Behaviour {
    /// No AI at all -- the shipped `none` row.
    None,
    Fixed,
    Patrol,
    Assault,
    FixedTech,
    PatrolTech,
    AssaultTech,
    Indifferent,
    Alarmist,
    /// `t_bot` -- trading bot.
    TradingBot,
    /// `r_bot` -- repair bot.
    RepairBot,
    /// `a_bot` -- advertising bot. Not used by any shipped row; the engine knows the type.
    AdvertisingBot,
    /// `randomNPC(<n>)`, tokenized: name plus one integer argument.
    RandomNpc(i32),
    /// `bus(<name>)`, tokenized: name plus one string argument.
    Bus(String),
    /// `seeker_<name>` -- the engine knows it, no shipped row uses it.
    Seeker(String),
    /// A string neither factory recognises. The original creates no node for it and says nothing;
    /// this port keeps the text so a caller can report it.
    Unknown(String),
}

impl Behaviour {
    /// Classify one `type` cell. Never fails -- an unrecognised string becomes
    /// [`Behaviour::Unknown`], which is what the original does (it creates no node and stays quiet).
    ///
    /// ⚠️ **One classifier for two factories.** The original has two: the enemy one compares
    /// strings EXACTLY, the civilian one tokenizes. This applies both rules to every cell, so
    /// `randomNPC(4)` written on an enemy row classifies here and would have produced no node at
    /// all in the original. Nothing in the shipped corpus does that, and telling the two apart
    /// needs a caller that knows which factory it stands in -- which no caller of this module has
    /// yet.
    #[must_use]
    pub fn classify(cell: &str) -> Behaviour {
        // Exact match first -- no case folding.
        if let Some(exact) = match cell {
            "none" => Some(Behaviour::None),
            "fixed" => Some(Behaviour::Fixed),
            "patrol" => Some(Behaviour::Patrol),
            "assault" => Some(Behaviour::Assault),
            "fixedtech" => Some(Behaviour::FixedTech),
            "patroltech" => Some(Behaviour::PatrolTech),
            "assaulttech" => Some(Behaviour::AssaultTech),
            "indifferent" => Some(Behaviour::Indifferent),
            "alarmist" => Some(Behaviour::Alarmist),
            "t_bot" => Some(Behaviour::TradingBot),
            "r_bot" => Some(Behaviour::RepairBot),
            "a_bot" => Some(Behaviour::AdvertisingBot),
            _ => None,
        } {
            return exact;
        }

        // Tokenized form: `name(argument)`.
        if let Some(open) = cell.find('(') {
            if cell.ends_with(')') {
                let name = &cell[..open];
                let arg = &cell[open + 1..cell.len() - 1];
                match name {
                    "randomNPC" => match arg.parse::<i32>() {
                        Ok(n) => return Behaviour::RandomNpc(n),
                        Err(_) => return Behaviour::Unknown(cell.to_owned()),
                    },
                    "bus" => return Behaviour::Bus(arg.to_owned()),
                    _ => return Behaviour::Unknown(cell.to_owned()),
                }
            }
        }

        // Prefix form: `seeker_<name>`.
        if let Some(suffix) = cell.strip_prefix("seeker_") {
            if !suffix.is_empty() {
                return Behaviour::Seeker(suffix.to_owned());
            }
            return Behaviour::Unknown(cell.to_owned());
        }

        Behaviour::Unknown(cell.to_owned())
    }
}

// ---------------------------------------------------------------------------
// AiRow -- one row of ai.txt
// ---------------------------------------------------------------------------

/// One row of `ai.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiRow {
    pub label: String,
    pub behaviour: Behaviour,
    /// `subteam` verbatim. `"none"` is a real, shipped value and is NOT turned into `Option::None`.
    pub subteam: String,
}

// ---------------------------------------------------------------------------
// AiTable -- the whole table, indexed by label
// ---------------------------------------------------------------------------

/// The whole table, indexed by `label`.
#[derive(Debug, Clone, Default)]
pub struct AiTable {
    rows: Vec<AiRow>,
    by_label: BTreeMap<String, usize>,
}

impl AiTable {
    /// Parse the table out of raw file bytes.
    pub fn parse(bytes: &[u8]) -> Result<Self, TableError> {
        let table = Table::parse("ai.txt", bytes)?;
        // Validate the header once, so a renamed column fails even on a table with no data rows
        // at all -- `Row::required` alone would never be reached in that case.
        for column in ["label", "type", "subteam"] {
            if table.column_index(column).is_none() {
                return Err(TableError {
                    table: "ai.txt".to_owned(),
                    record: None,
                    kind: TableErrorKind::NoSuchColumn {
                        column: column.to_owned(),
                    },
                });
            }
        }

        let mut rows: Vec<AiRow> = Vec::new();
        let mut by_label: BTreeMap<String, usize> = BTreeMap::new();

        for row in table.rows() {
            // A short record is an error, not an empty cell -- `super::alignment` reads the same
            // shipped corpus the same way, and a silently empty `label` would enter the index.
            let label = row.required("label")?.to_owned();
            let behaviour = Behaviour::classify(row.required("type")?);
            let subteam = row.required("subteam")?.to_owned();

            let index = rows.len();
            // First occurrence wins in the index.
            by_label.entry(label.clone()).or_insert(index);

            rows.push(AiRow {
                label,
                behaviour,
                subteam,
            });
        }

        Ok(AiTable { rows, by_label })
    }

    /// The row a spawn-table `label` cell selects, or `None` when the table has no such label.
    #[must_use]
    pub fn get(&self, label: &str) -> Option<&AiRow> {
        self.by_label.get(label).map(|&index| &self.rows[index])
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Iterate over all rows in file order, including duplicates not reachable via [`get`](Self::get).
    pub fn rows(&self) -> impl ExactSizeIterator<Item = &AiRow> {
        self.rows.iter()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // Helper: build a minimal ai.txt byte literal.
    fn ai_bytes(body: &[u8]) -> Vec<u8> {
        let mut buf = b"label\ttype\tsubteam\r\n".to_vec();
        buf.extend_from_slice(body);
        buf
    }

    // ---- 1. Every exact form maps to its own variant ----

    #[test]
    fn classify_exact_none() {
        assert_eq!(Behaviour::classify("none"), Behaviour::None);
    }
    #[test]
    fn classify_exact_fixed() {
        assert_eq!(Behaviour::classify("fixed"), Behaviour::Fixed);
    }
    #[test]
    fn classify_exact_patrol() {
        assert_eq!(Behaviour::classify("patrol"), Behaviour::Patrol);
    }
    #[test]
    fn classify_exact_assault() {
        assert_eq!(Behaviour::classify("assault"), Behaviour::Assault);
    }
    #[test]
    fn classify_exact_fixedtech() {
        assert_eq!(Behaviour::classify("fixedtech"), Behaviour::FixedTech);
    }
    #[test]
    fn classify_exact_patroltech() {
        assert_eq!(Behaviour::classify("patroltech"), Behaviour::PatrolTech);
    }
    #[test]
    fn classify_exact_assaulttech() {
        assert_eq!(Behaviour::classify("assaulttech"), Behaviour::AssaultTech);
    }
    #[test]
    fn classify_exact_indifferent() {
        assert_eq!(Behaviour::classify("indifferent"), Behaviour::Indifferent);
    }
    #[test]
    fn classify_exact_alarmist() {
        assert_eq!(Behaviour::classify("alarmist"), Behaviour::Alarmist);
    }
    #[test]
    fn classify_exact_t_bot() {
        assert_eq!(Behaviour::classify("t_bot"), Behaviour::TradingBot);
    }
    #[test]
    fn classify_exact_r_bot() {
        assert_eq!(Behaviour::classify("r_bot"), Behaviour::RepairBot);
    }
    #[test]
    fn classify_exact_a_bot() {
        assert_eq!(Behaviour::classify("a_bot"), Behaviour::AdvertisingBot);
    }

    // ---- 2. Exactness: no case folding, no prefix matching ----

    #[test]
    fn classify_case_sensitive() {
        assert_ne!(Behaviour::classify("Fixed"), Behaviour::Fixed);
        assert!(matches!(
            Behaviour::classify("Fixed"),
            Behaviour::Unknown(_)
        ));
    }

    #[test]
    fn classify_trailing_space_is_unknown() {
        assert!(matches!(
            Behaviour::classify("fixed "),
            Behaviour::Unknown(_)
        ));
    }

    #[test]
    fn classify_prefix_not_matching() {
        assert!(matches!(
            Behaviour::classify("fixedtec"),
            Behaviour::Unknown(_)
        ));
    }

    #[test]
    fn classify_fixedtech_not_fixed() {
        assert_ne!(Behaviour::classify("fixedtech"), Behaviour::Fixed);
    }

    // ---- 3. randomNPC with valid arguments ----

    #[test]
    fn classify_random_npc_zero() {
        assert_eq!(Behaviour::classify("randomNPC(0)"), Behaviour::RandomNpc(0));
    }

    #[test]
    fn classify_random_npc_100() {
        assert_eq!(
            Behaviour::classify("randomNPC(100)"),
            Behaviour::RandomNpc(100)
        );
    }

    #[test]
    fn classify_random_npc_negative() {
        assert_eq!(
            Behaviour::classify("randomNPC(-1)"),
            Behaviour::RandomNpc(-1)
        );
    }

    // ---- 4. randomNPC with bad arguments ----

    #[test]
    fn classify_random_npc_abc_is_unknown() {
        let result = Behaviour::classify("randomNPC(abc)");
        assert!(matches!(result, Behaviour::Unknown(_)));
        assert_ne!(result, Behaviour::RandomNpc(0));
    }

    #[test]
    fn classify_random_npc_empty_parens_is_unknown() {
        let result = Behaviour::classify("randomNPC()");
        assert!(matches!(result, Behaviour::Unknown(_)));
        assert_ne!(result, Behaviour::RandomNpc(0));
    }

    // ---- 5. bus with name ----

    #[test]
    fn classify_bus_train01() {
        assert_eq!(
            Behaviour::classify("bus(train01)"),
            Behaviour::Bus("train01".to_owned())
        );
    }

    #[test]
    fn classify_bus_train02() {
        assert_eq!(
            Behaviour::classify("bus(train02)"),
            Behaviour::Bus("train02".to_owned())
        );
    }

    // ---- 6. seeker_ prefix ----

    #[test]
    fn classify_seeker_boss() {
        assert_eq!(
            Behaviour::classify("seeker_boss"),
            Behaviour::Seeker("boss".to_owned())
        );
    }

    #[test]
    fn classify_seeker_empty_name() {
        let result = Behaviour::classify("seeker_");
        assert_eq!(result, Behaviour::Unknown("seeker_".to_owned()));
    }

    // ---- 7. Table parsing ----

    #[test]
    fn parse_table_and_lookup() {
        let input = ai_bytes(
            b"some_label\tnone\tnone\r\n\
              p_f\tfixed\tpolice\r\n\
              p_p\tpatrol\tpolice\r\n\
              pt_a\tassaulttech\tpolice\r\n\
              china_train1\tbus(train01)\tnone\r\n\
              china_train2\tbus(train02)\tnone\r\n",
        );
        let table = AiTable::parse(&input).expect("parse");
        assert_eq!(table.len(), 6);

        let pf = table.get("p_f").expect("p_f exists");
        assert_eq!(pf.behaviour, Behaviour::Fixed);
        assert_eq!(pf.subteam, "police");

        let ch = table.get("china_train1").expect("china_train1 exists");
        assert_eq!(ch.behaviour, Behaviour::Bus("train01".to_owned()));
        assert_eq!(ch.subteam, "none");
    }

    // ---- 8. subteam "none" is not Option::None ----

    #[test]
    fn subteam_none_is_verbatim_string() {
        let input = ai_bytes(b"some_label\tnone\tnone\r\n");
        let table = AiTable::parse(&input).expect("parse");
        let row = table.get("some_label").expect("exists");
        assert_eq!(row.subteam, "none");
    }

    // ---- 9. Unknown label returns None ----

    #[test]
    fn unknown_label_returns_none() {
        let input = ai_bytes(b"some_label\tnone\tnone\r\n");
        let table = AiTable::parse(&input).expect("parse");
        assert!(table.get("no such label").is_none());
    }

    // ---- 10. Duplicate label: first wins in index, both in rows ----

    #[test]
    fn duplicate_label_first_wins() {
        let input = ai_bytes(b"x\tfixed\tpolice\r\nx\tpatrol\tarmy\r\n");
        let table = AiTable::parse(&input).expect("parse");
        assert_eq!(table.len(), 2);

        let row = table.get("x").expect("x exists");
        assert_eq!(row.subteam, "police");
        assert_eq!(row.behaviour, Behaviour::Fixed);
    }

    // ---- 11. Empty type cell is Unknown, not None ----

    #[test]
    fn empty_type_is_unknown_not_none() {
        let result = Behaviour::classify("");
        assert_ne!(result, Behaviour::None);
        assert!(matches!(result, Behaviour::Unknown(ref s) if s.is_empty()));
    }
}
