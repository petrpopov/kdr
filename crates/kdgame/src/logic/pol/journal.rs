//! The quest log — what `addrec(...)` and `eraserec(...)` write, and where the `journal` tab reads.
//!
//! Recon: `docs/audit/m8/recon-journal.md` (the whole report is about this module; §2.1 the
//! storage, §2.2 the key index, §4.1 the record layout, §4.5 the dispatcher). The `journal` tab of
//! `JournalScreen` is **not** a diary the player writes: it is a two-level quest log —
//! theme → entries — filled by the campaign scripts and by nothing else in shipped data.
//!
//! # Two objects behind one verb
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
//! A third object lives here too and is NOT part of that pair: [`NewsPool`]
//! (`AIUtilsDetail::NewsInfoPoolImp`, singleton `0x70FBE8`), which the script fills through
//! `add_news(sys_name)` and the `NewsSheet` tab reads. It shares nothing with the diary but the
//! screen it ends up on — and the fact that both are written by a `PoL` act and by nothing else.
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
//!
//! # ✅ Where this is called from — wired 2026-08-18, task B5
//!
//! The original's caller is `PoL::JournalAct::Do` (slot 6, `sub_630AD0`, vtable `0x69A860`), which
//! branches on its own `mode` byte (`[ДИЗ]` `0x630ad3 cmp byte ptr [esi + 0x2c], 0`) into
//! `sub_630A00` (add) or straight into `sub_5CBCA0` (erase); `add_news` is the sibling
//! `PoL::AddNewsAct::Do` (`sub_6308C0`).
//!
//! In this port those three verbs reach [`super::act::LeafAct`], which logs its call text and
//! finishes, and [`super::runtime::PolRuntime`]'s `apply_new_effects` turns that log back into an
//! effect: a [`QuestLog`] and a [`NewsPool`] live beside the registry there, and
//! `apply_journal_verb` reads [`super::ast::ActVerbKind::AddRec`] / `EraseRec` / `AddNews` out of
//! the event's `args`, resolves the two locale keys through
//! [`super::super::locale::Locale::string`] — **the act resolves them, not this module** — and
//! calls [`QuestLog::add_rec`].
//!
//! ⭐ Live proof rather than a claim: entering `h_house` fires `__sys.act`'s
//! `strigger start_game`, whose act opens with three `addrec(...)` calls, and the boot log prints
//! `kdr pol: journal + one_manual_q -- РУКОВОДСТВО/СОВЕТЫ по игре`. What is still missing is the
//! READER: `JournalScreen` / `JF_DiarySheet` are a separate block, so the records exist and nothing
//! draws them.

use super::super::locale2::Locale2;
use super::super::table::{Row, Table};
use std::collections::BTreeMap;
use std::fmt;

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
///
/// `Serialize`/`Deserialize` — KDR-147 P9 волна 1: это в точности то, что пишет `sub_52D560`
/// (`{id, parent, string, flag}` per record) и читает его парный лоадер; модуль-док
/// («It does not serialize») закрыт волной сейвов.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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

    /// ⭐ KDR-118: запись показана — бит 0 `flag` («непрочитано») гасится.
    ///
    /// ≙ [ДИЗ] `0x593250` в `sub_593180` (показ темы) и `0x591DA3` в `sub_591CE0` (показ
    /// записи): `and dword ptr [eax + 0x14], 0FFFFFFFEh`. Бит ставит `addrec` единицей;
    /// по нему индикатор `journal_update` отвечает «есть непрочитанное» (`sub_58D960`).
    /// Промах по иду — не ошибка: сканирование оригинала просто заканчивается у головы.
    pub fn mark_shown(&mut self, id: i32) {
        if let Some(record) = self.records.iter_mut().find(|record| record.id == id) {
            record.flag &= !1;
        }
    }

    /// Есть ли запись с непогашенным битом 0 — предикат индикатора `journal_update`
    /// (⭐ KDR-118 ≙ `sub_58D960`: обход дневника до первой записи с `flag & 1 != 0`).
    #[must_use]
    pub fn has_unread(&self) -> bool {
        self.records.iter().any(|record| record.flag & 1 != 0)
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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

    /// The records, on write — [`Diary::mark_shown`] lives here (⭐ KDR-118).
    pub fn diary_mut(&mut self) -> &mut Diary {
        &mut self.diary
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

    /// ⭐ KDR-147 P9 волна 1: перезапись живого состояния из сейва — `last_id`, записи
    /// и ключевой индекс ЦЕЛИКОМ. ≙ парный лоадер `sub_52D560` (слот 3 `DiaryManagerImp`):
    /// `last_id`, затем счётчик и `{id, parent, string, flag}` на запись; ключевой индекс
    /// `dword_711340` читает его же парный кусок. Тихая запись: ни `Diary::Add`, ни
    /// `sub_57CBF0` при лоаде не зовутся — «В журнал добавлена запись» после загрузки
    /// звучать не должно.
    pub fn restore(&mut self, last_id: i32, records: Vec<Record>, keys: Vec<(String, QuestEntry)>) {
        self.diary.last_id = last_id;
        self.diary.records = records;
        self.keys = keys.into_iter().collect();
    }
}

// ---------------------------------------------------------------------------
// the news pool -- `add_news(...)`, the JournalScreen's fourth sheet
// ---------------------------------------------------------------------------

/// The `Scripts/Logic/` table `add_news` reads. Loaded through
/// [`super::super::tables::load_logic_table`].
pub const NEWS_TABLE: &str = "news";

/// The columns `sub_52EDA0` binds BY NAME, throwing `CasusImprovisus` if one is absent.
///
/// ⚠️ `news` — the column that looks like it holds the text — is **not among them**, and in the
/// shipped file it is `-` in all 64 rows (report §7.2). The text comes from the locale (see
/// [`NewsInfo::fill`]). `phase` and `episode` ARE read — by [`NewsPool::refresh`], the pool
/// refill that matches every row against the campaign's current episode and phase
/// (`[ДИЗ]` `sub_52E960`→`sub_52EC30`; разведка `docs/audit/2026-09-19-journal-full-recon.md`
/// §2 — снимает старый UNRESOLVED «кто фильтрует новости по episode», report §6.3).
pub const NEWS_COLUMNS: [&str; 5] = ["sys_name", "phase", "episode", "channel", "image"];

/// ≙ `sub_52CD60` (`0x52CD60`): does the cell's dot-list contain `current`?
///
/// `[ДИЗ]` the cell is tokenised over the delimiter set `".,;: "` (the literal the function
/// carries, `sub_42C2B0`/`sub_42C3A0` walk it), and each token goes through
/// `sub_4060B0` — `boost::lexical_cast<int>`; a token equal to `current` answers yes, running out
/// of tokens answers no. An EMPTY cell tokenises to nothing and matches nothing — the shipped
/// `news.txt` has such rows (`news_07_rt`, `news_06_ug`), they never enter the pool.
///
/// ⚠️ One divergence, silent here: a NON-numeric token (`bad_lexical_cast`) throws in the
/// original and is skipped here — every shipped cell is digits, so nothing observable differs.
#[must_use]
pub fn filter_matches(cell: &str, current: i32) -> bool {
    cell.split(['.', ',', ';', ':', ' '])
        .filter(|token| !token.is_empty())
        .any(|token| token.parse::<i32>().is_ok_and(|value| value == current))
}

/// ≙ `AIUtilsDetail::NewsInfo` (vtable `0x691034`): one news item as the sheet shows it.
///
/// The original's object is 52 bytes: a vptr and four `STL::string`s. The four are exactly these
/// fields — `sub_52F270` writes `+4`, `+16`, `+28`, `+40` and nothing else.
///
/// `Serialize`/`Deserialize` — KDR-147 P9 волна 1: пул новостей идёт в сейв целиком
/// (проект §2.1 «новости | pol::journal::NewsPool.items — целиком»), вместе с
/// ⭐ TD-J03-признаком прочтённости `shown`.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NewsInfo {
    /// `+4` — the row's own key, the name `add_news(...)` was called with.
    pub sys_name: String,
    /// `+16` — the body text, from the locale (NOT from the table).
    pub text: String,
    /// `+28` — base name of a picture under `pictures/interface/JournalScreen/News/`.
    pub image: String,
    /// `+40` — the channel caption, already Russian in the table (`Канал: RT16`), not a key.
    pub channel: String,
    /// ⭐ TD-J03: показана ли игроку. Оригинал гасит «непрочитано» ПОКАЗОМ записи
    /// (`58CF40`'s `has_unread` стоит на этом бите); порт отмечает показанную новость.
    pub shown: bool,
}

impl NewsInfo {
    /// ≙ `sub_52F270` (`0x52F270`) — build one item out of a table row plus the locale overlay.
    ///
    /// The locale key is assembled, not stored: `"news." + sys_name + ".news"`
    /// (`sub_404920`/`sub_404100` in the original), and looked up in `locale2`
    /// (`sub_5C31D0`/`sub_5C31A0`), whose miss is a silent empty string — unlike the journal's
    /// locale, which prints its miss. All 64 shipped rows have a key.
    #[must_use]
    pub fn fill(row: &Row<'_>, locale2: &Locale2) -> NewsInfo {
        let sys_name = row.get("sys_name").unwrap_or_default().trim().to_owned();
        NewsInfo {
            text: locale2.field_owned(NEWS_TABLE, &sys_name, NEWS_TABLE),
            image: row.get("image").unwrap_or_default().trim().to_owned(),
            channel: row.get("channel").unwrap_or_default().trim().to_owned(),
            sys_name,
            shown: false,
        }
    }
}

/// Why [`NewsPool::add`] could not take a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewsError {
    /// The table has no row with this `sys_name`. ≙ the `CasusImprovisus` `sub_52EA50` throws with
    /// the message `NewsInfoReader: не найден profile для <NAME>!` (`[ДИЗ]` `0x52eb38`–`0x52eb57`,
    /// literals at `0x691064` and `0x6905F8`).
    UnknownProfile(String),
    /// A column `sub_52EDA0` binds by name is missing from the table — the original refuses to
    /// load it at all (`[КОРПУС]`, report §3.2).
    MissingColumn(&'static str),
}

impl fmt::Display for NewsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NewsError::UnknownProfile(name) => {
                write!(formatter, "NewsInfoReader: no news profile for <{name}>!")
            }
            NewsError::MissingColumn(column) => {
                write!(formatter, "news.txt has no column {column}")
            }
        }
    }
}

/// ≙ `AIUtilsDetail::NewsInfoPoolImp`, the lazy singleton at `0x70FBE8` (`sub_52BB00`): the news
/// the player has been given, in the order the campaign gave them.
///
/// A `Vec`, because the original is one: `sub_52DC30` measures its size as `(end - begin) / 52`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewsPool {
    items: Vec<NewsInfo>,
}

impl NewsPool {
    /// An empty pool.
    #[must_use]
    pub fn new() -> NewsPool {
        NewsPool::default()
    }

    /// ≙ slot 3, `sub_52E930` → `sub_52EA50` (`0x52EA50`) — the `add_news(sys_name)` of the script.
    ///
    /// `[ДИЗ]` the scan starts at row **1** (`0x52eac3 cmp ebx, edi` with `edi = 1`, the header
    /// skipped) and walks to the end comparing `sys_name` by size and then bytes
    /// (`0x52eafc`, `0x52eb1e`). On a hit it fills (`0x52ebcc call 0x52f270`) and hands the item to
    /// the acceptor (`0x52ebdd call [eax + 4]`), which is the `push_back`; on a miss it builds the
    /// message and throws.
    ///
    /// ⚠️ **There is no duplicate check on the way in.** The loop's only test is the name
    /// comparison, and a hit jumps straight to fill-and-accept, so `add_news(x)` twice really does
    /// put `x` in the pool twice. Shipped data calls `add_news` 8 times with 6 distinct names.
    ///
    /// The EMPTY name is filtered one level up, in the act: `[ДИЗ]` `sub_6308C0` `0x6308c9
    /// string::empty()` / `0x6308d1 jne` skips the pool entirely. That gate belongs to
    /// `PoL::AddNewsAct`, not here, for the same reason locale resolution does — see the module doc.
    ///
    /// # Errors
    /// [`NewsError::UnknownProfile`] when the table has no such row, [`NewsError::MissingColumn`]
    /// when the table is missing one of [`NEWS_COLUMNS`].
    pub fn add(
        &mut self,
        table: &Table,
        locale2: &Locale2,
        sys_name: &str,
    ) -> Result<&NewsInfo, NewsError> {
        for column in NEWS_COLUMNS {
            if table.column_index(column).is_none() {
                return Err(NewsError::MissingColumn(column));
            }
        }
        let row = table
            .rows()
            .find(|row| row.get("sys_name").unwrap_or_default().trim() == sys_name)
            .ok_or_else(|| NewsError::UnknownProfile(sys_name.to_owned()))?;
        self.items.push(NewsInfo::fill(&row, locale2));
        Ok(self.items.last().expect("just pushed"))
    }

    /// ⭐ KDR-147 J1 ≙ `sub_52E960` → `sub_52EC30` (`0x52EC30`): the pool refill the original's
    /// spawner observer runs on the level-enter and phase-change events (observer ids 1 and 2 of
    /// `Observer<Spawner*, int, void*>`, vtable `0x6910DC`).
    ///
    /// `[ДИЗ]` the pool is CLEARED first, then `sub_52EC30` walks the table from row **1**
    /// (`v4 = 1`, the header skipped) and every row whose `episode` cell matches the campaign's
    /// current episode AND whose `phase` cell matches the current phase — both through
    /// [`filter_matches`] (`sub_52CD60`) — is built by `sub_52F270` (the same
    /// [`NewsInfo::fill`] `add` uses, locale key included) and added. The `add_news` act is the
    /// OTHER filling path and lives beside this one: a scripted `add_news` lands on top of the
    /// refreshed pool and dies at the next refill, exactly as in the original.
    ///
    /// The original reads episode/phase out of the spawner (`dword_70FD74`, slots 2 and 4) at the
    /// call site; here the caller hands them in (see
    /// [`super::runtime::PolRuntime::news_refresh`]).
    ///
    /// The trailing notification of `sub_52E960` (bus id `0xA`, "the news changed") is NOT part of
    /// this contract: the feed line «В журнал добавлена запись» is written only by `sub_57CBF0`,
    /// which Refresh does not call (разведдок §2).
    ///
    /// # Errors
    /// [`NewsError::MissingColumn`] when the table is missing one of [`NEWS_COLUMNS`] — checked
    /// BEFORE the clear, so a refused table leaves the pool untouched (the original refuses the
    /// whole table at load, `sub_52EDA0`).
    pub fn refresh(
        &mut self,
        table: &Table,
        locale2: &Locale2,
        episode: i32,
        phase: i32,
    ) -> Result<(), NewsError> {
        for column in NEWS_COLUMNS {
            if table.column_index(column).is_none() {
                return Err(NewsError::MissingColumn(column));
            }
        }
        self.items.clear();
        for row in table.rows() {
            let matches = row
                .get("episode")
                .is_some_and(|cell| filter_matches(cell, episode))
                && row
                    .get("phase")
                    .is_some_and(|cell| filter_matches(cell, phase));
            if matches {
                self.items.push(NewsInfo::fill(&row, locale2));
            }
        }
        Ok(())
    }

    /// Every item, oldest first — ≙ slot 5, `CreateIterator` (`sub_5292D0`).
    #[must_use]
    pub fn items(&self) -> &[NewsInfo] {
        &self.items
    }

    /// ⭐ TD-J03 ≙ `58CF40`'s половина: есть ли непоказанная новость. Вход новостей
    /// (`591A70`, показ листа с кодом 4) живёт ровно на этом предикате.
    #[must_use]
    pub fn has_unread(&self) -> bool {
        self.items.iter().any(|item| !item.shown)
    }

    /// ⭐ TD-J03: показанная новость становится прочитанной — только ДЕЙСТВИТЕЛЬНО
    /// показанная (приёмка TD-J02), не весь пул разом.
    pub fn mark_shown(&mut self, index: usize) {
        if let Some(item) = self.items.get_mut(index) {
            item.shown = true;
        }
    }

    /// ≙ slot 2, `sub_52FB50`: how many items the pool holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// ⭐ KDR-147 P9 волна 1: перезапись пула из сейва — в порядке, в котором кампания
    /// выдавал новости, с сохранённой прочтённостью. ≙ парный лоадер куска `logic_news`
    /// (`sub_52BB00`): счётчик, затем элементы в порядке записи. Тихая запись: `add`/`fill`
    /// при лоаде не зовутся — ни таблица, ни локаль лоадеру не нужны.
    pub fn restore(&mut self, items: Vec<NewsInfo>) {
        self.items = items;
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
    use crate::logic::table::encode_cp1251;

    /// A two-row `news.txt` in the shipped shape: six columns, the header first, `news` dead.
    fn news_table() -> Table {
        Table::parse(
            "news.txt",
            &encode_cp1251(
                "sys_name\tnews\tepisode\tphase\tchannel\timage\r\n\
                 news_01_rt\t-\t0\t2.3\tКанал: RT16\tnews_01_rt\r\n\
                 news_07_ug\t-\t0\t0.1\tКанал: UG\tnews_07_ug\r\n",
            ),
        )
        .expect("parse")
    }

    fn news_locale2() -> Locale2 {
        Locale2::parse(
            "locale2.txt",
            &encode_cp1251(
                "sys_id\ttext\r\n\
                 news.news_01_rt.news\tКомпания Нохомото...\r\n",
            ),
        )
        .expect("parse")
    }

    #[test]
    fn add_news_takes_the_text_from_the_locale_and_the_rest_from_the_table() {
        let (table, locale2) = (news_table(), news_locale2());
        let mut pool = NewsPool::new();

        let item = pool.add(&table, &locale2, "news_01_rt").expect("added");

        assert_eq!(item.sys_name, "news_01_rt");
        assert_eq!(item.text, "Компания Нохомото...");
        assert_eq!(item.channel, "Канал: RT16");
        assert_eq!(item.image, "news_01_rt");
    }

    #[test]
    fn a_news_row_without_a_locale_key_is_silently_blank() {
        // `locale2`'s miss is the empty string, not a diagnostic -- the opposite of the journal's
        // own locale. The dead `news` column of the table is NOT a fallback: nothing binds it.
        let (table, locale2) = (news_table(), news_locale2());
        let mut pool = NewsPool::new();

        let item = pool.add(&table, &locale2, "news_07_ug").expect("added");

        assert_eq!(item.text, "");
        assert_eq!(item.channel, "Канал: UG");
    }

    #[test]
    fn the_same_news_can_be_added_twice() {
        // `[ДИЗ]` `sub_52EA50` has no duplicate check; a hit goes straight to fill-and-accept.
        let (table, locale2) = (news_table(), news_locale2());
        let mut pool = NewsPool::new();
        pool.add(&table, &locale2, "news_01_rt").expect("added");
        pool.add(&table, &locale2, "news_01_rt").expect("added");
        assert_eq!(pool.len(), 2);
    }

    #[test]
    fn an_unknown_news_name_is_an_error_not_a_blank_item() {
        let (table, locale2) = (news_table(), news_locale2());
        let mut pool = NewsPool::new();

        let error = pool
            .add(&table, &locale2, "news_99")
            .expect_err("no such row");

        assert_eq!(error, NewsError::UnknownProfile("news_99".to_owned()));
        assert!(pool.is_empty(), "a throw leaves the pool untouched");
    }

    #[test]
    fn a_table_missing_a_bound_column_is_refused() {
        let table = Table::parse(
            "news.txt",
            &encode_cp1251("sys_name\tnews\r\nnews_01_rt\t-\r\n"),
        )
        .expect("parse");
        let mut pool = NewsPool::new();

        assert_eq!(
            pool.add(&table, &news_locale2(), "news_01_rt"),
            Err(NewsError::MissingColumn("phase"))
        );
    }

    // -----------------------------------------------------------------------
    // ⭐ KDR-147 J1: Refresh пула по (episode, phase) — sub_52E960/52EC30/52CD60.
    // Разведдок: docs/audit/2026-09-19-journal-full-recon.md §2 (симптом «J пустой
    // на старте» — порт не наполнял пул ничем, кроме add_news).
    // -----------------------------------------------------------------------

    /// Три строки в форме оригинала: два эпизода, фазы-списки разной длины — как в shipped
    /// `news.txt` (`0`, `0.1`, `2.3`, `0.1.2.3`).
    fn refresh_table() -> Table {
        Table::parse(
            "news.txt",
            &encode_cp1251(
                "sys_name\tepisode\tphase\tchannel\timage\r\n\
                 news_01_rt\t0\t2.3\tКанал: RT16\tnews_01_rt\r\n\
                 news_02_rt\t0\t0.1\tКанал: RT16\tnews_02_rt\r\n\
                 news_06_rt\t0\t0.1.2.3\tКанал: RT16\tnews_06_rt\r\n\
                 news_ncs_01\t1\t0.1\tКанал: NCS\tnews_ncs_01\r\n",
            ),
        )
        .expect("parse")
    }

    #[test]
    fn refresh_takes_only_rows_of_the_current_episode_and_phase() {
        let table = refresh_table();
        let locale2 = Locale2::default();
        let mut pool = NewsPool::new();

        // Фаза 0 эпизода 0: 02_rt («0.1») и 06_rt («0.1.2.3»); 01_rt («2.3») и эпизод 1 — мимо.
        pool.refresh(&table, &locale2, 0, 0).expect("refreshed");
        let names: Vec<&str> = pool
            .items()
            .iter()
            .map(|item| item.sys_name.as_str())
            .collect();
        assert_eq!(names, ["news_02_rt", "news_06_rt"]);

        // Фаза 3 того же эпизода: 01_rt («2.3» содержит 3) и 06_rt.
        pool.refresh(&table, &locale2, 0, 3).expect("refreshed");
        let names: Vec<&str> = pool
            .items()
            .iter()
            .map(|item| item.sys_name.as_str())
            .collect();
        assert_eq!(names, ["news_01_rt", "news_06_rt"]);

        // Другой эпизод — своя половина таблицы.
        pool.refresh(&table, &locale2, 1, 0).expect("refreshed");
        let names: Vec<&str> = pool
            .items()
            .iter()
            .map(|item| item.sys_name.as_str())
            .collect();
        assert_eq!(names, ["news_ncs_01"]);
    }

    #[test]
    fn refresh_clears_the_pool_before_filling() {
        // `sub_52E960` очищает пул, и add_news-вставки умирают при следующем рефреше, если
        // их строка не проходит фильтр — так в оригинале.
        let (table, locale2) = (news_table(), news_locale2());
        let mut pool = NewsPool::new();
        pool.add(&table, &locale2, "news_07_ug").expect("added");

        pool.refresh(&table, &locale2, 0, 0).expect("refreshed");

        let names: Vec<&str> = pool
            .items()
            .iter()
            .map(|item| item.sys_name.as_str())
            .collect();
        assert_eq!(
            names,
            ["news_07_ug"],
            "0.1 содержит 0 — строка возвращается"
        );

        pool.refresh(&table, &locale2, 0, 3).expect("refreshed");
        let names: Vec<&str> = pool
            .items()
            .iter()
            .map(|item| item.sys_name.as_str())
            .collect();
        assert_eq!(
            names,
            ["news_01_rt"],
            "«2.3» содержит 3; add-нутая news_07_ug фильтр не прошла и умерла"
        );
    }

    #[test]
    fn refresh_fills_the_locale_text_like_add_news_does() {
        // `sub_52EC30` строит NewsInfo тем же `sub_52F270`, что и add_news: текст — из locale2
        // по ключу news.<sys_name>.news.
        let (table, locale2) = (news_table(), news_locale2());
        let mut pool = NewsPool::new();

        pool.refresh(&table, &locale2, 0, 2).expect("refreshed");

        assert_eq!(pool.items()[0].sys_name, "news_01_rt");
        assert_eq!(pool.items()[0].text, "Компания Нохомото...");
        assert_eq!(pool.items()[0].channel, "Канал: RT16");
        assert!(
            !pool.items()[0].shown,
            "свежий рефреш — новости непрочитаны"
        );
    }

    #[test]
    fn refresh_refuses_a_table_without_bound_columns_untouched() {
        // Проверка колонок ДО очистки: оригинал резолвит их при загрузке таблицы (52EDA0)
        // и падает там же, не на рефреше.
        let table = Table::parse(
            "news.txt",
            &encode_cp1251("sys_name\tnews\r\nnews_01_rt\t-\r\n"),
        )
        .expect("parse");
        let mut pool = NewsPool::new();

        assert_eq!(
            pool.refresh(&table, &Locale2::default(), 0, 0),
            Err(NewsError::MissingColumn("phase"))
        );
    }

    #[test]
    fn the_dot_list_filter_is_the_lexical_cast_over_the_delimiters() {
        // `sub_52CD60`: токены по ".,;: ", каждый через lexical_cast<int>, сравнение с текущим.
        assert!(filter_matches("0", 0));
        assert!(filter_matches("0.1", 1));
        assert!(filter_matches("0.1.2.3", 2));
        assert!(!filter_matches("0.1", 2));
        assert!(!filter_matches("2.3", 0));
        // Пустая ячейка (news_07_rt в shipped news.txt) не содержит ничего.
        assert!(!filter_matches("", 0));
        // Остальные разделители набора ".,;: ".
        assert!(filter_matches("0,1;2:3 4", 4));
        // Нечисловой токен в оригинале бросает bad_lexical_cast; порт молча пропускает токен
        // и проверяет остальные (в shipped news.txt таких токенов нет).
        assert!(filter_matches("x.1", 1));
        assert!(!filter_matches("x", 1));
    }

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
