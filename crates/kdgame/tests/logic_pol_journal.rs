//! The quest log (`kdgame::logic::pol::journal`) against the two behaviours of the original that
//! nothing else can catch, and against the whole shipped campaign.
//!
//! Recon: `docs/audit/m8/recon-journal.md`. The two behaviours are `addrec` on a key that is
//! already there (a no-op, not an update) and `eraserec` (the whole theme, not one line) — both
//! read off the disassembler, both invisible to a test that only counts records.
//!
//! The corpus half answers a question the report left as a number and this file re-measures:
//! **do the keys the campaign writes actually resolve to text?** A locale miss is not silent in
//! this engine — it puts `No such string: <key>` in front of the player — so a rotten key is a
//! visible defect, and "how many are rotten" is a result whether the answer is 0 or 50.
//!
//! The corpus lives outside the repository; with no game directory mounted every corpus test here
//! degrades to a no-op, like the other real-data gates of this crate.

mod shipped_corpus;

use kdgame::logic::locale::Locale;
use kdgame::logic::locale2::Locale2;
use kdgame::logic::pol::ast::{ActExpr, ActVerb, ActVerbKind, Decl, QuestField};
use kdgame::logic::pol::journal::{
    key_hash, Diary, NewsPool, QuestEntry, QuestLog, SCRIPT_FLAG, THEME_PARENT,
};
use kdgame::logic::pol::parse;
use kdgame::logic::pol::runtime::PolRuntime;
use kdgame::logic::table::Table;
use shipped_corpus::{game_dir, shipped_files};
use std::path::PathBuf;

// ---------------------------------------------------------------------------
// the numbers this file measures, stated up front
// ---------------------------------------------------------------------------

/// `addrec(...)` calls in the live (non-commented) shipped campaign.
///
/// ⚠️ The recon report says **155**, counted with a regular expression over comment-stripped text
/// including the 35 dead Power of Law files. Counted here through the port's own parser — which
/// sees only what the campaign really declares — the live campaign holds 101, and all 101 sit in
/// the `_`-prefixed KDR files. Both numbers are right about different populations; this one is the
/// population the game runs. See §7.1 of the report, which found the same split from the other end.
const LIVE_ADDREC_CALLS: usize = 101;

/// `eraserec(...)` calls in the same population — 203 calls naming 97 distinct keys.
const LIVE_ERASEREC_CALLS: usize = 203;

/// Distinct keys those 203 `eraserec` calls name.
const LIVE_ERASEREC_KEYS: usize = 97;

/// `add_news(...)` calls in the same population — 8 calls, 6 distinct profiles, which is what the
/// recon report counted too.
const LIVE_ADD_NEWS_CALLS: usize = 8;

/// Distinct news profiles those 8 calls name. `_tom.act` names two of them twice.
const LIVE_ADD_NEWS_PROFILES: usize = 6;

// ---------------------------------------------------------------------------
// the two behaviours
// ---------------------------------------------------------------------------

/// ⭐ `addrec` on a key that is already in the log does **nothing**.
///
/// `[ДИЗ]` `0x5cb7f2 call 0x5cb3b0` / `0x5cb7f9 jne 0x5cb9a4`: the lookup is the first thing
/// `sub_5CB7C0` does and a hit jumps past both `Add`s and past the map insert. Not an update of the
/// text, not a second entry under the same theme — nothing at all.
///
/// This matters in shipped data: `_syndicate.act` re-issues the same `addrec` from several
/// triggers, and a port that appended on every call would show the player the same quest line four
/// times over.
#[test]
fn a_repeated_addrec_with_the_same_key_changes_nothing() {
    let mut log = QuestLog::new();
    let first = log
        .add_rec("synd_1q", "Синдикат", "Поговорить с Роем")
        .expect("the first call adds");

    let again = log.add_rec("synd_1q", "ДРУГОЙ заголовок", "ДРУГАЯ запись");

    assert_eq!(again, None, "the second call must do nothing");
    assert_eq!(log.len(), 1, "still one key");
    assert_eq!(log.diary().len(), 2, "still one theme and one entry");
    assert_eq!(
        log.find("synd_1q"),
        Some(first),
        "the ids are the ones the FIRST call made"
    );
    assert_eq!(
        log.diary().find(first.theme_id).expect("theme").text,
        "Синдикат",
        "the text of the existing pair is not overwritten"
    );
    assert_eq!(
        log.diary().last_id(),
        2,
        "no record was allocated and thrown away either"
    );
}

/// ⭐ `eraserec` takes the entry AND the theme — and, because `Remove(theme_id)` also drops the
/// theme's children, the theme WHOLE.
///
/// `[ДИЗ]` `0x5cbcbf` pushes `[esi + 0x14]` (entry) into slot 1, `0x5cbcce` pushes `[esi + 0x10]`
/// (theme), and `sub_529770`'s second loop (`0x529811 cmp dword ptr [esi + 0xc], edi`) removes
/// every record whose `parent` is the id just removed.
#[test]
fn eraserec_takes_the_entry_and_the_theme() {
    let mut log = QuestLog::new();
    let kept = log
        .add_rec("aqua_hint", "Аква", "Подсказка")
        .expect("added");
    let gone = log
        .add_rec("aqua_choose", "Выбор", "Решить")
        .expect("added");

    assert!(log.erase_rec("aqua_choose"));

    assert_eq!(log.find("aqua_choose"), None, "the key is gone");
    assert_eq!(log.diary().find(gone.theme_id), None, "the theme is gone");
    assert_eq!(log.diary().find(gone.entry_id), None, "the entry is gone");
    assert_eq!(log.diary().len(), 2, "the other quest is untouched");
    assert!(log.diary().find(kept.theme_id).is_some());
    assert!(log.diary().find(kept.entry_id).is_some());
}

/// A theme carrying more than one entry loses all of them — the case where "remove the theme" and
/// "remove one line" stop looking alike. Shipped data never builds such a theme through `addrec`
/// (one call makes exactly one theme and one entry); the editing widgets of `JournalSheet.txt`
/// could, and the original's `Remove` would still take the lot.
#[test]
fn removing_a_theme_takes_every_entry_hanging_under_it() {
    let mut diary = Diary::new();
    let theme = diary.add(THEME_PARENT, "Мила", SCRIPT_FLAG);
    diary.add(theme, "Первая запись", SCRIPT_FLAG);
    diary.add(theme, "Вторая запись", SCRIPT_FLAG);

    diary.remove(theme);

    assert!(diary.is_empty(), "three records went with one Remove");
}

/// `eraserec` on a key nobody added is silent: `[ДИЗ]` `0x5cbcb6 je 0x5cbce7` returns without a
/// diagnostic and without touching the diary. The campaign relies on it — 203 `eraserec` calls
/// name only 97 distinct keys, so most of them fire on a key that is already gone.
#[test]
fn eraserec_on_an_unknown_key_is_silent() {
    let mut log = QuestLog::new();
    log.add_rec("tom_1q", "Том", "Найти");

    assert!(!log.erase_rec("no_such_quest_key"));
    assert_eq!(log.diary().len(), 2, "nothing was removed");
    assert!(log.erase_rec("tom_1q"), "the real key still works");
    assert!(log.diary().is_empty());
}

/// `addrec` after `eraserec` on the same key works again, and gets FRESH ids: the counter at
/// `this + 4` is never rewound (`sub_529770` clears nodes, not the counter).
#[test]
fn a_key_can_be_added_again_after_it_was_erased() {
    let mut log = QuestLog::new();
    let first = log.add_rec("beyker_1q", "Бейкер", "Первый").expect("added");
    log.erase_rec("beyker_1q");
    let second = log
        .add_rec("beyker_1q", "Бейкер", "Второй")
        .expect("added again");

    assert_eq!(
        first,
        QuestEntry {
            theme_id: 1,
            entry_id: 2
        }
    );
    assert_eq!(
        second,
        QuestEntry {
            theme_id: 3,
            entry_id: 4
        }
    );
    assert_eq!(log.diary().len(), 2);
}

/// `sub_5CBCF0` — "clear the log" is a run of `eraserec`, not `Diary::remove(0)`.
#[test]
fn clear_erases_every_key_one_by_one() {
    let mut log = QuestLog::new();
    log.add_rec("a", "A", "a");
    log.add_rec("b", "B", "b");
    log.add_rec("c", "C", "c");

    log.clear();

    assert!(log.is_empty());
    assert!(log.diary().is_empty());
    assert_eq!(log.diary().last_id(), 6, "six records were handed out");
}

// ---------------------------------------------------------------------------
// the hash
// ---------------------------------------------------------------------------

/// The hash both this index and the locale tables use, pinned to values computed by hand from the
/// instructions.
///
/// ⚠️ The recon report carries **no golden values** for it — §4.4 states the recurrence and marks
/// the signed-byte question "not checked with the disassembler". These values close that: `[ДИЗ]`
/// `0x5cb3d8 movsx ecx, byte ptr [edx + ebx]` sign-extends, and `0x5cb3f8 div ecx` consumes the
/// result unsigned.
#[test]
fn the_key_hash_follows_the_instruction_sequence() {
    assert_eq!(key_hash(b""), 0);
    assert_eq!(key_hash(b"a"), 97);
    assert_eq!(key_hash(b"ab"), 583);
    assert_eq!(key_hash(b"synd_1q"), {
        let mut hash: i32 = 0;
        for byte in b"synd_1q" {
            hash = hash * 5 + i32::from(*byte);
        }
        #[allow(clippy::cast_sign_loss)]
        let hash = hash as u32;
        hash
    });
    // The signed half: 0xC0 is CP1251 'А' and contributes -64.
    assert_eq!(key_hash(&[0xC0]), (-64i32) as u32);
}

// ---------------------------------------------------------------------------
// the shipped campaign
// ---------------------------------------------------------------------------

fn acts_dir() -> PathBuf {
    game_dir().join("Data_unpacked/kdr_scripts/Scripts/acts")
}

fn locale_path() -> PathBuf {
    game_dir().join("Data_unpacked/kdr_scripts/Scripts/pol/locale.txt")
}

/// Every `addrec`/`eraserec` the live campaign contains, in file order, as `(file, verb, args)`.
///
/// Walked out of the parsed tree rather than grepped, so a call inside a comment, inside a dropped
/// declaration or inside a `/* … */` file cannot count: this is the population the game runs.
fn journal_calls() -> Vec<(String, ActVerbKind, Vec<String>)> {
    let directory = acts_dir();
    if !directory.is_dir() {
        eprintln!("skip: KDR act corpus unavailable ({})", directory.display());
        return Vec::new();
    }
    let mut calls = Vec::new();
    for path in shipped_files(&directory, "act") {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned();
        let script = parse(&std::fs::read(&path).expect("read act"));
        for decl in &script.decls {
            match decl {
                Decl::Trigger(def) => collect(&name, &def.action, &mut calls),
                Decl::Act(def) => collect(&name, &def.action, &mut calls),
                Decl::Quest(def) => {
                    for field in &def.fields {
                        if let QuestField::On(_, action) = field {
                            collect(&name, action, &mut calls);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    calls
}

fn collect(file: &str, expr: &ActExpr, out: &mut Vec<(String, ActVerbKind, Vec<String>)>) {
    match expr {
        ActExpr::Parallel(left, right) | ActExpr::Sequential(left, right) => {
            collect(file, left, out);
            collect(file, right, out);
        }
        ActExpr::Verb(verb) => {
            for arg in &verb.args {
                if let kdgame::logic::pol::ast::Arg::Act(inner) = arg {
                    collect(file, inner, out);
                }
            }
            if matches!(
                verb.kind,
                ActVerbKind::AddRec | ActVerbKind::EraseRec | ActVerbKind::AddNews
            ) {
                out.push((file.to_owned(), verb.kind, idents(verb)));
            }
        }
        // `REF_ACT` points at a named act, which is walked in its own declaration; following it
        // here would count the same call once per reference.
        ActExpr::Ref(_) => {}
    }
}

fn idents(verb: &ActVerb) -> Vec<String> {
    verb.args
        .iter()
        .filter_map(|arg| arg.as_ident().map(str::to_owned))
        .collect()
}

fn locale() -> Option<Locale> {
    let path = locale_path();
    if !path.is_file() {
        eprintln!("skip: locale.txt unavailable ({})", path.display());
        return None;
    }
    Some(Locale::parse("locale.txt", &std::fs::read(&path).expect("read locale")).expect("parse"))
}

/// How many journal calls the live campaign contains, measured through the parser.
#[test]
fn the_live_campaign_writes_the_journal_this_many_times() {
    let calls = journal_calls();
    if calls.is_empty() {
        return;
    }
    let adds = calls
        .iter()
        .filter(|(_, kind, _)| *kind == ActVerbKind::AddRec)
        .count();
    let erases = calls
        .iter()
        .filter(|(_, kind, _)| *kind == ActVerbKind::EraseRec)
        .count();
    let news = calls
        .iter()
        .filter(|(_, kind, _)| *kind == ActVerbKind::AddNews)
        .count();
    assert_eq!(adds, LIVE_ADDREC_CALLS);
    assert_eq!(erases, LIVE_ERASEREC_CALLS);
    assert_eq!(news, LIVE_ADD_NEWS_CALLS);

    // Every call carries the arity its verb row declares: `addrec` three identifiers, `eraserec`
    // and `add_news` one. A call that did not would have been dropped by the parser, so this also
    // pins that the 101 are whole calls and not salvage.
    for (file, kind, args) in &calls {
        let expected = if *kind == ActVerbKind::AddRec { 3 } else { 1 };
        assert_eq!(args.len(), expected, "{file}: {kind:?} has the wrong arity");
    }
}

/// ⭐ Every locale key the campaign's `addrec` calls name resolves to real text.
///
/// A miss would be visible to the player as `No such string: <key>` (`[ДИЗ]` `sub_5C5A20`,
/// `0x5c5a3d push 0x6982f4`), so this is a gate on the shipped DATA as much as on the port.
/// Measured: **101 of 101** header keys and **101 of 101** entry keys resolve, all of them in
/// `locale.txt` (none in `locale2.txt`, which holds only dotted `<table>.<name>.<column>` keys).
#[test]
fn every_shipped_addrec_resolves_to_real_locale_text() {
    let calls = journal_calls();
    let Some(locale) = locale() else { return };
    if calls.is_empty() {
        return;
    }

    let mut checked = 0;
    let mut missing: Vec<String> = Vec::new();
    for (file, kind, args) in &calls {
        if *kind != ActVerbKind::AddRec {
            continue;
        }
        checked += 1;
        for key in &args[1..] {
            if locale.get(key).is_none() {
                missing.push(format!("{file}: {key}"));
            }
        }
    }

    assert_eq!(checked, LIVE_ADDREC_CALLS);
    assert!(
        missing.is_empty(),
        "{} journal locale key(s) do not resolve: {missing:#?}",
        missing.len()
    );
}

/// ⭐ Replaying the campaign's journal writes end to end produces a log with no diagnostic text in
/// it, and every `eraserec` names a key some `addrec` really makes.
///
/// This is the path test, not the formula test: the keys go through the parser, the text through
/// [`Locale::string`] — the entry point `PoL::JournalAct` uses — and both through
/// [`QuestLog::add_rec`], in file order.
#[test]
fn replaying_every_shipped_journal_write_leaves_no_diagnostic_text() {
    let calls = journal_calls();
    let Some(locale) = locale() else { return };
    if calls.is_empty() {
        return;
    }

    let mut log = QuestLog::new();
    let mut added_keys: Vec<String> = Vec::new();
    let mut erased_keys: Vec<String> = Vec::new();
    for (_, kind, args) in &calls {
        match kind {
            ActVerbKind::AddRec => {
                added_keys.push(args[0].clone());
                log.add_rec(&args[0], locale.string(&args[1]), locale.string(&args[2]));
            }
            ActVerbKind::EraseRec => erased_keys.push(args[0].clone()),
            _ => {}
        }
    }

    for record in log.diary().records() {
        assert!(
            !record.text.starts_with("No such string:"),
            "a shipped journal record shows the player a locale diagnostic: {}",
            record.text
        );
        assert!(!record.text.is_empty(), "a shipped journal record is empty");
        assert_eq!(record.flag, SCRIPT_FLAG);
    }
    assert_eq!(log.len(), LIVE_ADDREC_CALLS, "101 distinct quest keys");
    assert_eq!(log.diary().len(), LIVE_ADDREC_CALLS * 2, "a theme each");

    // Every `eraserec` names a key the campaign really adds -- no orphan erases, which would be
    // the other kind of shipped-data rot and is the reason the erases are collected at all.
    erased_keys.sort_unstable();
    erased_keys.dedup();
    assert_eq!(erased_keys.len(), LIVE_ERASEREC_KEYS);
    let orphans: Vec<&String> = erased_keys
        .iter()
        .filter(|key| !added_keys.contains(key))
        .collect();
    assert!(
        orphans.is_empty(),
        "{} eraserec key(s) no addrec ever makes: {orphans:#?}",
        orphans.len()
    );

    // And erasing everything the campaign erases empties exactly those themes.
    for key in &erased_keys {
        assert!(log.erase_rec(key), "{key} was in the log");
    }
    assert_eq!(
        log.len(),
        LIVE_ADDREC_CALLS - LIVE_ERASEREC_KEYS,
        "four quest keys the campaign never erases stay"
    );
}

/// ⭐ Every `add_news(...)` of the campaign names a row of the shipped `news.txt`, and every one of
/// those rows has body text in `locale2.txt`.
///
/// A miss here is louder than a journal miss: `[ДИЗ]` `sub_52EA50` throws `CasusImprovisus` rather
/// than showing a diagnostic. Measured: **8 calls, 6 distinct profiles, 6 of 6 resolve.**
#[test]
fn every_shipped_add_news_names_a_real_profile_with_real_text() {
    let calls = journal_calls();
    if calls.is_empty() {
        return;
    }
    let news_path = game_dir().join("Data_unpacked/kdr_scripts/Scripts/Logic/news.txt");
    let locale2_path = game_dir().join("Data_unpacked/kdr_scripts/Scripts/pol/locale2.txt");
    if !news_path.is_file() || !locale2_path.is_file() {
        eprintln!("skip: news.txt / locale2.txt unavailable");
        return;
    }
    let table = Table::parse("news.txt", &std::fs::read(&news_path).expect("read")).expect("parse");
    let locale2 =
        Locale2::parse("locale2.txt", &std::fs::read(&locale2_path).expect("read")).expect("parse");

    let mut pool = NewsPool::new();
    let mut names: Vec<&str> = Vec::new();
    for (file, kind, args) in &calls {
        if *kind != ActVerbKind::AddNews {
            continue;
        }
        names.push(&args[0]);
        pool.add(&table, &locale2, &args[0])
            .unwrap_or_else(|error| panic!("{file}: {error}"));
    }

    assert_eq!(names.len(), LIVE_ADD_NEWS_CALLS);
    assert_eq!(
        pool.len(),
        LIVE_ADD_NEWS_CALLS,
        "the pool takes duplicates, and `_tom.act` really does add two of its news twice"
    );
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), LIVE_ADD_NEWS_PROFILES);

    for item in pool.items() {
        assert!(
            !item.text.is_empty(),
            "{} has no news.<name>.news text in locale2",
            item.sys_name
        );
        assert!(!item.channel.is_empty(), "{} has no channel", item.sys_name);
        assert!(!item.image.is_empty(), "{} has no image", item.sys_name);
    }
}

// ---------------------------------------------------------------------------
// the change stamp -- what the message pane's «В журнал добавлена запись» reads
// ---------------------------------------------------------------------------

/// A campaign of exactly the two verbs one test needs: `give` adds a journal record the way
/// `_samlee.act`'s `on_talk` does, `take` erases it. Named acts are declared the shipped way,
/// `<name> = <body>.` (`__sys.act`'s `job_join_act = sscene(...)`), with no keyword.
fn stamp_campaign() -> PolRuntime {
    PolRuntime::from_sources(vec![(
        "kdr81.act".to_owned(),
        concat!(
            "give_rec = addrec(kdr81_probe, kdr81_header, kdr81_entry).\n",
            "take_rec = eraserec(kdr81_probe).\n",
            "strigger give_on_turn = on_start_turn : give_rec.\n",
            "strigger give_again = on_end_turn : give_rec.\n",
            "strigger take_on_level = context(nowhere,0) : take_rec.\n",
        )
        .as_bytes()
        .to_vec(),
    )])
}

/// ⭐ KDR-81: the change counter behind the message pane's «В журнал добавлена запись».
///
/// `[ДИЗ]` the increment (`sub_57CBF0`, `++dword_710F24`) lives at the end of `Diary::Add`
/// (`sub_52C780`), and one `addrec` makes exactly TWO `Add`s (`sub_5CB7C0`) — so a fired
/// `addrec` moves the stamp by exactly 2. A repeated `addrec` on the same key runs neither
/// `Add` (`0x5cb7f2`/`0x5cb7f9`), and `eraserec` runs only `Remove`s (`sub_529770`), which
/// carries no increment — so neither moves it. The reader is
/// `GameFormImp::Do` (`sub_569F30`): every 0.35 s it asks [`PolRuntime::journal_changed_since`]
/// and, on a change, posts the line — recon
/// `docs/audit/2026-09-05-kdr81-journal-message-pane.md` §2–3.
///
/// Driven the way the game drives it — a signal, then a frame of the scheduler — and never by
/// touching [`QuestLog`] directly.
#[test]
fn a_fired_addrec_raises_the_stamp_and_nothing_else_does() {
    use kdgame::logic::pol::world::NoWorld;

    let mut campaign = stamp_campaign();
    assert_eq!(
        campaign.journal_stamp(),
        0,
        "a fresh campaign wrote nothing"
    );
    assert!(!campaign.journal_changed_since(0));
    assert_eq!(
        campaign.stats().declarations_skipped,
        0,
        "the test campaign must parse whole: {:?}",
        campaign.stats()
    );

    // The quest is taken: the trigger fires, the act runs on the frame AFTER it was queued (the
    // queue's head starts on one tick and finishes on the next, `sub_5C27D0`'s own rhythm).
    campaign.start_turn();
    assert!(
        campaign.fired().iter().any(|name| name == "give_on_turn"),
        "on_start_turn must fire the trigger; fired: {:?}",
        campaign.fired()
    );
    campaign.tick(0.1, &mut NoWorld);
    campaign.tick(0.1, &mut NoWorld);
    assert_eq!(
        campaign.journal_stamp(),
        2,
        "addrec = two Diary::Add calls, each +1"
    );
    assert!(campaign.journal_changed_since(0));

    // The reader takes its snapshot: the same state must stop reading as "changed".
    let stamp = campaign.journal_stamp();
    campaign.tick(0.1, &mut NoWorld);
    assert!(
        !campaign.journal_changed_since(stamp),
        "a frame with no journal writes must not look like a change"
    );

    // A repeated addrec on the same key is a no-op in the log AND to the pane.
    campaign.end_turn();
    campaign.tick(0.1, &mut NoWorld);
    campaign.tick(0.1, &mut NoWorld);
    assert_eq!(
        campaign.journal_stamp(),
        stamp,
        "a repeated addrec runs no Diary::Add, so the pane must stay quiet"
    );

    // eraserec removes records but posts nothing: `Diary::Remove` has no increment.
    campaign.enter_level("nowhere", 0, &[]);
    campaign.tick(0.1, &mut NoWorld);
    campaign.tick(0.1, &mut NoWorld);
    assert_eq!(
        campaign.journal_stamp(),
        stamp,
        "eraserec never increments; «В журнал добавлена запись» must not appear for it"
    );
    assert!(
        !campaign.journal_changed_since(stamp),
        "nothing since the snapshot changed"
    );
    assert_eq!(campaign.journal().len(), 0, "the key really was erased");
}
