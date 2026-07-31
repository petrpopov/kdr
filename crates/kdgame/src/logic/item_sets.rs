//! `Scripts/Logic/item_sets.txt` — 254 named piles of items.
//!
//! A set is one [`ThingScript`] under a `sys_name`, and everything that hands out items refers to
//! a set by that name: a character's `hands`/`backpack`/`body` columns in `Scripts/Spawn/*.txt`,
//! a container's `storage=items(<set>)`, a terminal's `database=items(<set>)`.
//!
//! Two shipped records do not parse — and neither do they in the original, which logs them to
//! `itemsets.log` and carries on ([`ItemSets::diagnostics`] is this port's version of that log):
//!
//! * `set_body` = `armor(name, implant, implant, implant)`, but `armor` takes one argument.
//! * `set_knee_left` = `equip(medic_toolkit)`, and `equip` is not a keyword.
//!
//! Both belong to the player's starting kit, so the effect in-game is that the hero begins
//! without body armour and without the knee-slot toolkit those records meant to grant.

use super::table::Table;
use super::tables::{load_logic_table, LogicError};
use super::things::{ThingScript, ThingScriptError};
use crate::shell::Assets;
use std::collections::BTreeMap;

/// One parsed set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemSet {
    pub name: String,
    pub script: ThingScript,
    /// The `caliber` column, present on 84 of the 254 records; empty on the rest.
    pub caliber: String,
    pub description: String,
}

/// A record that did not parse, kept rather than dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemSetDiagnostic {
    pub name: String,
    /// The record's own `content`, so the log says what failed and not just where.
    pub content: String,
    pub error: ThingScriptError,
}

/// Every set that parsed, plus the diagnostics for those that did not.
#[derive(Debug, Clone, Default)]
pub struct ItemSets {
    sets: BTreeMap<String, ItemSet>,
    diagnostics: Vec<ItemSetDiagnostic>,
}

impl ItemSets {
    /// Build from an already-parsed `item_sets.txt`.
    #[must_use]
    pub fn from_table(table: &Table) -> Self {
        let mut sets = BTreeMap::new();
        let mut diagnostics = Vec::new();
        for row in table.rows() {
            let Some(name) = row.get("sys_name") else {
                continue;
            };
            let content = row.get("content").unwrap_or_default();
            match ThingScript::parse(content) {
                Ok(script) => {
                    sets.insert(
                        name.to_owned(),
                        ItemSet {
                            name: name.to_owned(),
                            script,
                            caliber: row.get("caliber").unwrap_or_default().to_owned(),
                            description: row.get("description").unwrap_or_default().to_owned(),
                        },
                    );
                }
                Err(error) => diagnostics.push(ItemSetDiagnostic {
                    name: name.to_owned(),
                    content: content.to_owned(),
                    error,
                }),
            }
        }
        ItemSets { sets, diagnostics }
    }

    /// Read and build from the shipped table.
    pub fn load(assets: &Assets) -> Result<Self, LogicError> {
        Ok(Self::from_table(&load_logic_table(assets, "item_sets")?))
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&ItemSet> {
        self.sets.get(name)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.sets.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sets.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &ItemSet> {
        self.sets.values()
    }

    /// Records that failed to parse — the original's `itemsets.log` contents.
    #[must_use]
    pub fn diagnostics(&self) -> &[ItemSetDiagnostic] {
        &self.diagnostics
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::things::ThingSpec;

    fn table(rows: &str) -> Table {
        let text = format!("sys_name\tcontent\tcaliber\tdescription\r\n{rows}");
        Table::parse("item_sets.txt", text.as_bytes()).expect("parse")
    }

    #[test]
    fn builds_sets_from_the_table() {
        let sets = ItemSets::from_table(&table(
            "set_hands\tweapon(wolf2, bursting_cannon_shell, 10000)\t1.1\tstart kit\r\n",
        ));
        let set = sets.get("set_hands").expect("set_hands");
        assert_eq!(
            set.script.items,
            [ThingSpec::Weapon {
                name: "wolf2".to_owned(),
                ammo: Some("bursting_cannon_shell".to_owned()),
                rounds: Some(10000),
            }]
        );
        assert_eq!(set.caliber, "1.1");
        assert_eq!(set.description, "start kit");
        assert!(sets.diagnostics().is_empty());
    }

    #[test]
    fn an_unparsable_record_becomes_a_diagnostic_instead_of_a_set() {
        let sets = ItemSets::from_table(&table("set_knee_left\tequip(medic_toolkit)\t\t\r\n"));
        assert!(sets.get("set_knee_left").is_none());
        let diagnostics = sets.diagnostics();
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].name, "set_knee_left");
        assert_eq!(diagnostics[0].content, "equip(medic_toolkit)");
    }

    #[test]
    fn a_failed_record_does_not_stop_the_ones_after_it() {
        let sets = ItemSets::from_table(&table("bad\tequip(x)\t\t\r\ngood\tmoney(500)\t\t\r\n"));
        assert_eq!(sets.len(), 1);
        assert!(sets.get("good").is_some());
        assert_eq!(sets.diagnostics().len(), 1);
    }
}
