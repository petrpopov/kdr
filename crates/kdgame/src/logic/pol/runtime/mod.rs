//! Шов между скриптами кампании и работающей игрой: загрузчик, поточный синглтон, покадровый тик и
//! шесть мест, где факт мира попадает в граф условий.
//!
//! # Загрузка идёт ДО объявления уровня — это не предпочтение
//!
//! Сигнал — импульс, а условие уведомляет триггер только **при смене** ([`super::cond`],
//! `cond_set_internal`); построение графа (`cond_init_all`) гасит узлы молча. Условие, уже истинное
//! при построении, ребра больше не даст, и триггер не сработает никогда. `strigger start_game =
//! context(h_house,0) & hero(player) : …` — ровно такой случай: объяви игра `h_house` до разбора
//! скриптов, вся первая сцена мертва, и НИ ОДИН автоматический тест этого не заметит (реестр на
//! месте, триггеров 400 с лишним, журнал просто тих). Порядок держится двумя способами:
//! * [`init`] зовётся из конструктора `Shell` порта ([`crate::shell::app::run`]) до построения
//!   маршрутов — как у оригинала (`sub_5C8420` из `sub_4AE070`);
//! * [`with`] грузит при первом обращении (тесты, `GameScene::load`).
//!
//! # Поточный синглтон
//!
//! ≙ синглтоны `dword_711328` (сервер квестов) и `dword_7112C0` (очередь актов): по одному на
//! процесс, не пересоздаются на уровень. Порт делает их на ПОТОК: [`ActQueue`] держит `Box<dyn
//! Act>`, а [`super::act::Act`] не `Send`, так что `static Mutex` не собрался бы; игра однопоточна,
//! а `cargo test` даёт каждому тесту свой поток и чистую кампанию.
//!
//! # Откуда эффекты актов
//!
//! Остальные глаголы — заглушки (пишут вызов и завершаются), но `inc` так нельзя: `trigger
//! inc_nturns = on_start_turn : inc(nturns);` без движения `nturns` неотличим от не запустившегося.
//! Поэтому [`PolRuntime::tick`] читает новые [`ActEvent`] и применяет пять глаголов СЧЁТЧИКОВ
//! (`apply_counter_verb`), три глагола ЖУРНАЛА (`apply_journal_verb`), три глагола ОТРЯДА
//! (`apply_hero_verb`) и `qsend` ([`Registry::quest_apply_act_log`]).
//!
//! # Тексты журнала разрешает АКТ, а не журнал
//!
//! `{ДИЗ}` `sub_630A00` (добавление в `PoL::JournalAct`) дважды зовёт `sub_6300E0` (`0x630a31`,
//! `0x630a47`) = `sub_5C6100()` → `sub_5C5A20(out, key)` и лишь потом кладёт `key`, `header_text`,
//! `entry_text` в `sub_5CB7C0` (`0x630a4f`–`0x630a60`). В [`super::journal::QuestLog::add_rec`]
//! приходит уже ТЕКСТ — поэтому у [`PolRuntime`] есть [`Locale`] (иначе игрок читал бы
//! `bartolomiu_2_header` вместо «Союз обездоленных.»). Так же `news.txt` и `locale2.txt`: `{ДИЗ}`
//! `sub_6308C0` (`PoL::AddNewsAct::Do`) отбрасывает пустое имя (`0x6308c9 string::empty()` /
//! `0x6308d1 jne`), иначе отдаёт имя пулу, берущему строку таблицы и текст из `locale2`
//! (`sub_52F270`); см. [`ScriptData`].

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
use crate::data::locale::Locale;
use crate::data::locale2::Locale2;
use crate::data::table::Table;
use crate::data::tables::load_logic_table;
use crate::data::Assets;
use std::cell::{Cell, RefCell};

mod bring;
#[cfg(test)]
mod convert_pc18_tests;
mod flow;
mod global;
mod original;
mod save;
mod state;
mod verbs;

pub use self::global::*;
#[cfg_attr(
    not(feature = "internals"),
    expect(unused_imports, reason = "публичный путь для тестов и harness")
)]
pub use self::original::OriginalReport;
use self::state::*;
use self::verbs::*;

/// Логический каталог скриптов кампании.
/// Оригинал обходит его `FindFirstFile` и `std::sort`; [`Assets::list_directory`] уже отсортирован,
/// [`RegistryBuilder::build`] сортирует ещё раз.
pub const ACTS_DIRECTORY: &str = "Scripts/acts";

/// Как далеко ушла выдача `bring`: две половины `sub_629260`/`sub_629330`, которые оригинал гонит
/// внутри обхода уведомлений сигнала разговора.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BringStage {
    /// Половина «нашёл» — `sub_629260`: импульс `BringSignal`, который ставит акт `on pre_success`
    /// квеста, если есть.
    Found,
    /// Половина поднята; ждём, пока `on pre_success` доиграет (`sub_625B20` качает очередь изнутри
    /// обработчика) — в порту `Self::drain_pre_success`.
    FoundWait,
    /// Вопрос `qqs_want_give_item` (`sub_550A90`) поднят; ждём ответа.
    Ask,
}

/// Одна выдача `bring(item, who)` в очереди.
/// Оригинал спрашивает про каждое задание по очереди модальными вопросами (у samlee три квеста
/// сразу).
#[derive(Debug, Clone, PartialEq, Eq)]
struct BringDelivery {
    task: super::task::TaskNodeId,
    item: String,
    who: String,
    stage: BringStage,
}

pub const ACT_EXTENSION: &str = ".act";

/// Что дала одна загрузка `Scripts/acts/` (числа для лога загрузки).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoadStats {
    pub files_found: usize,
    /// Сколько прочитано и разобрано: нечитаемый файл — найден, но не разобран; плохо разобранный —
    /// разобран (парсер не падает, а отбрасывает объявление и записывает это).
    pub files_parsed: usize,
    pub declarations_skipped: usize,
    pub triggers: usize,
    pub counters: usize,
    pub conditions: usize,
    pub quests: usize,
    /// Ссылки в никуда; не фатально, см. [`Registry::unresolved`].
    pub unresolved: usize,
    /// Имена, объявленные дважды (в данных — один раз, намеренно).
    pub duplicates: usize,
}

/// Три файла данных, которые читают акты; загружаются один раз рядом с кампанией.
///
/// В оригинале это три независимых ленивых синглтона (`sub_5C6100` — `locale.txt`, `sub_5C31D0` —
/// `locale2.txt`, таблица читателя `news`);
/// порт группирует их по общему сроку жизни и ради одного заимствования на сторону.
#[derive(Debug, Default)]
pub struct ScriptData {
    /// `Scripts/pol/locale.txt` — через него разрешаются два ключа `addrec` (`sub_5C5A20`) и текст
    /// `say(...)`.
    pub locale: Locale,
    /// `Scripts/pol/locale2.txt` — тело новости (`sub_52F270`).
    pub locale2: Locale2,
    /// `Scripts/Logic/news.txt` — профиль, который называет `add_news(<sys_name>)`; `None` без
    /// файла — каждый `add_news` становится logged miss.
    pub news: Option<Table>,
}

impl ScriptData {
    /// Читает три словаря из каталога игры. Нет файла — не фатально, как у оригинала: без `locale.txt` записи журнала читаются как промахи, без `locale2.txt` локализованные имена пусты (`sub_5C31A0`), без `news.txt` каждый `add_news` — промах. Ничего не пишет в среду, поэтому зовётся из любого потока.
    #[must_use]
    pub fn read(assets: &Assets) -> Self {
        let locale = match Locale::load(assets) {
            Ok(locale) => locale,
            Err(error) => {
                eprintln!("kdrport pol: no Scripts/pol/locale.txt, journal entries will read as misses: {error}");
                Locale::default()
            }
        };
        let locale2 = Locale2::load_or_empty(assets);
        let news = match load_logic_table(assets, NEWS_TABLE) {
            Ok(table) => Some(table),
            Err(error) => {
                eprintln!(
                    "kdrport pol: no Scripts/Logic/news.txt, add_news will find no profile: {error}"
                );
                None
            }
        };
        Self {
            locale,
            locale2,
            news,
        }
    }
}

/// Кампания плюс очередь, исполняющая то, что она запускает. ≙ пара синглтонов `dword_711328`
/// (сервер квестов, владелец всех `PoL::`-объектов) и `dword_7112C0` (очередь актов): один объект,
/// потому что насос «триггер сработал → в очередь его акт» должен быть в одном месте. Журнал и пул
/// новостей — тут же: их единственные писатели — три глагола актов, а место, где эффект акта
/// становится фактом, — `PolRuntime::apply_new_effects`.
#[derive(Debug)]
pub struct PolRuntime {
    registry: Registry,
    queue: ActQueue,
    stats: LoadStats,
    /// Сколько [`ActEvent`] журнала очереди уже применено.
    applied: usize,
    /// Сработавшие с загрузки триггеры по порядку (на это опираются тесты вместо stderr).
    fired: Vec<String>,
    /// Уровень, последний раз объявленный [`Self::enter_level`], чтобы [`Self::leave_level`] не расходился.
    level: Option<String>,
    /// ≙ `DiaryManagerImp` (`0x70FC04`) + карта ключей `dword_711340`.
    journal: QuestLog,
    /// ≙ `dword_710F24`: счётчик «дневник менялся». `Diary::Add` (`sub_52C780`) кончается
    /// `sub_57CBF0()` (`++dword_710F24`), один `addrec` делает два `Add` (`sub_5CB7C0`), т.е.
    /// сдвигает на 2; `Diary::Remove` (`sub_529770`) не увеличивает. Читает форма уровня
    /// (`GameFormImp::Do`, `sub_569F30`): каждые 0.35 с сравнивает со снимком (`sub_57CBD0` над
    /// `dword_710F20`) и пишет «В журнал добавлена запись».
    journal_stamp: u64,
    /// ≙ `NewsInfoPoolImp` (`0x70FBE8`).
    news: NewsPool,
    /// Три словаря глаголов; пусты до [`PolRuntime::load_data`].
    data: ScriptData,
    /// Сколько разговоров начато ≙ `QuestServer+148` (`{ДИЗ}` `0x5D0551 inc dword ptr [ebx+0x94]`);
    /// что оригинал делает с числом, не установлено.
    talks: u64,
    /// Выдачи `bring` по порядку очереди — вторая половина тракта разговора; пустеет только
    /// ответами мира ([`PolRuntime::pump_bring_deliveries`]).
    bring_pending: Vec<BringDelivery>,
    /// С кем идёт разговор: `sys_name` тела, по которому щёлкнул игрок ([`PolRuntime::talk`]); держится, пока очередь актов и выдачи `bring` этого разговора не опустеют. Акты, поставленные за это время, получают рамку тихого разговора ([`crate::logic::pol::quiet_talk`]). В сейв не пишется: загрузка начинается с пустой очереди.
    talk_partner: Option<String>,
    /// Длины поиндексных кусков (условия, квесты, задачи) реестра БЕЗ добавочного файла правок
    /// данных; `None` — кампания собрана без него. Сейв этой формы записан до правки.
    base_shape: Option<(usize, usize, usize)>,
    /// Только хвост ВЗ вычисляет новые условия из мира старого сейва.
    refresh_vz_tail: bool,
}
