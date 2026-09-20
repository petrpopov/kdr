//! KDR-147 P9 волна 1: сериализуемый снимок живого состояния скриптовой кампании
//! — кусок-носитель «PoL::Persistent» (проект `docs/superpowers/specs/2026-09-20-saves-design.md`
//! §1.3, §2.1).
//!
//! Состав установлен разведкой Persistent-потока (`docs/audit/recon-script-02-triggers.md` §4,
//! `recon-script-03-quests.md` §4) и переносится **поимённо или поиндексно — ровно как решено
//! в проекте (§3.5)**:
//!
//! * счётчики и триггеры — **поимённо** (`Vec<(name, …)>`): устойчиво к изменению порядка
//!   разбора `.act`, читаемо в тесте;
//! * условия, квесты, задачи — **поиндексно**: порядок узлов детерминирован
//!   [`super::registry::RegistryBuilder::build`] (сортировка файлов + порядок объявлений),
//!   на загрузке — `len()`-проверка;
//! * `initial`/гейты счётчиков и вся конструкция (условия-узлы, акты, ссылки) НЕ сохраняются —
//!   восстанавливаются разбором (решение (а): лоад = пересборка реестра обычным путём +
//!   перезапись живых полей).
//!
//! НЕ сохраняется (§2.1 «НЕ сохранять» — к моменту сейва пусто по гейту §4 проекта): очередь
//! актов, `applied`, журнал сработавших `fired`, bring-заявки/приостановленный обход, контекст
//! разговора, `pending`, `quest_dirty`/`pre_success_pending`.
//!
//! ⛔ Порядок чтения при лоаде — ТИХИЙ: поля перезаписываются напрямую, без
//! `counter_set`/`set_context`/`cond_set_internal` и прочих нотификаций. Иначе восстановление
//! само поднимет граф, и одноразовые `strigger` с заново проставленным `fired` успеют
//! переиграться до перезаписи триггеров (тест-приёмка 2 проекта §6).

use super::journal::{NewsInfo, QuestEntry, Record};
use super::quest::QuestState;
use super::task::TaskState;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Один счётчик в сейве. ≙ `Counter+16` (`value`, u32/i32) — единственное, что сериализует
/// оригинал (`recon-script-02` §4); `initial` и гейты восстанавливаются разбором.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveCounter {
    /// Имя узла, lower-case как в реестре. Анонимные константы сравнений не сохраняются.
    pub name: String,
    /// `Counter+16`.
    pub value: i32,
}

/// Один триггер в сейве. ≙ `Trigger+29` (`fired`) — единственное живое поле триггера
/// (`single_shot`/имена/подписки восстанавливаются разбором).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveTrigger {
    /// Имя триггера, как объявлено (сравнение — по реестровому ключу, lower-case).
    pub name: String,
    /// `Trigger+29` — «сработал». Для `strigger` это весь смысл сохранения.
    pub fired: bool,
}

/// Один узел условия в сейве, поиндексно. ≙ порядок записи `sub_62F7C0`:
/// `initial (+16)`, `internal_state (+17)`, `enabled (+19)`, `state (+18)` — все четыре бита
/// живого состояния (проект §1.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveCond {
    /// `+16` — значение, в которое возвращает `Init`.
    pub initial: bool,
    /// `+17` — «сырое» вычисленное значение, ведётся всегда.
    pub internal: bool,
    /// `+18` — опубликованное значение.
    pub state: bool,
    /// `+19` — публикация включена.
    pub enabled: bool,
}

/// Один квест в сейве, поиндексно. ≙ шесть полей `sub_626150`/`sub_625FE0` (проект §1.3):
/// `enabled +16`, `state +20`, три зеркала задач `+44/48/52`, `short_circuit +96` и
/// разговорный номер `pre_success_talk +100`.
///
/// Слоты задач (`tasks: [Option<TaskNodeId>; 3]`), `remind`/`depends_on` и хук-акты —
/// от разбора, НЕ сохраняются.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveQuest {
    /// `+16`.
    pub enabled: bool,
    /// `+17` — хозяйское разрешение из `quest disabled`; `reset` сжимает `enabled` им.
    pub master: bool,
    /// `+20` — состояние машины.
    pub state: QuestState,
    /// `+44/+48/+52` — зеркало публикации каждой из трёх задач.
    pub task_states: [TaskState; 3],
    /// `+96` — «короткий путь уже сыграл»: единственная защита от двойной награды.
    pub short_circuit: bool,
    /// `+100` — номер рассылки разговора, в которой импульс «нашёл» прошёл последним
    /// (⭐ KDR-104; `None` ≙ конструкторский `-1`).
    pub pre_success_talk: Option<u64>,
}

/// Одна задача в сейве, поиндексно. ≙ `Task.internal +16 / published +20 / enabled +24`
/// (`TaskList` — состояния детей, они же отдельные узлы) плюс EliminateTask-наблюдаемые:
/// `+60` список наблюдаемых тел (⭐ TD-Q05b — счётчик живёт самим списком) и признак
/// владельца-условия (⭐ TD-Q05a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveTask {
    /// `+16` — «сырое» состояние; выключенная задача копит в нём провалы.
    pub internal: TaskState,
    /// `+20` — что последний раз услышали подписчики.
    pub published: TaskState,
    /// `+24`.
    pub enabled: bool,
    /// ⭐ TD-Q05a: узел построен условием `completed(...)/notcompleted(...)`, а не полем
    /// `task :` квеста.
    pub condition_owned: bool,
    /// ⭐ TD-Q05b ≙ `EliminateTask+60`: наблюдаемые тела. «Никогда никого не добавляли» ≠
    /// «всех убрали» — восстановление списка и есть восстановление счётчика.
    pub watched: Vec<String>,
}

/// Дневник + ключевой индекс в сейве. ≙ кусок `logic_diary` (`sub_52B890` → `sub_52D560`:
/// `last_id`, счётчик, `{id, parent, string, flag}` на запись) плюс ключевой индекс
/// `dword_711340` (`quest key → {theme_id, entry_id}`), без которого `eraserec` слепнет.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveJournal {
    /// ≙ `this + 4` — счётчик выданных id; переживает очистку списка.
    pub last_id: i32,
    /// Все записи, в порядке вставки.
    pub records: Vec<Record>,
    /// Индекс `addrec`-ключей.
    pub keys: Vec<(String, QuestEntry)>,
}

/// Живое состояние кампании в сейве — то, что [`super::runtime::PolRuntime`] перезаписывает
/// при загрузке поверх пересобранного из исходников реестра (решение (а) проекта §5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavePol {
    /// Счётчики, поимённо (только именованные узлы).
    pub counters: Vec<SaveCounter>,
    /// Триггеры, поимённо.
    pub triggers: Vec<SaveTrigger>,
    /// Условия, поиндексно.
    pub conditions: Vec<SaveCond>,
    /// Квесты, поиндексно.
    pub quests: Vec<SaveQuest>,
    /// Задачи, поиндексно.
    pub tasks: Vec<SaveTask>,
    /// Зеркало `context(...)` — уровень.
    pub context_level: String,
    /// Зеркало `context(...)` — фаза.
    pub context_phase: i32,
    /// Зеркало `episode(N)`.
    pub context_episode: i32,
    /// Зеркало `hero(X)`.
    pub heroes: BTreeSet<String>,
    /// Зеркало `alive(X)/dead(X)` — кто в могиле.
    pub corpses: BTreeSet<String>,
    /// Дневник с ключами.
    pub journal: SaveJournal,
    /// ≙ `dword_710F24` — штамп «дневник менялся» (⭐ KDR-81).
    pub journal_stamp: u64,
    /// Пул новостей, в порядке выдачи, с прочтённостью (⭐ TD-J03).
    pub news: Vec<NewsInfo>,
    /// Счётчик начатых разговоров (⭐ E2, ≙ `QuestServer+148`).
    pub talks: u64,
}

/// Почему [`SavePol`] нельзя перезаписать в этот реестр: длины поиндексных кусков не сошлись.
/// ≙ класс гейта `Wrong save version`: сейв от другой кампании (или другой сборки порта)
/// молча смешивать нельзя.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolSaveError {
    /// `save.conditions.len() != registry.condition_count()`.
    Conditions {
        /// Сколько узлов в сейве.
        saved: usize,
        /// Сколько построил свежий разбор.
        registry: usize,
    },
    /// `save.quests.len() != registry.quest_count()`.
    Quests {
        /// Сколько квестов в сейве.
        saved: usize,
        /// Сколько построил свежий разбор.
        registry: usize,
    },
    /// `save.tasks.len() != registry.task_node_count()`.
    Tasks {
        /// Сколько задач в сейве.
        saved: usize,
        /// Сколько построил свежий разбор.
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
