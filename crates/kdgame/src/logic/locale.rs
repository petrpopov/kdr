//! `Scripts/pol/locale.txt` — every spoken line of the campaign, keyed by phrase id.
//!
//! Where [`super::locale2`] overlays the `Scripts/Logic/` tables, this file is a flat dictionary
//! with no dots in its keys, and its value is a PAIR: the text to show and the `.wav` to play.
//! Its consumer is the script language — `PoL::SayAct` (`classes/PoL__SayAct.c:177`) calls
//! `sub_5CFA30(out, this + 24)` with the phrase id parsed out of `say(<кто>,<phrase_id>)` in
//! `Scripts/acts/*.act`. That is the whole reason the shipped `.act` files contain no Cyrillic at
//! all outside `//` comments (checked on all 53): the story text lives here, not in the scripts.
//!
//! Shipped shape, measured: 966 records = 1 header + 144 blank separators + **821 phrase keys**,
//! 582 of them with a `sound` cell and 239 without. The header names four columns but `sub_5C5A70`
//! asks for only three — `sys_id`, `text`, `sound` — and `description` is absent from every data
//! record anyway (Excel dropped the trailing empties).
//!
//! # `sub_5C5A70` (0x5C5A70), read off the decompilation and confirmed instruction by instruction
//!
//! * columns are fetched by NAME (`sub_5CC950`), iteration starts at record 1, so no header row;
//! * the KEY is lower-cased through `tolower` — as in [`super::locale2`], and every shipped key is
//!   already lower-case, so this only matters for hand-edited data;
//! * the SOUND path is lower-cased too, and then:
//!   `if (find(sound, "sounds/", 0) != 0) sound.insert(0, "sounds/")`.
//!   Note what that condition says: the prefix goes on unless `sounds/` is already at position 0.
//!   There is **no emptiness check**, so a phrase with no `sound` cell comes out as the bare string
//!   `"sounds/"` — reproduced here rather than tidied away, and pinned by a test. None of the 582
//!   shipped paths starts with `sounds/` (they are spelled `UNITS/Husky/cm_04.wav`,
//!   `quests2/gann/sm_01.wav`), so in practice the prefix is added every single time.
//!
//! # The one dictionary that shows the player its own misses
//!
//! `sub_5C5930` (0x5C5930) returns, when the key is not found,
//! `text = "No such phrase: " + key`, `sound = ""`. That is a real difference of behaviour, not a
//! debug build's leftover: [`super::str_res::StringTable::get`] and
//! [`super::locale2::Locale2::get`] both return a silent empty string, and this one puts its
//! diagnostic on the screen. [`Locale::say`] reproduces it, which is why it returns an owned
//! [`Phrase`] rather than a borrow.

use super::table::{Table, TableError};
use super::tables::LogicError;
use crate::shell::Assets;
use std::collections::BTreeMap;

/// Logical path, as `sub_5C5A70` spells it (`"scripts/pol/locale.txt"`).
pub const LOCALE_PATH: &str = "Scripts/pol/locale.txt";

/// The prefix `sub_5C5A70` forces onto every sound path.
pub const SOUND_PREFIX: &str = "sounds/";

const KEY_COLUMN: &str = "sys_id";
const TEXT_COLUMN: &str = "text";
const SOUND_COLUMN: &str = "sound";

/// One `say(...)` line: what is written and what is played.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Phrase {
    /// The line itself, verbatim from the `text` column — or the `No such phrase: …` diagnostic.
    pub text: String,
    /// Lower-cased `sounds/`-prefixed path. See the module doc: a phrase with no authored sound
    /// carries the bare prefix `"sounds/"`, exactly as the original leaves it. A MISS carries the
    /// empty string instead, which is how a caller tells the two apart.
    pub sound: String,
}

impl Phrase {
    /// Whether this phrase names a playable file, as opposed to the bare `"sounds/"` an unauthored
    /// cell produces or the empty string a miss produces.
    #[must_use]
    pub fn has_sound(&self) -> bool {
        self.sound.len() > SOUND_PREFIX.len()
    }
}

/// ≙ the `sub_5C6100` singleton's map: all 821 phrases, keyed lower-case.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Locale {
    rows: BTreeMap<String, Phrase>,
}

impl Locale {
    /// ≙ `sub_5C5A70` (0x5C5A70): read `Scripts/pol/locale.txt` into the phrase dictionary.
    ///
    /// # Errors
    /// Whatever [`Table::parse`] rejects.
    pub fn parse(name: &str, bytes: &[u8]) -> Result<Locale, TableError> {
        Ok(Locale::from_table(&Table::parse(name, bytes)?))
    }

    /// The same over an already-parsed table.
    #[must_use]
    pub fn from_table(table: &Table) -> Locale {
        let mut rows = BTreeMap::new();
        for row in table.rows() {
            let Some(key) = row.get(KEY_COLUMN).map(str::trim) else {
                continue;
            };
            if key.is_empty() {
                continue;
            }
            rows.insert(
                key.to_ascii_lowercase(),
                Phrase {
                    text: row.get(TEXT_COLUMN).unwrap_or_default().to_owned(),
                    sound: sound_path(row.get(SOUND_COLUMN).unwrap_or_default()),
                },
            );
        }
        Locale { rows }
    }

    /// Read the dictionary through the asset layer.
    ///
    /// # Errors
    /// [`LogicError::Read`] when the file is absent, [`LogicError::Parse`] when it is malformed.
    pub fn load(assets: &Assets) -> Result<Locale, LogicError> {
        let path = assets.asset(LOCALE_PATH);
        let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
        Ok(Locale::parse("locale.txt", &bytes)?)
    }

    /// ≙ `sub_5C5930` (0x5C5930) through `sub_5CFA30` (0x5CFA30, the only entry point the image
    /// has into this file): the phrase for a `say(...)` id.
    ///
    /// A miss is NOT silent — see the module doc. The player sees `No such phrase: <key>`.
    #[must_use]
    pub fn say(&self, key: &str) -> Phrase {
        let key = key.to_ascii_lowercase();
        match self.rows.get(&key) {
            Some(phrase) => phrase.clone(),
            None => Phrase {
                text: format!("No such phrase: {key}"),
                sound: String::new(),
            },
        }
    }

    /// ≙ `sub_5C5A20` (0x5C5A20): the TEXT alone, for the callers that have no use for a `.wav`.
    ///
    /// The same table and the same lookup as [`Locale::say`], but a different function of the
    /// original with a **different miss message**. `[ДИЗ]`:
    ///
    /// ```text
    /// 0x005c5a30  call 0x5cb3b0                  ; the shared hash find
    /// 0x005c5a37  jne  0x5c5a54                  ; hit  -> basic_string(node + 0x10) = the text
    /// 0x005c5a3d  push 0x6982f4                  ; miss -> "No such string: " (read out of the PE)
    /// 0x005c5a43  call 0x404920                  ;         concatenated with the key
    /// ```
    ///
    /// So a bad key in a journal entry reaches the player as `No such string: <key>`, where a bad
    /// key in a line of dialogue reaches him as `No such phrase: <key>` — two diagnostics, one
    /// table. This is the entry point `PoL::JournalAct` uses: `[ДИЗ]` `sub_630A00` calls
    /// `sub_6300E0` (`0x630a31`, `0x630a47`), which is `sub_5C6100()` → `sub_5C5A20`, once for the
    /// header key and once for the entry key, before handing both TEXTS to
    /// [`super::pol::journal::QuestLog::add_rec`].
    #[must_use]
    pub fn string(&self, key: &str) -> String {
        let key = key.to_ascii_lowercase();
        match self.rows.get(&key) {
            Some(phrase) => phrase.text.clone(),
            None => format!("No such string: {key}"),
        }
    }

    /// Borrowed lookup for callers that want to know whether the key exists at all.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Phrase> {
        self.rows.get(&key.to_ascii_lowercase())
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

/// ≙ the sound half of `sub_5C5A70`'s loop: lower-case, then force the `sounds/` prefix.
///
/// Reproduced literally, including the case the original plainly did not think about: an empty
/// cell yields the bare prefix, because `find("sounds/")` on an empty string is `npos`, which is
/// `!= 0`.
fn sound_path(raw: &str) -> String {
    let mut sound = raw.trim().to_lowercase();
    if !sound.starts_with(SOUND_PREFIX) {
        sound.insert_str(0, SOUND_PREFIX);
    }
    sound
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::table::encode_cp1251;

    fn locale(text: &str) -> Locale {
        Locale::parse("locale.txt", &encode_cp1251(text)).expect("parse")
    }

    #[test]
    fn a_phrase_is_text_plus_sound() {
        let locale = locale(
            "sys_id\ttext\tsound\tdescription\r\n\
             husky_talk\tКогда я о чем-то думаю\tUNITS/Husky/cm_04.wav\r\n",
        );
        let phrase = locale.say("husky_talk");
        assert_eq!(phrase.text, "Когда я о чем-то думаю");
        assert_eq!(phrase.sound, "sounds/units/husky/cm_04.wav");
        assert!(phrase.has_sound());
    }

    #[test]
    fn the_sound_path_is_lowercased_and_prefixed_but_never_prefixed_twice() {
        assert_eq!(
            sound_path("UNITS/Husky/cm_04.wav"),
            "sounds/units/husky/cm_04.wav"
        );
        assert_eq!(sound_path("Sounds/Q/a.wav"), "sounds/q/a.wav");
        // No emptiness check in `sub_5C5A70`: an unauthored cell really does come out as the bare
        // prefix. `has_sound` is how a caller tells that from a real path.
        assert_eq!(sound_path(""), "sounds/");
    }

    #[test]
    fn a_phrase_with_no_sound_column_carries_the_bare_prefix() {
        let locale = locale("sys_id\ttext\tsound\r\none_manual_entry\tТекст\r\n");
        let phrase = locale.say("one_manual_entry");
        assert_eq!(phrase.sound, "sounds/");
        assert!(!phrase.has_sound());
    }

    #[test]
    fn a_missing_phrase_prints_itself_on_the_screen() {
        // The one dictionary of the three that does NOT return a silent blank.
        let locale = locale("sys_id\ttext\tsound\r\na\tA\tq.wav\r\n");
        let miss = locale.say("bartolomiu_9_start");
        assert_eq!(miss.text, "No such phrase: bartolomiu_9_start");
        assert_eq!(miss.sound, "");
        assert!(!miss.has_sound());
        assert_eq!(locale.get("bartolomiu_9_start"), None);
    }

    #[test]
    fn the_key_is_lowercased_on_the_way_in_and_on_the_way_out() {
        let locale = locale("sys_id\ttext\tsound\r\nBartolomiu_Talk\tЭ-э-э\tq.wav\r\n");
        assert_eq!(locale.say("bartolomiu_talk").text, "Э-э-э");
        assert_eq!(locale.say("BARTOLOMIU_TALK").text, "Э-э-э");
    }

    #[test]
    fn a_multi_line_unquoted_phrase_keeps_its_sound() {
        // `bartolomiu_talk`'s shipped shape: five physical lines, one record. Before 2026-08-10
        // this reader saw five records, the first `"Э-э-э, "` with no `.wav` at all.
        let locale = locale("sys_id\ttext\tsound\r\ntalk\tЭ-э-э, \nвот\tq/rm_04.wav\r\n");
        assert_eq!(locale.len(), 1);
        let phrase = locale.say("talk");
        assert_eq!(phrase.text, "Э-э-э, \nвот");
        assert_eq!(phrase.sound, "sounds/q/rm_04.wav");
    }

    #[test]
    fn blank_separator_records_are_not_phrases() {
        // 144 of `locale.txt`'s 966 records are empty spacers.
        let locale = locale("sys_id\ttext\tsound\r\na\tA\tq.wav\r\n\t\t\r\nb\tB\tw.wav\r\n");
        assert_eq!(locale.len(), 2);
    }
}
