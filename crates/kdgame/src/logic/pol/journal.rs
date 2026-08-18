//! The quest log — what `addrec(...)` and `eraserec(...)` write, and where the `journal` tab reads.
//!
//! Recon: `docs/audit/m8/recon-journal.md` (the whole report is about this module; §2.1 the
//! storage, §2.2 the key index, §4.1 the record layout, §4.5 the dispatcher). The `journal` tab of
//! `JournalScreen` is **not** a diary the player writes: it is a two-level quest log —
//! theme → entries — filled by the campaign scripts and by nothing else in shipped data.
//!
//! # Two objects, not one
//!
//! | original | here | what it is |
//! |---|---|---|
//! | `AIUtilsDetail::DiaryManagerImp`, singleton `0x70FC04` (`sub_52B890`) | [`Diary`] | the records themselves: a circular doubly-linked list of 32-byte nodes, each holding a 24-byte record `{int id, int parent, STL::string text, int flag}` |
//! | the hash map `dword_711340` (`sub_5CBC90`) | the key index inside [`QuestLog`] | `quest key → {theme_id, entry_id}`, so that `eraserec(key)` can find what `addrec(key, …)` made |
//!
//! [`QuestLog`] owns both, because neither of the two writers (`sub_5CB7C0`, `sub_5CBCA0`) can do
//! its job with only one of them, and a port that let them drift apart would lose records the
//! script can no longer name.
//!
//! # `parent == 0` is the whole data model
//!
//! `[ДИЗ]` `sub_5CB7C0` builds two records on the stack and pushes each through slot 2 (`Add`):
//!
//! ```text
//! 0x005cb809  mov  dword ptr [ebp - 0x24], eax   ; record.parent = 0        <- the THEME
//! 0x005cb812  mov  dword ptr [ebp - 0x14], 1     ; record.flag   = 1
//! 0x005cb82d  call dword ptr [edx + 8]           ; Add -> eax = theme_id
//! 0x005cb83f  mov  dword ptr [ebp - 0x68], esi   ; record.parent = theme_id <- the ENTRY
//! 0x005cb858  ...                                ; record.flag   = 1
//! 0x005cb860  call dword ptr [edx + 8]           ; Add -> eax = entry_id
//! 0x005cb870  mov  dword ptr [ebp - 0x8c], esi   ; into the key node: theme_id
//! 0x005cb876  mov  dword ptr [ebp - 0x88], eax   ; into the key node: entry_id
//! ```
//!
//! So one `addrec` makes exactly TWO records: a parent-less one carrying the header text and a
//! child of it carrying the entry text. That is what the `theme_number` / `entry_number` widgets of
//! `JournalSheet.txt` count.
//!
//! # The two behaviours a reader will otherwise get wrong
//!
//! * **A repeated key does nothing at all.** `[ДИЗ]` `0x5cb7f2 call 0x5cb3b0` / `0x5cb7f9 jne
//!   0x5cb9a4` — the key is looked up FIRST, and a hit jumps past both `Add`s and past the map
//!   insert. Not "update the text", not "add a second entry under the same theme": nothing. In
//!   shipped data `_syndicate.act` and `__sys.act` lean on it, re-issuing the same `addrec` from
//!   several triggers.
//! * **`eraserec` deletes the THEME, not one line.** `[ДИЗ]` `0x5cbcbf`/`0x5cbcce` remove
//!   `entry_id` and then `theme_id`, and `Remove(theme_id)` (`sub_529770`, second loop at
//!   `0x529811 cmp dword ptr [esi + 0xc], edi`) also drops every record whose `parent` is that
//!   theme. With one entry per theme the difference is invisible; it stops being invisible the
//!   moment anything adds a second entry to a theme.
//!
//! # What this module does NOT do, on purpose
//!
//! * **It does not resolve locale keys.** `[ДИЗ]` `sub_630A00` — `PoL::JournalAct`'s add path —
//!   calls `sub_6300E0` twice (`0x630a31`, `0x630a47`), each of which is
//!   `sub_5C6100()` → `sub_5C5A20(out, key)`, and only then pushes `key`, `header_text`,
//!   `entry_text` into `sub_5CB7C0` (`0x630a4f`–`0x630a60`). The text stored here is therefore
//!   already resolved, exactly as in the original, and the resolution belongs to the act.
//!   [`super::super::locale::Locale::string`] is that lookup (`sub_5C5A20`), miss message and all.
//! * **It does not draw anything.** `JournalScreen` / `JF_DiarySheet` are a separate block.
//! * **It does not serialize.** `sub_52D560` (slot 3) writes `last_id`, a count, then
//!   `{id, parent, string, flag}` per record; the port has no save file to write it into yet.
//! * **It does not signal.** `Add` ends in `sub_50F660(&dword_70FB88, …)` + `sub_57CBF0()` — a
//!   "the diary changed" notification whose subscribers were not read. Nothing in the port listens
//!   for it, and inventing a listener is how a feature gets silently disabled.

use std::collections::BTreeMap;

/// The `parent` value that makes a record a theme. `[ДИЗ]` `0x5cb809`: the theme's `parent` field
/// is written from `eax`, which the preceding `test eax, eax` / `jne` proved to be zero.
pub const THEME_PARENT: i32 = 0;

/// The `flag` every script-written record carries. `[ДИЗ]` `0x5cb812` and `0x5cb848` both
/// `mov dword ptr [...], 1`.
///
/// ⚠️ What the field MEANS is not established (recon §6.4): the scripts always write `1`, it is
/// serialized, and the eight readers of the diary singleton were not read. The hypothesis in the
/// report — "unread", feeding the `journal_update` indicator — is a hypothesis and is not acted on
/// here.
pub const SCRIPT_FLAG: i32 = 1;

/// One diary record — the 24 bytes at `node + 8`.
///
/// Layout `[ДИЗ]` (§4.1 of the report): `+0` `id`, `+4` `parent`, `+8` `STL::string text`,
/// `+20` `flag`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// Assigned by [`Diary::add`], never by the caller — see that method.
    pub id: i32,
    /// `0` for a theme, otherwise the [`Record::id`] of the theme this entry hangs under.
    pub parent: i32,
    /// The text as the player reads it: already resolved through the locale by the caller.
    pub text: String,
    /// See [`SCRIPT_FLAG`].
    pub flag: i32,
}

impl Record {
    /// Is this a theme (a top-level line of the `journal` tab) rather than an entry under one?
    #[must_use]
    pub fn is_theme(&self) -> bool {
        self.parent == THEME_PARENT
    }
}

/// ≙ `AIUtilsDetail::DiaryManagerImp`, the lazy singleton at `0x70FC04` (`sub_52B890`).
///
/// The original is a circular doubly-linked list with a sentinel head; a `Vec` in list order is the
/// same thing observable from outside, because the only order the original offers is the one its
/// iterator (slot 4, `sub_529260`) walks, and that is insertion order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diary {
    /// ≙ the counter at `this + 4`. Never reset by [`Diary::remove`] — see there.
    last_id: i32,
    records: Vec<Record>,
}

impl Diary {
    /// An empty diary — the state `sub_52B890` leaves after allocating the sentinel head.
    #[must_use]
    pub fn new() -> Diary {
        Diary::default()
    }

    /// ≙ slot 2, `sub_52C780` (`0x52C780`): append a record, hand back the id it was given.
    ///
    /// ⚠️ **The caller's `id` is ignored.** `[ДИЗ]`:
    ///
    /// ```text
    /// 0x0052c7c5  mov  ecx, dword ptr [ebx + 4]   ; last_id
    /// 0x0052c7cb  inc  ecx
    /// 0x0052c7cc  mov  dword ptr [ebx + 4], ecx   ; ++last_id
    /// 0x0052c7cf  mov  eax, dword ptr [eax + 4]   ; head->prev = the node just linked in
    /// 0x0052c7d2  mov  dword ptr [eax + 8], ecx   ; node->record.id = last_id
    /// ```
    ///
    /// which is why the two records `sub_5CB7C0` builds both set `record.id = 0` on the stack and
    /// still come back with real ids. Ids therefore start at **1**, and `0` is free to mean both
    /// "this is a theme" ([`THEME_PARENT`]) and "clear everything" ([`Diary::remove`]).
    ///
    /// The node goes in **before the sentinel head**, i.e. at the tail (`0x52c7b8`–`0x52c7c2`).
    pub fn add(&mut self, parent: i32, text: impl Into<String>, flag: i32) -> i32 {
        self.last_id += 1;
        self.records.push(Record {
            id: self.last_id,
            parent,
            text: text.into(),
            flag,
        });
        self.last_id
    }

    /// ≙ slot 0, `sub_52B180` (`0x52B180`): the record with this id, or nothing.
    #[must_use]
    pub fn find(&self, id: i32) -> Option<&Record> {
        self.records.iter().find(|record| record.id == id)
    }

    /// ≙ slot 1, `sub_529770` (`0x529770`): drop one record **and everything hanging under it**.
    ///
    /// Three behaviours, all `[ДИЗ]`:
    ///
    /// * `id == 0` clears the whole list (`0x5297bb test edx, edx` / `0x5297c2 call 0x530ed0`) —
    ///   and leaves `last_id` alone, so ids keep climbing across a clear;
    /// * otherwise the first record with that id is unlinked (`0x5297d2 cmp dword ptr [esi + 8],
    ///   edx`), and a record that is not there is not an error — the scan simply ends at the head
    ///   (`0x5297e1 je 0x529843`);
    /// * **only then**, and only if something was removed, every record whose `parent` equals the
    ///   removed id goes too (`0x529811 cmp dword ptr [esi + 0xc], edi`, where `edi` was saved from
    ///   the removed node's own id field).
    pub fn remove(&mut self, id: i32) {
        if id == 0 {
            self.records.clear();
            return;
        }
        let Some(index) = self.records.iter().position(|record| record.id == id) else {
            return;
        };
        self.records.remove(index);
        self.records.retain(|record| record.parent != id);
    }

    /// Every record, in the order the original's iterator (slot 4, `sub_529260`) walks them.
    #[must_use]
    pub fn records(&self) -> &[Record] {
        &self.records
    }

    /// The themes alone — the top level of the `journal` tab.
    pub fn themes(&self) -> impl Iterator<Item = &Record> {
        self.records.iter().filter(|record| record.is_theme())
    }

    /// The entries under one theme, in insertion order.
    pub fn entries_of(&self, theme: i32) -> impl Iterator<Item = &Record> {
        self.records
            .iter()
            .filter(move |record| record.parent == theme)
    }

    /// How many records the diary holds, themes and entries together.
    #[must_use]
    pub fn len(&self) -> usize {
        self.records.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// ≙ `this + 4`: the last id handed out. Part of the save format (`sub_52D560`).
    #[must_use]
    pub fn last_id(&self) -> i32 {
        self.last_id
    }
}

/// What one quest key owns in the diary. ≙ the hash node's `+0x10` / `+0x14`
/// (`[ДИЗ]` `0x5cbcbf` pushes `[esi + 0x14]`, `0x5cbcce` pushes `[esi + 0x10]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestEntry {
    /// The theme record `addrec` made out of `header`.
    pub theme_id: i32,
    /// The entry record `addrec` made out of `entry`, whose `parent` is [`Self::theme_id`].
    pub entry_id: i32,
}

/// The diary plus the `quest key → {theme_id, entry_id}` index the script writes through.
///
/// ≙ the pair `AIUtilsDetail::DiaryManagerImp` (`0x70FC04`) + the hash map `dword_711340`
/// (`sub_5CBC90`, ctor `sub_5CB4F0`, table built by `sub_5CD360(100, …)`).
///
/// The index is a [`BTreeMap`] rather than a 100-bucket hash table on the report's own reading
/// (§4.4): the buckets are not observable from outside — the map is only ever asked about one key
/// at a time — and the bucket count is not even settled, since STLport rounds the requested 100 up
/// to a prime. What IS reproduced is the comparison: `[ДИЗ]` `sub_5CB3B0` compares the sizes
/// (`0x5cb415 cmp edi, eax`) and then the bytes (`0x5cb437 call [0x681a24]`, `memcmp`), so lookup
/// is **case-sensitive**, unlike name resolution in [`super::registry`]. Every quest key in shipped
/// data is lower-case ASCII, so nothing in the campaign can tell the two apart.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestLog {
    diary: Diary,
    keys: BTreeMap<String, QuestEntry>,
}

impl QuestLog {
    /// An empty log.
    #[must_use]
    pub fn new() -> QuestLog {
        QuestLog::default()
    }

    /// ≙ `sub_5CB7C0` (`0x5CB7C0`) — the `addrec(key, header, entry)` of the script language.
    ///
    /// `header_text` and `entry_text` are TEXT, not locale keys: `PoL::JournalAct` resolves them
    /// before it gets here (see the module doc). A key that is already in the index makes this a
    /// **no-op** — no records, no index write, and the text of the existing pair is left as it was.
    ///
    /// Returns the ids the two new records got, or `None` for the duplicate case, which is a
    /// convenience of this port: the original returns nothing and the ids are only ever read back
    /// out of the index.
    pub fn add_rec(
        &mut self,
        key: &str,
        header_text: impl Into<String>,
        entry_text: impl Into<String>,
    ) -> Option<QuestEntry> {
        if self.keys.contains_key(key) {
            return None;
        }
        let theme_id = self.diary.add(THEME_PARENT, header_text, SCRIPT_FLAG);
        let entry_id = self.diary.add(theme_id, entry_text, SCRIPT_FLAG);
        let entry = QuestEntry { theme_id, entry_id };
        self.keys.insert(key.to_owned(), entry);
        Some(entry)
    }

    /// ≙ `sub_5CBCA0` (`0x5CBCA0`) — `eraserec(key)`.
    ///
    /// `[ДИЗ]`, in this order and no other: look the key up (`0x5cbcad`), and on a miss do nothing
    /// whatsoever (`0x5cbcb6 je 0x5cbce7` — no diagnostic, no throw); on a hit `Remove(entry_id)`
    /// (`0x5cbcbf`), then `Remove(theme_id)` (`0x5cbcce`), then unlink the key
    /// (`0x5cbce2 call 0x5cbac0`).
    ///
    /// Because `Remove(theme_id)` also drops the theme's children, this erases the theme WHOLE —
    /// see the module doc. Returns whether the key was there, which the original does not.
    pub fn erase_rec(&mut self, key: &str) -> bool {
        let Some(entry) = self.keys.remove(key) else {
            return false;
        };
        self.diary.remove(entry.entry_id);
        self.diary.remove(entry.theme_id);
        true
    }

    /// ≙ `sub_5CBCF0` (`0x5CBCF0`): run [`QuestLog::erase_rec`] over every key.
    ///
    /// Note what this is NOT: `Diary::remove(0)`. Clearing the log key by key is what the original
    /// does, and it leaves `last_id` climbing exactly as a run of `eraserec` would.
    pub fn clear(&mut self) {
        let keys: Vec<String> = self.keys.keys().cloned().collect();
        for key in keys {
            self.erase_rec(&key);
        }
    }

    /// ≙ `sub_5CB3B0` on this map: what a key owns, if anything.
    #[must_use]
    pub fn find(&self, key: &str) -> Option<QuestEntry> {
        self.keys.get(key).copied()
    }

    /// Is this quest key in the log? The predicate `addrec` asks before it does anything.
    #[must_use]
    pub fn contains(&self, key: &str) -> bool {
        self.keys.contains_key(key)
    }

    /// Every key currently in the log, sorted.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.keys.keys().map(String::as_str)
    }

    /// The records, for the sheet that will draw them.
    #[must_use]
    pub fn diary(&self) -> &Diary {
        &self.diary
    }

    /// How many quest keys are in the log. Half the record count, while every theme holds one
    /// entry — which is all shipped data does.
    #[must_use]
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }
}

/// ≙ `sub_5CB3B0`'s hash loop (`0x5CB3B0`) — the hash BOTH this index and the locale tables use.
///
/// `[ДИЗ]` `0x5cb3d8`–`0x5cb3e4`, over `size()` bytes of the string:
///
/// ```text
/// 0x005cb3d0  xor  edx, edx                      ; i    = 0
/// 0x005cb3d2  ...                                ; edi  = 0 (0x5cb3bd xor edi, edi)
/// 0x005cb3d8  movsx ecx, byte ptr [edx + ebx]    ; c    = (signed char)s[i]
/// 0x005cb3dc  lea  edi, [edi + edi*4]            ; h   *= 5
/// 0x005cb3e0  add  edi, ecx                      ; h   += c
/// 0x005cb3e4  jb   0x5cb3d8
/// ```
///
/// Two details the report left open and this settles:
///
/// * the byte is read with **`movsx`**, so a CP1251 byte ≥ `0x80` contributes a NEGATIVE value —
///   the recon's `[КОРПУС]` reading (`*(char *)`) was right and is now disassembled;
/// * the result is used as **unsigned** — `0x5cb3f8 div ecx` divides by the bucket count, and
///   `div` is the unsigned instruction — hence the `u32` here.
///
/// Takes bytes, not a `&str`, because the original hashes the string's bytes and those are CP1251.
/// Every quest key and every locale key in shipped data is ASCII, where the two coincide.
///
/// Nothing in this port needs the value: the index above is a [`BTreeMap`] and the bucket count is
/// not established. It is written down because it is a named function of the original that two
/// subsystems share, and because a future save-format or bucket-order question will start here.
#[must_use]
pub fn key_hash(key: &[u8]) -> u32 {
    let mut hash: i32 = 0;
    for &byte in key {
        hash = hash.wrapping_mul(5).wrapping_add(i32::from(byte as i8));
    }
    #[allow(clippy::cast_sign_loss)]
    let hash = hash as u32;
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_addrec_makes_a_theme_and_one_entry_under_it() {
        let mut log = QuestLog::new();
        let made = log
            .add_rec("ann_execution", "Казнь", "Энн просит...")
            .expect("new");

        assert_eq!(
            made,
            QuestEntry {
                theme_id: 1,
                entry_id: 2
            }
        );
        assert_eq!(log.diary().len(), 2);

        let theme = log.diary().find(1).expect("theme");
        assert!(theme.is_theme(), "the header record is the theme");
        assert_eq!(theme.text, "Казнь");
        assert_eq!(theme.flag, SCRIPT_FLAG);

        let entry = log.diary().find(2).expect("entry");
        assert_eq!(entry.parent, 1, "the entry hangs under the theme");
        assert_eq!(entry.text, "Энн просит...");
    }

    #[test]
    fn ids_start_at_one_because_zero_is_taken() {
        // `Add` hands out `++last_id`, so nothing ever gets id 0 -- which is what lets 0 mean both
        // "theme" and "clear the list".
        let mut diary = Diary::new();
        assert_eq!(diary.add(THEME_PARENT, "a", SCRIPT_FLAG), 1);
        assert_eq!(diary.add(1, "b", SCRIPT_FLAG), 2);
        assert_eq!(diary.last_id(), 2);
    }

    #[test]
    fn removing_a_theme_takes_its_entries_with_it() {
        let mut diary = Diary::new();
        let theme = diary.add(THEME_PARENT, "header", SCRIPT_FLAG);
        diary.add(theme, "one", SCRIPT_FLAG);
        diary.add(theme, "two", SCRIPT_FLAG);
        let other = diary.add(THEME_PARENT, "other", SCRIPT_FLAG);

        diary.remove(theme);

        assert_eq!(diary.len(), 1, "only the untouched theme is left");
        assert_eq!(diary.find(other).expect("kept").text, "other");
    }

    #[test]
    fn removing_zero_clears_the_list_but_not_the_counter() {
        let mut diary = Diary::new();
        diary.add(THEME_PARENT, "a", SCRIPT_FLAG);
        diary.add(THEME_PARENT, "b", SCRIPT_FLAG);

        diary.remove(0);

        assert!(diary.is_empty());
        assert_eq!(
            diary.last_id(),
            2,
            "`sub_530ED0` clears nodes, not `this+4`"
        );
        assert_eq!(diary.add(THEME_PARENT, "c", SCRIPT_FLAG), 3);
    }

    #[test]
    fn removing_an_id_that_is_not_there_is_not_an_error() {
        let mut diary = Diary::new();
        diary.add(THEME_PARENT, "a", SCRIPT_FLAG);
        diary.remove(77);
        assert_eq!(diary.len(), 1);
    }

    #[test]
    fn the_key_lookup_is_case_sensitive() {
        // `sub_5CB3B0` compares size then `memcmp`; there is no `tolower` anywhere on this path.
        let mut log = QuestLog::new();
        log.add_rec("aqua_choose", "h", "e");
        assert!(log.contains("aqua_choose"));
        assert!(!log.contains("Aqua_Choose"));
    }

    #[test]
    fn the_hash_is_five_times_the_running_value_plus_a_signed_byte() {
        // Hand-computed from the instruction sequence; the recon report carries no golden values.
        assert_eq!(key_hash(b""), 0);
        assert_eq!(key_hash(b"a"), 97);
        assert_eq!(key_hash(b"ab"), 5 * 97 + 98);
        assert_eq!(key_hash(b"abc"), 5 * (5 * 97 + 98) + 99);
        // `movsx`: 0xC0 is -64, not 192. This is the half the report could not confirm.
        assert_eq!(key_hash(&[0xC0]), (-64i32) as u32);
        assert_eq!(key_hash(&[0x61, 0xC0]), (5 * 97 - 64) as u32);
    }

    #[test]
    fn the_hash_wraps_instead_of_overflowing() {
        // 32-bit `lea`/`add` wrap; a key long enough to overflow is legal input.
        let long = vec![b'z'; 64];
        let _ = key_hash(&long);
    }
}
