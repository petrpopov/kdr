//! `PoL::Task` и подклассы — критерии завершения, из которых строится квест.
//!
//! # Задача — не предикат, а защёлка, питаемая сигналом
//!
//! `TalkTask`, `KillTask`, `BringTask` и `StubTask` не переопределяют слоты сохранения — их слоты
//! 4/5/6 это 9- и 5-байтовые переходники в `PoL::Task` (`sub_6267B0`, `sub_629580`, `sub_6267A0`),
//! своего состояния нет. Всё состояние — три поля базового класса, двигается только сигналом. В
//! двенадцатислотовом vtable нет тика, кадр задачу не зовёт.
//!
//! ```text
//! +16  internal   the raw state
//! +20  published  what the quest's mirror was last told
//! +24  enabled
//! ```
//!
//! `{ПСК}` Имена оригинальные: `PoL::Task::dump` (`sub_622000`) печатает `+20` под `state[` и `+16`
//! под `internal-state[` из таблицы `{"not completed", "completed", "failed"}` — отсюда
//! [`TaskState`].
//!
//! # Завершение пишется только при ENABLED; провал — всегда
//!
//! Асимметрия — две функции; от неё зависит каждый квест с `start_task == end_task`. `{ПСК}`
//! `0x628340`, callback «completed» — один `if` вокруг всего тела:
//!
//! ```text
//! if (this->enabled && this->internal != Completed) {
//!     if (this->published != Completed) { this->published = Completed; notify(Completed); }
//!     this->internal = Completed;
//! }
//! ```
//!
//! `{ПСК}` `0x628310`, callback «failed», пишет `internal` ВНЕ гейта:
//!
//! ```text
//! if (this->internal == NotCompleted) {
//!     if (this->enabled && this->published != Failed) { this->published = Failed; notify(Failed); }
//!     this->internal = Failed;
//! }
//! ```
//!
//! ВЫКЛЮЧЕННАЯ задача игнорирует завершение, но запоминает провал и публикует его при включении
//! ([`Registry::task_set_enabled`], ≙ `sub_624610`). Важны обе половины:
//! * без гейта на завершении `bartolomiu_2` закрылся бы в миг разговора с Мору: его `end_task`
//!   (второй независимый объект `talk(bartolomiu)`) запомнил бы разговор, ВЫДАВШИЙ квест, и
//!   переопубликовал при включении — докладывать не пришлось бы;
//! * без отложенной публикации задача, проваленная выключенной, молчала бы вечно, и квест не дошёл
//!   бы до `ReadyToFail`.
//!
//! # Что чем движется
//!
//! Числа — объекты, которые кампания строит (`tests/logic_pol_quest.rs`), а не вхождения слова:
//!
//! | task | objects built | driven by |
//! |---|---|---|
//! | `talk(X)` | 181 | [`SignalKind::Talk`] keyed on `X` |
//! | `dead(X)` | 48 | [`SignalKind::Dead`] keyed on `X` — `KillTask` flag=1, named-1 ONLY (`6279B0`) |
//! | a multi-part field | 2 | its members, aggregated |
//! | `bring(item, who)` | 28 | [`SignalKind::Talk`] keyed on `who`, through the delivery walk of `Registry::walk_bus` |
//! | `stub` | 6 | nothing, by design — the author drives it with `qsend` from a trigger |
//! | `kill(X)` as a TASK | 1 | [`SignalKind::Kill`] → Completed / [`SignalKind::Dead`] → Failed, keyed on `X` — named victim, not a faction |
//! | `eliminate(faction, level)` | 15 (в условиях `completed`) | событийный автомат: спавн тела группы на уровне задачи, деструкция, вход на уровень — см. `Registry::eliminate_spawn` |
//! | `talk2(X)` / `bring2(item, who)` | 0 в КДР, ~40 в ВЗ (все ордера пилоту/водителю/дрону) | как `talk`/`bring`, но без провала по смерти — флаг `+48`/`+64` = 1 |
//! | `alive` | **0** | not mapped, see [`TaskKind::Unmapped`] |
//!
//! 232 из 266 объектов задач несёт настоящее событие, остальные 6 — `stub`. Инертный критерий квест
//! не двигает, `qsend` двигает — им кампания ведёт квесты, критерии которых выразить не может.

use super::ast::{TaskExpr, TaskPrim, TaskVerb, TaskVerbKind};
use super::quest::QuestTaskSlot;
use super::registry::{QuestId, Registry};
use super::signal::{BusLeaf, SignalKind};

/// Глубина цепочки `REF_TASK`, до которой порт идёт; в данных нет ни одной задачи верхнего уровня.
pub const MAX_TASK_REF_DEPTH: usize = 16;

/// Три значения задачи ≙ таблица `PoL::Task::dump` (`sub_622000`): `{"not completed", "completed",
/// "failed"}` = `0`, `1`, `2`.
/// `internal`/`published` идут в сейв (`code()` — то, что сериализует оригинал).
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
)]
pub enum TaskState {
    #[default]
    NotCompleted,
    Completed,
    Failed,
}

impl TaskState {}

/// Где порт хранит один объект задачи — индекс в арене задач [`Registry`].
/// ⚠️ Не [`super::registry::TaskId`] (тот — ОБЪЯВЛЕНИЯ `task NAME = …;`, которых в кампании нет):
/// это живой объект, и квест `start_task : talk(x); end_task : talk(x);` владеет ДВУМЯ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskNodeId(pub(super) u32);

impl TaskNodeId {
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Какой класс построил бы оригинал для этого критерия.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskKind {
    /// `talk(X)` / `talk2(X)` ≙ `PoL::TalkTask`, v-table `0x69A1A0`. Сигнал разговора (`+40`) и,
    /// если `fails_on_death`, сигнал смерти X (`+44`, провал).
    /// `{ДИЗ}` `talk` (узел 66) → `sub_5F5430` → `sub_621740` → ctor `sub_627DA0`: флаг `+48 = 0`,
    /// обе подписки. `talk2` (узел 67) → `sub_5F4FA0` → `sub_621580` → ctor `sub_627FD0` с
    /// `push 1` (`0x6215CC`): флаг `+48 = 1`, подписка на смерть (`sub_628310`) пропущена.
    Talk { who: String, fails_on_death: bool },
    /// `dead(X)` ≙ `PoL::KillTask`, v-table `0x69A16C`.
    /// ДВА сигнала (`+44`, `+48`), оба помечены `sub_627D70`; порт читает их как `on_kill` и
    /// `on_dead` — единственные два сигнала смерти на шине.
    /// {ДАН} 49 живых вхождений, `X` всегда ТЕЛО (`dead(lor)`, `dead(gill)`, `dead(stream)`).
    Dead { who: String },
    /// `kill(X)` **как задача** ≙ `PoL::KillTask 6279B0` с флагом `+28 = 0`: X — ключ ИМЕНОВАННОЙ
    /// ЖЕРТВЫ в TaskDatabase, не фракция. `{ДИЗ}` `627D40`/`627CD0`: подписки named-0 (сигнал kill)
    /// → **Completed**, named-1 (любая смерть) → **Failed**, если ещё не Completed (убийство не
    /// должно превратиться в провал от следующего dead-сигнала). Внутреннее состояние пишется и при
    /// ВЫКЛЮЧЕННОЙ задаче, `enabled` гейтит только публикацию (в отличие от TalkTask `628340`,
    /// `Self::task_react`). «`kill(X)` называет ФРАКЦИЮ» опровергнуто: в конструкторе нет ни
    /// Alignment, ни обхода членов. Единственное живое употребление `kill(mercenaries)` (`quest
    /// syndicate_1`) называет ключ, для которого данные не порождают сигнал `Kill` — свойство
    /// ДАННЫХ, не повод моделировать зачистку. (Двухаргументный АКТ `kill(jerom,gate_1)` — другой
    /// глагол; различаются арностью.)
    Kill { victim: String },
    /// `bring(item, who)` ≙ `PoL::BringTask`, v-table `0x69A21C`: сигнал плюс подобъект, который
    /// отдаёт слот 8 (`sub_6291C0` → `*(this+7)`) — половина, которую слушает `on pre_success`:
    /// `BringTaskDetails::ThingsFinder`/`ThingsTaker`.
    /// `{ДИЗ}` Как у `TalkTask`, флаг `+64` решает, подписан ли `sub_628310` на смерть `who`
    /// (провал): `bring` (узел 59) → `sub_5D7890` → `sub_620130` → ctor `sub_6284D0`, флаг 0,
    /// подписан; `bring2` (узел 60) → `sub_5D72D0` → `sub_61FF40` → ctor `sub_628740` с `push 1`
    /// (`0x61FF8E`), не подписан.
    Bring {
        item: String,
        who: String,
        fails_on_death: bool,
    },
    /// `eliminate(faction, level)` ≙ `PoL::EliminateTask`, v-table `0x69A458`. Единственная задача
    /// со своим состоянием: переопределяет слоты 4/5/6 и держит `TaskDatabase::Connection`. ⚠️
    /// **Инертна**, как задача без драйвера: оба аргумента — фракция и карта (`s_service,club_out`,
    /// `rich_guard,suburbia`, `police,gigamarket`, `army,crossroad`), `recon-script-03` называет
    /// класс и соединение, семантику не берёт. `Registry::task_eliminate_done` — шов для будущего
    /// рекона. {ДАН} Кампании это НИЧЕГО не стоит: `eliminate(...)` 15 раз, но все живые — внутри
    /// условий `completed(...)`/`notcompleted(...)`; четыре настоящих поля `task : eliminate(...)`
    /// — в `beyker.act`, весь файл — один `/* … */`. `tests/logic_pol_quest.rs` считает ноль
    /// объектов `Eliminate`.
    Eliminate { faction: String, level: String },
    /// `stub` ≙ `PoL::StubTask`, v-table `0x69A124`.
    /// Все слоты базовые: сам не кончится, автор двигает его `qsend` из триггера.
    Stub,
    /// Голый список примитивов — многосоставное поле `task :` ≙ `PoL::TaskList`, v-table
    /// `0x699FA0`, агрегируется `sub_627750`.
    List(Vec<TaskNodeId>),
    /// Глагол задачи, который рекон не сопоставил классу. ⚠️ **Намеренно инертен.** {ДАН} `alive` —
    /// **0** вхождений как поле `task :` (36 раз, всегда УСЛОВИЕ). В образе нет v-table
    /// `AliveTask`: глагол сворачивается в один из пяти классов, но в какой и с каким флагом — не
    /// измерено, а гадать запрещено. Записывается, не завершается, сообщается. (`talk2`/`bring2`
    /// сюда больше не попадают — см. [`TaskKind::Talk`], [`TaskKind::Bring`].)
    Unmapped { verb: TaskVerbKind },
    /// `REF_TASK`, называющая необъявленную задачу: инертна, записана в
    /// [`Registry::unresolved`](super::registry::Registry::unresolved).
    Missing(String),
}

/// Кого извещать при публикации ≙ `NotifyFn<function<void(TaskState)>>` по `Task+12`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskSubscriber {
    /// Один из трёх слотов квеста ≙ `sub_625DC0` / `sub_625C70` / `sub_625A80`.
    Quest(QuestId, QuestTaskSlot),
    /// `TaskList`, в которую входит задача ≙ `sub_627750`.
    List(TaskNodeId),
}

/// Один живой объект задачи ≙ `PoL::Task`, база всех критериев.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskNode {
    pub kind: TaskKind,
    /// `+16` — сырое состояние; завершение двигает его только при enabled, провал — всегда.
    internal: TaskState,
    /// `+20` — что последний раз услышали подписчики.
    published: TaskState,
    enabled: bool,
    /// `+12`, в порядке подписки.
    subscribers: Vec<TaskSubscriber>,
    /// Построен ли объект УСЛОВИЕМ (`completed(...)` над выражением), а не полем `task :` квеста:
    /// критерий тот же, владелец другой.
    pub(super) condition_owned: bool,
    /// Список наблюдаемых тел EliminateTask (`62C070+60`, счётчик `+0x44`).
    /// Пуст у остальных видов; «никого не добавляли» ≠ «всех убрали» — счётчик живёт самим списком,
    /// 1→0 бывает только из непустого. Запись — ОДНО тело (пара имя + номер сущности), не имя:
    /// три одноимённых `police_w` — три записи ([`Watched`]).
    pub(super) watched: Vec<Watched>,
}

/// Наблюдаемое тело EliminateTask. Узел списка `+0x3C` оригинала несёт пару: копию строки имени
/// (`{ДИЗ 0x62C9CD..0x62C9D7}` копирующий конструктор от `[ebp+8]`) и номер сущности
/// (`{ДИЗ 0x62C9DD..0x62C9E0}` `[ebp+0xC]` → поле узла `+0x24`); обработчик деструкции
/// `62CC60` ищет узел по НОМЕРУ (`{ДИЗ 0x62CCA4}` `cmp [esi+0x24], ecx`), имя для поиска не читается.
/// `entity` — номер тела сцены (≙ id сущности); `None` — запись из сейва или с прошлого визита
/// уровня, ещё не привязанная к живому телу: её привязывает первый спавн тела того же имени
/// ([`Registry::eliminate_spawn`]), а снимает деструкция тела того же имени, если своей записи у
/// тела нет ([`Registry::eliminate_destroy`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watched {
    pub name: String,
    pub entity: Option<usize>,
}

impl TaskNode {
    fn new(kind: TaskKind) -> Self {
        Self {
            kind,
            internal: TaskState::NotCompleted,
            published: TaskState::NotCompleted,
            // Квест включает три задачи через `Quest::recalcEnabled` (`sub_6256A0`) при своём
            // reset, а `Task::setEnabled` действует только на СМЕНУ — начинать с «выключена» нужно,
            // чтобы первый вызов что-то сделал.
            enabled: false,
            subscribers: Vec::new(),
            // Объекты, построенные УСЛОВИЕМ: квест их не включает (рождаются включёнными) и в счёт
            // покрытия полей они не входят.
            condition_owned: false,
            watched: Vec::new(),
        }
    }

    #[must_use]
    pub fn internal(&self) -> TaskState {
        self.internal
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn condition_owned(&self) -> bool {
        self.condition_owned
    }

    /// Наблюдаемые тела EliminateTask (`+60`) — читает parity-тест сейва: список и есть счётчик,
    /// восстановление списка = восстановление задачи.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn watched(&self) -> Vec<String> {
        self.watched.iter().map(|w| w.name.clone()).collect()
    }

    #[must_use]
    pub fn published(&self) -> TaskState {
        self.published
    }

    #[must_use]
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Тихая перезапись живого состояния из сейва — все три поля базового класса (`internal +16 /
    /// published +20 / enabled +24`) разом, БЕЗ публикации и нотификации (загрузка не вправе
    /// переиграть переходы квестов).
    /// `watched` и `condition_owned` пишет сам [`super::saves`] (они `pub(super)`).
    pub(super) fn restore_state(
        &mut self,
        internal: TaskState,
        published: TaskState,
        enabled: bool,
    ) {
        self.internal = internal;
        self.published = published;
        self.enabled = enabled;
    }
}

impl Registry {
    #[must_use]
    pub fn task_node(&self, id: TaskNodeId) -> &TaskNode {
        &self.task_nodes[id.index()]
    }

    /// Сколько объектов задач построила кампания; больше числа полей `task :`: многосоставное поле
    /// строит `TaskList` поверх членов.
    #[must_use]
    pub fn task_node_count(&self) -> usize {
        self.task_nodes.len()
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn task_nodes(&self) -> &[TaskNode] {
        &self.task_nodes
    }

    /// Построить дерево объектов одного поля `task :`/`start_task :`/`end_task :`.
    /// `None` для пустого выражения (грамматика позволяет, данные не пишут); ОТСУТСТВУЮЩЕЕ поле —
    /// другое дело: при reset оно стоит `TaskState::Completed`
    /// ([`Registry::quest_reset`](super::registry::Registry)).
    pub(super) fn build_task(
        &mut self,
        expr: &TaskExpr,
        owner: &str,
        file: &str,
    ) -> Option<TaskNodeId> {
        self.build_task_at(expr, owner, file, 0)
    }

    fn build_task_at(
        &mut self,
        expr: &TaskExpr,
        owner: &str,
        file: &str,
        depth: usize,
    ) -> Option<TaskNodeId> {
        let parts: Vec<TaskNodeId> = expr
            .parts
            .iter()
            .map(|part| self.build_task_prim(part, owner, file, depth))
            .collect();
        match parts.len() {
            0 => None,
            1 => Some(parts[0]),
            _ => {
                // ⚠️ Голый СПИСОК, не операторное выражение: `task : dead(andre) dead(max);` без
                // разделителя, выполнить надо каждый (`_tom.act:65`).
                let list = self.push_task(TaskKind::List(parts.clone()));
                for child in parts {
                    self.task_nodes[child.index()]
                        .subscribers
                        .push(TaskSubscriber::List(list));
                }
                Some(list)
            }
        }
    }

    fn build_task_prim(
        &mut self,
        part: &TaskPrim,
        owner: &str,
        file: &str,
        depth: usize,
    ) -> TaskNodeId {
        match part {
            TaskPrim::Verb(verb) => {
                let kind = task_kind(verb);
                self.push_task(kind)
            }
            TaskPrim::Ref(name) => {
                let declared = self
                    .task_by_name(name)
                    .map(|id| self.tasks()[id.index()].task.clone());
                match declared {
                    Some(expr) if depth < MAX_TASK_REF_DEPTH => self
                        .build_task_at(&expr, owner, file, depth + 1)
                        .unwrap_or_else(|| self.push_task(TaskKind::Missing(name.clone()))),
                    _ => {
                        // ОТСТУПЛЕНИЕ без последствий: оригинал разрешает `REF_TASK` в ОДИН объект
                        // объявления, порт строит свежий на каждую ссылку. {ДАН} верхнеуровневых
                        // `task` в кампании нет, все `REF_TASK` висят.
                        self.note_task_ref(file, owner, name);
                        self.push_task(TaskKind::Missing(name.clone()))
                    }
                }
            }
        }
    }

    pub(super) fn push_task(&mut self, kind: TaskKind) -> TaskNodeId {
        let id = TaskNodeId(self.task_nodes.len() as u32);
        let signals: &[SignalKind] = match &kind {
            // ОДИН лист и для разговора, и для смерти собеседника (второй узел оригинала,
            // `sub_628310`, только при флаге 0): листы шины не помечены видом сигнала, второй лист
            // попал бы в обход разговора дважды — `bring` спросил бы о выдаче снова после «нет».
            // Смерть фильтрует [`Self::task_leaf_matches`].
            TaskKind::Talk { .. } => &[SignalKind::Talk],
            // `bring(item, who)` слушает ТОТ ЖЕ сигнал разговора, что `talk(X)`, ключ — второй
            // аргумент (`sub_6284D0`/`sub_628740` подписывают `sub_629330` на сигнал с именем
            // `who`, {ДИЗ}); смерть `who` — как у `talk`.
            TaskKind::Bring { .. } => &[SignalKind::Talk],
            // (`6279B0` flag +28): `dead(X)` подписан ТОЛЬКО на dead (named-1) — kill его не
            // завершает; `kill(X)` на ОБА: kill → Completed (`627D40`), dead → Failed, если ещё не
            // Completed (`627CD0`).
            TaskKind::Dead { .. } => &[SignalKind::Dead],
            TaskKind::Kill { .. } => &[SignalKind::Kill, SignalKind::Dead],
            _ => &[],
        };
        // Подписка задачи — узел ТОЙ ЖЕ шины, что у условий; регистрация в одном журнале с
        // `push_cond` ([`super::registry`]) даёт порядок подписки, в котором разбирался каталог.
        for _ in signals {
            self.bus_leaves.push(BusLeaf::Task(id));
        }
        self.task_nodes.push(TaskNode::new(kind));
        id
    }

    pub(super) fn subscribe_task(&mut self, id: TaskNodeId, subscriber: TaskSubscriber) {
        self.task_nodes[id.index()].subscribers.push(subscriber);
    }

    /// Включить/выключить задачу ≙ `Task::setEnabled`, `sub_624610`:
    ///
    /// ```text
    /// if (this->enabled != v) {
    ///     this->enabled = v;
    ///     vslot11(this, v);                              // push `enabled` into the signal
    ///     if (this->enabled && this->internal != this->published) {
    ///         this->published = this->internal;
    ///         notify(this->published);                   // the DEFERRED publication
    ///     }
    /// }
    /// ```
    ///
    /// Отдельного объекта-сигнала у порта нет, слот 11 — само поле `enabled`, его читает
    /// `Registry::walk_bus`.
    pub fn task_set_enabled(&mut self, id: TaskNodeId, enabled: bool) {
        let published = {
            let node = &mut self.task_nodes[id.index()];
            if node.enabled == enabled {
                return;
            }
            node.enabled = enabled;
            if !enabled || node.internal == node.published {
                None
            } else {
                node.published = node.internal;
                Some(node.published)
            }
        };
        // ≙ `TaskList::setEnabled` (`sub_627290`): обходит детей и зовёт `sub_624610` на каждом —
        // член списка включается и выключается вместе с ним.
        if let TaskKind::List(children) = self.task_nodes[id.index()].kind.clone() {
            for child in children {
                self.task_set_enabled(child, enabled);
            }
        }
        if let Some(state) = published {
            self.task_notify(id, state);
        }
    }

    /// Критерий выполнен ≙ `0x628340` — полностью игнорируется при выключенной задаче (почему
    /// банкование KillTask сюда не распространяется — `Self::task_react`).
    pub fn task_mark_completed(&mut self, id: TaskNodeId) {
        let published = {
            let node = &mut self.task_nodes[id.index()];
            if !node.enabled || node.internal == TaskState::Completed {
                return;
            }
            let publish = node.published != TaskState::Completed;
            node.published = TaskState::Completed;
            node.internal = TaskState::Completed;
            publish
        };
        if published {
            self.task_notify(id, TaskState::Completed);
        }
    }

    /// Критерий уже не выполнить ≙ `0x628310` — банкуется и при выключенной, публикуется
    /// [`Registry::task_set_enabled`] при включении.
    pub fn task_mark_failed(&mut self, id: TaskNodeId) {
        let published = {
            let node = &mut self.task_nodes[id.index()];
            if node.internal != TaskState::NotCompleted {
                return;
            }
            let publish = node.enabled && node.published != TaskState::Failed;
            if publish {
                node.published = TaskState::Failed;
            }
            node.internal = TaskState::Failed;
            publish
        };
        if published {
            self.task_notify(id, TaskState::Failed);
        }
    }

    /// Подходящий сигнал дошёл до листа задачи — реакция ПО ВИДУ: задачи смерти НЕ следуют правилам
    /// TalkTask (`6279B0` flags):
    ///
    /// * `kill(X)` + сигнал KILL → completed (`627D40`), **банкуется** и при выключенной;
    /// * `kill(X)` + сигнал DEAD → failed (`627CD0`, flag=0) — no-op, если уже completed;
    /// * `dead(X)` + сигнал DEAD → completed (`627CD0`, flag=1), банкуется так же;
    /// * остальное (`talk`, `bring`) — по правилу TalkTask `628340`: весь callback завершения
    ///   гейтится `enabled`, завершение при выключенной отбрасывается. Контракт данных: квест
    ///   `start_task+end_task : talk(держатель)` обязан требовать ВТОРОГО разговора, а не
    ///   закрываться в момент решения главной задачи (`logic_pol_quest.rs`, errand); поэтому факт
    ///   на выключенной задаче НЕ банкуется.
    pub(super) fn task_react(&mut self, id: TaskNodeId, kind: SignalKind) {
        match self.task_nodes[id.index()].kind.clone() {
            TaskKind::Kill { .. } => {
                if kind == SignalKind::Dead {
                    self.task_mark_failed(id);
                } else {
                    self.task_bank_completed(id);
                }
            }
            TaskKind::Dead { .. } => self.task_bank_completed(id),
            // `talk(X)` (токен 66, `sub_5F5430` → `sub_627DA0`) подписан и на DEAD(X) вторым узлом
            // (`sub_628310`, вид 1): собеседник погиб — разговор уже не состоится, задача
            // проваливается (банкуется и выключенной). `talk2` (67, флаг=1) второго узла не имеет.
            // `bring` — тот же `sub_628310` по `who`.
            TaskKind::Talk { .. } | TaskKind::Bring { .. } if kind == SignalKind::Dead => {
                self.task_mark_failed(id);
            }
            _ => self.task_mark_completed(id),
        }
    }

    /// Критерий выполнен, и ФАКТ банкуется даже при выключенной задаче — публикуется
    /// [`Registry::task_set_enabled`] при включении. ≙ писатели завершения KillTask
    /// `627D40`/`627CD0`: пишут внутреннее состояние безусловно,
    /// `enabled` гейтит только публикацию. `628340` TalkTask гейтит ВСЁ завершение (см.
    /// [`Self::task_react`]) — два правила намеренно НЕ сливаются.
    pub(super) fn task_bank_completed(&mut self, id: TaskNodeId) {
        let published = {
            let node = &mut self.task_nodes[id.index()];
            if node.internal == TaskState::Completed {
                return;
            }
            let publish = node.enabled && node.published != TaskState::Completed;
            if publish {
                node.published = TaskState::Completed;
            }
            node.internal = TaskState::Completed;
            publish
        };
        if published {
            self.task_notify(id, TaskState::Completed);
        }
    }

    /// Пересчитать `TaskList` по членам ≙ `sub_627750`: любой провал проваливает список, иначе
    /// завершены должны быть все.
    fn task_recompute_list(&mut self, id: TaskNodeId) {
        let TaskKind::List(children) = self.task_nodes[id.index()].kind.clone() else {
            return;
        };
        let failed = children
            .iter()
            .filter(|child| self.task_nodes[child.index()].published == TaskState::Failed)
            .count();
        let done = children
            .iter()
            .filter(|child| self.task_nodes[child.index()].published == TaskState::Completed)
            .count();
        let value = if failed != 0 {
            TaskState::Failed
        } else if done == children.len() {
            TaskState::Completed
        } else {
            TaskState::NotCompleted
        };
        let published = {
            let node = &mut self.task_nodes[id.index()];
            node.internal = value;
            if node.enabled && node.published != value {
                node.published = value;
                true
            } else {
                false
            }
        };
        if published {
            self.task_notify(id, value);
        }
    }

    /// Обойти список уведомлений в порядке подписки ≙ `sub_6295B0`.
    fn task_notify(&mut self, id: TaskNodeId, state: TaskState) {
        let subscribers = self.task_nodes[id.index()].subscribers.clone();
        for subscriber in subscribers {
            match subscriber {
                TaskSubscriber::Quest(quest, slot) => self.quest_on_task_state(quest, slot, state),
                TaskSubscriber::List(parent) => self.task_recompute_list(parent),
            }
        }
        // ≙ `62D840`: задача опубликовала состояние — все условия, держащие ЕЁ объект,
        // пересчитываются и публикуют изменение родителям (триггерам/квестам).
        let cond_leaves = self
            .task_pred_leaves
            .get(&id.0)
            .cloned()
            .unwrap_or_default();
        for cond in cond_leaves {
            self.cond_recompute(cond);
        }
    }

    /// Сигнал дошёл до задач; зовётся из [`Registry::signal_about`] сразу после того, как условия
    /// увидели тот же импульс. ⚠️ ПОРЯДОК листьев условий и задач не установлен (у оригинала оба —
    /// подписчики одного сигнала в порядке конструирования); для кампании неважен: триггер лишь
    /// СТАВИТ акт в очередь, так что `qsend` вдогонку ложится после публикации задачи, а `qsend`
    /// идемпотентен на достигнутом состоянии (`0x626060` пишет `Completed` только поверх
    /// не-`Failed`).
    ///
    /// # Заявка `bring` ПРИОСТАНАВЛИВАЕТ обход на своей позиции
    ///
    /// У оригинала каждая задача держит одно соединение с сигналом, обход (`sub_6295B0`) достигает
    /// их в порядке подписки; обработчик `BringTask` — `sub_629330` — спрашивает игрока модальным
    /// вопросом (`sub_550A90`, `qqs_want_give_item`), т.е. обход стоит внутри обработчика до
    /// ответа. Слушатели после bring идут потом, когда «да» уже завершило bring и через пересчёт
    /// квеста включило `end_task`, чей talk завершает сдачу (`crazy_mary_1` закрывается на ВТОРОМ
    /// разговоре именно поэтому). Порт не может блокировать обход вопросом и делает явно то, что
    /// оригинал делает неявно: обход встаёт на первой заявке, остаток запускает
    /// [`Registry::bring_resume_walk`] в момент ответа.
    pub(super) fn task_leaf_matches(&self, id: TaskNodeId, kind: SignalKind, key: &str) -> bool {
        let kind_of = |who: &str| who.eq_ignore_ascii_case(key);
        // `talk(X)`/`bring(_, X)` висят на kind 3 (разговор) и, при флаге 0, kind 1 (смерть X —
        // провал); `talk2`/`bring2` — только на kind 3.
        // `dead(X)` — только на DEAD (`6279B0` flag=1, named-1);
        // `kill(X)` — на ОБА вида смерти с разной реакцией ([`Self::task_react`]).
        match (&self.task_nodes[id.index()].kind, kind) {
            (TaskKind::Talk { who, .. }, SignalKind::Talk) => kind_of(who),
            (
                TaskKind::Talk {
                    who,
                    fails_on_death: true,
                }
                | TaskKind::Bring {
                    who,
                    fails_on_death: true,
                    ..
                },
                SignalKind::Dead,
            ) => kind_of(who),
            (TaskKind::Dead { who }, SignalKind::Dead) => kind_of(who),
            (TaskKind::Kill { victim }, SignalKind::Kill | SignalKind::Dead) => kind_of(victim),
            (TaskKind::Bring { who, .. }, SignalKind::Talk) => kind_of(who),
            _ => false,
        }
    }

    /// Лист `bring` с неотвеченной выдачей — лист, на котором паркуется обход (сторона импульса;
    /// гейт при вопросе — [`Registry::bring_claim_alive`]).
    pub(super) fn task_leaf_is_unsolved_bring(&self, id: TaskNodeId, kind: SignalKind) -> bool {
        kind == SignalKind::Talk
            && matches!(&self.task_nodes[id.index()].kind, TaskKind::Bring { .. })
            && self.task_nodes[id.index()].internal() == TaskState::NotCompleted
    }

    /// Запарковать обход на неразрешённой bring: заявка уходит в тракт выдачи, листья после неё В
    /// ПОРЯДКЕ ОБХОДА ждут ответа; `true`, если запарковали.
    /// Парковка игнорирует enabled задачи (гейт enable принадлежит вопросу, не позиции обхода).
    pub(super) fn task_park_bring(
        &mut self,
        id: TaskNodeId,
        kind: SignalKind,
        remaining: Vec<BusLeaf>,
    ) -> bool {
        if kind != SignalKind::Talk || !self.task_leaf_is_unsolved_bring(id, kind) {
            return false;
        }
        if self.bring_suspended.is_some() {
            return false;
        }
        let TaskKind::Bring { item, who, .. } = self.task_nodes[id.index()].kind.clone() else {
            return false;
        };
        self.bring_claims.push(BringClaim {
            task: id,
            item: item.clone(),
            who,
        });
        self.bring_suspended = Some(SuspendedBring {
            task: id,
            item,
            remaining,
        });
        true
    }

    /// Заявки give-тракта: обработчики `bring`, которые оригинал выполнил бы на импульсе разговора,
    /// в порядке обхода.
    /// Выдаёт [`Registry::walk_bus`] (и [`Registry::bring_resume_walk`] для идущих следом bring),
    /// забирает владелец кадра — `PolRuntime::talk`: всё после заявки (скан носимого, вопрос,
    /// изъятие) — половина мира. ≙ модальный give-тракт `sub_629330`, блокирующий обход сигнала.
    pub(super) fn take_bring_claims(&mut self) -> Vec<BringClaim> {
        std::mem::take(&mut self.bring_claims)
    }

    /// По хотя бы одной заявке отряд НЕСЁТ предмет — разговор ещё заведёт реплику `on pre_success`
    /// или вопрос выдачи, и болтовне места нет. ≙ гейт болтовни `sub_5D04B0`: `sub_5CF9F0(target)`
    /// — «уже говорил в этом событии». У оригинала говорившего вставляет в множество
    /// `QuestServer+152` say-акт при исполнении (`sub_62FCD0` → `sub_5CECF0`, флаг `+145`), чистит
    /// `sub_473D30` в конце `sub_5D04B0`; прокачка `sub_625B20` исполняет реплику ДО гейта, поэтому
    /// фраза выдачи болтовню подавляет. Порт ставит реплику выдачи кадром позже, так что подавление
    /// — по предсказанию «фраза/ вопрос будут»: заявка есть и предмет несём.
    #[must_use]
    pub(super) fn bring_claim_carried(&self, carried: &mut dyn FnMut(&str) -> bool) -> bool {
        self.bring_claims.iter().any(|claim| carried(&claim.item))
    }

    /// Гейт прилавка: живая заявка (включена и не решена, [`Self::bring_claim_alive`]) И предмет
    /// несём — разговор ещё заведёт вопрос «отдать?» и на «да» акты `on success`. У оригинала
    /// вопрос модален внутри обхода `sub_629330`, гейту `sub_5C2060` (шаг 2 `sub_572110`) исход уже
    /// виден; у порта вопрос встаёт кадрами позже
    /// (`super::runtime::PolRuntime::pump_bring_deliveries`), и шаг 2 спрашивает предсказание:
    /// такой разговор прилавок В ЭТОМ клике не открывает.
    #[must_use]
    pub(super) fn bring_claim_will_ask(&self, carried: &mut dyn FnMut(&str) -> bool) -> bool {
        self.bring_claims
            .iter()
            .any(|claim| carried(&claim.item) && self.bring_claim_alive(claim.task))
    }

    /// Долежать обход выдач ВНУТРИ импульса разговора до первой «несомой» заявки (живой прогон:
    /// сдача `samlee___0`). У оригинала обход `on_talk` не останавливается на bring, чьего предмета
    /// у отряда нет: гейт Finder-акта в `sub_629260`/`sub_629330` (`0x6292fb`/`0x6293e8`) молча
    /// выводит обработчик, и подписчики ПОСЛЕ неё опрашиваются тем же импульсом. Порт паркует обход
    /// на ПЕРВОЙ незавершённой bring независимо от предмета, ответ «несём/не несём» переносится в
    /// [`super::runtime::PolRuntime::pump_bring_deliveries`] кадрами позже. Пока головой очереди
    /// непронесённая заявка, гейты прилавка ([`Self::bring_claim_will_ask`]) и болтовни
    /// ([`Self::bring_claim_carried`]) отвечают «вопроса не будет» — прилавок открывается сразу, а
    /// вопрос по СЛЕДУЮЩЕЙ bring (уже несомой) встаёт поверх торговли. Живой случай:
    /// `samlee_notebook` (`bring(notebook,samlee)`, тот же стартовый триггер) стоит в обходе ПЕРЕД
    /// `samlee___0` (`bring(money500,samlee)`) из-за обратного порядка подписки. Непронесённые и
    /// неживые (гейт `sub_629330`: выключена либо решена) головы снимаются тем же ходом
    /// [`Self::bring_resume_walk`] (`false`) (≙ выход гейта и продолжение обхода), пока головой не
    /// станет заявка, которую вопрос действительно ждёт. Зовёт владелец импульса
    /// ([`super::runtime::PolRuntime::talk`]) по окончании обхода, ДО ответа на вопрос болтовни: в
    /// очереди остаются только вопросы, которые встанут.
    ///
    /// ⚠️ Здесь снимаются только НЕПРОНЕСЁННЫЕ заявки, живость не проверяется. Задание, выданное
    /// этим же разговором, ещё выключено: его `on start` (`inc(troll_money_started)`) ждёт в очереди
    /// за окном реплики, и проверка живости снимала заявку как «неживую» — у Тролля (`kdr104`)
    /// пропадали вторая реплика и вопрос (регрессия `f6c4948d`). Оригинал (`sub_625B20`) сперва
    /// доигрывает очередь; живость перечитывает [`super::runtime::PolRuntime::pump_bring_deliveries`]
    /// после неё.
    pub(super) fn settle_bring_claims(&mut self, carried: &mut dyn FnMut(&str) -> bool) {
        while let Some(head) = self.bring_claims.first() {
            if carried(&head.item) {
                return;
            }
            eprintln!(
                "kdrport pol: bring {} -> {} -- заявка снята внутри разговора (гейт вопроса), \
                 обход продолжён",
                head.item, head.who
            );
            self.bring_claims.remove(0);
            self.bring_resume_walk(false);
        }
    }

    /// Половина «нашёл» обхода разговора на позиции, которую даёт оригинал: подписчик `BringSignal`
    /// (`sub_629260`) соединяется конструктором поля задачи ДО построения условия remind, так что
    /// для каждого `bring(item, <who>)` флаг Finder сканируется раньше, чем сработает подписчик
    /// remind. `carried` отвечает флагом Finder-акта: деньги — «сумма <= кошелёк» (`[ДИЗ sub_628CB0
    /// setle]`), вещь — скан семи слотов. Флаг гейтит импульс (`{ДИЗ 0x6292fb: cmp [ebp+var_F0],0 …
    /// jz}`); единственный слушатель импульса — `sub_625B00` квеста (гейт зеркала: start ==
    /// Completed && main == NotCompleted), чьё тело `sub_625B20` ЗАПИСЫВАЕТ счётчик рассылок в
    /// `Quest+100` до взгляда на поле акта (`[ДИЗ sub_625B20: if (byte[+144]) *(this+100) =
    /// dword[+148]]`) — запись читает гейт remind (`sub_625CF0`). Откладывается только половина
    /// акта ([`Registry::quest_pre_success`], зовёт обход выдач после актов самого разговора —
    /// форма внутриобходной прокачки оригинала).
    pub(super) fn note_bring_finder(&mut self, who: &str, carried: &mut dyn FnMut(&str) -> bool) {
        let brings: Vec<(TaskNodeId, String)> = self
            .task_nodes
            .iter()
            .enumerate()
            .filter_map(|(index, node)| match &node.kind {
                TaskKind::Bring {
                    item,
                    who: want_who,
                    ..
                } if want_who.eq_ignore_ascii_case(who) => {
                    Some((TaskNodeId(index as u32), item.clone()))
                }
                _ => None,
            })
            .collect();
        for (task, item) in brings {
            if !carried(&item) {
                continue;
            }
            let owners: Vec<QuestId> = (0..self.quest_count())
                .map(|index| QuestId(index as u32))
                .filter(|id| {
                    let node = self.quest(*id);
                    node.tasks[super::quest::QuestTaskSlot::Main.index()] == Some(task)
                        && node.task_state(super::quest::QuestTaskSlot::Start)
                            == TaskState::Completed
                        && node.task_state(super::quest::QuestTaskSlot::Main)
                            == TaskState::NotCompleted
                })
                .collect();
            for id in owners {
                self.quest_node_mut(id).pre_success_talk = self.talk_context;
            }
        }
    }

    /// Открывающий гейт `sub_629330`, перечитанный, когда выдача доходит до вопроса: `if (байт 24
    /// == 0 || dword 16 != 0) return;` — выключена или уже решена.
    #[must_use]
    pub(super) fn bring_claim_alive(&self, task: TaskNodeId) -> bool {
        let node = &self.task_nodes[task.index()];
        node.enabled() && node.internal() == TaskState::NotCompleted
    }

    /// Следующий проход обхода шины ≙ один круг цикла `sub_5CF170`: из ждущих берутся листья, чей
    /// байт «включён» поднят СЕЙЧАС (`sub_5CCC80` — stable_partition по флагу `elem+12`), остальные
    /// остаются ждать. Флаг пишет слот 11 задачи: у `TalkTask` (`sub_6282F0`) это `enabled`;
    /// `KillTask`/`StubTask` держат слот пустым (`0x520370`) — их узел включён всегда, поэтому
    /// kill/dead слышат импульс и выключенными. `bring` порт не гейтит ([`Registry::walk_bus`]).
    pub(super) fn next_task_pass(
        &self,
        pending: &mut Vec<TaskNodeId>,
        kind: SignalKind,
    ) -> Vec<TaskNodeId> {
        let (pass, rest): (Vec<TaskNodeId>, Vec<TaskNodeId>) =
            pending.iter().copied().partition(|id| {
                let node = &self.task_nodes[id.index()];
                kind != SignalKind::Talk
                    || !matches!(node.kind, TaskKind::Talk { .. })
                    || node.enabled
            });
        *pending = rest;
        pass
    }

    /// Продолжить приостановленный заявкой обход. `delivered` отвечает на give-вопрос, на котором
    /// оригинал блокируется: `true` ≙ «да», bring завершается НА СВОЕЙ позиции обхода (хвост
    /// `sub_629330` — тело `0x628340`) до слушателей после неё; `false` ≙ «нет» или «не спросили» —
    /// обработчик возвращается без завершения, обход идёт дальше. Обход встаёт на СЛЕДУЮЩЕЙ живой
    /// bring, как у оригинала: её обработчик — новая точка остановки со своим хвостом, а слушатели
    /// МЕЖДУ (в частности `end_task` сданного квеста) завершаются СЕЙЧАС, на позиции обхода. Без
    /// этого `samlee_notebook` (вторая bring после `samlee___0`) вечно стоял в `TaskDone`: его
    /// `end_task : talk(samlee)` не завершался.
    pub(super) fn bring_resume_walk(&mut self, delivered: bool) {
        let Some(suspended) = self.bring_suspended.take() else {
            return;
        };
        if delivered {
            self.task_mark_completed(suspended.task);
        }
        // Хвост обхода — ТОЛЬКО Task-листья того же (kind, key): слой условий `walk_bus` уже
        // отработал при импульсе целиком (двойной pulse был бы ошибкой).
        // Хвост — те же проходы, что в `walk_bus`: выключенный в начале прохода ждёт следующего.
        let mut pending: Vec<TaskNodeId> = suspended
            .remaining
            .into_iter()
            .filter_map(|leaf| match leaf {
                BusLeaf::Task(id) => Some(id),
                BusLeaf::Cond(_) => None,
            })
            .collect();
        loop {
            let pass = self.next_task_pass(&mut pending, SignalKind::Talk);
            if pass.is_empty() {
                return;
            }
            let mut rest = pass.into_iter();
            while let Some(id) = rest.next() {
                let node = &self.task_nodes[id.index()];
                let alive = node.enabled() && node.internal() == TaskState::NotCompleted;
                if let TaskKind::Bring { item, who, .. } = self.task_nodes[id.index()].kind.clone()
                {
                    if alive {
                        // Новая точка остановки обхода: вопрос встанет по этой заявке, хвост после
                        // неё продолжится её ответом.
                        self.bring_claims.push(BringClaim {
                            task: id,
                            item: item.clone(),
                            who,
                        });
                        self.bring_suspended = Some(SuspendedBring {
                            task: id,
                            item,
                            remaining: rest
                                .map(BusLeaf::Task)
                                .chain(pending.iter().copied().map(BusLeaf::Task))
                                .collect(),
                        });
                        return;
                    }
                    // Гейт `sub_629330` (`байт 24 == 0 || dword 16 != 0 → выйти молча`) стоит ДО
                    // его хвоста: выключенная/решённая bring НЕ завершается и НЕ банкуется, обход
                    // идёт дальше (владелец импульса — обработчик выдачи, а не общий `0x628340`).
                    continue;
                }
                self.task_react(id, SignalKind::Talk);
            }
        }
    }

    // EliminateTask как событийный автомат (62C070): словарь TaskDatabase, НЕ entity-шина. Спавн
    // не-player-тела группы на уровне добавляет наблюдаемого, деструкция снимает; смена уровня
    // включает/выключает задачу. `on_dead` идёт ДРУГИМ путём и сюда не приходит.

    /// `62CBF0`/`62CED0`: задача eliminate живёт только на своём уровне.
    pub fn eliminate_level(&mut self, level: &str) {
        let nodes: Vec<TaskNodeId> = self.eliminate_nodes();
        for id in nodes {
            let matches = match &self.task_nodes[id.index()].kind {
                TaskKind::Eliminate { level: want, .. } => want.eq_ignore_ascii_case(level),
                _ => false,
            };
            self.task_set_enabled(id, matches);
        }
    }

    /// Спавн-событие тела `sys_name` группы `group` на уровне `level` (фильтр «не сторона игрока»
    /// на вызывающем, `62CEA0`): добавляет наблюдаемого; 0→1 после Completed снова открывает задачу
    /// (респавн), публикация — при enabled.
    ///
    /// Наблюдаемого получает задача ТОЛЬКО своего уровня. `{ДИЗ 0x62CD7A..0x62CDD5}` обработчик
    /// спавна `62CD50` первым делом сравнивает строку уровня задачи (`[task+0x28]`) с именем
    /// текущего уровня (`sub_5CF9E0()+0x5C`) и на несовпадении выходит; группа
    /// (`[task+0x1C]` против `sub_554120`, `{ДИЗ 0x62CE16..0x62CE57}`) проверяется только потом.
    /// Без этой проверки тела подкоманды `police` с h_sandbox/h_house (`controller` и др.)
    /// навсегда оседали в `eliminate(police, stone_park)`: на парке их нет, список не пустел, и
    /// `tony_join_trigger` (`__sys.act:358`) не срабатывал.
    pub fn eliminate_spawn(&mut self, sys_name: &str, entity: usize, group: &str, level: &str) {
        let nodes: Vec<TaskNodeId> = self.eliminate_nodes();
        for id in nodes {
            let matches = match &self.task_nodes[id.index()].kind {
                TaskKind::Eliminate {
                    faction,
                    level: want,
                } => faction.eq_ignore_ascii_case(group) && want.eq_ignore_ascii_case(level),
                _ => false,
            };
            if !matches {
                continue;
            }
            // Подписка `62C740` — на КОНКРЕТНУЮ сущность (связка `{this, id}` слота `62CC60`,
            // `{ДИЗ 0x62C7BE..0x62C7E4}`): то же тело второй раз не добавляется, одноимённое —
            // добавляется своей записью. Непривязанная запись того же имени (из сейва, с прошлого
            // визита) достаётся этому телу вместо новой.
            let reopened = {
                let node = &mut self.task_nodes[id.index()];
                if node.watched.iter().any(|w| w.entity == Some(entity)) {
                    continue;
                }
                if let Some(slot) = node
                    .watched
                    .iter_mut()
                    .find(|w| w.entity.is_none() && w.name == sys_name)
                {
                    slot.entity = Some(entity);
                    continue;
                }
                node.watched.push(Watched {
                    name: sys_name.to_owned(),
                    entity: Some(entity),
                });
                if node.internal == TaskState::Completed {
                    node.internal = TaskState::NotCompleted;
                    true
                } else {
                    false
                }
            };
            if reopened {
                let published = {
                    let node = &mut self.task_nodes[id.index()];
                    if node.enabled && node.published != TaskState::NotCompleted {
                        node.published = TaskState::NotCompleted;
                        true
                    } else {
                        false
                    }
                };
                if published {
                    self.task_notify(id, TaskState::NotCompleted);
                }
            }
        }
    }

    /// Деструкция-событие (14): снять наблюдаемого.
    /// `62CC60`: переход 1→0 из непустого списка завершает задачу; факт пишется и при выключенной
    /// (enabled гейтит публикацию). Пустой список — нет (никого не добавляли ≠ убили всех).
    /// Снимается ОДНА запись — этого тела (`{ДИЗ 0x62CCA4}` поиск по номеру сущности); одноимённые
    /// соседи остаются. Тело без своей записи снимает непривязанную запись своего имени (сейв,
    /// прошлый визит).
    pub fn eliminate_destroy(&mut self, sys_name: &str, entity: usize) {
        for id in self.eliminate_nodes() {
            self.eliminate_destroy_in(id, sys_name, Some(entity));
        }
    }

    /// Снять одну запись в одной задаче: своего тела (`entity`), иначе непривязанную своего имени.
    fn eliminate_destroy_in(&mut self, id: TaskNodeId, sys_name: &str, entity: Option<usize>) {
        let removed = {
            let node = &mut self.task_nodes[id.index()];
            let slot = entity
                .and_then(|entity| node.watched.iter().position(|w| w.entity == Some(entity)))
                .or_else(|| {
                    node.watched
                        .iter()
                        .position(|w| w.entity.is_none() && w.name == sys_name)
                });
            match slot {
                Some(slot) => {
                    node.watched.remove(slot);
                    true
                }
                None => false,
            }
        };
        if !removed {
            return;
        }
        let completed = {
            let node = &self.task_nodes[id.index()];
            node.watched.is_empty() && node.internal == TaskState::NotCompleted
        };
        if completed {
            let published = {
                let node = &mut self.task_nodes[id.index()];
                node.internal = TaskState::Completed;
                if node.enabled && node.published != TaskState::Completed {
                    node.published = TaskState::Completed;
                    true
                } else {
                    false
                }
            };
            if published {
                self.task_notify(id, TaskState::Completed);
            }
        }
    }

    /// Сейв, записанный до того, как порт понимал событие 9 (переход тела к игроку): запись
    /// `eliminate` ЭТОГО уровня, оставшаяся непривязанной после спавн-прохода входа, а на уровне
    /// стоит тело стороны игрока с тем же именем, — тело, перешедшее к игроку, и снимается, как
    /// снял бы его `sub_62CC60`. `{ВЫВ}` у оригинала такой записи не бывает: событие 9 снимает её
    /// в момент взлома. Чужие уровни не трогаются — одноимённые тела там другие.
    pub fn eliminate_drop_joined(&mut self, sys_name: &str, level: &str) {
        for id in self.eliminate_nodes() {
            let on_level = matches!(
                &self.task_nodes[id.index()].kind,
                TaskKind::Eliminate { level: want, .. } if want.eq_ignore_ascii_case(level)
            );
            let unbound = self.task_nodes[id.index()]
                .watched
                .iter()
                .any(|w| w.entity.is_none() && w.name == sys_name);
            if on_level && unbound {
                self.eliminate_destroy_in(id, sys_name, None);
            }
        }
    }

    /// Номера тел живут один визит уровня: на входе (и после загрузки сейва) все записи
    /// отвязываются, спавн-проход входа привязывает их заново по имени.
    pub fn eliminate_unbind(&mut self) {
        for node in &mut self.task_nodes {
            for watched in &mut node.watched {
                watched.entity = None;
            }
        }
    }

    fn eliminate_nodes(&self) -> Vec<TaskNodeId> {
        self.task_nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| matches!(node.kind, TaskKind::Eliminate { .. }))
            .map(|(index, _)| TaskNodeId(index as u32))
            .collect()
    }
}

fn task_kind(verb: &TaskVerb) -> TaskKind {
    let first = verb
        .args
        .first()
        .cloned()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let second = verb
        .args
        .get(1)
        .cloned()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match verb.kind {
        TaskVerbKind::Talk | TaskVerbKind::Talk2 => TaskKind::Talk {
            who: first,
            fails_on_death: verb.kind == TaskVerbKind::Talk,
        },
        // `dead(X)` и `kill(X)` — ОДИН класс оригинала (`KillTask 6279B0`) с разными флагами +28.
        // `kill(X)` называет ЖЕРТВУ по имени, не фракцию (в конструкторе нет ни Alignment, ни
        // обхода членов). Аргумент единственного живого употребления (`kill(mercenaries)`) —
        // свойство данных.
        TaskVerbKind::Dead => TaskKind::Dead { who: first },
        TaskVerbKind::Kill => TaskKind::Kill { victim: first },
        TaskVerbKind::Bring | TaskVerbKind::Bring2 => TaskKind::Bring {
            item: first,
            who: second,
            fails_on_death: verb.kind == TaskVerbKind::Bring,
        },
        TaskVerbKind::Eliminate => TaskKind::Eliminate {
            faction: first,
            level: second,
        },
        TaskVerbKind::Stub => TaskKind::Stub,
        // См. [`TaskKind::Unmapped`]: живых вхождений нет, класса в образе, куда сворачивать без
        // гадания, тоже.
        TaskVerbKind::Alive => TaskKind::Unmapped { verb: verb.kind },
    }
}

/// Одна заявка give-тракта: задача `bring`, на которой остановился обход разговора, плюс предмет и
/// получатель, на которых действовал бы её обработчик `sub_629330`
/// ([`Registry::take_bring_claims`](Registry::take_bring_claims)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct BringClaim {
    /// Объект задачи, чей обработчик занял обход — тот, что завершает выдача.
    pub task: TaskNodeId,
    pub item: String,
    /// Второй аргумент: получатель, о котором импульс разговора.
    pub who: String,
}

/// Обход, приостановленный заявкой: слушатели, до которых обход оригинала дошёл бы только после
/// ответа на give-вопрос ([`Registry::bring_resume_walk`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SuspendedBring {
    pub task: TaskNodeId,
    pub item: String,
    /// Подписчики после заявки в порядке обхода — условия и задачи.
    pub remaining: Vec<BusLeaf>,
}
