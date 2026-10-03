//! Сериализуемый снимок живого состояния скриптовой кампании — кусок-носитель `PoL::Persistent`.
//!
//! Состав установлен разведкой Persistent-потока и переносится **поимённо или поиндексно**:
//! * счётчики и триггеры — **поимённо** (`Vec<(name, …)>`): устойчиво к смене порядка разбора `.act`;
//! * условия, квесты, задачи — **поиндексно**: порядок узлов детерминирован
//!   [`super::registry::RegistryBuilder::build`] (сортировка файлов + порядок объявлений), на
//!   загрузке — проверка `len()`;
//! * `initial`/гейты счётчиков и вся конструкция (узлы, акты, ссылки) НЕ сохраняются: загрузка =
//!   пересборка реестра обычным путём + перезапись живых полей.
//!
//! НЕ сохраняется (к моменту сейва пусто): очередь актов, `applied`, журнал `fired`,
//! bring-заявки/приостановленный обход, контекст разговора, `pending`,
//! `quest_dirty`/`pre_success_pending`.
//!
//! ⛔ Чтение при загрузке ТИХОЕ: поля пишутся напрямую, без
//! `counter_set`/`set_context`/`cond_set_internal` и прочих нотификаций, иначе восстановление само
//! поднимет граф,
//! и одноразовые `strigger` с заново проставленным `fired` переиграются до перезаписи триггеров.

use super::journal::{NewsInfo, QuestEntry, Record};
use super::quest::QuestState;
use super::task::TaskState;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Один счётчик ≙ `Counter+16` (`value`) — единственное, что сериализует оригинал; `initial` и
/// гейты восстанавливаются разбором.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveCounter {
    /// Имя узла в нижнем регистре, как в реестре; анонимные константы сравнений не сохраняются.
    pub name: String,
    pub value: i32,
}

/// Один триггер ≙ `Trigger+29` (`fired`) — единственное живое поле триггера.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveTrigger {
    pub name: String,
    /// `Trigger+29` — «сработал»; для `strigger` в этом весь смысл сохранения.
    pub fired: bool,
}

/// Один узел условия, поиндексно. ≙ порядок записи `sub_62F7C0`: `initial (+16)`, `internal_state
/// (+17)`, `enabled (+19)`, `state (+18)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveCond {
    pub initial: bool,
    pub internal: bool,
    pub state: bool,
    pub enabled: bool,
}

/// Один квест, поиндексно. ≙ шесть полей `sub_626150`/`sub_625FE0`: `enabled +16`, `state +20`, три
/// зеркала задач `+44/48/52`, `short_circuit +96`, `pre_success_talk +100`.
/// Слоты задач, `remind`/`depends_on` и хук-акты — от разбора, не сохраняются.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveQuest {
    pub enabled: bool,
    /// `+17` — разрешение из `quest disabled`; `reset` сжимает `enabled` им.
    pub master: bool,
    pub state: QuestState,
    /// `+44/+48/+52` — зеркало публикации каждой из трёх задач.
    pub task_states: [TaskState; 3],
    /// `+96` — «короткий путь уже сыграл»: единственная защита от двойной награды.
    pub short_circuit: bool,
    /// `+100` — номер рассылки разговора, где импульс «нашёл» прошёл последним (`None` ≙
    /// конструкторский `-1`).
    pub pre_success_talk: Option<u64>,
}

/// Одна задача, поиндексно. ≙ `Task.internal +16 / published +20 / enabled +24` плюс наблюдаемые
/// EliminateTask: `+60` список тел и признак владельца-условия.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveTask {
    /// `+16` — «сырое» состояние; выключенная задача копит в нём провалы.
    pub internal: TaskState,
    /// `+20` — что последний раз услышали подписчики.
    pub published: TaskState,
    pub enabled: bool,
    /// Узел построен условием `completed(...)/notcompleted(...)`, а не полем `task :` квеста.
    pub condition_owned: bool,
    /// ≙ `EliminateTask+60`: наблюдаемые тела.
    /// «Никого не добавляли» ≠ «всех убрали»; восстановление списка и есть восстановление счётчика.
    pub watched: Vec<String>,
}

/// Дневник + индекс ключей. ≙ кусок `logic_diary` (`sub_52B890` → `sub_52D560`: `last_id`, счётчик,
/// `{id, parent, string, flag}`) и индекс `dword_711340` (`quest key → {theme_id, entry_id}`), без
/// которого `eraserec` слепнет.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveJournal {
    /// ≙ `this + 4` — счётчик выданных id; переживает очистку списка.
    pub last_id: i32,
    pub records: Vec<Record>,
    pub keys: Vec<(String, QuestEntry)>,
}

/// Живое состояние кампании, которое [`super::runtime::PolRuntime`] перезаписывает при загрузке
/// поверх пересобранного реестра.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavePol {
    pub counters: Vec<SaveCounter>,
    pub triggers: Vec<SaveTrigger>,
    pub conditions: Vec<SaveCond>,
    pub quests: Vec<SaveQuest>,
    pub tasks: Vec<SaveTask>,
    pub context_level: String,
    pub context_phase: i32,
    pub context_episode: i32,
    pub heroes: BTreeSet<String>,
    pub corpses: BTreeSet<String>,
    pub journal: SaveJournal,
    /// ≙ `dword_710F24` — штамп «дневник менялся».
    pub journal_stamp: u64,
    pub news: Vec<NewsInfo>,
    /// Счётчик начатых разговоров ≙ `QuestServer+148`.
    pub talks: u64,
}

/// Почему [`SavePol`] нельзя записать в этот реестр: длины поиндексных кусков не сошлись (≙ `Wrong
/// save version`); сейв от другой кампании или сборки смешивать нельзя.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolSaveError {
    Conditions {
        saved: usize,
        registry: usize,
    },
    Quests {
        saved: usize,
        registry: usize,
    },
    Tasks {
        saved: usize,
        registry: usize,
    },
}

impl std::fmt::Display for PolSaveError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            PolSaveError::Conditions { saved, registry } => write!(
                formatter,
                "save holds {saved} condition node(s), the rebuilt registry has {registry}"
            ),
            PolSaveError::Quests { saved, registry } => write!(
                formatter,
                "save holds {saved} quest(s), the rebuilt registry has {registry}"
            ),
            PolSaveError::Tasks { saved, registry } => write!(
                formatter,
                "save holds {saved} task object(s), the rebuilt registry has {registry}"
            ),
        }
    }
}

impl std::error::Error for PolSaveError {}
