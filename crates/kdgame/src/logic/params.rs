//! The `key(value)` parameter strings carried by `.mllev` object properties — `storage=`,
//! `database=` and friends.
//!
//! These look like the item scripts in [`super::things`], but they are read by a completely
//! different, much cruder mechanism, and reproducing that crudeness matters:
//!
//! * `sub_491DD0` first strips EVERY whitespace character from the string.
//! * `sub_40ECD0(text, key)` (numbers) does `text.find(key)`; on no match it returns **0**, not an
//!   error. On a match it takes the substring from `pos + key.len() + 1` — i.e. straight past the
//!   `(` it assumes is there — and reads an integer off it with `operator>>`.
//! * `sub_40EDC0(text, key)` (strings) does the same `find`, returning **""** on no match, and
//!   otherwise takes everything up to the next `)`.
//!
//! So there is no syntax to violate: order does not matter, the commas are decoration, a missing
//! key silently reads as `0`/`""`, and a key is matched anywhere in the string rather than only at
//! a call boundary. That is why the shipped typos (`storagg`, `wisdog(100), itemg(money500)`) do
//! not "half-work": their whole property is never looked at, or the keys inside it never match.
//!
//! Readers of the two shipped uses:
//!
//! | property   | keys read (`sub_42ADC0` / `sub_42A790`)            |
//! |------------|----------------------------------------------------|
//! | `storage`  | `experience`, `wisdom`, `respawn`, `items`, `weight`|
//! | `database` | `experience`, `wisdom`, `items`                     |
//!
//! `respawn` is read by the engine but appears in no shipped map.

/// A whitespace-stripped parameter string, queried the way the original queries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Params {
    text: String,
}

impl Params {
    /// Strip all whitespace, as `sub_491DD0` does before any lookup.
    #[must_use]
    pub fn new(raw: &str) -> Self {
        Params {
            text: raw.chars().filter(|c| !c.is_whitespace()).collect(),
        }
    }

    /// Integer parameter; `0` when the key is absent or the value is not a number — exactly what
    /// `sub_40ECD0` returns.
    #[must_use]
    pub fn number(&self, key: &str) -> i32 {
        let Some(position) = self.text.find(key) else {
            return 0;
        };
        let after = position + key.len() + 1; // skip the '(' the original skips blindly
        let Some(rest) = self.text.get(after..) else {
            return 0;
        };
        let digits: String = rest
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '-')
            .collect();
        digits.parse().unwrap_or(0)
    }

    /// String parameter: everything from just after the key's `(` up to the next `)`, or `""`.
    #[must_use]
    pub fn string(&self, key: &str) -> &str {
        let Some(position) = self.text.find(key) else {
            return "";
        };
        let after = position + key.len() + 1;
        let Some(rest) = self.text.get(after..) else {
            return "";
        };
        match rest.find(')') {
            Some(end) => &rest[..end],
            None => rest,
        }
    }

    /// Whether the key appears at all — `number` cannot distinguish "absent" from `0`.
    #[must_use]
    pub fn has(&self, key: &str) -> bool {
        self.text.contains(key)
    }
}

/// A container's `storage=` property.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageSpec {
    /// `items(<item_sets name>)` — the set whose contents fill the container.
    pub items: String,
    /// `weight(N)` — carrying capacity.
    pub weight: i32,
    /// `wisdom(N)` — the skill needed to open it; `0` means no check.
    pub wisdom: i32,
    /// `experience(N)` — awarded for opening it.
    pub experience: i32,
    /// `respawn(N)` — read by the engine, absent from every shipped map.
    pub respawn: i32,
}

impl StorageSpec {
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        let params = Params::new(raw);
        StorageSpec {
            items: params.string("items").to_owned(),
            weight: params.number("weight"),
            wisdom: params.number("wisdom"),
            experience: params.number("experience"),
            respawn: params.number("respawn"),
        }
    }
}

/// A terminal's `database=` property: the same shape minus weight and respawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatabaseSpec {
    /// `items(<item_sets name>)` — the set of `info(...)` records the terminal holds.
    pub items: String,
    pub wisdom: i32,
    pub experience: i32,
}

impl DatabaseSpec {
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        let params = Params::new(raw);
        DatabaseSpec {
            items: params.string("items").to_owned(),
            wisdom: params.number("wisdom"),
            experience: params.number("experience"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_shipped_container() {
        let storage = StorageSpec::parse("items(army_box_2),weight(90)");
        assert_eq!(storage.items, "army_box_2");
        assert_eq!(storage.weight, 90);
        // Absent keys read as 0, not as an error — this is the original's behaviour, not a default
        // this port invented.
        assert_eq!(storage.wisdom, 0);
        assert_eq!(storage.experience, 0);
    }

    #[test]
    fn whitespace_anywhere_is_irrelevant() {
        let storage =
            StorageSpec::parse("wisdom(20), items(penta2_normal), weight(100), experience(100)");
        assert_eq!(storage.items, "penta2_normal");
        assert_eq!(
            (storage.wisdom, storage.weight, storage.experience),
            (20, 100, 100)
        );
    }

    #[test]
    fn order_does_not_matter_because_lookup_is_a_substring_search() {
        let a = StorageSpec::parse("items(x),weight(5)");
        let b = StorageSpec::parse("weight(5),items(x)");
        assert_eq!(a, b);
    }

    #[test]
    fn a_shipped_typo_yields_nothing_rather_than_half_a_container() {
        // `storagg` on two maps writes `wisdog(100), itemg(money500),weighg(30), experiencg(360)`.
        // Even if a caller fed it here, not one key matches.
        let storage =
            StorageSpec::parse("wisdog(100), itemg(money500),weighg(30), experiencg(360)");
        assert_eq!(storage.items, "");
        assert_eq!(
            (storage.weight, storage.wisdom, storage.experience),
            (0, 0, 0)
        );
    }

    #[test]
    fn a_database_reads_its_own_three_keys() {
        let database = DatabaseSpec::parse("wisdom(50), items(database_03), experience(50)");
        assert_eq!(database.items, "database_03");
        assert_eq!((database.wisdom, database.experience), (50, 50));
    }

    #[test]
    fn has_distinguishes_an_absent_key_from_a_zero_one() {
        let params = Params::new("weight(0)");
        assert_eq!(params.number("weight"), 0);
        assert!(params.has("weight"));
        assert!(!params.has("wisdom"));
    }

    #[test]
    fn an_unterminated_value_runs_to_the_end_like_the_original_substring() {
        assert_eq!(Params::new("items(x").string("items"), "x");
    }
}
