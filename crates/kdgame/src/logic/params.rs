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
    ///
    /// The number itself is read by [`extract_int`], which is `operator>>` and not a scan for
    /// "digit-ish characters" — see that function's doc for why the difference is visible.
    #[must_use]
    pub fn number(&self, key: &str) -> i32 {
        let Some(position) = self.text.find(key) else {
            return 0;
        };
        let after = position + key.len() + 1; // skip the '(' the original skips blindly
        let Some(rest) = self.text.get(after..) else {
            return 0;
        };
        extract_int(rest)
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

/// The integer `sub_40ECD0` reads off the tail of a parameter string: `_STL::basic_istringstream`
/// plus one `operator>>` into an `int`.
///
/// **Доказано дизассемблером** (`0x0040ECD0..0x0040EDBC`, read instruction by instruction):
/// `find(key)` (`0x0040ED09`), `-1` → return `0` (`0x0040ED11 cmp ebx,-1` / `0x0040ED16 xor eax,eax`),
/// `substr(pos + key.size() + 1)` (`0x0040ED27 inc eax` / `0x0040ED28 add eax,ebx` /
/// `0x0040ED34 call substr`), then a stream built over that substring (`0x0040ED4C`) and exactly one
/// `operator>>(int&)` (`0x0040ED80 call [0x68195C]`, the same integer-extraction thunk `sub_5401D0`
/// uses to read every numeric column of `weapons.txt`). The extracted value is picked back up at
/// `0x0040ED86 mov esi,[ebp-0xE8]` and returned.
///
/// ⇒ the grammar is `operator>>`'s and nothing else: **at most one leading sign, then digits, and
/// the read STOPS at the first character that is not a digit.** It is not an error to stop early,
/// and the stream is thrown away immediately afterwards, so the trailing text is simply never seen.
///
/// This matters on real input rather than in theory. The first version of this reader collected
/// every character that was a digit *or* a `-`, anywhere, and handed the lot to `parse()`:
/// `"50-60"` then produced `0` (the whole collected string `"50-60"` is not an integer) where the
/// original produces `50`. A range written into a parameter therefore read as "absent" instead of
/// as its lower bound.
///
/// # The one thing that is NOT reproduced
///
/// On a FAILED extraction the original leaves `[ebp-0xE8]` exactly as it was — the frame slot is
/// never initialised before the call (there is no store to it anywhere in the function), so a
/// `key(x)` reads back whatever that stack word happened to hold. This returns `0` instead, which
/// is what the port has always returned and is the only value that is stable across runs. **Вывод:**
/// no shipped property reaches that path (every `(` in the two readers' keys is followed by a
/// number or by an item-set name that `string()` reads, not `number()`), so the divergence is
/// unobservable on the shipped corpus, but it is a divergence and not a recovered behaviour.
#[must_use]
pub fn extract_int(text: &str) -> i32 {
    let bytes = text.as_bytes();
    // `skipws` is on by default, but `Params::new` has already stripped every whitespace character
    // (`sub_491DD0`), so there is nothing for it to skip.
    let sign_len = usize::from(matches!(bytes.first(), Some(b'-' | b'+')));
    let end = bytes[sign_len..]
        .iter()
        .position(|byte| !byte.is_ascii_digit())
        .map_or(bytes.len(), |offset| sign_len + offset);
    if end == sign_len {
        // No digits at all: the extraction fails and writes nothing. See the doc's last section.
        return 0;
    }
    // `parse` accepts the same `[+-]?digits` this just delimited, so the only way it can fail is
    // an out-of-range magnitude -- a case no shipped property comes near, and one whose original
    // behaviour (C++98 `num_get` on overflow) this port has not measured.
    text[..end].parse().unwrap_or(0)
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

    /// The bug this reader was rewritten for: `operator>>` stops at the FIRST non-digit, so a range
    /// reads as its lower bound. The old reader collected `-` from anywhere and handed `"50-60"` to
    /// `parse`, which fails, which read as `0`.
    ///
    /// Both sides are pinned: the value the original produces, and the value the rejected
    /// implementation produced.
    #[test]
    fn a_range_reads_as_its_lower_bound_because_extraction_stops_at_the_dash() {
        assert_eq!(Params::new("weight(50-60)").number("weight"), 50);
        assert_ne!(
            Params::new("weight(50-60)").number("weight"),
            0,
            "the rejected reading: `-` swallowed mid-number, parse fails, key reads as absent"
        );
        assert_ne!(
            Params::new("weight(50-60)").number("weight"),
            -10,
            "and it is not arithmetic on the range either"
        );
        assert_eq!(extract_int("50-60"), 50);
    }

    /// `operator>>`'s grammar, both sides of every boundary it has: a sign is optional and at most
    /// one; digits run until they stop; a stream with no digits at all extracts nothing.
    #[test]
    fn extraction_takes_one_optional_sign_then_digits_and_stops() {
        assert_eq!(extract_int("42"), 42);
        assert_eq!(extract_int("-42"), -42);
        assert_eq!(extract_int("+42"), 42);
        // Stops at the first non-digit, whatever it is.
        assert_eq!(extract_int("42)"), 42);
        assert_eq!(extract_int("42abc"), 42);
        assert_eq!(extract_int("7,items(x)"), 7);
        // A sign in the MIDDLE is a stop, not part of the number.
        assert_eq!(extract_int("1-2"), 1);
        assert_eq!(extract_int("1+2"), 1);
        // A second sign is not a digit, so it stops the read before any digit is seen.
        assert_eq!(extract_int("--5"), 0);
        assert_eq!(extract_int("+-5"), 0);
        // Nothing extractable at all.
        assert_eq!(extract_int(""), 0);
        assert_eq!(extract_int("-"), 0);
        assert_eq!(extract_int("+"), 0);
        assert_eq!(extract_int(")"), 0);
        assert_eq!(extract_int("abc"), 0);
        // Leading zeros are digits like any other; base is decimal, so `010` is ten.
        assert_eq!(extract_int("010"), 10);
        assert_ne!(extract_int("010"), 8, "decimal, not octal");
    }

    /// A negative value survives the whole `Params` path, not just [`extract_int`] — the `-` at the
    /// front is the one place the old reader happened to be right, and a rewrite must not lose it.
    #[test]
    fn a_negative_parameter_still_reads_negative() {
        assert_eq!(Params::new("weight(-30)").number("weight"), -30);
        assert_eq!(Params::new("weight( -30 )").number("weight"), -30);
    }
}
