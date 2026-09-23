//! Task A5: the seam between the campaign scripts and the running game.
//!
//! Everything under [`super`] was written, proved by tests and called by nothing. This module is
//! what makes the game call it — the loader, the per-thread singleton, the frame tick and the six
//! places a world fact reaches the condition graph. Plan: `docs/superpowers/plans/
//! 2026-08-16-script-engine-plan.md`, task A5. Spec: `docs/superpowers/specs/
//! 2026-08-16-script-engine.md`.
//!
//! # ⭐ The load happens BEFORE the game announces a level, and that is not a preference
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
//! HERO verbs (`apply_hero_verb`, ⭐ сцена спасения Томаса) and
//! `qsend` ([`Registry::quest_apply_act_log`]). Every other verb stays a stub.
//!
//! This is a seam, not a design: sessions C and D hand the acts a world, and when they do, this
//! function goes away with them.
//!
//! # ⭐ The journal's texts are resolved HERE, by the act, not by the journal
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

/// Logical directory the campaign's scripts live in. The original enumerates it with a real
/// `FindFirstFile` and `std::sort`s the result; [`Assets::list_directory`] is the port's listing and
/// is already sorted, and [`RegistryBuilder::build`] sorts again regardless.
pub const ACTS_DIRECTORY: &str = "Scripts/acts";

/// ⭐ **N5.** How far one bring delivery has got. ≙ the two halves of `sub_629260`/`sub_629330`
/// that the original runs inside the talk signal's notify walk; recon
/// `docs/audit/recon-bring-tract.md` §3, §5.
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

/// ⭐ **N5.** One queued `bring(item, who)` delivery. The original asks for every bring task in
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
    /// ⭐ **KDR-81** ≙ `dword_710F24`: the "the diary changed" counter. `Diary::Add`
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
    /// ⭐ **E2:** сколько разговоров начато — ≙ счётчику `QuestServer+148` (`[ДИЗ]` `0x5D0551
    /// inc dword ptr [ebx+0x94]`). Что оригинал делает с этим числом, разведка не установила;
    /// здесь оно — наблюдаемый выход тракта [`PolRuntime::talk`].
    talks: u64,
    /// ⭐ **N5:** bring-выдачи в порядке очереди — вторая половина тракта разговора. Пустеет
    /// только через ответы мира; см. [`PolRuntime::pump_bring_deliveries`].
    bring_pending: Vec<BringDelivery>,
}

impl PolRuntime {
    /// Parse every `Scripts/acts/*.act` and build the registry. ≙ the script load in the `Shell`
    /// constructor `sub_5C8420`.
    #[must_use]
    pub fn load(assets: &Assets) -> PolRuntime {
        let listing = assets.list_directory(ACTS_DIRECTORY);
        let mut sources = Vec::new();
        let mut files_found = 0;
        for logical in listing {
            if !logical.ends_with(ACT_EXTENSION) {
                continue;
            }
            files_found += 1;
            let path = assets.asset(&logical);
            match std::fs::read(&path) {
                Ok(bytes) => sources.push((file_name(&logical), bytes)),
                Err(error) => eprintln!("kdr pol: {logical} could not be read ({error})"),
            }
        }
        let mut runtime = PolRuntime::from_sources(sources);
        runtime.stats.files_found = files_found;
        runtime.load_data(assets);
        runtime
    }

    /// Read the three dictionaries the acts consult while they run. ≙ the lazy singletons
    /// `sub_5C6100` (`locale.txt`), `sub_5C31D0` (`locale2.txt`) and the `news` reader's table.
    ///
    /// Separate from [`PolRuntime::from_sources`] on purpose: a campaign can be built out of text
    /// with no game directory in sight, and every test that does so still gets a runtime whose
    /// journal verbs work — they simply resolve every key to the original's own miss diagnostic,
    /// `No such string: <key>` (`[ДИЗ]` `0x5c5a3d`).
    ///
    /// None of the three is fatal by absence, and that is the original's behaviour rather than a
    /// convenience: a missing `locale2.txt` blanks every localized name (`sub_5C31A0` returns the
    /// empty string), and a missing phrase prints its own miss.
    pub fn load_data(&mut self, assets: &Assets) {
        self.data.locale = match Locale::load(assets) {
            Ok(locale) => locale,
            Err(error) => {
                eprintln!("kdr pol: no Scripts/pol/locale.txt, journal entries will read as misses: {error}");
                Locale::default()
            }
        };
        self.data.locale2 = Locale2::load_or_empty(assets);
        self.data.news = match load_logic_table(assets, NEWS_TABLE) {
            Ok(table) => Some(table),
            Err(error) => {
                eprintln!(
                    "kdr pol: no Scripts/Logic/news.txt, add_news will find no profile: {error}"
                );
                None
            }
        };
    }

    /// The same over sources already in memory — what a test builds a campaign out of.
    ///
    /// `name` is the file name the registry sorts and reports by; `bytes` is the file verbatim,
    /// CP1251 and all ([`parse`] owns the decoding).
    #[must_use]
    pub fn from_sources(sources: Vec<(String, Vec<u8>)>) -> PolRuntime {
        let mut builder = RegistryBuilder::new();
        let mut files_parsed = 0;
        let mut declarations_skipped = 0;
        for (name, bytes) in sources {
            let script = parse(&bytes);
            declarations_skipped += script.skipped.len();
            files_parsed += 1;
            builder.add_file(name, script);
        }
        let registry = builder.build();
        let stats = LoadStats {
            files_found: files_parsed,
            files_parsed,
            declarations_skipped,
            triggers: registry.trigger_count(),
            counters: registry.counter_count(),
            conditions: registry.condition_count(),
            quests: registry.quest_count(),
            unresolved: registry.unresolved().len(),
            duplicates: registry.duplicates().len(),
        };
        PolRuntime {
            registry,
            queue: ActQueue::new(),
            stats,
            applied: 0,
            fired: Vec::new(),
            level: None,
            journal: QuestLog::new(),
            journal_stamp: 0,
            news: NewsPool::new(),
            data: ScriptData::default(),
            talks: 0,
            bring_pending: Vec::new(),
        }
    }

    /// The numbers of the load.
    #[must_use]
    pub fn stats(&self) -> &LoadStats {
        &self.stats
    }

    /// The registry, for a caller that wants to read a counter or a trigger's state.
    #[must_use]
    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// The scheduler, for a caller that wants to read the act log back.
    #[must_use]
    pub fn queue(&self) -> &ActQueue {
        &self.queue
    }

    /// The quest log — what the `journal` tab of `JournalScreen` will draw.
    #[must_use]
    pub fn journal(&self) -> &QuestLog {
        &self.journal
    }

    /// ⭐ KDR-118: показ темы и её записи ГАСИТ бит 0 «непрочитано» у обеих записей.
    ///
    /// ≙ `[ДИЗ]` гашение стоит в показывателях листа дневника: `0x591DA3` (`sub_591CE0`,
    /// показ записи) и `0x593250` (`sub_593180`, показ темы) — оба
    /// `and dword ptr [запись + флаг], 0FFFFFFFEh`. Ими жив индикатор `journal_update`
    /// (`sub_58D960` — «в дневнике есть запись с `flag & 1`»), а сами биты пишет `addrec`
    /// единицей (`recon-journal.md` §4.1 — `mov dword ptr [..], 1`).
    pub fn journal_mark_shown(&mut self, theme_id: i32, entry_id: i32) {
        let diary = self.journal.diary_mut();
        diary.mark_shown(theme_id);
        diary.mark_shown(entry_id);
    }

    /// ⭐ **KDR-81** ≙ reading `dword_710F24`: how many `Diary::Add`s have happened. The snapshot
    /// is the reader's business — in the original `sub_57CC60` writes the level form's own
    /// `dword_710F20`, and here the scene keeps its copy of this number.
    #[must_use]
    pub fn journal_stamp(&self) -> u64 {
        self.journal_stamp
    }

    /// ≙ `sub_57CBD0`: has any `addrec` actually added records since `stamp`? The pane reader
    /// asks this every 0.35 s; `eraserec` never makes the answer yes (see
    /// [`Self::journal_stamp`]).
    #[must_use]
    pub fn journal_changed_since(&self, stamp: u64) -> bool {
        self.journal_stamp != stamp
    }

    /// The news the campaign has handed out — what the `NewsSheet` tab will draw.
    #[must_use]
    pub fn news(&self) -> &NewsPool {
        &self.news
    }

    /// ⭐ TD-J03: показанная новость становится прочитанной — шов листа новостей
    /// журнала (маркер стоит в показывателе, как гашение бита дневника выше).
    pub fn news_mark_shown(&mut self, index: usize) {
        self.news.mark_shown(index);
    }

    /// ⭐ KDR-147 J1 ≙ `sub_52E960` — перечитать пул новостей из `news.txt` по фильтру
    /// (episode, phase). Разведдок: `docs/audit/2026-09-19-journal-full-recon.md` §2 —
    /// это ПЕРВЫЙ из трёх путей наполнения пула в оригинале (наблюдатель спавнера,
    /// события 1 «вход на уровень» и 2 «смена фазы»); порт до сих пор знал только
    /// `add_news` (второй путь), поэтому J на старте показывал пустой лист.
    ///
    /// Эпизод и фазу читает ВЫЗЫВАЮЩИЙ (в оригинале — из слотов 2 и 4 спавнера
    /// `dword_70FD74`, в порту — [`crate::logic::campaign::Campaign`]; см.
    /// [`refresh_news_if_loaded`]). Отсутствие `news.txt` — не ошибка: это тот же
    /// «logged miss», что и у [`Self::debug_add_news`].
    pub fn news_refresh(&mut self, episode: i32, phase: i32) {
        let Some(table) = self.data.news.clone() else {
            return;
        };
        if let Err(error) = self
            .news
            .refresh(&table, &self.data.locale2, episode, phase)
        {
            eprintln!("kdr pol: news refresh refused: {error}");
            return;
        }
        eprintln!(
            "kdr pol: news pool refreshed for episode {episode} phase {phase} — {} item(s)",
            self.news.len()
        );
    }

    /// ⭐ TD-Q05b (мост TD-F03): спавн тела группы на текущем уровне — добавить
    /// наблюдаемого в каждый eliminate. Вызывает сцена при входе и спавнах.
    pub fn eliminate_spawn(&mut self, sys_name: &str, group: &str) {
        self.registry.eliminate_spawn(sys_name, group);
    }

    /// ⭐ TD-Q05b (мост TD-F03): деструкция сущности (не on_dead — другой словарь!).
    pub fn eliminate_destroy(&mut self, sys_name: &str) {
        self.registry.eliminate_destroy(sys_name);
    }

    /// ⭐ TD-J03 test seam: завести новость в пул тем же путём, что акт `add_news`
    /// (таблица + локаль — те же поля данных кампании).
    #[doc(hidden)]
    pub fn debug_add_news(&mut self, sys_name: &str) -> bool {
        let Some(table) = self.data.news.clone() else {
            return false;
        };
        self.news.add(&table, &self.data.locale2, sys_name).is_ok()
    }

    /// ⭐ KDR-147 P9 волна 1, тестовый шов: подложить таблицу `news.txt` тем же полем
    /// [`ScriptData::news`], каким [`PolRuntime::load_data`] кладёт настоящую, — чтобы
    /// parity-тест сейва мог наполнить пул новостей `debug_add_news` без игрового каталога.
    #[doc(hidden)]
    pub fn debug_set_news_table(&mut self, table: Table) {
        self.data.news = Some(table);
    }

    /// Тестовый шов: размер пула новостей — проверить, что отложенный
    /// [`refresh_news_if_loaded`] действительно исполнился хвостом [`with`].
    #[doc(hidden)]
    #[must_use]
    pub fn debug_news_len(&self) -> usize {
        self.news.len()
    }

    // -----------------------------------------------------------------------
    // ⭐ TD-J06: пользовательский дневник — команды 5/6 контроллера `sub_58ED90`.
    // -----------------------------------------------------------------------

    /// ≙ `sub_58ED90` команда 5 (принять заголовок): запись с `parent = 0` и **flag = 0**
    /// (`[ДИЗ]` `v31 = 0` / `v36 = 0` в декомпиляте — стековая запись пользователя несёт
    /// ноль, тогда как `addrec` пишет единицу, [`SCRIPT_FLAG`]). Ноль в бите 0 значит:
    /// пользовательская запись никогда не «непрочитана» и `journal_update` на неё не
    /// отвечает — так у оригинала, отдельного хранилища под пользователя нет, та же
    /// общая список дневника.
    ///
    /// Возвращает id новой темы (`Diary::Add` → `++last_id`), чтобы сцена выбрала её
    /// ([`Diary::add`]'s own doc). Ид всегда ≥ 1, `0` тем и так не бывает.
    pub fn journal_add_user_theme(&mut self, text: &str) -> i32 {
        self.journal
            .diary_mut()
            .add(crate::logic::pol::journal::THEME_PARENT, text, 0)
    }

    /// ≙ `sub_58ED90` команда 6 (принять текст): запись с `parent = id выбранной темы`
    /// и flag = 0 (см. [`Self::journal_add_user_theme`]). Возвращает id новой записи.
    pub fn journal_add_user_entry(&mut self, theme_id: i32, text: &str) -> i32 {
        self.journal.diary_mut().add(theme_id, text, 0)
    }

    /// ≙ «удалить» команд 1/3: слот 1 менеджера, `sub_529770` — убрать запись и всё, что
    /// под ней (тема уносит свои записи). Вопрос `jf_can_erase_theme`/`jf_can_erase_entry`
    /// задаёт ВЫЗЫВАЮЩИЙ (`sub_550A90` стоит в `sub_58ED90` ПЕРЕД слотом удаления) — здесь
    /// только само удаление, отдельных защит у сценарных записей нет: оригинал спросит
    /// и удалит любую выбранную.
    pub fn journal_remove(&mut self, id: i32) {
        self.journal.diary_mut().remove(id);
    }

    /// The three dictionaries the acts read.
    #[must_use]
    pub fn data(&self) -> &ScriptData {
        &self.data
    }

    /// Every trigger that has fired since load, oldest first.
    #[must_use]
    pub fn fired(&self) -> &[String] {
        &self.fired
    }

    /// One counter by name, or `None` when the campaign declares no such counter.
    #[must_use]
    pub fn counter(&self, name: &str) -> Option<i32> {
        self.registry
            .counter_by_name(name)
            .map(|id| self.registry.counter_value(id))
    }

    /// The level currently announced to `context(...)`.
    #[must_use]
    pub fn level(&self) -> Option<&str> {
        self.level.as_deref()
    }

    /// One line of the boot log — parsed files and what came out of them.
    pub fn log_load(&self) {
        let stats = &self.stats;
        eprintln!(
            "kdr pol: {} of {} script(s) parsed -- {} trigger(s), {} counter(s), {} quest(s), \
             {} condition node(s); {} unresolved name(s), {} duplicate name(s), \
             {} dropped declaration(s)",
            stats.files_parsed,
            stats.files_found,
            stats.triggers,
            stats.counters,
            stats.quests,
            stats.conditions,
            stats.unresolved,
            stats.duplicates,
            stats.declarations_skipped,
        );
    }

    /// ⭐ **KDR-147 P9 волна 1** — снять живое состояние кампании в сериализуемый снимок
    /// [`super::saves::SavePol`]. ≙ Persistent-половина кусков §1.1 проекта сейвов:
    /// `logic_news` + `logic_diary` напрямую и носитель «PoL::Persistent» (Trigger.fired,
    /// Counter.value, Cond-узлы, Quest, Task, eliminate-наблюдаемые, зеркала мира).
    ///
    /// Вызов гейтится «миром осел» (§4 проекта): очередь актов, `fired`-журнал и
    /// bring-выдачи к этому моменту пусты и в файл не идут — снимать можно в любой момент
    /// такого покоя, снимок консистентен.
    ///
    /// Счётчики и триггеры идут ПОИМЁННО, условия/квесты/задачи — ПОИНДЕКСНО (§3.5 проекта);
    /// состав и то, что НЕ сохраняется, — в доке [`super::saves`].
    #[must_use]
    pub fn snapshot(&self) -> SavePol {
        SavePol {
            counters: self
                .registry
                .counters
                .iter()
                .filter_map(|node| {
                    node.name.as_ref().map(|name| SaveCounter {
                        name: name.clone(),
                        value: node.value,
                    })
                })
                .collect(),
            triggers: self
                .registry
                .triggers
                .iter()
                .map(|node| SaveTrigger {
                    name: node.name.clone(),
                    fired: node.fired,
                })
                .collect(),
            conditions: self
                .registry
                .conditions
                .iter()
                .map(|node| SaveCond {
                    initial: node.initial,
                    internal: node.internal,
                    state: node.state,
                    enabled: node.enabled,
                })
                .collect(),
            quests: self
                .registry
                .quests
                .iter()
                .map(|slot| SaveQuest {
                    enabled: slot.node.enabled,
                    master: slot.node.master,
                    state: slot.node.state,
                    task_states: slot.node.task_states,
                    short_circuit: slot.node.short_circuit,
                    pre_success_talk: slot.node.pre_success_talk,
                })
                .collect(),
            tasks: self
                .registry
                .task_nodes
                .iter()
                .map(|node| SaveTask {
                    internal: node.internal(),
                    published: node.published(),
                    enabled: node.enabled(),
                    condition_owned: node.condition_owned,
                    watched: node.watched.clone(),
                })
                .collect(),
            context_level: self.registry.level.clone(),
            context_phase: self.registry.phase,
            context_episode: self.registry.episode,
            heroes: self.registry.heroes.clone(),
            corpses: self.registry.corpses.clone(),
            journal: SaveJournal {
                last_id: self.journal.diary().last_id(),
                records: self.journal.diary().records().to_vec(),
                keys: self
                    .journal
                    .keys()
                    .filter_map(|key| self.journal.find(key).map(|entry| (key.to_owned(), entry)))
                    .collect(),
            },
            journal_stamp: self.journal_stamp,
            news: self.news.items().to_vec(),
            talks: self.talks,
        }
    }

    /// ⭐ **KDR-147 P9 волна 1** — перезаписать живое состояние кампании из снимка.
    /// Решение (а) проекта §5: лоад = пересборка реестра обычным путём + перезапись
    /// живых полей; этот метод — вторая половина, вызывает его [`runtime::restore`]
    /// (модульный вход) поверх РАНЕЕ пересобранного реестра. `reset` здесь не живёт:
    /// сброс живой игры между «пересобрать» и «перезаписать» потерял бы состояние.
    ///
    /// Перезапись ТИХАЯ: поля пишутся напрямую, без `counter_set`/`set_context`/
    /// `cond_set_enabled` и прочих нотификаций — лоад не имеет права поднять граф и
    /// переиграть одноразовые `strigger` (тест-приёмка 2 §6). Производные состояния
    /// (публикации условий, зеркала задач) не пересчитываются — они сами в файле.
    ///
    /// # Errors
    /// [`PolSaveError`] с первым не сошедшимся поиндексным куском — сейв от другой
    /// кампании (другой набор `.act`) смешивать нельзя, ≙ `Wrong save version`.
    pub fn apply_save(&mut self, save: &SavePol) -> Result<(), PolSaveError> {
        if save.conditions.len() != self.registry.condition_count() {
            return Err(PolSaveError::Conditions {
                saved: save.conditions.len(),
                registry: self.registry.condition_count(),
            });
        }
        if save.quests.len() != self.registry.quest_count() {
            return Err(PolSaveError::Quests {
                saved: save.quests.len(),
                registry: self.registry.quest_count(),
            });
        }
        if save.tasks.len() != self.registry.task_node_count() {
            return Err(PolSaveError::Tasks {
                saved: save.tasks.len(),
                registry: self.registry.task_node_count(),
            });
        }
        // Счётчики — поимённо: прямо в `+16`, гейты и `initial` остаются от разбора.
        for saved in &save.counters {
            if let Some(id) = self.registry.counter_by_name(&saved.name) {
                self.registry.counters[id.index()].value = saved.value;
            }
        }
        // Триггеры — поимённо: `fired` восстановлен ДО первого сигнала, поэтому
        // одноразовый `strigger` из сейва не срабатывает второй раз.
        for saved in &save.triggers {
            if let Some(id) = self.registry.trigger_by_name(&saved.name) {
                self.registry.triggers[id.index()].fired = saved.fired;
            }
        }
        for (index, cond) in save.conditions.iter().enumerate() {
            let node = &mut self.registry.conditions[index];
            node.initial = cond.initial;
            node.internal = cond.internal;
            node.state = cond.state;
            node.enabled = cond.enabled;
        }
        for (index, quest) in save.quests.iter().enumerate() {
            let node = &mut self.registry.quests[index].node;
            node.enabled = quest.enabled;
            node.master = quest.master;
            node.state = quest.state;
            node.task_states = quest.task_states;
            node.short_circuit = quest.short_circuit;
            node.pre_success_talk = quest.pre_success_talk;
        }
        for (index, task) in save.tasks.iter().enumerate() {
            let node = &mut self.registry.task_nodes[index];
            node.restore_state(task.internal, task.published, task.enabled);
            node.condition_owned = task.condition_owned;
            node.watched = task.watched.clone();
        }
        // Зеркала мира — напрямую, тихо (см. док полей в [`super::registry`]).
        self.registry.level = save.context_level.clone();
        self.registry.phase = save.context_phase;
        self.registry.episode = save.context_episode;
        self.registry.heroes = save.heroes.clone();
        self.registry.corpses = save.corpses.clone();
        // Дневник и новости — целиком, вместе со штампами (тихие `restore` journal.rs).
        self.journal.restore(
            save.journal.last_id,
            save.journal.records.clone(),
            save.journal.keys.clone(),
        );
        self.news.restore(save.news.clone());
        self.journal_stamp = save.journal_stamp;
        self.talks = save.talks;
        // Двойник зеркала `context(...)`: [`Self::enter_level`] пишет оба, лоад обязан тоже.
        self.level = if save.context_level.is_empty() {
            None
        } else {
            Some(save.context_level.clone())
        };
        Ok(())
    }

    // -- world facts --------------------------------------------------------

    /// A level was entered: announce it to `context(...)` and the squad to `hero(...)`.
    ///
    /// ⚠️ **Order inside this call is load-bearing.** The heroes go in FIRST and the context LAST,
    /// so that `context(h_house,0) & hero(player)` gets its rising edge from the context — the fact
    /// that actually changed. Announcing the context first and the squad second would work just as
    /// well for this particular `&`, but not for a script that only names a context: that node
    /// would go true, notify, and the `hero` side would still be false. Putting the level last
    /// means the level change is always the edge, which is what "entering a level" means.
    pub fn enter_level(&mut self, level: &str, phase: i32, heroes: &[String]) {
        for hero in heroes {
            self.registry.set_hero(hero, true);
        }
        self.registry.set_context(level, phase);
        self.level = Some(level.to_ascii_lowercase());
        self.pump();
        // ⭐ TD-Q05b ≙ `62CBF0/62CED0`: eliminate-задачи живут только на своём уровне.
        self.registry.eliminate_level(level);
    }

    /// The squad is leaving `level` for `destination`. ≙ `ONLEAVELEVEL_SIGNAL`, the bus's `kind=11`.
    ///
    /// The second argument is the DESTINATION: `a_system.act:137` writes
    /// `on_leave_level(pd_5floor,plaza) | on_leave_level(pd_5floor,…)`, which only reads as
    /// "leaving pd_5floor towards plaza". A one-argument node ignores it
    /// ([`super::signal::SignalSpec::matches`]).
    pub fn leave_level(&mut self, level: &str, destination: Option<&str>) {
        self.registry
            .signal_about(SignalKind::LeaveLevel, level, destination);
        self.pump();
    }

    /// ⭐ Волна 4: доиграть мгновенные акты очереди — те, что завершаются при нулевом
    /// времени (`Timing::Instant`: сбросы счётчиков, `addrec`, новости). Сцена зовёт это
    /// на УХОДЕ с карты, сразу после [`Self::leave_level`] и ДО постройки сцены
    /// назначения: акты сигнала ухода (`clear_nturns_a` = `on_leave_level(china_town) … :
    /// reset(nturns)`) обязаны лечь в счётчики раньше, чем новый уровень объявит свой
    /// `context` — иначе составное условие `_doors.act` вида `context(L) & nturns = 1 &
    /// c > 0` перевзводится на входе устаревшей единицей (счётчик ещё держит `1`
    /// прошлого визита) и дверь переигрывает анимацию: по два акта `open(door_08)` на
    /// каждый вход (живой прогон, волна 4; у оригинала `nturns = 1` даёт ОДИН акт на
    /// визит).
    ///
    /// Останавливается на первом акте, которому нужно реальное время (окно реплики, сцена,
    /// ожидание) — его доигрывает обычный [`Self::tick`]; `NoWorld`-мир здесь безопасен,
    /// потому что мгновенные акты мир не трогают.
    ///
    /// ⭐ **Волна 4-хвост: только СВОИ акты.** Флеш играет весь мгновенный префикс очереди,
    /// включая чужие — так он схлопывал транзиент `1 -> 2 -> 0` счётчика `nturns` в один
    /// синхронный вызов: ставший позади стартовой сцены `inc(nturns)` закончившегося хода
    /// и сигналный `reset(nturns)` уходили в счётчик в ОДНОМ кадре, и ни один наблюдатель
    /// между кадрами двойки не видел (`ending_a_turn` красный, регресс c0cb1009). У
    /// оригинала `sub_5C27D0` гоняет только ГОЛОВУ очереди: чужие акты — по кадру и уже
    /// после смены уровня. Поэтому сцены зовут [`Self::leave_level_flushing_signal`], где
    /// граница чужого префикса снята до сигнала, а этот метод остаётся целиком (`mark = 0`)
    /// для тестов и вызовов с заведомо пустой очередью.
    pub fn flush_instant(&mut self, world: &mut dyn ScriptWorld) {
        self.flush_instant_since(world, 0);
    }

    /// [`Self::flush_instant`] с границей: играет только суффикс очереди с позиции `mark` —
    /// акты, поставленные самим сигналом (и каскадом за ним), — и не двигает чужой префикс
    /// `[0..mark)`: тот снимается с головы ([`ActQueue::split_off_prefix`]), переживает
    /// флеш нетронутым и возвращается на место ([`ActQueue::prepend`]).
    pub fn flush_instant_since(&mut self, world: &mut dyn ScriptWorld, mark: usize) {
        let prefix = self.queue.split_off_prefix(mark);
        let mut guard = 0_usize;
        while !self.queue.is_empty() && guard < 256 {
            guard += 1;
            let before = self.queue.len();
            // Два такта на голову — `start`, затем `update`: мгновенный акт (`Timing::Instant`)
            // завершается ко второму (`Act::is_done` спрашивается перед `update`, never merged).
            self.queue.tick(0.0, world);
            if self.queue.len() < before {
                self.pump();
                self.apply_new_effects();
                continue;
            }
            self.queue.tick(0.0, world);
            if self.queue.len() < before {
                self.pump();
                self.apply_new_effects();
                continue;
            }
            // Голова суффикса требует реального времени (окно реплики, сцена, ожидание) —
            // её доигрывает обычный [`Self::tick`] кадрового насоса, в общем порядке.
            break;
        }
        self.queue.prepend(prefix);
    }

    /// ⭐ Волна 4-хвост: сигнал ухода и доигрывание ТОЛЬКО его собственных актов — один
    /// вызов, чтобы границу чужого префикса нельзя было снять не вовремя. Сцена зовёт это
    /// на УХОДЕ с карты, ДО постройки сцены назначения: актам сигнала (`clear_nturns_a` =
    /// `on_leave_level(china_town) … : reset(nturns)`) флеш ещё доступен до context-края
    /// новой карты (дверь_08, разбор у [`Self::flush_instant`]), а чужие акты — хвост
    /// стартовой сцены, отложенные счётчики закончившегося хода — переживают шов нетронутыми
    /// и доигрывают по кадру уже на новой карте, как у оригинала.
    pub fn leave_level_flushing_signal(
        &mut self,
        level: &str,
        destination: Option<&str>,
        world: &mut dyn ScriptWorld,
    ) {
        let mark = self.queue.len();
        self.leave_level(level, destination);
        self.flush_instant_since(world, mark);
    }

    /// A new turn began. ≙ `ONSTURN_SIGNAL`, the bus's `kind=6`, emitter `sub_5D0400`.
    ///
    /// The turn is the PLAYER's, and that is the image's own filter rather than a reading of the
    /// campaign. The script layer's observer on the game message bus (`sub_556210`, branch of
    /// message `2`, payload `{side code, phase}`) opens with `[ДИЗ]` `0x5563ca cmp dword ptr
    /// [eax], 4` / `0x5563cd jne skip`: only side `4` — the player — reaches the script layer at
    /// all, and the enemy (`2`) and neutral (`8`) turns are dropped before any signal exists.
    /// Phase `0` then goes to `sub_5C25D0` → kind 6 (`[ДИЗ]` `0x5563da`), phase `1` to
    /// `sub_5C2150` → kind 5 ([`Self::end_turn`]). Recon: `docs/audit/
    /// recon-script-08-death-and-turn-signals.md` §2.5.
    ///
    /// Out of combat the signal still arrives, and that too is disassembled rather than inferred:
    /// the turn ring `sub_557150` sends `{4,1}` and then, at `[ДИЗ]` `0x557224 je 0x557386`,
    /// jumps straight to the "turn began" send for the SAME side instead of rotating the ring, so
    /// the pair `{4,1}`/`{4,0}` goes out on a peaceful map exactly as it does in a firefight.
    /// The shipped campaign agrees: `strigger job_join_call = context(china_town,0) & nturns = 1`
    /// and `trigger crazy_mary_remind = context(club_out) & on_start_turn : inc(...)` both count
    /// turns on maps with nothing hostile on them.
    ///
    /// The signal carries no key — the original subscribes through `sub_5CEE80` (no key) and
    /// broadcasts through `sub_5CFB20(bus, 6)` (empty key), so an empty string here is exact.
    pub fn start_turn(&mut self) {
        self.registry.signal(SignalKind::StartTurn, "");
        self.pump();
    }

    /// The player's turn ended. ≙ `ONETURN_SIGNAL`, the bus's `kind=5`, emitter `sub_5CFBE0`.
    ///
    /// The mirror of [`Self::start_turn`] and gated by the same instruction: `[ДИЗ]` `0x5563ca
    /// cmp dword ptr [eax], 4` admits only the player's side, and `[ДИЗ]` `0x5563e1 cmp eax, 1` /
    /// `0x5563ea call 0x5c2150` turns phase `1` into `sub_5CFB20(bus, 5)` — keyless, like kind 6.
    ///
    /// ⚠️ **No shipped `.act` listens to it**: `on_end_turn` occurs 0 times across all 53 files,
    /// including the 35 commented-out Power of Law leftovers. It is wired anyway because the
    /// engine really does send it — token 123 `ONETURN_SIGNAL`, rule `sub_5E6EA0`, factory
    /// `sub_620A20` — and a runtime that parses the keyword but never raises it would fail the
    /// first mod silently. Recon: same report, §2.7.
    pub fn end_turn(&mut self) {
        self.registry.signal(SignalKind::EndTurn, "");
        self.pump();
    }

    /// A body died. ≙ `ONDEAD_SIGNAL` always, `ONKILL_SIGNAL` only when the player's side did it.
    ///
    /// Both signals live in one emitter, `sub_5D0020`, and the branch between them is `[ДИЗ]`:
    ///
    /// ```text
    /// 0x5d0172  killer sys_id -> basic_string::empty      ; no killer      -> only on_dead
    /// 0x5d0191  entity lookup 0x516550 / 0x515c40, je     ; killer is gone -> only on_dead
    /// 0x5d0197  call 0x516670                             ; *(byte*)(entity+8) = SIDE CODE
    /// 0x5d019c  cmp eax, 4                                ; 4 = the player's side
    /// 0x5d019f  jne …                                     ; anybody else   -> only on_dead
    /// 0x5d01b1  call 0x5cfa60                             ; kind 0 = on_kill(VICTIM)
    /// 0x5d01bb  call 0x5cfa60                             ; kind 1 = on_dead(VICTIM), always
    /// ```
    ///
    /// So `killed_by_player_side` is that three-part predicate, computed by the caller that knows
    /// the killer ([`crate::level::scene::GameScene`]'s death path), and the order here — `Kill`
    /// first, `Dead` second — is the order of those two `call 0x5cfa60` sites.
    ///
    /// ⚠️ **The key of BOTH emissions is the VICTIM's `sys_id`** (`edi = record+0x20` at both
    /// `0x5d01a1` and `0x5d01b7`); the killer never reaches the key, and the `.act` language has
    /// no way to name him.
    ///
    /// The shipped campaign confirms it on a single name: `strigger add_moru_fail = on_dead(lor) :
    /// qsend(add_moru,quest_task_failed)` fails the quest whoever shot `lor`, while `strigger
    /// kill_lor = on_kill(lor) : alignment(bar_guard,player,enemy)` only turns the bar guards
    /// hostile when the squad did. Raising both — this port's behaviour until 2026-08-18 — hung
    /// other people's kills on the player. Recon: `docs/audit/
    /// recon-script-08-death-and-turn-signals.md` §1, §2.2, §2.4.
    ///
    /// ⭐ **`died_at` is not decoration — it is a third thing this one emitter does.** Before either
    /// signal goes out, `sub_5D0020` writes `{victim sys_id → the victim's position}` into the bus's
    /// fourth hash map (`[ДИЗ]` `0x5D0143 lea ecx, [ebx + 0x3c]`, `0x5D0146 call 0x5cf8d0`), and
    /// that map is what `camfocus`'s SECOND resolution step reads for a body the entity registry no
    /// longer holds. It is written from here rather than beside the caller because splitting one
    /// emitter of the original into two port entry points is defect №6 of `docs/REGLAMENT.md` §6.
    /// See [`super::death_place`] for the disassembly of both ends of that field.
    pub fn body_died(&mut self, sys_name: &str, killed_by_player_side: bool, died_at: [f32; 3]) {
        super::death_place::record(sys_name, died_at);
        self.registry.set_alive(sys_name, false);
        if killed_by_player_side {
            self.registry.signal(SignalKind::Kill, sys_name);
        }
        self.registry.signal(SignalKind::Dead, sys_name);
        self.pump();
    }

    /// An object was used. ≙ `ONUSE_SIGNAL`, the bus's `kind=2`.
    ///
    /// `what` is the object's own name as the level document spells it; `who` is the `sys_name` of
    /// the body that used it, which is what the signal's second argument is read as
    /// ([`super::signal::SignalSpec::who`]).
    pub fn object_used(&mut self, what: &str, who: Option<&str>) {
        self.registry.signal_about(SignalKind::Use, what, who);
        self.pump();
    }

    /// ⭐ **E2.** Боец заговорил с кем-то. ≙ `QuestServer::onTalk` (`sub_5D04B0`, `0x5D04B0`) —
    /// вид сигнала **3**, ключ — `sys_name` СОБЕСЕДНИКА.
    ///
    /// `[ДИЗ]` 0x5D0529…0x5D0575, весь стык:
    ///
    /// ```text
    /// 0x005d0529  mov  eax, [ebp+8]          ; запись события
    /// 0x005d052c  add  eax, 0x20             ; +32 = STL-строка sys_name ЦЕЛИ
    /// 0x005d0551  inc  dword ptr [ebx+0x94]  ; ++счётчик разговоров (+148)
    /// 0x005d056e  push 3                     ; <<< ВИД СИГНАЛА = 3
    /// 0x005d0570  push dword ptr [ebp-0x10]  ; ключ = sys_name цели
    /// 0x005d0575  call 0x5cfa60              ; QuestServer::raise(key, kind)
    /// ```
    ///
    /// ⚠️ **Ключ — цель, а не говорящий.** `on_talk(samlee)` срабатывает, когда игрок подошёл к
    /// Сэм Ли, кто бы из отряда к нему ни подошёл; чей боец это был, язык `.act` назвать не умеет.
    /// Тот же импульс закрывает и задачу `talk(X)` квеста ([`super::task`]) — у оригинала это два
    /// подписчика одного сигнала, и здесь тоже.
    ///
    /// **Момент — по завершении ПОДХОДА**, до всякого экрана: событие 7 — первый оператор тела
    /// обоих визиторов `EntityUseManager` (`sub_5723F0` для обычного NPC, `sub_572110` для
    /// торговца), и у торговца прилавок открывается только ПОСЛЕ него
    /// (`docs/audit/recon-script-05-dialogs.md` §2.4, §2.8).
    ///
    /// ⛔ **Двух вещей, которые оригинал делает следом, здесь нет, и обе названы:**
    ///
    /// * **предложение вступить в отряд** (`sub_5C6BF0` + `QuestionBox` `gqs_add_hero`) — функция
    ///   разведкой не разбиралась, кто именно вербуется, не установлено. Домысливать запрещено
    ///   (`docs/REGLAMENT.md`, запрет 2), поэтому порт не предлагает никому;
    /// * **отметка «этот говорил»** (`sub_5CECF0` → множество `QuestServer+152`) — см.
    ///   [`crate::level::scene::GameScene`]'s `finish_say_window`: у оригинала реплики уходят в
    ///   ОЧЕРЕДЬ и играются позже, а множество опрашивается здесь же, поэтому его роль целиком
    ///   берёт на себя третье условие болтовни, [`Self::script_holds_the_game`].
    ///
    /// Возвращает **разрешена ли болтовня** — третье условие `sub_5D04B0` и единственное, которое
    /// порт может проверить: «очередь актов пуста», то есть скрипт на этот разговор промолчал.
    /// Показывает её вызывающий, потому что показ — это уровень
    /// ([`crate::level::scene::GameScene`]'s `play_random_phrase`).
    ///
    /// ⭐ **KDR-104.** `carried` — флаг Finder-акта для набора (деньги — «сумма <= кошелёк»,
    /// вещь — скан хранилищ, [`crate::logic::bring`]). Оригиналу он нужен ВНУТРИ обхода:
    /// подписчик BringSignal стоит в списке раньше remind-подписчика, и его импульс (через
    /// `sub_625B20`) записывает в `Quest+100` номер ЭТОЙ рассылки, чем подавляет remind этого же
    /// разговора (`sub_625CF0`). Порт зовёт половину «нашёл» здесь же, по позиции подписчика —
    /// [`Registry::note_bring_finder`].
    pub fn talk(&mut self, target_sys_name: &str, carried: &mut dyn FnMut(&str) -> bool) -> bool {
        self.talks += 1;
        eprintln!(
            "kdr pol: on_talk({target_sys_name}) -- разговор #{}",
            self.talks
        );
        // ≙ `sub_5D04B0`: флаг «идёт рассылка» (+144) и счётчик рассылок (+148) живут, пока
        // обходит подписчиков; гейт remind (`sub_625CF0`) читает оба.
        self.registry.talk_context = Some(self.talks);
        // ⭐ Половина «нашёл» — по позиции подписчика BringSignal: раньше триггера remind.
        self.registry.note_bring_finder(target_sys_name, carried);
        self.registry.signal(SignalKind::Talk, target_sys_name);
        self.pump();
        // ⭐ KDR-136/137-хвост (живой прогон 21.09): обход выдач доливается ДО конца
        // разговора — непронесённые и неживые заявки снимаются здесь, внутри импульса
        // (≙ гейтам Finder/`sub_629330` у оригинала), и в очереди выдач остаются только
        // вопросы, которые действительно встанут. Без этого гейт прилавка и болтовни видит
        // голову-«не несём» и разрешает торговлю/фразу, а вопрос следующей bring встаёт
        // поверх открытого прилавка. См. [`super::task::Registry::settle_bring_claims`].
        self.registry.settle_bring_claims(carried);
        // ⭐ KDR-136/137-хвост, волна 2 (живой прогон 21.09, выдача «формой Б» —
        // `start_task : talk(holder)` + `on start` квестов samlee___1/2/3/9, bartolomiu_2-5):
        // хвост settle — это [`super::task::Registry::bring_resume_walk`], и он ЗАВЕРШАЕТ
        // задачи — переход квеста `NotStarted -> Started` гонит хук `on start` в
        // [`super::quest`]'s `push_fired`, а pump() выше уже отработал. Без этого pump акты
        // выдачи остаются вне очереди до следующего кадра, и гейты возврата читаются
        // пустыми: болтовня успевает открыть окно, прилавок открывается ЭТИМ же кликом, а
        // реплика выдачи приезжает кадром позже ПОВЕРХ прилавка. У оригинала акты хвоста
        // обхода стоят в очереди уже к моменту возврата `sub_5D04B0` (`sub_625B20` качает
        // изнутри обхода) — здесь ровно та же модальность, одним pump.
        self.pump();
        self.registry.talk_context = None;
        // ⭐ N5: вторая половина тракта разговора. У оригинала подписки `bring` висят на том же
        // сигнале `on_talk(<who>)` (`sub_628740` → `sub_5CED20(…, who, 3)`), и их обработчик
        // `sub_629330` спрашивает игрока модально ПРЯМО ВНУТРИ обхода подписчиков. Заявка не
        // снимается здесь: прокачка `sub_625B20` играет акты ранних подписчиков (начальная сцена
        // с её `inc`) ДО гейтов `sub_629330`, поэтому заявки снимает
        // [`Self::pump_bring_deliveries`] — когда очередь разговора опустела.
        // ⭐ KDR-104: болтовня молчит и когда этот разговор заведёт реплику выдачи/вопрос
        // (заявка есть, предмет несем) — ≙ множеству «уже говорил» `QuestServer+152`
        // (`sub_62FCD0` → `sub_5CECF0` вставляет say-акт, `sub_5CF9F0` читает, `sub_473D30`
        // чистит в конце `sub_5D04B0`): без этого болтовня открывала окно реплики, и фраза
        // pre_success упиралась в занятое окно.
        !self.script_holds_the_game() && !self.registry.bring_claim_carried(carried)
    }

    /// ≙ `sub_5C2060()` — «в очереди планировщика есть хотя бы один акт», прикладной смысл:
    /// **скрипт сейчас ведёт игру**.
    ///
    /// Шесть потребителей у оригинала (`docs/audit/recon-script-10-say-and-modality.md` §2.4); в
    /// порту первыми появились два: `TradeScreen` не открывается, пока это истинно
    /// (`sub_572110`, шаг 2), и болтовня `random_phrases.txt` не звучит (`sub_5D04B0`).
    ///
    /// ⚠️ НЕ путать с соседним `sub_5C1FF0` — тот отдаёт байт `+8`, реентрантный замок тика
    /// ([`super::sched::ActQueue::is_held`]).
    #[must_use]
    pub fn script_holds_the_game(&self) -> bool {
        !self.queue.is_empty()
    }

    /// ⭐ **KDR-136/баг26.** Есть ли среди заявок ЭТОГО разговора живая bring-задача, по которой
    /// вопрос «Вы желаете отдать предметы?» стоит задать: задача включена и не решена
    /// (`super::task::Registry::bring_claim_alive`) и флаг Finder-акта предмет находит
    /// (`carried` — [`crate::logic::bring`]).
    ///
    /// Зачем: у оригинала вопрос отыгрывается ВНУТРИ обхода подписчиков `on_talk`
    /// (`sub_629330` → модальный `sub_550A90`), поэтому гейт прилавка `sub_5C2060` (шаг 2
    /// `sub_572110`) видит его ИСХОД — на «да» очередь уже несёт акты `on success`, и экран
    /// в этот клик не открывается вовсе. Порт поднимает вопрос кадрами позже
    /// ([`Self::pump_bring_deliveries`]), так что на шаге 2 его исход ещё неизвестен — гейт
    /// спрашивает предсказание. Кто читает: [`crate::level::scene::GameScene`]'s
    /// `finish_use_approach`.
    #[must_use]
    pub fn bring_claim_will_ask(&self, carried: &mut dyn FnMut(&str) -> bool) -> bool {
        self.registry.bring_claim_will_ask(carried)
    }

    /// ⭐ **KDR-136/баг26.** Очередь выдач [`Self::pump_bring_deliveries`] пуста: ни вопроса
    /// «отдать?», ни отложенного ответа мир сейчас не ждёт. Вторая половина условия «разговор
    /// доигран», на которую опирается отложенное открытие прилавка.
    #[must_use]
    pub fn bring_deliveries_settled(&self) -> bool {
        self.bring_pending.is_empty()
    }

    /// Сколько разговоров начато с загрузки — ≙ счётчику `QuestServer+148`, который `sub_5D04B0`
    /// увеличивает на каждом входе. Наблюдаемый выход тракта для тестов.
    #[must_use]
    pub fn talks(&self) -> u64 {
        self.talks
    }

    // -- the frame ----------------------------------------------------------

    /// One logic frame. `dt` is seconds since the previous one.
    ///
    /// Six steps, in an order that matters: queue whatever fired since the last frame, run one
    /// frame of the head act, apply the writes that frame produced — which can fire further
    /// triggers and move quests, inside this call — queue those too, honour a quest that is
    /// waiting on `on pre_success`, walk the bring deliveries — whose resume walks can fire
    /// further quest hooks — and queue THOSE as well, before the frame's readers ask the gates.
    ///
    /// `world` is the level the acts may touch ([`ScriptWorld`], task C0). It is threaded straight
    /// down to the act bodies and read nowhere in this module: `apply_new_effects` below stays the
    /// applier of the counter, journal and `qsend` verbs, whose addressee is the registry rather
    /// than the level (`docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md` §1).
    pub fn tick(&mut self, dt: f32, world: &mut dyn ScriptWorld) {
        self.pump();
        self.queue.tick(dt, world);
        self.apply_new_effects();
        self.pump();
        self.drain_pre_success(dt, world);
        self.pump_bring_deliveries(world);
        // ⭐ KDR-136/137-хвост, волна 2 (живой прогон 21.09): выдачи «предмета нет» /
        // «задача вне игры» / «мертва» / «нечем спросить» доигрывают
        // [`super::task::Registry::bring_resume_walk`] БЕЗ своего pump (он стоит только
        // в ветке ответа «да/нет»), и хук `on start` квеста, выданного этим хвостом,
        // остаётся в `registry.fired`. Гейт отложенного прилавка читается сценой ТЕМ ЖЕ
        // кадром после tick — пустая очередь отвечала «торговля можно», и прилавок
        // открывался на кадр раньше реплики выдачи (≙ `sub_5C2060` у оригинала: вопрос и
        // реплика модальны ВНУТРИ обхода, к возврату очередь уже несёт акты хвоста).
        self.pump();
    }

    /// Очередь выдач пополняется заявками реестра — и из [`Self::talk`] (заявка этого импульса),
    /// и после каждого [`Registry::bring_resume_walk`] (следующие bring того же разговора):
    /// у оригинала вопросы модальны и встают друг за другом В ОДНОМ разговоре, поэтому обход,
    /// продолженный после ответа, имеет право поставить следующий вопрос немедленно.
    fn enqueue_bring_claims(&mut self, claims: Vec<super::task::BringClaim>) {
        for claim in claims {
            eprintln!(
                "kdr pol: bring {} -> {} -- разговор дошёл до задачи «принести»",
                claim.item, claim.who
            );
            self.bring_pending.push(BringDelivery {
                task: claim.task,
                item: claim.item,
                who: claim.who,
                stage: BringStage::Found,
            });
        }
    }

    /// ⭐ **N5.** Довести выдачи «принеси предмет» до конца. ≙ два обработчика одного импульса
    /// `on_talk(<who>)`:
    ///
    /// * половина «нашёл» (`sub_629260`): предмет разрешён по `item_sets.txt` — импульс
    ///   `BringSignal`, и `on pre_success` квеста обязан ДОИГРАТЬ до вопроса
    ///   (`sub_625B20` качает очередь изнутри обработчика); в порту это [`Self::drain_pre_success`]
    ///   шагом выше, поэтому стадия [`BringStage::Found`] просто ждёт его опустошения;
    /// * половина «отдай» (`sub_629330`): вопрос `qqs_want_give_item` (та же модальная форма, что
    ///   «выйти на уровень?»), «да» — изъятие предмета из хранилищ стороны игрока и завершение
    ///   задачи; после ответа продолжается ПРИОСТАНОВЛЕННЫЙ обход задач
    ///   ([`Registry::bring_resume_walk`]) — у оригинала он и не останавливался, вопрос блокировал
    ///   его изнутри.
    ///
    /// Выдачи разбираются строго по одной, головой очереди: у оригинала вопросы модальны и
    /// встают друг за другом.
    fn pump_bring_deliveries(&mut self, world: &mut dyn ScriptWorld) {
        loop {
            if self.bring_pending.is_empty() {
                let claims = self.registry.take_bring_claims();
                if claims.is_empty() {
                    return;
                }
                self.enqueue_bring_claims(claims);
            }
            // ⭐ KDR-123. Вопрос не ждёт ОЧЕРЕДИ целиком: у оригинала он задаётся на позиции
            // обхода, а её хвост (условия после парковой bring — при обратном обходе это
            // стартовые сцены) играет уже ПОСЛЕ модального ответа. Ждать остаётся только
            // открытое окно реплики — двух модальных окон друг на друге не бывает.
            if self.queue.is_held() {
                return;
            }
            let Some(head) = self.bring_pending.first().cloned() else {
                return;
            };
            match head.stage {
                BringStage::Found => {
                    // ≙ `sub_629260` (половина «нашёл»): импульс конкретного `BringSignal`
                    // задачи. Гейт — флаг Finder-акта (`[ДИЗ 0x6292fb]`): не несём — ни
                    // импульса (реплики `on pre_success` нет), ни вопроса.
                    if !world.squad_carries(&head.item) {
                        eprintln!(
                            "kdr pol: bring {} -> {} -- предмета у отряда нет, импульса и \
                             вопроса нет",
                            head.item, head.who
                        );
                        self.registry.bring_resume_walk(false);
                        self.bring_pending.remove(0);
                        self.take_resumed_claims();
                        continue;
                    }
                    self.registry.quest_pre_success(head.task);
                    self.bring_pending[0].stage = BringStage::FoundWait;
                    if !self.registry.quest_pre_success_pending().is_empty() {
                        return;
                    }
                }
                BringStage::FoundWait => {
                    if !self.registry.quest_pre_success_pending().is_empty() {
                        return;
                    }
                }
                BringStage::Ask => {
                    // Гейты `sub_629330`, перечитанные на позиции обхода: enabled && не решена
                    // и флаг Finder-акта ещё раз (`[ДИЗ 0x6293e8]` — свой скан своей половины).
                    if !self.registry.bring_claim_alive(head.task)
                        || !world.squad_carries(&head.item)
                    {
                        eprintln!(
                            "kdr pol: bring {} -> {} -- задача вне игры, вопроса нет",
                            head.item, head.who
                        );
                        self.registry.bring_resume_walk(false);
                        self.bring_pending.remove(0);
                        self.take_resumed_claims();
                        continue;
                    }
                    let Some(answer) = world.bring_answer() else {
                        return; // игрок ещё думает -- очередь и мир ждут
                    };
                    let (item, who) = (head.item.clone(), head.who.clone());
                    if answer {
                        // ≙ `ThingsTaker` (`sub_628FA0`): один экземпляр уходит из хранилищ
                        // стороны игрока. Оригинал завершает задачу и когда изымать нечего —
                        // [`ScriptWorld::take_from_squad`] поэтому и не гейтит завершение.
                        if world.take_from_squad(&item) {
                            eprintln!("kdr pol: bring {item} -> {who} -- предмет взят");
                        } else {
                            eprintln!(
                                "kdr pol: bring {item} -> {who} -- изымать нечего (как в оригинале)"
                            );
                        }
                        // ⭐ TD-Q01 (`629330` меняет поля ТОЛЬКО СВОЕГО this): завершается
                        // одна задача — та, чья заявка подняла вопрос. Прежний массовый
                        // `task_bring_taken(item, who)` закрывал ВСЕ задачи пары: второй
                        // независимый bring с теми же item/who умирал чужим «да»
                        // (воспроизведено 13.09: обе задачи Completed после одного изъятия).
                        // Завершение нужной задачи делает `bring_resume_walk(true)` ниже —
                        // по своему suspended.task.
                    } else {
                        eprintln!("kdr pol: bring {item} -> {who} -- отказ игрока");
                    }
                    self.registry.bring_resume_walk(answer);
                    self.bring_pending.remove(0);
                    self.take_resumed_claims();
                    self.pump();
                    continue;
                }
            }
            // Сюда попадаем только из `Found`/`FoundWait` с опустевшим pre_success: пора спросить.
            // ⭐ KDR-137/баг27. Открывающий гейт `sub_629330` перечитан НА МОМЕНТ ВОПРОСА
            // (`if (байт 24 == 0 || dword 16 != 0) return;` — выключенная или решённая задача
            // молча пропускается, обход идёт дальше). Позиция обхода паркуется независимо от
            // enabled (KDR-104), а гейт туда просто не доходит: прокачка акта выдачи квеста
            // (`inc`) играет РАНЬШЕ pump_bring_deliveries, поэтому «мёртвая на обходе» задача
            // к моменту вопроса могла и не ожить — спрашивать по ней нельзя, иначе окно
            // «отдать?» всплывает по квесту, которого нет (баг27: Тору, деньги в кошельке).
            if !self.registry.bring_claim_alive(head.task) {
                eprintln!(
                    "kdr pol: bring {} -> {} -- задача мертва на момент вопроса, вопроса нет",
                    head.item, head.who
                );
                self.registry.bring_resume_walk(false);
                self.bring_pending.remove(0);
                self.take_resumed_claims();
                continue;
            }
            if !world.bring_ask(&head.item, &head.who) {
                // Спросить не на чем: ≙ ответ «нет», выдача снимается, а приостановленный
                // обход продолжается мимо незавершённой задачи.
                eprintln!(
                    "kdr pol: bring {} -> {} -- нечем спросить, выдача снята",
                    head.item, head.who
                );
                self.registry.bring_resume_walk(false);
                self.bring_pending.remove(0);
                self.take_resumed_claims();
                continue;
            }
            self.bring_pending[0].stage = BringStage::Ask;
        }
    }

    /// Продолжение приостановленного обхода ставит следующие bring-заявки В ОЧЕРЕДЬ выдач сразу
    /// (≙ обход, продолженный сразу после модального ответа).
    fn take_resumed_claims(&mut self) {
        let claims = self.registry.take_bring_claims();
        self.enqueue_bring_claims(claims);
    }

    /// Drain [`Registry::take_fired`] into the scheduler, resolving `REF_ACT` names as it goes.
    ///
    /// A trigger whose act is missing is still recorded as fired: the trigger DID go off, and
    /// hiding that would make an empty `.act` right-hand side look like a wiring failure.
    fn pump(&mut self) {
        loop {
            let fired = self.registry.take_fired();
            if fired.is_empty() {
                return;
            }
            for entry in fired {
                let name = entry.name.clone();
                let token = entry.token.clone();
                match entry.act {
                    Some(id) => {
                        let body = self.registry.act(id).body.clone();
                        let resolver = RegistryActs(&self.registry);
                        // ⭐ **KDR-91.** Хук-акт квеста (`trigger: None` — таких в `pending`
                        // только `quest_queue_act`) ставится в очередь ВНУТРИ репортёра
                        // награды: `[ДИЗ 0x625870]` все семь обработчиков переходов квеста
                        // (`0x625A10`/`AC0`/`B20`/`C00`/`C40`/`CF0`/`D40`) гоняют хвост через
                        // `QuestReportAct` (ctor `0x61C7C0`), и на его закрытии накопленные
                        // `exp`/`money`/`give` выходят одной строкой в ленту (`0x624080` ->
                        // `0x56E350`). Триггерные акты оригинал не оборачивает — их путь в
                        // очередь не проходит через `sub_625870`.
                        if entry.trigger.is_none() {
                            let act = super::act::build(&body, &resolver);
                            let reported: Box<dyn super::act::Act> =
                                Box::new(super::act::ReportAct::new(act));
                            // ⭐ **TD-Q02 (KDR-147).** У pre_success-акта — свой жетон
                            // завершения: `sub_625B20` ждёт `isFinished()` КОНКРЕТНОГО
                            // обёрнутого акта, поэтому обёртка с жетоном ставится СНАРУЖИ
                            // репортёра (у оригинала ждут акт, возвращённый `sub_625870`,
                            // т.е. уже обёрнутый в репортёр).
                            let act: Box<dyn super::act::Act> = match token {
                                Some(done) => {
                                    Box::new(super::act::PreSuccessMark::new(reported, done))
                                }
                                None => reported,
                            };
                            self.queue.push(act);
                        } else {
                            self.queue.push_expr(&body, &resolver);
                        }
                        eprintln!("kdr pol: trigger {name} fired -> act queued");
                    }
                    None => eprintln!("kdr pol: trigger {name} fired -> no act"),
                }
                self.fired.push(name);
            }
        }
    }

    /// Apply the effects of every act event logged since the last pass. See this module's own doc
    /// for why a stub's log is where the effects come from, and for how long.
    ///
    /// Three appliers, and the third one is a function of the registry rather than of this module
    /// because a `qsend` addresses a QUEST: [`Registry::quest_apply_act_log`] walks the same slice
    /// and delivers `SendQuestMessageAct`'s six messages (≙ `0x634770` → `Quest::onMessage`,
    /// `sub_626060`). It is called once over the whole slice instead of per event so that its own
    /// `from`/count contract — which `tests/logic_pol_quest.rs` drives the same way — is used as
    /// written.
    fn apply_new_effects(&mut self) {
        let from = self.applied;
        let events: Vec<ActEvent> = self.queue.log().events()[from..].to_vec();
        self.applied += events.len();
        for event in &events {
            eprintln!("kdr pol: act {}", event.text);
            apply_counter_verb(&mut self.registry, event.verb, &event.args);
            // ⭐ Сцена спасения Томаса: hero-состояние следует за глаголами отряда.
            // Идёт ПЕРЕД хвостовым pump() в [`Self::tick`], так что пересчитанные
            // hero-листья взводят `moru_disappear`/`tomas_disappear` тем же кадром.
            apply_hero_verb(&mut self.registry, event.verb, &event.args);
            if apply_journal_verb(
                &mut self.journal,
                &mut self.news,
                &self.data,
                event.verb,
                &event.args,
            ) {
                // ≙ `Diary::Add`'s own `sub_57CBF0()`: two Adds, two increments. The duplicate
                // case adds nothing and `eraserec` adds nothing — the applier returns whether
                // the log actually grew.
                self.journal_stamp += 2;
            }
        }
        self.registry.quest_apply_act_log(self.queue.log(), from);
    }

    /// Honour `on pre_success`: a quest that is waiting for its handler act BLOCKS until that act
    /// has finished. ≙ `sub_625B20`, whose whole body after queueing the act is
    ///
    /// ```text
    /// for (state = act->isFinished(); !state; state = act->isFinished())
    ///     sub_5C2750();          // tick the act manager, same thread, same stack
    /// ```
    ///
    /// (recon `docs/audit/recon-script-03-quests.md` §2.2, §3 — the ONE place in the whole quest
    /// layer where control does not come straight back). [`Registry::quest_pre_success`] cannot do
    /// this itself: the registry does not own a scheduler, so it records the waiting quests in
    /// [`Registry::quest_pre_success_pending`] and this — the only object that owns both — is what
    /// drains them.
    ///
    /// ⭐ **TD-Q02 (KDR-147).** «Дождаться» значит «жетон МОЕГО акта взведён», а не «очередь
    /// пуста»: у оригинала ожидание спрашивает `isFinished()` у конкретного акта, и независимый
    /// долгий акт, вставший в очередь ПОСЛЕ pre_success-акта (здесь — поднятый вложенными
    /// `inc`/`qsend` из самого pre_success-акта), выдачу не отодвигает. Взводит жетон обёртка
    /// [`super::act::PreSuccessMark`] из тика очереди; здесь жетоны только читаются.
    ///
    /// ⭐ **KDR-104.** The original's pump has NO cap: the say act of a `pre_success` field runs
    /// its own modal loop (`sub_45D720`) and finishes when the player closes the phrase window —
    /// the walk waits as long as the reader needs. The port has no modal loop, so the wait spreads
    /// over frames: one act-manager step per frame (≙ the frame's own step, `[ДИЗ sub_46B900]:
    /// if (sub_5C2060()) sub_5C2750();`) and the pending list stands until the жетон взведён.
    /// The previous shape — 100 000 ticks inside one frame, then give up and clear —
    /// lifted the block while the phrase window was still open: the give-question piled up on top
    /// of it, and the pre_success line played only after «да» (живой лог владельца, nnn.log
    /// 456–472).
    fn drain_pre_success(&mut self, dt: f32, world: &mut dyn ScriptWorld) {
        if self.registry.quest_pre_success_pending().is_empty() {
            return;
        }
        if !self.queue.is_empty() {
            self.queue.tick(dt, world);
            self.apply_new_effects();
            self.pump();
        }
        // Мои акты, что завершились, ожидание снимают — каждый кадр, пока хоть один ждёт.
        self.registry.quest_pre_success_retain_undone();
        if self.queue.is_empty() && !self.registry.quest_pre_success_pending().is_empty() {
            // Страховка, не контракт: очередь пуста, а жетон не взведён — акт потерян по пути
            // (например, очередь снята сменой уровня). Оригинал в этой ситуации ждать не может
            // по построению; выдаче лучше идти, чем стоять навсегда.
            self.registry.quest_pre_success_clear();
        }
    }
}

/// The five verbs that write a counter — the whole of what task A5 takes out of stub state.
///
/// ⚠️ `enable_counter`/`disable_counter` are deliberately NOT here: they move a counter's GATE, the
/// gate is a condition, and which condition `enable_counter(x)` names was never established (the
/// gates the port builds come from `counter x = <cond> : inc` clauses, not from a name). Session C
/// owns that; guessing it here would put a live node under a reader that does not exist.
fn apply_counter_verb(registry: &mut Registry, verb: ActVerbKind, args: &[Arg]) {
    let Some(target) = counter_argument(registry, args) else {
        return;
    };
    #[allow(clippy::cast_possible_truncation)]
    let delta = || args.get(1).and_then(Arg::as_number).unwrap_or(0.0) as i32;
    match verb {
        ActVerbKind::Inc => registry.counter_inc(target),
        ActVerbKind::Dec => registry.counter_dec(target),
        ActVerbKind::Add => registry.counter_add(target, delta()),
        ActVerbKind::Reset => registry.counter_reset(target),
        ActVerbKind::Pulse => registry.counter_pulse(target, delta()),
        _ => {}
    }
}

/// ⭐ **Сцена спасения Томаса (`__sys.act:121-137`).** Три глагола отряда из `PoL::HeroAct`
/// (`0x5D11E0`), читающих/пишущих hero-состояние реестра — то, что `hero(X)`/`nohero(X)`
/// задают условием ([`Registry::set_hero`]). До этого applier'а состояние синхронизировалось
/// ТОЛЬКО при входе на уровень ([`PolRuntime::enter_level`]): скриптовые глаголы писали
/// ростер и отряд (`ScriptWorld::roster_set`/`squad_add`/`squad_remove`), а реестр не
/// уведомляли, поэтому `hero(X)` оставался на загрузочном значении до перезахода на карту.
///
/// Симптом: после `remove_hero(moru)` внутри freezone условие `nohero(moru)` триггеров
/// `moru_disappear`/`tomas_disappear` оставалось ложным навсегда — Мору и Томас не
/// исчезали никогда. Тот же класс дыры держал мёртвыми `_rejoining.act` (ветки на
/// `hero(...)`), `samlee___9/9a` (`nohero`/`hero(katrin)`) и `kill_lil`.
///
/// # Почему `AddHero` ставит бит ПО СОБЫТИЮ СТАРТА акта, а не по ответу игрока
///
/// `[ДИЗ]` `PoL::HeroAct` инкрементирует roster-счётчик (`sub_5CA090`) ДО вопроса
/// `sub_5C71E0`, и отказ вопроса счётчик НЕ откатывает: `hero(X)` у оригинала читает
/// «допущен ростером», а не «вступил» (рекон UNRESOLVED-5 в `super::cond` — «X is in the
/// player's squad» так и не закрыта по телу класса). Событие в журнале актов появляется
/// на первом `update` акта — ровно в тот момент, когда `super::act_entity::recruit_update`
/// делает свой шаг 1 (`roster_set`), то есть порядок «реестр → вопрос» воспроизводится
/// сам собой. `RemoveHero` и `ForceAddHero` — мгновенные глаголы, их событие и есть акт
/// применения.
///
/// Повторное применение безопасно: [`Registry::set_hero`] пересчитывает только hero-листья,
/// а взвод триггеров идёт по фронту условия, а не по факту записи.
fn apply_hero_verb(registry: &mut Registry, verb: ActVerbKind, args: &[Arg]) {
    let Some(name) = args.first().and_then(Arg::as_ident) else {
        return;
    };
    match verb {
        ActVerbKind::AddHero | ActVerbKind::ForceAddHero => registry.set_hero(name, true),
        ActVerbKind::RemoveHero => registry.set_hero(name, false),
        _ => {}
    }
}

/// The three verbs that write the quest log or the news feed. ≙ `PoL::JournalAct::Do`
/// (`sub_630AD0`, vtable `0x69A860`) and `PoL::AddNewsAct::Do` (`sub_6308C0`).
///
/// ⭐ **The locale is asked HERE, twice, and the journal is handed TEXT** — see this module's own
/// doc and `[ДИЗ]` `sub_630A00` `0x630a31`/`0x630a47`. Getting that boundary wrong is invisible in
/// a unit test of either half and glaring on screen.
///
/// Returns whether the QUEST LOG actually grew — only `addrec` on a new key does, and that is
/// what moves [`PolRuntime::journal_stamp`] (≙ `Diary::Add`'s `sub_57CBF0`).
fn apply_journal_verb(
    journal: &mut QuestLog,
    news: &mut NewsPool,
    data: &ScriptData,
    verb: ActVerbKind,
    args: &[Arg],
) -> bool {
    match verb {
        // `[ДИЗ]` `sub_630A00`: `addrec(<key>, <header key>, <entry key>)`. A key already in the
        // index makes the whole call a no-op (`0x5cb7f2`/`0x5cb7f9`), which shipped data leans on.
        ActVerbKind::AddRec => {
            let (Some(key), Some(header), Some(entry)) = (
                args.first().and_then(Arg::as_ident),
                args.get(1).and_then(Arg::as_ident),
                args.get(2).and_then(Arg::as_ident),
            ) else {
                return false;
            };
            let header_text = data.locale.string(header);
            let entry_text = data.locale.string(entry);
            if journal
                .add_rec(key, header_text.clone(), entry_text)
                .is_some()
            {
                eprintln!("kdr pol: journal + {key} -- {header_text}");
                true
            } else {
                false
            }
        }
        // `[ДИЗ]` `sub_5CBCA0`: a miss does nothing whatsoever, no diagnostic and no throw.
        // A hit removes records but runs no `Diary::Add`, so the change stamp stays put
        // (`sub_529770` has no `sub_57CBF0`) and the pane says nothing.
        ActVerbKind::EraseRec => {
            let Some(key) = args.first().and_then(Arg::as_ident) else {
                return false;
            };
            if journal.erase_rec(key) {
                eprintln!("kdr pol: journal - {key}");
            }
            false
        }
        // `[ДИЗ]` `sub_6308C0` `0x6308c9`/`0x6308d1`: the EMPTY name is filtered by the act, before
        // the pool is touched at all. The pool itself has no duplicate check (`sub_52EA50`), so
        // `add_news(x)` twice really does file `x` twice.
        ActVerbKind::AddNews => {
            let Some(name) = args.first().and_then(Arg::as_ident) else {
                return false;
            };
            if name.is_empty() {
                return false;
            }
            let Some(table) = data.news.as_ref() else {
                eprintln!("kdr pol: add_news({name}) with no news.txt loaded");
                return false;
            };
            match news.add(table, &data.locale2, name) {
                Ok(item) => eprintln!("kdr pol: news + {} ({})", item.sys_name, item.channel),
                Err(error) => eprintln!("kdr pol: {error}"),
            }
            false
        }
        _ => false,
    }
}

/// The counter an `inc`/`dec`/`add`/`reset`/`pulse` names, or `None` when it names nothing the
/// campaign declared — which [`Registry::unresolved`] has already recorded at load.
fn counter_argument(registry: &Registry, args: &[Arg]) -> Option<CounterId> {
    registry.counter_by_name(args.first()?.as_ident()?)
}

/// [`ActResolver`] over the registry's name table — how `REF_ACT` finds `first_scene_act`.
struct RegistryActs<'a>(&'a Registry);

impl ActResolver for RegistryActs<'_> {
    fn resolve(&self, name: &str) -> Option<&ActExpr> {
        self.0.act_by_name(name).map(|id| &self.0.act(id).body)
    }
}

/// The bare file name of a logical path, which is what the registry sorts and reports by.
fn file_name(logical: &str) -> String {
    logical
        .rsplit('/')
        .next()
        .unwrap_or(logical)
        .to_ascii_lowercase()
}

// ---------------------------------------------------------------------------
// the singleton
// ---------------------------------------------------------------------------

thread_local! {
    /// ≙ `dword_711328` + `dword_7112C0`. See this module's doc for why per-thread.
    static RUNTIME: RefCell<Option<PolRuntime>> = const { RefCell::new(None) };
}

/// Load the campaign now. ≙ the script load in the `Shell` constructor.
///
/// ⭐ Called from [`crate::shell::app::run`] before any route is built, i.e. before the game can
/// possibly announce a level. Loading a SECOND time would throw away every counter and every
/// `strigger` mark, so this is a one-shot: a runtime that already exists is left alone.
pub fn init(assets: &Assets) {
    RUNTIME.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_some() {
            return;
        }
        let runtime = PolRuntime::load(assets);
        runtime.log_load();
        *slot = Some(runtime);
    });
}

/// Do something with the campaign, loading it first if nobody has yet.
///
/// The lazy branch is the second half of the ordering guarantee this module's doc describes: a
/// caller that never went through `Shell` — every test, and `GameScene::load` — still gets a
/// registry that finished building before its own closure ran.
///
/// # Panics
/// If called re-entrantly (a closure that calls `with` again). Nothing does; the closures at the
/// call sites are one statement each.
pub fn with<R>(assets: &Assets, body: impl FnOnce(&mut PolRuntime) -> R) -> R {
    RUNTIME.with(|cell| {
        let mut slot = cell.borrow_mut();
        let runtime = slot.get_or_insert_with(|| {
            let runtime = PolRuntime::load(assets);
            runtime.log_load();
            runtime
        });
        let result = body(runtime);
        drop(slot);
        // ⭐ Исполняем отложенный refresh новостей (см. `refresh_news_if_loaded`):
        // сейчас borrow свободен, а эпизод/фаза уже досчитаны телом вызова.
        flush_pending_news_refresh();
        result
    })
}

/// Read something out of the campaign without being able to change it. `None` before it is loaded —
/// this one never loads, so a reader cannot accidentally be the thing that decides the load order.
pub fn peek<R>(body: impl FnOnce(&PolRuntime) -> R) -> Option<R> {
    RUNTIME.with(|cell| cell.borrow().as_ref().map(body))
}

/// ⭐ KDR-147 J1: перечитать пул новостей по (episode, phase) кампании — если кампания УЖЕ
/// загружена. ≙ нотификация наблюдателя спавнера `sub_52E960`: в оригинале её отправитель —
/// события 1 (вход на уровень, `UsualLevelEnter` `sub_5107C0`) и 2 (смена фазы, слот 3
/// `sub_54BFD0`) существующего спавнера `dword_70FD74`; эпизод и фаза читаются из него же
/// (слоты 2 и 4). Если скриптовая кампания ещё не поднята, нотификации нет и здесь делать
/// нечего — лениво создавать рантайм ради очистки пустого пула было бы выдумкой.
pub fn refresh_news_if_loaded() {
    // ⭐ Re-entrancy: акт `phase` (act_campaign) зовёт нас ИЗНУТРИ исполняемых актов,
    // пока `with` держит `borrow_mut` — прямой вызов здесь паниковал «RefCell already
    // borrowed» (краш живой игры при смерти Стрим: dead_stream → phase → refresh).
    // Если borrow занят — запоминаем просьбу, её исполняет хвост `with` уже со
    // свободным borrow и досчитанными эпизодом/фазой.
    let immediate = RUNTIME.with(|cell| cell.try_borrow_mut().is_ok());
    if immediate {
        news_refresh_now();
    } else {
        NEWS_REFRESH_PENDING.with(|pending| pending.set(true));
    }
}

// Отложенная половина `refresh_news_if_loaded`: флаг «просили, но borrow был занят».
thread_local! {
    static NEWS_REFRESH_PENDING: Cell<bool> = const { Cell::new(false) };
}

/// Сам refresh, вынесенный отдельно, чтобы отложенный и прямой пути не разошлись.
fn news_refresh_now() {
    let episode =
        crate::logic::campaign::peek(crate::logic::campaign::Campaign::episode).unwrap_or(0);
    let phase = crate::logic::campaign::peek(crate::logic::campaign::Campaign::phase).unwrap_or(0);
    RUNTIME.with(|cell| {
        if let Some(runtime) = cell.borrow_mut().as_mut() {
            runtime.news_refresh(episode, phase);
        }
    });
}

/// Хвост [`with`]: исполнить отложенный [`refresh_news_if_loaded`], если он случился.
fn flush_pending_news_refresh() {
    if NEWS_REFRESH_PENDING.replace(false) {
        news_refresh_now();
    }
}

/// ⭐ **KDR-147 P9 волна 1** (решение (а) проекта §5): загрузить состояние кампании из
/// сейва в живой рантайм. Реестр пересобирается ОБЫЧНЫМ ПУТЁМ — ленивой загрузкой [`with`]
/// из исходников `Scripts/acts/` — и затем живые поля перезаписываются из `save`
/// ([`PolRuntime::apply_save`]). `reset` здесь не живёт никогда: сброс живой игры означал бы
/// потерю состояния (и порядка загрузки) между «пересобрать» и «перезаписать» — то самое
/// «не заменять загрузку созданием новой карты» TD-M02.
///
/// # Errors
/// [`PolSaveError`], когда поиндексные куски сейва не сходятся со свежесобранным реестром.
pub fn restore(assets: &Assets, save: &SavePol) -> Result<(), PolSaveError> {
    with(assets, |runtime| runtime.apply_save(save))
}

/// Put `runtime` in place of whatever campaign is loaded.
///
/// The seam an integration test needs to watch a REAL game event reach a script: the shipped
/// campaign subscribes to `on_kill`/`on_dead` by NAME, and to `on_end_turn` not at all (0
/// occurrences across all 53 `.act` files), so a test that ends a turn or kills a body on a real
/// map has to bring its own subscriber for the signal to be visible at all.
///
/// The game never calls this — [`init`] is a one-shot and [`with`] loads lazily.
pub fn install(runtime: PolRuntime) {
    RUNTIME.with(|cell| {
        *cell.borrow_mut() = Some(runtime);
    });
}

/// Throw the campaign away, so the next [`with`] loads a fresh one.
///
/// For tests that need to measure the load itself. The game never calls it: a campaign is loaded
/// once per run, and "new game" does not re-read the scripts in the original either.
pub fn reset() {
    RUNTIME.with(|cell| {
        *cell.borrow_mut() = None;
    });
}
