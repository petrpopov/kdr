//! `PoL::Quest` — машина из десяти состояний над тремя задачами и семь актов на её рёбрах.
//!
//! # Десять состояний
//!
//! `{ДАН}` Имена из образа: `sub_67D890` строит десять `std::string` по `0x7115D0` (шаг 12) из
//! литералов `0x69A054`+, длину подтверждает деструктор `sub_6802F0`. По порядку:
//!
//! ```text
//! 0 NotStarted   1 Started    2 ReadyToPass    3 Passed         4 Failed
//! 5 TaskDone     6 Completed  7 ReadyToFail    8 ReadyToPassBad 9 Destroyed
//! ```
//!
//! `Passed`, `Failed`, `Completed` — конечные; `Destroyed` не встречается ни в одном переходе
//! (таблица `0x625ED8` покрывает 0..=8), и в образе его никто не ставит.
//!
//! # Машина — ЦИКЛ, а не шаг
//!
//! `{ПСК}` `Quest::recalc` = `sub_625E10`:
//!
//! ```text
//! for (i = state; this->enabled; i = this->state) {
//!     switch (state) { … setState(…) … }
//!     if (this->state == i) break;
//! }
//! ```
//!
//! Один факт проводит квест через несколько переходов за вызов, и обязан: у `job_join`
//! (`__sys.act`) нет ни `start_task`, ни `end_task`, оба считаются `Completed` с начала, и
//! `talk(job)` ведёт его `Started → TaskDone → Completed` разом; машина с одним переходом на
//! событие потеряла бы квест. `enabled` проверяется в ВЕРХУ цикла: выключенный квест не двигается
//! даже на шаг.
//!
//! # Обработчики — не в машине
//!
//! Они в таблице переходов (`0x709E48`, 32 слота по 16 байт, заполняется `sub_67D800`, используются
//! пять), которую смотрит `Quest::setState` (`sub_625750`): сначала ПИШЕТ новое состояние, затем
//! зовёт обработчик, затем извещает подписчиков ([`TRANSITIONS`]). ⇒ `complons` и `failons` — это
//! **completed-on-start** и **failed-on-start** (по машине): `ReadyToPass` и `ReadyToPassBad`
//! достижимы только из `NotStarted`, т.е. когда цель достигнута или потеряна до выдачи квеста.
//!
//! # Почему награда не платится дважды
//!
//! `on complons` и `on failons` безусловно ставят `Quest+96` (`{ПСК}` `0x625A10`: запись после
//! блока `if (act)`), а `on success` — один `if` вокруг всего тела (`{ПСК}` `0x625C00`: `if
//! (*(this+96) == 0)`). Короткий путь ЗАМЕНЯЕТ `on success`, а не дополняет: `bartolomiu_2` платит
//! 200 опыта один раз.
//!
//! # Два умолчания, похожие на баги
//!
//! * `{ПСК}` `Quest::reset` (`sub_625F40`) даёт ОТСУТСТВУЮЩЕМУ слоту задачи `Completed`, не
//!   `NotCompleted`: `*(this+11) = task ? task->published : 1` — так работает `job_join` (квест с
//!   одним `task`).
//! * `{ПСК}` `Quest::setEnabled` (`sub_625A50`) — `if ((state == NotStarted || v) && enabled !=
//!   v)`: начавшийся квест `depends_on` может только снова ВКЛЮЧИТЬ.
//!
//! # Исполнение синхронно
//!
//! Рекон §3, из образа: ни одна функция `PoL::Quest`/`Task`/`Act`/`Condition` не трогает
//! `PoL::WorkingThread`, очередь актов — однопоточный FIFO из кадровой функции, а единственное
//! блокирующее ожидание квестового слоя (`on pre_success`, `sub_625B20`) — РЕКУРСИВНАЯ прокачка той
//! же очереди на том же стеке. Порт сохраняет три следствия — цикл до неподвижной точки,
//! блокирующий `pre_success`, реентерабельный `qsend` — и отбрасывает потоки. Реентерабельность —
//! рабочий список: `Registry::quest_touch` собирает затронутые квесты и разбирает до исчерпания,
//! так что `qsend` из обработчика не войдёт в полуобновлённый квест.

use super::act::ActLog;
use super::ast::{ActVerbKind, Arg, QuestField, QuestHook, QuestMsg, TaskExpr};
use super::cond::{CondId, QuestPred};
use super::registry::{ActId, FiredAct, QuestId, Registry};
use super::task::{TaskNodeId, TaskState};

/// Десять состояний `PoL::Quest` в порядке таблицы имён образа.
/// `Serialize`/`Deserialize` — состояние идёт в сейв как есть (≙ `Quest+20`).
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
pub enum QuestState {
    /// `0` — квест не выдан.
    #[default]
    NotStarted,
    /// `1` — выдан, цель открыта.
    Started,
    /// `2` — цель достигнута ДО выдачи квеста.
    ReadyToPass,
    /// `3` — закрыт без настоящей сдачи. ⚠️ Не то, что проверяет предикат `passed(X)`.
    Passed,
    /// `4` — провален и доложен.
    Failed,
    /// `5` — цель достигнута, сдача впереди.
    TaskDone,
    /// `6` — закрыт успешно.
    Completed,
    /// `7` — цель потеряна, сдача впереди.
    ReadyToFail,
    /// `8` — цель потеряна ДО выдачи квеста.
    ReadyToPassBad,
    /// `9` — ни в одном переходе `sub_625E10`; ничто его не ставит (рекон НЕ УСТАНОВЛЕНО 6).
    Destroyed,
}

impl QuestState {
    /// Имя из таблицы образа по `0x7115D0`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub const fn label(self) -> &'static str {
        match self {
            QuestState::NotStarted => "NotStarted",
            QuestState::Started => "Started",
            QuestState::ReadyToPass => "ReadyToPass",
            QuestState::Passed => "Passed",
            QuestState::Failed => "Failed",
            QuestState::TaskDone => "TaskDone",
            QuestState::Completed => "Completed",
            QuestState::ReadyToFail => "ReadyToFail",
            QuestState::ReadyToPassBad => "ReadyToPassBad",
            QuestState::Destroyed => "Destroyed",
        }
    }

    /// Есть ли выход из состояния; у `Passed`, `Failed`, `Completed` нет.
    #[must_use]
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            QuestState::Passed | QuestState::Failed | QuestState::Completed
        )
    }
}

/// Какой из трёх слотов задач квеста; нумерация объекта: `start_task` — `+24` с зеркалом `+44`,
/// `task` — `+28`/`+48`, `end_task` — `+32`/`+52`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QuestTaskSlot {
    /// `+24` / `+44` — что выдаёт квест.
    Start,
    /// `+28` / `+48` — цель.
    Main,
    /// `+32` / `+52` — что закрывает квест.
    End,
}

impl QuestTaskSlot {
    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }
}

/// Таблица переходов `0x709E48`, заполняется `sub_67D800`. Пять записей, и только эти переходы
/// что-то запускают.
///
/// | from → to | handler | field |
/// |---|---|---|
/// | `NotStarted` → `Started` | `sub_625D40` | `on start` |
/// | `ReadyToPass` → `TaskDone` | `sub_625A10` | `on complons` |
/// | `TaskDone` → `Completed` | `sub_625C00` | `on success` |
/// | `ReadyToFail` → `Failed` | `sub_625C40` | `on failure` |
/// | `ReadyToPassBad` → `Passed` | `sub_625AC0` | `on failons` |
pub const TRANSITIONS: [(QuestState, QuestState, QuestHook); 5] = [
    (
        QuestState::NotStarted,
        QuestState::Started,
        QuestHook::Start,
    ),
    (
        QuestState::ReadyToPass,
        QuestState::TaskDone,
        QuestHook::CompletedOnStart,
    ),
    (
        QuestState::TaskDone,
        QuestState::Completed,
        QuestHook::Success,
    ),
    (
        QuestState::ReadyToFail,
        QuestState::Failed,
        QuestHook::Failure,
    ),
    (
        QuestState::ReadyToPassBad,
        QuestState::Passed,
        QuestHook::FailedOnStart,
    ),
];

/// Обработчик, который `0x709E48` держит для ребра ≙ поиск `sub_625820`.
#[must_use]
pub fn transition_hook(from: QuestState, to: QuestState) -> Option<QuestHook> {
    TRANSITIONS
        .iter()
        .find(|(a, b, _)| *a == from && *b == to)
        .map(|(_, _, hook)| *hook)
}

/// Сколько полей-обработчиков у квеста. ⚠️ Семь, не шесть: `on pre_success` настоящий.
pub const QUEST_HOOKS: usize = 7;

/// Жетон завершения pre_success-акта. Оригинал ждёт `isFinished()` КОНКРЕТНОГО обёрнутого акта
/// (`sub_625B20` качает планировщик); сторона порта очередью не владеет, поэтому конкретность несёт
/// этот флаг: обёртка [`super::act::PreSuccessMark`] взводит его из планировщика,
/// [`Registry::quest_pre_success_pending`] держит рядом с квестом,
/// [`super::runtime::PolRuntime::drain_pre_success`] снимает ожидание по взведённым.
pub(super) type PreSuccessToken = std::rc::Rc<std::cell::Cell<bool>>;

/// Слот поля `on <hook>` в порядке объекта: `+68` start, `+72` failure, `+76` success, `+80`
/// remind, `+84` complons, `+88` failons, `+92` pre_success.
#[must_use]
pub fn hook_index(hook: QuestHook) -> usize {
    match hook {
        QuestHook::Start => 0,
        QuestHook::Failure => 1,
        QuestHook::Success => 2,
        QuestHook::Remind => 3,
        QuestHook::CompletedOnStart => 4,
        QuestHook::FailedOnStart => 5,
        QuestHook::PreSuccess => 6,
    }
}

#[must_use]
pub const fn hook_keyword(hook: QuestHook) -> &'static str {
    match hook {
        QuestHook::Start => "start",
        QuestHook::Failure => "failure",
        QuestHook::Success => "success",
        QuestHook::Remind => "remind",
        QuestHook::CompletedOnStart => "complons",
        QuestHook::FailedOnStart => "failons",
        QuestHook::PreSuccess => "pre_success",
    }
}

/// Один живой квест ≙ `PoL::Quest`, `operator new(0x140)` в `sub_622830`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestNode {
    /// `+16` — ведётся `depends_on`.
    pub enabled: bool,
    /// `+17` — общее разрешение из объявления (`quest NAME disabled`); `reset` сворачивает как
    /// `enabled = enabled && master`.
    pub master: bool,
    pub state: QuestState,
    /// `+24` / `+28` / `+32` по [`QuestTaskSlot`].
    pub tasks: [Option<TaskNodeId>; 3],
    /// `+44` / `+48` / `+52` — собственное зеркало того, что последний раз опубликовала каждая задача.
    pub task_states: [TaskState; 3],
    pub remind: Option<CondId>,
    pub depends_on: Option<CondId>,
    /// `+56` — персонаж, выдающий квест; ищется `on start` (`sub_5C6A50`).
    pub holder: String,
    /// `+68`…`+92` по [`hook_index`].
    pub acts: [Option<ActId>; QUEST_HOOKS],
    /// `+96` — «короткий обработчик отработал»: единственное, что не даёт двойной награды.
    pub short_circuit: bool,
    /// `+100` — номер рассылки разговора, где импульс «нашёл» прошёл последним ≙ `Quest+100`:
    /// конструктор пишет `-1` (`{ДИЗ sub_6247C0: *(this+25) = -1}`), `sub_625B20` на каждом
    /// импульсе перезаписывает счётчиком рассылок
    /// (`if (byte[singleton+144]) *(this+100) = dword[singleton+148]`). `None` ≙ `-1`.
    pub pre_success_talk: Option<u64>,
}

impl QuestNode {
    #[must_use]
    pub fn act(&self, hook: QuestHook) -> Option<ActId> {
        self.acts[hook_index(hook)]
    }

    #[must_use]
    pub fn task_state(&self, slot: QuestTaskSlot) -> TaskState {
        self.task_states[slot.index()]
    }
}

impl Registry {
    #[must_use]
    pub fn quest(&self, id: QuestId) -> &QuestNode {
        &self.quests()[id.index()].node
    }

    #[must_use]
    pub fn quest_state(&self, name: &str) -> Option<QuestState> {
        self.quest_by_name(name).map(|id| self.quest(id).state)
    }

    /// Построить задачи, условия и акты-обработчики одного квеста и повесить подписки.
    /// ⚠️ Грамматика допускает повтор поля и порядок не навязывает; 13-сторонний диспетчер
    /// оригинала `sub_614470` пишет член каждый раз, ПОБЕЖДАЕТ последнее написание (в данных
    /// повторов нет).
    pub(super) fn construct_quest(&mut self, id: QuestId, file: &str) {
        let slot = &self.quests()[id.index()];
        let owner = slot.name.clone();
        let fields = slot.def.fields.clone();
        let disabled = slot.def.disabled;

        // ≙ конструктор `sub_6247C0`, заполняющий И `+16`, И `+17` одним байтом дескриптора: квест
        // включён, если объявление не говорит `disabled`, а `reset` лишь сужает это `depends_on`.
        // `enabled = false` оставил бы мёртвым каждый квест без `depends_on` — 21 из 105 в
        // кампании.
        let mut node = QuestNode {
            enabled: !disabled,
            master: !disabled,
            ..QuestNode::default()
        };
        // Три задачи строятся — и встают на шину — в ФИКСИРОВАННОМ порядке слотов Start, End, Main,
        // а не в порядке полей текста. Обход шины идёт в ОБРАТНОМ порядке подписки, и живой bring
        // паркует обход на своей позиции: хвост `sub_629330` после «да» продолжает со СЛЕДУЮЩИХ
        // подписчиков, где обязана стоять `end_task` (главная задача уже решена, `recalcEnabled`
        // включил end, и его завершение тем же импульсом закрывает квест) — реплика `on success`
        // играется до прилавка. При порядке полей end ходил бы ВПЕРЕДИ bring, отказывал
        // выключенным, и квест висел в `TaskDone` до следующего разговора (живой прогон, сдача
        // `samlee___0`).
        let mut task_exprs: [Option<TaskExpr>; 3] = [None, None, None];
        for field in &fields {
            match field {
                QuestField::Task(expr) => {
                    task_exprs[QuestTaskSlot::Main.index()] = Some(expr.clone());
                }
                QuestField::StartTask(expr) => {
                    task_exprs[QuestTaskSlot::Start.index()] = Some(expr.clone());
                }
                QuestField::EndTask(expr) => {
                    task_exprs[QuestTaskSlot::End.index()] = Some(expr.clone());
                }
                QuestField::Remind(expr) => {
                    node.remind = Some(self.build_quest_cond(file, &owner, expr));
                }
                QuestField::DependsOn(expr) => {
                    node.depends_on = Some(self.build_quest_cond(file, &owner, expr));
                }
                QuestField::Holder(name) => node.holder = name.to_ascii_lowercase(),
                QuestField::On(hook, action) => {
                    node.acts[hook_index(*hook)] = Some(self.push_quest_act(
                        file,
                        &format!("{owner} on {}", hook_keyword(*hook)),
                        action.clone(),
                    ));
                }
            }
        }
        for slot_kind in [
            QuestTaskSlot::Start,
            QuestTaskSlot::End,
            QuestTaskSlot::Main,
        ] {
            if let Some(expr) = &task_exprs[slot_kind.index()] {
                node.tasks[slot_kind.index()] = self.build_task(expr, &owner, file);
            }
        }

        // Подписчики квеста на задачи — в том же фиксированном порядке слотов.
        for slot_kind in [
            QuestTaskSlot::Start,
            QuestTaskSlot::End,
            QuestTaskSlot::Main,
        ] {
            if let Some(task) = node.tasks[slot_kind.index()] {
                self.subscribe_task(task, super::task::TaskSubscriber::Quest(id, slot_kind));
            }
        }
        if let Some(cond) = node.depends_on {
            self.subscribe_cond(cond, super::cond::Subscriber::QuestEnabled(id));
        }
        if let Some(cond) = node.remind {
            self.subscribe_cond(cond, super::cond::Subscriber::QuestRemind(id));
        }
        // `on pre_success` подписывается на подобъект, который `BringTask` отдаёт слотом 8, а не на
        // саму задачу (`sub_625B00`, и только если указатель не нулевой) — поэтому поле встречается
        // только у `bring(...)`-квестов (9 живых вхождений).
        self.set_quest_node(id, node);
    }

    /// Привести каждый квест к объявленным умолчаниям, когда граф условий устаканился ≙ слот
    /// «загрузить умолчания» `PoL::Persistent` по всему реестру.
    pub(super) fn quest_reset_all(&mut self) {
        for index in 0..self.quest_count() {
            self.quest_reset(QuestId(index as u32));
        }
    }

    /// ≙ `Quest::reset`, `sub_625F00` + `sub_625F40`:
    ///
    /// ```text
    /// if (depends_on) enabled = depends_on->internal;   // +17, the RAW value
    /// enabled = enabled && master;
    /// short_circuit = 0;
    /// state = NotStarted;
    /// for each slot: mirror = task ? task->published : Completed;   // ⭐ 1, not 0
    /// recalcEnabled(); recalc();
    /// ```
    pub fn quest_reset(&mut self, id: QuestId) {
        let mut node = self.quest(id).clone();
        if let Some(cond) = node.depends_on {
            node.enabled = self.cond_internal(cond);
        }
        node.enabled = node.enabled && node.master;
        node.short_circuit = false;
        node.state = QuestState::NotStarted;
        for index in 0..3 {
            node.task_states[index] = node.tasks[index].map_or(TaskState::Completed, |task| {
                self.task_node(task).published()
            });
        }
        self.set_quest_node(id, node);
        self.quest_recalc_enabled(id);
        self.quest_touch(id);
    }

    /// Куда один шаг `sub_625E10` отправляет квест по состоянию и трём зеркалам.
    /// Порядок проверок — порядок машинного кода (`0x625E33`…`0x625EB7`) и наблюдаем: из
    /// `NotStarted` проваленная цель бьёт завершённый `start_task`.
    #[must_use]
    pub fn quest_step(state: QuestState, tasks: [TaskState; 3]) -> QuestState {
        let start = tasks[QuestTaskSlot::Start.index()];
        let main = tasks[QuestTaskSlot::Main.index()];
        let end = tasks[QuestTaskSlot::End.index()];
        match state {
            QuestState::NotStarted => {
                if main == TaskState::Failed {
                    QuestState::ReadyToPassBad
                } else if start == TaskState::Failed || end == TaskState::Failed {
                    QuestState::Passed
                } else if start == TaskState::Completed {
                    QuestState::Started
                } else if main == TaskState::Completed {
                    QuestState::ReadyToPass
                } else {
                    state
                }
            }
            QuestState::Started => {
                if main == TaskState::Failed {
                    QuestState::ReadyToFail
                } else if end == TaskState::Failed {
                    QuestState::Failed
                } else if main == TaskState::Completed {
                    QuestState::TaskDone
                } else {
                    state
                }
            }
            QuestState::ReadyToPass => {
                if end == TaskState::Failed || start == TaskState::Failed {
                    QuestState::Passed
                } else if start == TaskState::Completed {
                    QuestState::TaskDone
                } else {
                    state
                }
            }
            QuestState::TaskDone => {
                if end == TaskState::Failed {
                    QuestState::Failed
                } else if end == TaskState::Completed {
                    QuestState::Completed
                } else {
                    state
                }
            }
            QuestState::ReadyToFail => {
                if end == TaskState::Failed {
                    QuestState::Passed
                } else if end == TaskState::Completed {
                    QuestState::Failed
                } else {
                    state
                }
            }
            QuestState::ReadyToPassBad => {
                if end == TaskState::Completed {
                    QuestState::Passed
                } else {
                    state
                }
            }
            QuestState::Passed
            | QuestState::Failed
            | QuestState::Completed
            | QuestState::Destroyed => state,
        }
    }

    /// Пометить квест на пересчёт и разобрать рабочий список до исчерпания. ⚠️ Всё, что меняет
    /// квест, идёт через это; [`Registry::quest_recalc`] напрямую никто не зовёт:
    /// `Quest::recalcEnabled` включает задачи, включённая задача может опубликовать накопленное
    /// состояние, и оно доходит до квеста — оригинал реентерабельно зовёт `sub_625E10` на своём
    /// стеке. Порт держит рабочий список вне заимствования и приходит в ту же неподвижную точку.
    pub(super) fn quest_touch(&mut self, id: QuestId) {
        self.quest_dirty.push(id);
        if self.quest_draining {
            return;
        }
        self.quest_draining = true;
        while !self.quest_dirty.is_empty() {
            let next = self.quest_dirty.remove(0);
            self.quest_recalc(next);
        }
        self.quest_draining = false;
    }

    /// ≙ `Quest::recalc`, `sub_625E10` — цикл, а не шаг.
    fn quest_recalc(&mut self, id: QuestId) {
        loop {
            if !self.quest(id).enabled {
                return;
            }
            let before = self.quest(id).state;
            let next = Registry::quest_step(before, self.quest(id).task_states);
            if next != before {
                self.quest_set_state(id, before, next);
            }
            if self.quest(id).state == before {
                return;
            }
        }
    }

    /// ≙ `Quest::setState`, `sub_625750`: найти ребро в `0x709E48`, записать новое состояние,
    /// запустить обработчик, известить.
    /// Запись идёт ДО обработчика — он видит новое состояние.
    fn quest_set_state(&mut self, id: QuestId, from: QuestState, to: QuestState) {
        self.quest_node_mut(id).state = to;
        // YOLO «статистика игры»: задание журнала закрыто успехом (`Completed`) или провалом (`Failed`).
        if self.count_quest_outcomes
            && matches!(to, QuestState::Completed | QuestState::Failed)
            && self.quest_touches_journal(id)
        {
            crate::logic::game_stats::with(|stats| {
                stats.record_quest(to == QuestState::Completed);
            });
        }
        if let Some(hook) = transition_hook(from, to) {
            self.quest_run_hook(id, hook);
        }
        self.quest_recalc_enabled(id);
        self.quest_publish_state(id);
    }

    /// Квест — задание журнала: хоть один его акт-обработчик пишет или стирает запись журнала (`addrec`/`eraserec`), считая акты, на которые он ссылается по имени. Решение порта для счёта партии ([`crate::logic::game_stats`]): у оригинала понятия «задание журнала» нет, служебные квесты (вербовка, приказы, отправка на миссию) журнала не касаются.
    pub(super) fn quest_touches_journal(&self, id: QuestId) -> bool {
        let mut stack: Vec<&super::ast::ActExpr> = self
            .quest(id)
            .acts
            .iter()
            .flatten()
            .map(|act| &self.act(*act).body)
            .collect();
        let mut visited = std::collections::BTreeSet::new();
        while let Some(expr) = stack.pop() {
            match expr {
                super::ast::ActExpr::Parallel(left, right)
                | super::ast::ActExpr::Sequential(left, right) => {
                    stack.push(left);
                    stack.push(right);
                }
                super::ast::ActExpr::Verb(verb) => {
                    if matches!(verb.kind, ActVerbKind::AddRec | ActVerbKind::EraseRec) {
                        return true;
                    }
                }
                super::ast::ActExpr::Ref(reference) => {
                    if let Some(act) = self.act_by_name(&reference.name) {
                        if visited.insert(act.index()) {
                            stack.push(&self.act(act).body);
                        }
                    }
                }
            }
        }
        false
    }

    /// Запустить поле-обработчик с двумя гейтами оригинала.
    fn quest_run_hook(&mut self, id: QuestId, hook: QuestHook) {
        match hook {
            // `{ПСК}` `0x625C00`: всё тело — `if (*(this+96) == 0)`.
            QuestHook::Success if self.quest(id).short_circuit => return,
            // `{ПСК}` `0x625A10` / `0x625AC0`: флаг ставится, есть поле или нет.
            QuestHook::CompletedOnStart | QuestHook::FailedOnStart => {
                self.quest_node_mut(id).short_circuit = true;
            }
            _ => {}
        }
        self.quest_queue_act(id, hook, None);
    }

    /// Поставить акт обработчика в очередь планировщика ≙ `Quest::runAct` (`sub_625870`) +
    /// `sub_5C2B60`. Оригинал заворачивает акт в `QuestContextAct` при поднятом флаге отчёта
    /// `sub_5CF9E0()+144` (у порта контекстного объекта нет — как у гейта `sub_625CF0`) и ВСЕГДА в
    /// `QuestReportAct` — репортёр наград: открывает отчёт на старте, листья `exp`/`money`/`give`
    /// суммируются, на завершении акта-хука печатает строку «Команда получила: …» в панель
    /// сообщений (`{ДИЗ 0x625870`, семь вызывающих; `0x624080 → 0x56E350}`). Заворачивание — там,
    /// где разбирается запись очереди: [`super::runtime::PolRuntime::pump`] узнаёт хук по `trigger:
    /// None` и оборачивает [`super::act::ReportAct`]. `token` — жетон завершения
    /// ([`super::act::PreSuccessMark`]); `None` у всех хуков, кроме `on pre_success`.
    fn quest_queue_act(&mut self, id: QuestId, hook: QuestHook, token: Option<PreSuccessToken>) {
        let Some(act) = self.quest(id).act(hook) else {
            return;
        };
        let name = format!(
            "{} on {}",
            self.quests()[id.index()].name,
            hook_keyword(hook)
        );
        self.push_fired(FiredAct {
            trigger: None,
            name,
            act: Some(act),
            token,
        });
    }

    /// ≙ `Quest::recalcEnabled`, `sub_6256A0`, ветка в ветку:
    ///
    /// ```text
    /// if (!enabled) { start.off; end.off; task.off; remind.off }
    /// else {
    ///     start.on;
    ///     remind.setEnabled(state(start) == Completed && state(task) == NotCompleted);
    ///     if (task) { task.on; if (end) end.setEnabled(state(task) != NotCompleted); }
    ///     else      { if (end) end.on; }
    /// }
    /// ```
    ///
    /// Ветку `else` легко пропустить: из-за неё квест без `task` закрывается, как только закрылся
    /// его `end_task`.
    fn quest_recalc_enabled(&mut self, id: QuestId) {
        let node = self.quest(id).clone();
        if !node.enabled {
            for slot in [
                QuestTaskSlot::Start,
                QuestTaskSlot::End,
                QuestTaskSlot::Main,
            ] {
                if let Some(task) = node.tasks[slot.index()] {
                    self.task_set_enabled(task, false);
                }
            }
            if let Some(cond) = node.remind {
                self.cond_set_enabled(cond, false);
            }
            return;
        }
        if let Some(task) = node.tasks[QuestTaskSlot::Start.index()] {
            self.task_set_enabled(task, true);
        }
        if let Some(cond) = node.remind {
            let wanted = node.task_state(QuestTaskSlot::Start) == TaskState::Completed
                && node.task_state(QuestTaskSlot::Main) == TaskState::NotCompleted;
            self.cond_set_enabled(cond, wanted);
        }
        match node.tasks[QuestTaskSlot::Main.index()] {
            Some(main) => {
                self.task_set_enabled(main, true);
                if let Some(end) = node.tasks[QuestTaskSlot::End.index()] {
                    let wanted = node.task_state(QuestTaskSlot::Main) != TaskState::NotCompleted;
                    self.task_set_enabled(end, wanted);
                }
            }
            None => {
                if let Some(end) = node.tasks[QuestTaskSlot::End.index()] {
                    self.task_set_enabled(end, true);
                }
            }
        }
    }

    /// Одна из трёх задач опубликовала состояние ≙ `sub_625DC0` (start), `sub_625C70` (task),
    /// `sub_625A80` (end). Различия несущие:
    /// * все три отказываются писать `Completed` поверх зеркала, уже говорящего `Failed`;
    /// * callback START при завершении включает условие `remind`;
    /// * callback MAIN включает `end_task` при ОБОИХ исходах — сдача открывается при любом решении
    ///   цели;
    /// * `NotCompleted` не делает ничего ни в одном из трёх.
    pub(super) fn quest_on_task_state(
        &mut self,
        id: QuestId,
        slot: QuestTaskSlot,
        state: TaskState,
    ) {
        if state == TaskState::NotCompleted {
            return;
        }
        if slot == QuestTaskSlot::Main {
            if let Some(end) = self.quest(id).tasks[QuestTaskSlot::End.index()] {
                self.task_set_enabled(end, true);
            }
        }
        if slot == QuestTaskSlot::Start && state == TaskState::Completed {
            if let Some(cond) = self.quest(id).remind {
                self.cond_set_enabled(cond, true);
            }
        }
        if state == TaskState::Completed && self.quest(id).task_state(slot) == TaskState::Failed {
            return;
        }
        self.quest_node_mut(id).task_states[slot.index()] = state;
        self.quest_touch(id);
    }

    /// Опубликовано `depends_on` ≙ `Quest::setEnabled`, `sub_625A50`.
    pub(super) fn quest_set_enabled(&mut self, id: QuestId, enabled: bool) {
        let node = self.quest(id);
        if (node.state != QuestState::NotStarted && !enabled) || node.enabled == enabled {
            return;
        }
        self.quest_node_mut(id).enabled = enabled;
        self.quest_recalc_enabled(id);
        self.quest_touch(id);
    }

    /// Опубликовано условие `remind` ≙ `sub_625CD0`: `if (value && state(start) == Completed &&
    /// state(task) == NotCompleted) onRemind()`. `sub_625CF0` добавляет гейт разговора: `if
    /// (byte[singleton+144] != 0 && Quest+100 == dword[singleton+148]) return;` — «внутри этой же
    /// рассылки импульс „нашёл“ уже прошёл» (`sub_625B20` записал `Quest+100` ЭТОЙ рассылкой).
    /// Правило одного разговора: несём предмет — реплика pre_success и вопрос, remind молчит; не
    /// несём — remind-реплика. Вне рассылки (+144 == 0, `self.talk_context == None`) remind играет
    /// всегда. Писатель `Quest+100` — `sub_625B20`, а не старт квеста.
    pub(super) fn quest_on_remind(&mut self, id: QuestId, value: bool) {
        if !value {
            return;
        }
        let node = self.quest(id);
        if node.task_state(QuestTaskSlot::Start) != TaskState::Completed
            || node.task_state(QuestTaskSlot::Main) != TaskState::NotCompleted
        {
            return;
        }
        if self.talk_context.is_some() && node.pre_success_talk == self.talk_context {
            return;
        }
        self.quest_queue_act(id, QuestHook::Remind, None);
    }

    /// `bring`-задача нашла свою половину ≙ `sub_625B20`, `on pre_success`. ⚠️ **Единственный
    /// блокирующий акт квестового слоя.** Оригинал ставит акт и сам качает планировщик до его конца
    /// (`for (s = act->isFinished(); !s; s = …) sub_5C2750();`) — корутина на стеке, не поток. Порт
    /// не может реентерабельно зайти в свой планировщик отсюда (реестр им не владеет), поэтому акт
    /// ставится как обычный, а БЛОКИРУЮЩУЮ половину сообщает
    /// [`Registry::quest_pre_success_pending`]: шов выдачи ждёт опустошения очереди и завершает
    /// СВОЮ приостановленную задачу через [`Registry::bring_resume_walk`] (только свою — `629330`
    /// меняет поля одного `this`, массового закрытия пары item/who нет). Ожидание — ЖЕТОН
    /// конкретного акта, а не пустая очередь. Если поля `on pre_success` нет (`runAct` не создал
    /// акт — `sub_625870` выходит), ждать нечего. Запись `Quest+100`, которую `sub_625B20` делает
    /// до проверки акта, живёт в [`Registry::note_bring_finder`]: у порта половина «нашёл» идёт во
    /// время разговора на позиции подписчика BringSignal (раньше подписчика remind) и подавляет
    /// remind ЭТОГО ЖЕ разговора. Этот метод держит только половину акта.
    pub(super) fn quest_pre_success(&mut self, task: TaskNodeId) {
        let owners: Vec<QuestId> = (0..self.quest_count())
            .map(|index| QuestId(index as u32))
            .filter(|id| {
                let node = self.quest(*id);
                node.tasks[QuestTaskSlot::Main.index()] == Some(task)
                    && node.task_state(QuestTaskSlot::Start) == TaskState::Completed
                    && node.task_state(QuestTaskSlot::Main) == TaskState::NotCompleted
            })
            .collect();
        for id in owners {
            // Поля нет — акта не будет, ждать нечего: `sub_625B20` в этом случае не ждёт.
            if self.quest(id).act(QuestHook::PreSuccess).is_none() {
                continue;
            }
            let token: PreSuccessToken = std::rc::Rc::new(std::cell::Cell::new(false));
            self.quest_pre_success_pending.push((id, token.clone()));
            self.quest_queue_act(id, QuestHook::PreSuccess, Some(token));
        }
    }

    /// Квесты с поставленным в очередь `on pre_success`, чья выдача ждёт его, — в паре с жетоном
    /// завершения их актов.
    /// Пусто = ждать нечего: все СВОИ pre_success-акты завершились, даже если ещё играет ЧУЖОЙ.
    /// Явная форма стековой корутины оригинала: ничто здесь не входит в планировщик, ждёт тот, кто
    /// им владеет.
    #[must_use]
    pub fn quest_pre_success_pending(&self) -> &[(QuestId, PreSuccessToken)] {
        &self.quest_pre_success_pending
    }

    /// Забыть список ожидающих `pre_success`, когда планировщик его разобрал.
    pub fn quest_pre_success_clear(&mut self) {
        self.quest_pre_success_pending.clear();
    }

    /// Снять с ожидания тех, чей жетон взведён обёрткой акта: их pre_success завершился, выдача
    /// может идти, пока остальные ещё ждут.
    pub fn quest_pre_success_retain_undone(&mut self) {
        self.quest_pre_success_pending
            .retain(|(_, done)| !done.get());
    }

    /// `qsend(<quest>, <message>)` ≙ `Quest::onMessage`, `sub_626060`, `switch` по кодам 0..=5.
    ///
    /// | keyword | token | code | what it does |
    /// |---|---|---|---|
    /// | `quest_task_completed` | 239 | 0 | switch `end_task` on; `state(task) = Completed` unless already `Failed` |
    /// | `quest_task_failed` | 240 | 3 | switch `end_task` on; `state(task) = Failed` |
    /// | `quest_start_task_completed` | 241 | 1 | switch `remind` on; `state(start) = Completed` unless already `Failed` |
    /// | `quest_start_task_failed` | 242 | 4 | `state(start) = Failed` |
    /// | `quest_end_task_completed` | 243 | 2 | `state(end) = Completed` unless already `Failed` |
    /// | `quest_end_task_failed` | 244 | 5 | `state(end) = Failed` |
    ///
    /// ⚠️ Асимметрия: «completed» НЕ перезаписывает слот, уже читающий `Failed` (`if (*(this+n) !=
    /// 2)`), «failed» перезаписывает `Completed` безусловно. {ДАН} В кампании три из шести —
    /// `quest_task_completed` 22, `quest_task_failed` 5, `quest_start_task_completed` 4, всего 31;
    /// остальные построены, потому что их диспетчит движок. ⚠️ Сообщение идёт ПРЯМО в зеркало
    /// квеста, не через задачу: `stub` ничего не опубликует, и шесть квестов кампании ведутся
    /// только так.
    pub fn quest_message(&mut self, id: QuestId, message: QuestMsg) {
        let (slot, value) = match message {
            QuestMsg::TaskCompleted => (QuestTaskSlot::Main, TaskState::Completed),
            QuestMsg::TaskFailed => (QuestTaskSlot::Main, TaskState::Failed),
            QuestMsg::StartTaskCompleted => (QuestTaskSlot::Start, TaskState::Completed),
            QuestMsg::StartTaskFailed => (QuestTaskSlot::Start, TaskState::Failed),
            QuestMsg::EndTaskCompleted => (QuestTaskSlot::End, TaskState::Completed),
            QuestMsg::EndTaskFailed => (QuestTaskSlot::End, TaskState::Failed),
        };
        // `{ПСК}` только случаи 0 и 3: ни `quest_end_task_*`, ни `quest_start_task_failed` не
        // трогают `end_task`.
        if slot == QuestTaskSlot::Main {
            if let Some(end) = self.quest(id).tasks[QuestTaskSlot::End.index()] {
                self.task_set_enabled(end, true);
            }
        }
        // `{ПСК}` только случай 1.
        if message == QuestMsg::StartTaskCompleted {
            if let Some(cond) = self.quest(id).remind {
                self.cond_set_enabled(cond, true);
            }
        }
        if value == TaskState::Completed && self.quest(id).task_state(slot) == TaskState::Failed {
            return;
        }
        self.quest_node_mut(id).task_states[slot.index()] = value;
        self.quest_touch(id);
    }

    /// `qsend` по имени ≙ `SendQuestMessageAct::execute` (`0x634770`), начинающийся `test ecx, ecx;
    /// je done`: акт, назвавший необъявленный квест, — вечный тихий no-op; порт так и оставляет, а
    /// не логирует каждый кадр.
    pub fn quest_message_by_name(&mut self, quest: &str, message: QuestMsg) -> bool {
        match self.quest_by_name(quest) {
            Some(id) => {
                self.quest_message(id, message);
                true
            }
            None => false,
        }
    }

    /// Применить все `qsend`, которые журнал актов дал с `from`; вернуть, сколько событий поглощено.
    /// Шов, который владелец планировщика зовёт раз в кадр.
    pub fn quest_apply_act_log(&mut self, log: &ActLog, from: usize) -> usize {
        let events: Vec<(ActVerbKind, Vec<Arg>)> = log.events()[from..]
            .iter()
            .map(|event| (event.verb, event.args.clone()))
            .collect();
        let count = events.len();
        for (verb, args) in events {
            if verb != ActVerbKind::QSend {
                continue;
            }
            let Some(name) = args.first().and_then(Arg::as_ident) else {
                continue;
            };
            let Some(Arg::QuestMsg(message)) = args.get(1) else {
                continue;
            };
            self.quest_message_by_name(name, *message);
        }
        count
    }

    /// Что отвечает узел `completed`/`started`/`passed`/`not_started`/`failed` ≙
    /// `QuestCondition::eval`, `sub_62DFA0`; пять ветвей (`q` может быть null):
    ///
    /// | kind | formula | set of states |
    /// |---|---|---|
    /// | 0 | `s == 6` | `{Completed}` |
    /// | 1 | `q == null \|\| s == 0` | `{no quest, NotStarted}` |
    /// | 2 | `q != null && s != 0` | everything but `NotStarted` |
    /// | 3 | `q != null && (s==6 \|\| s==4 \|\| s==3)` | `{Completed, Failed, Passed}` |
    /// | 4 | `q != null && (s==3 \|\| s==4)` | `{Passed, Failed}` |
    ///
    /// ⚠️ **`passed` — не состояние `Passed`**: предикат «закончен с любым исходом» (`Completed`,
    /// `Failed`, `Passed`), СОСТОЯНИЕ `Passed` — один исход «закрыт без настоящей сдачи» (52 поля
    /// `depends_on : passed(...)` зависят от разницы). ⚠️ **Какое слово несёт какой kind — рекон НЕ
    /// УСТАНОВИЛ**: формулы измерены, соответствие нет. Порт сопоставляет kind 4 с
    /// `failed(<quest>)`, а не с `notcompleted(<quest>)` (поправка к рекону по двум замерам):
    /// `notcompleted` — токен **91**, берёт ВЫРАЖЕНИЕ ЗАДАЧИ ({ДАН} все семь живых употреблений —
    /// `notcompleted(eliminate(...))`); `failed` — токен 74, берёт имя квеста и встречается **0**
    /// раз, так что кампания два чтения не различает.
    #[must_use]
    pub fn quest_predicate(&self, pred: QuestPred, quest: &str) -> bool {
        let state = self.quest_state(quest);
        match pred {
            QuestPred::Completed => state == Some(QuestState::Completed),
            QuestPred::NotStarted => state.is_none() || state == Some(QuestState::NotStarted),
            QuestPred::Started => state.is_some_and(|state| state != QuestState::NotStarted),
            QuestPred::Passed => state.is_some_and(QuestState::is_terminal),
            QuestPred::Failed => {
                state.is_some_and(|state| matches!(state, QuestState::Passed | QuestState::Failed))
            }
        }
    }

    /// Состояние квеста изменилось: пересчитать все узлы предикатов, называющие его ≙ позднее
    /// связывание через `PoL::QuestRef` (`sub_5D1B80`): ссылка подписана на квест, каждый
    /// `QuestCondition` над ней пересчитывается и публикует заново.
    /// Индекс порта по ИМЕНИ, как у карты оригинала: предикат может быть написан раньше объявления
    /// квеста, в другом файле.
    fn quest_publish_state(&mut self, id: QuestId) {
        let key = self.quests()[id.index()].name.to_ascii_lowercase();
        for node in self.quest_pred_leaves(&key) {
            self.cond_recompute(node);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::parse::parse_str;
    use super::super::registry::RegistryBuilder;
    use super::*;

    /// YOLO «статистика игры»: в счёт идут только задания журнала (акты трогают `addrec`/`eraserec`, в том числе через именованный акт), успех и провал раздельно; переходы самой сборки реестра не считаются.
    #[test]
    fn only_journal_quests_closed_after_the_build_are_counted() {
        let source = "\
journal_tail = eraserec(ref_qq).
quest journal_q =
\ttask : talk(bob);
\ton success : eraserec(journal_qq);
.
quest ref_q =
\ttask : talk(tom);
\ton success : journal_tail;
.
quest fail_q =
\ttask : talk(eve);
\ton failure : eraserec(fail_qq);
.
quest service_q =
\ttask : talk(ann);
\ton success : add_hero(ann);
.
quest built_done_q =
\ton success : eraserec(built_qq);
.
";
        crate::logic::game_stats::reset_for_new_game();
        let mut builder = RegistryBuilder::new();
        builder.add_file("probe.act", parse_str(source));
        let mut registry = builder.build();
        assert_eq!(
            registry.quest_state("built_done_q"),
            Some(QuestState::Completed),
            "квест без задач закрывается уже при сборке"
        );
        assert_eq!(
            crate::logic::game_stats::snapshot().quests_completed,
            0,
            "сборка реестра в счёт не идёт"
        );
        for name in ["journal_q", "ref_q", "service_q"] {
            assert!(registry.quest_message_by_name(name, QuestMsg::TaskCompleted));
            assert_eq!(
                registry.quest_state(name),
                Some(QuestState::Completed),
                "{name}"
            );
        }
        assert!(registry.quest_message_by_name("fail_q", QuestMsg::TaskFailed));
        assert_eq!(registry.quest_state("fail_q"), Some(QuestState::Failed));
        let stats = crate::logic::game_stats::snapshot();
        assert_eq!(
            stats.quests_completed, 2,
            "journal_q и ref_q; service_q служебный"
        );
        assert_eq!(stats.quests_failed, 1);
        crate::logic::game_stats::reset_for_new_game();
    }
}
