//! `Scripts/Logic/str_res.txt` — every line of text the game shows, keyed by name.
//!
//! The engine never holds display text inline: a caption, a refusal or a message is a KEY, and
//! `sub_5230E0` turns it into a string at the moment it is shown. That is why the port has been
//! able to carry keys around for eight milestones (`uo_wooddoor`, `gf_need_key`, `aiu_no_ammo`)
//! without ever resolving one — nothing drew text. M8 changes that, and this is the resolver.
//!
//! # `sub_5230E0`, and the one surprise in it
//!
//! ```text
//! sub_5230E0(out, key):
//!     if (sub_5231E0(key, tmp))  out = tmp;
//!     else                       out = byte_6820FC;
//! ```
//!
//! and `byte_6820FC` is a zero byte — **the EMPTY string**. An unknown key does not print itself,
//! does not print a placeholder and does not warn: the original shows nothing at all. Read out of
//! the image rather than guessed (`pefile.get_data(0x6820FC)` = `b"\x00..."`).
//!
//! [`StringTable::get`] reproduces that, and [`StringTable::resolve`] is the same lookup with the
//! port's own diagnostic attached, for callers that would rather see the key than a blank line in
//! a log.
//!
//! # Formatting
//!
//! `sub_492000` is `vsprintf` into a `std::string` — plain C formatting, and the arguments are
//! pushed by whichever site is posting the message. Only `%s` occurs in the shipped lines this
//! port has resolved so far, so [`format1`]/[`format2`] substitute positionally rather than
//! pulling in a printf implementation; anything else in the template is left alone.

use super::table::{Table, TableError};
use std::collections::BTreeMap;

/// The table's own columns: `sys_name`, `contents`, `description`.
const KEY_COLUMN: &str = "sys_name";
/// The column holding the text itself.
const TEXT_COLUMN: &str = "contents";

/// Every `str_res.txt` line, by key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StringTable {
    rows: BTreeMap<String, String>,
}

impl StringTable {
    /// Read the table. Rows with no `sys_name` are skipped, the way an unnamed record is skipped
    /// everywhere else in `Scripts/Logic/`.
    ///
    /// # Errors
    /// Whatever [`Table::parse`] rejects.
    pub fn parse(name: &str, bytes: &[u8]) -> Result<StringTable, TableError> {
        Ok(StringTable::from_table(&Table::parse(name, bytes)?))
    }

    /// The same, over a table somebody else already read (the scene reads all of
    /// `Scripts/Logic/` through one loader).
    #[must_use]
    pub fn from_table(table: &Table) -> StringTable {
        let mut rows = BTreeMap::new();
        for row in table.rows() {
            let Some(key) = row.get(KEY_COLUMN).map(str::trim) else {
                continue;
            };
            if key.is_empty() {
                continue;
            }
            rows.insert(
                key.to_owned(),
                row.get(TEXT_COLUMN).unwrap_or_default().to_owned(),
            );
        }
        StringTable { rows }
    }

    /// ≙ `sub_5230E0`: the text for `key`, or **the empty string** when the table has no such row.
    /// See the module doc — that blank is the original's own behaviour, not a fallback this port
    /// chose.
    #[must_use]
    pub fn get(&self, key: &str) -> &str {
        self.rows.get(key).map_or("", String::as_str)
    }

    /// The same lookup, but says so when the key is missing instead of returning a blank. For log
    /// lines and tests; the SCREEN must go through [`Self::get`].
    #[must_use]
    pub fn resolve(&self, key: &str) -> String {
        match self.rows.get(key) {
            Some(text) => text.clone(),
            None => format!("<{key}?>"),
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

/// ≙ `sub_492000` with one argument: substitute the first `%s` of a `str_res` template.
///
/// Not a printf: the shipped templates this port resolves carry `%s` and nothing else, and a real
/// formatter would be a subsystem with no second caller. A template with no `%s` comes back
/// unchanged, exactly as `vsprintf` would leave it.
#[must_use]
pub fn format1(template: &str, first: &str) -> String {
    template.replacen("%s", first, 1)
}

/// ≙ `sub_492000` with two arguments — `gf_key_used` is `%s: использовали: %s`.
#[must_use]
pub fn format2(template: &str, first: &str, second: &str) -> String {
    format1(&format1(template, first), second)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> StringTable {
        let text = "sys_name\tcontents\tdescription\r\nopen_fail\t%s: shut!\t-\r\n\tstray\t-\r\n";
        let bytes: Vec<u8> = text.bytes().collect();
        StringTable::parse("str_res.txt", &bytes).expect("parse")
    }

    #[test]
    fn a_missing_key_resolves_to_the_empty_string_the_way_sub_5230e0_does() {
        let table = table();
        assert_eq!(table.get("open_fail"), "%s: shut!");
        // `byte_6820FC` is a zero byte: the original prints NOTHING for an unknown key.
        assert_eq!(table.get("no_such_key"), "");
        // ...while the diagnostic form says which key it was.
        assert_eq!(table.resolve("no_such_key"), "<no_such_key?>");
        // A row with no `sys_name` is not a row.
        assert_eq!(table.len(), 1);
    }

    #[test]
    fn the_formatter_fills_the_slots_left_to_right_and_leaves_the_rest_alone() {
        assert_eq!(format1("%s: shut!", "Loris"), "Loris: shut!");
        assert_eq!(
            format2("%s used: %s", "Loris", "picklock"),
            "Loris used: picklock"
        );
        // No slot, no change -- `vsprintf` would copy the template verbatim too.
        assert_eq!(format1("plain", "Loris"), "plain");
        // One slot, two arguments: the second has nowhere to go, and nothing is appended.
        assert_eq!(format2("%s only", "a", "b"), "a only");
    }
}
