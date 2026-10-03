//! Task A5: the seam between the campaign scripts and the running game.
//!
//! Everything under [`super`] was written, proved by tests and called by nothing. This module is
//! what makes the game call it — the loader, the per-thread singleton, the frame tick and the six
//! places a world fact reaches the condition graph. Plan: `docs/superpowers/plans/
//! 2026-08-16-script-engine-plan.md`, task A5. Spec: `docs/superpowers/specs/
//! 2026-08-16-script-engine.md`.
//!
//! # The load happens BEFORE the game announces a level, and that is not a preference
//!
//! A signal is an impulse and a condition only notifies its trigger **on a change**
//! ([`super::cond`]'s `cond_set_internal`). The graph's own build pass settles every node quietly
//! (the same module's `cond_init_all`). So a condition that is already true when the graph is built
//! has no edge left to give, and its trigger never fires — not late, never.
//!
//! `strigger start_game = context(h_house,0) & hero(player) : …` is exactly that shape. If the game
//! could announce `h_house` before the scripts were parsed, the whole first scene of the campaign
//! would be dead, and **no automatic check would notice**: every unit test would still pass, the
//! registry would still hold 400-odd triggers, and the log would simply be quiet.
//!
//! Two things guarantee the order here, and they are deliberately belt and braces:
//!
//! * [`init`] is called from the port's `Shell` constructor
//!   ([`crate::shell::app::run`]), before any route is built — which is where the original does it
//!   (`sub_5C8420`, reached from `sub_4AE070`);
//! * [`with`] loads on first touch, so a caller that never went through `Shell` — every test, and
//!   `GameScene::load` — still gets a registry that was built before its own call ran.
//!
//! # The per-thread singleton
//!
//! ≙ the quest-server singleton `dword_711328` and the act-queue singleton `dword_7112C0`: one of
//! each per process, built once, never rebuilt per level. The port makes them per THREAD rather
//! than per process for two reasons, one forced and one welcome:
//!
//! * forced — an [`ActQueue`] holds `Box<dyn Act>`, and [`super::act::Act`] is not `Send`, so a
//!   `static Mutex<…>` would not compile without putting a thread-safety bound on an interface
//!   recovered from a single-threaded engine;
//! * welcome — the game runs its logic on one thread, so per-thread and per-process are the same
//!   thing at run time, while `cargo test` gives every test its own thread and therefore its own
//!   clean campaign, with no shared-state ordering between tests.
//!
//! # Where the acts' effects come from
//!
//! Task A4's verbs are stubs: they log their call and finish. That is enough for `spawnz` or `say`,
//! whose effects belong to later sessions — but not for `inc`. A scheduler that runs
//! `trigger inc_nturns = on_start_turn : inc(nturns);` without moving `nturns` cannot be told apart
//! from one that never ran at all, and "cannot be told apart" is precisely the defect this task
//! exists to close. So [`PolRuntime::tick`] reads the new [`ActEvent`]s back and applies the five
//! COUNTER verbs (`apply_counter_verb`), the three JOURNAL verbs (`apply_journal_verb`), the three
//! HERO verbs (`apply_hero_verb`, сцена спасения Томаса) and
//! `qsend` ([`Registry::quest_apply_act_log`]). Every other verb stays a stub.
//!
//! This is a seam, not a design: sessions C and D hand the acts a world, and when they do, this
//! function goes away with them.
//!
//! # The journal's texts are resolved HERE, by the act, not by the journal
//!
//! `[ДИЗ]` `sub_630A00` — `PoL::JournalAct`'s add path — calls `sub_6300E0` twice (`0x630a31`,
//! `0x630a47`), each of which is `sub_5C6100()` → `sub_5C5A20(out, key)`, and only then pushes
//! `key`, `header_text`, `entry_text` into `sub_5CB7C0` (`0x630a4f`–`0x630a60`). So the locale is
//! asked by the ACT, twice, and what reaches [`super::journal::QuestLog::add_rec`] is already TEXT.
//! That is why [`PolRuntime`] carries a [`Locale`]: without it `addrec` would file locale KEYS in
//! the quest log and the player would read `bartolomiu_2_header` where the original shows
//! «Союз обездоленных.».
//!
//! The same reasoning puts `news.txt` and `locale2.txt` here: `[ДИЗ]` `sub_6308C0`
//! (`PoL::AddNewsAct::Do`) drops an empty name (`0x6308c9 string::empty()` / `0x6308d1 jne`) and
//! otherwise hands the name to the pool, which reads its row out of the table and its text out of
//! `locale2` (`sub_52F270`). Three shipped files, loaded once, beside the campaign — see
//! [`ScriptData`].

use super::act::{ActEvent, ActResolver};
use super::ast::{ActExpr, ActVerbKind, Arg};
use super::counter::CounterId;
use super::journal::{NewsPool, QuestLog, NEWS_TABLE};
use super::parse::parse;
use super::registry::{Registry, RegistryBuilder};
use super::saves::{
    PolSaveError, SaveCond, SaveCounter, SaveJournal, SavePol, SaveQuest, SaveTask, SaveTrigger,
};
use super::sched::ActQueue;
use super::signal::SignalKind;
use super::world::ScriptWorld;
use crate::logic::locale::Locale;
use crate::logic::locale2::Locale2;
use crate::logic::table::Table;
use crate::logic::tables::load_logic_table;
use crate::shell::Assets;
use std::cell::{Cell, RefCell};

mod bring;
mod flow;
mod global;
mod save;
mod state;
mod verbs;

pub use self::global::*;
use self::state::*;
use self::verbs::*;

/// Logical directory the campaign's scripts live in. The original enumerates it with a real
/// `FindFirstFile` and `std::sort`s the result; [`Assets::list_directory`] is the port's listing and
/// is already sorted, and [`RegistryBuilder::build`] sorts again regardless.
pub const ACTS_DIRECTORY: &str = "Scripts/acts";

/// **N5.** How far one bring delivery has got. ≙ the two halves of `sub_629260`/`sub_629330`
/// that the original runs inside the talk signal's notify walk; recon
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BringStage {
    /// Поднимаем половину «нашёл» — `sub_629260`: импульс `BringSignal`, который ставит акт
    /// `on pre_success` квеста, если тот есть.
    Found,
    /// Половина поднята; ждём, пока `on pre_success` доиграет (`sub_625B20` качает очередь
    /// изнутри обработчика) — в порту это [`Self::drain_pre_success`] шагом выше.
    FoundWait,
    /// Вопрос `qqs_want_give_item` (`sub_550A90`) поднят; ждём ответа.
    Ask,
}

/// **N5.** One queued `bring(item, who)` delivery. The original asks for every bring task in
/// turn, one modal question after another (samlee carries three such quests at once), so the
/// deliveries queue instead of one field.
#[derive(Debug, Clone, PartialEq, Eq)]
struct BringDelivery {
    task: super::task::TaskNodeId,
    item: String,
    who: String,
    stage: BringStage,
}

/// Extension of a campaign script.
pub const ACT_EXTENSION: &str = ".act";

/// What one load of `Scripts/acts/` produced — the numbers the boot log prints.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoadStats {
    /// How many `.act` files the directory listing offered.
    pub files_found: usize,
    /// How many of them were read and parsed. A file that cannot be READ is counted as found and
    /// not as parsed; a file that parses badly is still parsed, because the parser never fails —
    /// it drops the declaration it choked on and records it.
    pub files_parsed: usize,
    /// Declarations the parser had to drop, summed over every file.
    pub declarations_skipped: usize,
    pub triggers: usize,
    pub counters: usize,
    pub conditions: usize,
    pub quests: usize,
    /// References that resolved to nothing. Not fatal — see [`Registry::unresolved`].
    pub unresolved: usize,
    /// Names declared twice. Shipped data does this once, on purpose.
    pub duplicates: usize,
}

/// The three shipped files the acts read while they run, loaded once beside the campaign.
///
/// Not a structure of the original: there they are three independent lazy singletons
/// (`sub_5C6100` for `locale.txt`, `sub_5C31D0` for `locale2.txt`, the `news` reader's own table),
/// asked for by whichever act needs them. The port groups them because they share a lifetime —
/// loaded by the `Shell`, never re-read — and because grouping keeps the applier's signature down
/// to one borrow per side.
#[derive(Debug, Default)]
pub struct ScriptData {
    /// `Scripts/pol/locale.txt` — what `addrec`'s two key arguments resolve through
    /// (`sub_5C5A20`), and what `say(...)` will read when session E gives it a window.
    pub locale: Locale,
    /// `Scripts/pol/locale2.txt` — where a news item's body text comes from (`sub_52F270`).
    pub locale2: Locale2,
    /// `Scripts/Logic/news.txt` — the profile `add_news(<sys_name>)` names. `None` when the file is
    /// absent, which makes every `add_news` a logged miss instead of a panic.
    pub news: Option<Table>,
}

/// The campaign, loaded, plus the queue that runs what it fires.
///
/// ≙ the pair of singletons `dword_711328` (the quest server, which owns every persistent `PoL::`
/// object) and `dword_7112C0` (the act queue). They are one object here because nothing in the port
/// needs one without the other and because the pump between them — "a trigger fired, queue its
/// act" — has to happen in one place or not at all.
///
/// The quest log and the news pool sit here for the same reason and on the recon's own instruction
/// (`docs/audit/m8/recon-journal.md`, the module doc of [`super::journal`]): their only writers are
/// three act verbs, and the one place an act's effect becomes a fact is
/// [`PolRuntime::apply_new_effects`].
#[derive(Debug)]
pub struct PolRuntime {
    registry: Registry,
    queue: ActQueue,
    stats: LoadStats,
    /// How many [`ActEvent`]s of the queue's log have already had their effects applied.
    applied: usize,
    /// Every trigger that has fired since load, in order, by name — the acceptance trace, and what
    /// a test asserts on instead of scraping stderr.
    fired: Vec<String>,
    /// The level [`Self::enter_level`] last announced, so [`Self::leave_level`] does not have to be
    /// told and cannot disagree.
    level: Option<String>,
    /// ≙ `DiaryManagerImp` (`0x70FC04`) + the key map `dword_711340`.
    journal: QuestLog,
    /// ≙ `dword_710F24`: the "the diary changed" counter. `Diary::Add`
    /// (`sub_52C780`) ends in the notification + `sub_57CBF0()` — `++dword_710F24` — and one
    /// `addrec` makes exactly two `Add`s (`sub_5CB7C0`), so a fired `addrec` moves this by 2;
    /// `Diary::Remove` (`sub_529770`) carries no increment, so `eraserec` leaves it alone. The
    /// reader is the level form (`GameFormImp::Do`, `sub_569F30`): every 0.35 s it compares this
    /// against its snapshot (`sub_57CBD0` over `dword_710F20`) and posts «В журнал добавлена
    /// запись» to the message pane. Recon:
    /// `docs/audit/2026-09-05-kdr81-journal-message-pane.md` §2–3.
    journal_stamp: u64,
    /// ≙ `NewsInfoPoolImp` (`0x70FBE8`).
    news: NewsPool,
    /// ≙ the three dictionaries the verbs above read. Empty until [`PolRuntime::load_data`] runs.
    data: ScriptData,
    /// **E2:** сколько разговоров начато — ≙ счётчику `QuestServer+148` (`[ДИЗ]` `0x5D0551
    /// inc dword ptr [ebx+0x94]`). Что оригинал делает с этим числом, разведка не установила;
    /// здесь оно — наблюдаемый выход тракта [`PolRuntime::talk`].
    talks: u64,
    /// **N5:** bring-выдачи в порядке очереди — вторая половина тракта разговора. Пустеет
    /// только через ответы мира; см. [`PolRuntime::pump_bring_deliveries`].
    bring_pending: Vec<BringDelivery>,
}
