//! `PoL::Quest` — a ten-state machine over three tasks, and the seven acts hung off its edges.
//!
//! Recon: `docs/audit/recon-script-03-quests.md`. Plan tasks B1 and B3.
//!
//! # The ten states
//!
//! `[ДАН]` The names are the image's own: the run-time initialiser `sub_67D890` builds ten
//! `std::string`s at `0x7115D0` (stride 12) out of the literals at `0x69A054`+, and the destructor
//! `sub_6802F0` confirms the length. In order:
//!
//! ```text
//! 0 NotStarted   1 Started    2 ReadyToPass    3 Passed         4 Failed
//! 5 TaskDone     6 Completed  7 ReadyToFail    8 ReadyToPassBad 9 Destroyed
//! ```
//!
//! `Passed`, `Failed` and `Completed` are terminal; `Destroyed` appears in no transition at all (the
//! jump table at `0x625ED8` covers 0..=8) and nothing in the image was found to set it.
//!
//! # ⭐ The machine is a LOOP, not a step
//!
//! `[ПСК]` `Quest::recalc` = `sub_625E10`:
//!
//! ```text
//! for (i = state; this->enabled; i = this->state) {
//!     switch (state) { … setState(…) … }
//!     if (this->state == i) break;
//! }
//! ```
//!
//! One fact can therefore carry a quest through several transitions inside a single call, and it has
//! to: `job_join` (`__sys.act`) has neither `start_task` nor `end_task`, so both count as
//! `Completed` from the start, and `talk(job)` takes it `Started → TaskDone → Completed` in one go.
//! A machine that made one transition per event would lose the quest silently.
//!
//! Note also where the `enabled` test sits — at the TOP of the loop, so a disabled quest does not
//! move at all, not even one step.
//!
//! # The handlers are not in the machine
//!
//! They live in a transition table (`0x709E48`, 32 slots of 16 bytes, filled at start-up by
//! `sub_67D800`, five of them used) which `Quest::setState` (`sub_625750`) looks up. `setState`
//! writes the new state FIRST and calls the handler afterwards, then notifies its own subscribers.
//! [`TRANSITIONS`] is that table.
//!
//! ⇒ `complons` and `failons` decode as **completed-on-start** and **failed-on-start**, and that is
//! read off the machine rather than off the words: `ReadyToPass` and `ReadyToPassBad` are reachable
//! from `NotStarted` only, i.e. only when the objective was already met or already lost before the
//! quest was handed out.
//!
//! # Why the reward is not paid twice
//!
//! `on complons` and `on failons` set `Quest+96` unconditionally (`[ПСК]` `0x625A10`: the write sits
//! after the `if (act)` block), and `on success` is one `if` around its whole body
//! (`[ПСК]` `0x625C00`: `if (*(this+96) == 0)`). So the short-circuit path REPLACES `on success`
//! rather than adding to it, and `bartolomiu_2` pays 200 experience once whichever way it is played.
//!
//! # Two defaults that look like bugs and are not
//!
//! * `[ПСК]` `Quest::reset` (`sub_625F40`) gives an ABSENT task slot `Completed`, not
//!   `NotCompleted`: `*(this+11) = task ? task->published : 1`. That is what makes `job_join` — a
//!   quest with only a `task` — work at all.
//! * `[ПСК]` `Quest::setEnabled` (`sub_625A50`) is `if ((state == NotStarted || v) && enabled != v)`:
//!   once a quest has started, its `depends_on` can only ever switch it back ON.
//!
//! # Execution is synchronous
//!
//! Recon §3, argued from the image: no `PoL::Quest`/`Task`/`Act`/`Condition` function touches
//! `PoL::WorkingThread`, the act queue is a single-threaded FIFO ticked from the frame function, and
//! the one blocking wait in the whole quest layer (`on pre_success`, `sub_625B20`) is a RECURSIVE
//! pump of that same queue on the same stack. The port keeps the three properties that follow —
//! the fixed-point loop, the blocking `pre_success` and re-entrant `qsend` — and drops the threads.
//!
//! Re-entrancy is spelled as a work list here rather than as recursion: [`Registry::quest_touch`]
//! collects the quests a change reached and drains them to exhaustion, so a `qsend` fired from
//! inside a handler cannot re-enter a half-updated quest.

use super::act::ActLog;
use super::ast::{ActVerbKind, Arg, QuestField, QuestHook, QuestMsg, TaskExpr};
use super::cond::{CondId, QuestPred};
use super::registry::{ActId, FiredAct, QuestId, Registry};
use super::task::{TaskNodeId, TaskState};

/// The ten states of `PoL::Quest`, in the order the image's own name table holds them.
///
/// `Serialize`/`Deserialize` — KDR-147 P9 волна 1: state идёт в сейв как есть
/// (проект §2.1, поле `Quest.state`, ≙ `Quest+20` — «the number the original stores
/// in `Quest+20` and serialises»).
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
    /// `0` — the quest has not been handed out.
    #[default]
    NotStarted,
    /// `1` — handed out, objective open.
    Started,
    /// `2` — the objective was met BEFORE the quest was handed out.
    ReadyToPass,
    /// `3` — closed without a proper hand-in. ⚠️ Not what the predicate `passed(X)` tests.
    Passed,
    /// `4` — failed and reported.
    Failed,
    /// `5` — objective met, hand-in outstanding.
    TaskDone,
    /// `6` — closed successfully.
    Completed,
    /// `7` — objective lost, hand-in outstanding.
    ReadyToFail,
    /// `8` — the objective was lost BEFORE the quest was handed out.
    ReadyToPassBad,
    /// `9` — in no transition of `sub_625E10`; nothing found sets it (recon UNRESOLVED 6).
    Destroyed,
}

impl QuestState {
    /// The number the original stores in `Quest+20` and serialises.
    #[must_use]
    pub fn code(self) -> u32 {
        self as u32
    }

    /// The name from the image's table at `0x7115D0`.
    #[must_use]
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

    /// Is there any way out of this state? `Passed`, `Failed` and `Completed` have none.
    #[must_use]
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            QuestState::Passed | QuestState::Failed | QuestState::Completed
        )
    }
}

/// Which of a quest's three task slots. The numbering is the object's own: `start_task` is `+24`
/// with its mirror at `+44`, `task` is `+28`/`+48`, `end_task` is `+32`/`+52`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QuestTaskSlot {
    /// `+24` / `+44` — what hands the quest out.
    Start,
    /// `+28` / `+48` — the objective.
    Main,
    /// `+32` / `+52` — what closes the quest.
    End,
}

impl QuestTaskSlot {
    /// The index into [`QuestNode::tasks`] and [`QuestNode::task_states`].
    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }
}

/// The transition table `0x709E48`, filled by `sub_67D800`. Five entries, and only these five
/// transitions run anything.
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

/// The handler `0x709E48` holds for one edge, if any. ≙ the lookup `sub_625820`.
#[must_use]
pub fn transition_hook(from: QuestState, to: QuestState) -> Option<QuestHook> {
    TRANSITIONS
        .iter()
        .find(|(a, b, _)| *a == from && *b == to)
        .map(|(_, _, hook)| *hook)
}

/// How many handler fields a quest has. ⚠️ Seven, not six — `on pre_success` is real.
pub const QUEST_HOOKS: usize = 7;

/// ⭐ **TD-Q02 (KDR-147).** Жетон завершения pre_success-акта. Оригинал ждёт `isFinished()`
/// КОНКРЕТНОГО обёрнутого акта (`sub_625B20` качает планировщик, пока тот сам не ответит
/// «да»); в порту ожидающая сторона не владеет очередью, поэтому конкретность ожидания
/// несёт этот общий флаг: обёртка [`super::act::PreSuccessMark`] взводит его из
/// планировщика, [`Registry::quest_pre_success_pending`] держит его рядом с квестом,
/// [`super::runtime::PolRuntime::drain_pre_success`] снимает ожидание по взведённым.
pub(super) type PreSuccessToken = std::rc::Rc<std::cell::Cell<bool>>;

/// The slot one `on <hook>` field occupies, in the object's own order: `+68` start, `+72` failure,
/// `+76` success, `+80` remind, `+84` complons, `+88` failons, `+92` pre_success.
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

/// The keyword one handler field is written with, for a log line.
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

/// One live quest. ≙ `PoL::Quest`, `operator new(0x140)` in `sub_622830`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestNode {
    /// `+16` — driven by `depends_on`.
    pub enabled: bool,
    /// `+17` — the master permission out of the declaration (`quest NAME disabled`). `reset` folds
    /// it in as `enabled = enabled && master`.
    pub master: bool,
    /// `+20`.
    pub state: QuestState,
    /// `+24` / `+28` / `+32`, indexed by [`QuestTaskSlot`].
    pub tasks: [Option<TaskNodeId>; 3],
    /// `+44` / `+48` / `+52` — the quest's own mirror of what each task last published.
    pub task_states: [TaskState; 3],
    /// `+36`.
    pub remind: Option<CondId>,
    /// `+40`.
    pub depends_on: Option<CondId>,
    /// `+56` — the character who hands the quest out. Looked up by `on start` (`sub_5C6A50`).
    pub holder: String,
    /// `+68`…`+92`, indexed by [`hook_index`].
    pub acts: [Option<ActId>; QUEST_HOOKS],
    /// `+96` — "a short-circuit handler has run". The one thing that stops a double reward.
    pub short_circuit: bool,
    /// ⭐ **KDR-104.** `+100` — номер рассылки разговора, в которой импульс «нашёл» последний раз
    /// прошёл. ≙ `Quest+100`: конструктор пишет `-1` (`[ДИЗ sub_6247C0: *(this+25) = -1]`), a
    /// `sub_625B20` при каждом импульсе переписывает его счётчиком рассылок
    /// (`if (byte[singleton+144]) *(this+100) = dword[singleton+148]`). `None` ≙ `-1`.
    pub pre_success_talk: Option<u64>,
}

impl QuestNode {
    /// The act one handler field holds.
    #[must_use]
    pub fn act(&self, hook: QuestHook) -> Option<ActId> {
        self.acts[hook_index(hook)]
    }

    /// What one slot last published.
    #[must_use]
    pub fn task_state(&self, slot: QuestTaskSlot) -> TaskState {
        self.task_states[slot.index()]
    }
}

impl Registry {
    // -- reading ------------------------------------------------------------

    /// One quest's machine.
    #[must_use]
    pub fn quest(&self, id: QuestId) -> &QuestNode {
        &self.quests()[id.index()].node
    }

    /// One quest's state, by name — the shape a log line or a test wants.
    #[must_use]
    pub fn quest_state(&self, name: &str) -> Option<QuestState> {
        self.quest_by_name(name).map(|id| self.quest(id).state)
    }

    // -- construction -------------------------------------------------------

    /// Build one quest's tasks, conditions and handler acts, and hang the subscriptions.
    ///
    /// ⚠️ The grammar allows a field to repeat and imposes no order; the original's 13-way
    /// dispatcher `sub_614470` writes the member each time, so the LAST spelling wins. Shipped data
    /// never repeats one.
    pub(super) fn construct_quest(&mut self, id: QuestId, file: &str) {
        let slot = &self.quests()[id.index()];
        let owner = slot.name.clone();
        let fields = slot.def.fields.clone();
        let disabled = slot.def.disabled;

        // ≙ the constructor `sub_6247C0`, which fills BOTH `+16` and `+17` from one byte of the
        // descriptor: a quest is switched on unless the declaration says `disabled`, and `reset`
        // only ever narrows that with `depends_on`. Starting `enabled` at false instead would leave
        // every quest without a `depends_on` — 21 of the campaign's 105 — dead for the whole game.
        let mut node = QuestNode {
            enabled: !disabled,
            master: !disabled,
            ..QuestNode::default()
        };
        // ⭐ **KDR-136/137-хвост** (живой прогон владельца 21.09, сдача `samlee___0`):
        // три задачи квеста строятся — и встают на шину — в ФИКСИРОВАННОМ порядке слотов
        // Start, End, Main, а не в порядке полей текста. Обход шины идёт в ОБРАТНОМ порядке
        // подписки (KDR-123), и живой bring паркует обход на своей позиции — хвост
        // `sub_629330` после ответа «да» продолжает обход со СЛЕДУЮЩИХ подписчиков, где
        // обязана стоять `end_task`: главная задача к этому моменту решена, `recalcEnabled`
        // включил end, и его завершение тем же импульсом закрывает квест — реплика
        // `on success` играется до прилавка (владелец: вопрос → «да» → реплика → торговля;
        // спека KDR-104 §1.2: «последующие подписчики (end_task, remind) видят уже решённую
        // задачу»). При порядке полей (`task` раньше `end_task` в данных) end ходит ВПЕРЕДИ
        // bring'а, выключенным отказывает и никогда не доигрывается — квест висел в
        // `TaskDone` до следующего разговора, реплика приёмки съезжала на повторный клик.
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
        // ⭐ `on pre_success` subscribes to the sub-object a `BringTask` hands out through slot 8,
        // not to the task itself (`sub_625B00`, and only when the pointer is non-null) — which is
        // why the field only ever appears on `bring(...)` quests. Nine live occurrences.
        self.set_quest_node(id, node);
    }

    /// Bring every quest to its declared defaults, once the condition graph has settled.
    /// ≙ `PoL::Persistent`'s "load defaults" slot running over the whole registry.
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

    // -- the machine --------------------------------------------------------

    /// Where one iteration of `sub_625E10` sends a quest, given its state and its three mirrors.
    ///
    /// The order of the tests is the order of the machine code (`0x625E33`…`0x625EB7`) and it is
    /// observable: from `NotStarted`, a failed objective beats a completed `start_task`.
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

    /// Mark a quest as needing a recalculation and drain the work list to exhaustion.
    ///
    /// ⚠️ Everything that changes a quest goes through here, and nothing calls
    /// [`Registry::quest_recalc`] directly. `Quest::recalcEnabled` switches tasks on, a task that is
    /// switched on may publish a banked state, and that publication reaches a quest — so the
    /// original re-enters `sub_625E10` on its own stack. Spelling it as a work list keeps the port
    /// out of a borrow it cannot express, and reaches the same fixed point.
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

    /// ≙ `Quest::recalc`, `sub_625E10` — the loop, not one step.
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

    /// ≙ `Quest::setState`, `sub_625750`: look the edge up in `0x709E48`, write the new state, run
    /// the handler, then notify. The write comes BEFORE the handler, so a handler that asks for the
    /// state sees the new one.
    fn quest_set_state(&mut self, id: QuestId, from: QuestState, to: QuestState) {
        self.quest_node_mut(id).state = to;
        if let Some(hook) = transition_hook(from, to) {
            self.quest_run_hook(id, hook);
        }
        self.quest_recalc_enabled(id);
        self.quest_publish_state(id);
    }

    /// Run one handler field, with the two gates the original puts on them.
    fn quest_run_hook(&mut self, id: QuestId, hook: QuestHook) {
        match hook {
            // `[ПСК]` `0x625C00`: the whole body is `if (*(this+96) == 0)`.
            QuestHook::Success if self.quest(id).short_circuit => return,
            // `[ПСК]` `0x625A10` / `0x625AC0`: the flag is set whether or not the field exists.
            QuestHook::CompletedOnStart | QuestHook::FailedOnStart => {
                self.quest_node_mut(id).short_circuit = true;
            }
            _ => {}
        }
        self.quest_queue_act(id, hook, None);
    }

    /// Put one handler's act on the queue the scheduler drains. ≙ `Quest::runAct` (`sub_625870`) +
    /// `sub_5C2B60`.
    ///
    /// ⭐ **KDR-91.** The original wraps the act twice on the way — in `QuestContextAct` when the
    /// report flag `sub_5CF9E0()+144` is set (the port has no context object, so that half never
    /// fires, as in `sub_625CF0`'s own gate), and ALWAYS in `QuestReportAct`. The second wrapper is
    /// the reward REPORTER: it opens a report on start, the `exp`/`money`/`give` leaves sum into
    /// it, and on the hook act's completion it prints the one line «Команда получила: …» into the
    /// message pane (`[ДИЗ 0x625870`, семь вызывающих; `0x624080 → 0x56E350]`). The wrapping
    /// itself happens where this queue entry is drained — [`super::runtime::PolRuntime::pump`]
    /// recognises a hook by `trigger: None` and decorates it with [`super::act::ReportAct`].
    ///
    /// ⭐ **TD-Q02:** `token` — жетон завершения, который `pump` повернёт в обёртку акта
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

    /// ≙ `Quest::recalcEnabled`, `sub_6256A0`, transcribed branch for branch:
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
    /// ⭐ The `else` branch is easy to miss and it is the whole reason a quest with no `task` closes
    /// as soon as its `end_task` does.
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

    // -- what moves a quest -------------------------------------------------

    /// One of the three tasks published. ≙ `sub_625DC0` (start), `sub_625C70` (task),
    /// `sub_625A80` (end).
    ///
    /// The three differ, and the differences are load-bearing:
    ///
    /// * all three refuse to write `Completed` over a mirror that already says `Failed`;
    /// * the START callback switches the `remind` condition on when it completes;
    /// * the MAIN callback switches `end_task` on for BOTH outcomes — that is what opens the hand-in
    ///   once the objective has resolved either way;
    /// * `NotCompleted` does nothing at all, in all three.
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

    /// `depends_on` published. ≙ `Quest::setEnabled`, `sub_625A50`.
    pub(super) fn quest_set_enabled(&mut self, id: QuestId, enabled: bool) {
        let node = self.quest(id);
        if (node.state != QuestState::NotStarted && !enabled) || node.enabled == enabled {
            return;
        }
        self.quest_node_mut(id).enabled = enabled;
        self.quest_recalc_enabled(id);
        self.quest_touch(id);
    }

    /// The `remind` condition published. ≙ `sub_625CD0`:
    /// `if (value && state(start) == Completed && state(task) == NotCompleted) onRemind()`.
    ///
    /// ⭐ **KDR-104.** `sub_625CF0` then adds the talk gate:
    /// `if (byte[singleton+144] != 0 && Quest+100 == dword[singleton+148]) return;` — «внутри
    /// этой же рассылки импульс „нашёл“ уже прошёл» (`sub_625B20` записал `Quest+100` ЭТОЙ
    /// рассылкой). Правило одного разговора: несём предмет — реплика pre_success и вопрос,
    /// remind молчит; не несём — remind-реплика. Вне рассылки (+144 == 0,
    /// `self.talk_context == None`) remind играет всегда. Прежнее чтение («контекст изменился
    /// с момента старта», recon-script-03 §2.2) неверно: писатель `Quest+100` — `sub_625B20`,
    /// не старт квеста; поправлено в спеке KDR-104.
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

    /// A `bring` task found its half. ≙ `sub_625B20`, `on pre_success`.
    ///
    /// ⚠️ **The one blocking act in the quest layer.** The original queues the act and then pumps
    /// the scheduler itself until it finishes (`for (s = act->isFinished(); !s; s = …) sub_5C2750();`),
    /// which is a coroutine on the stack rather than a thread. The port cannot re-enter its own
    /// scheduler from here — the registry does not own it — so the act is queued like any other and
    /// the BLOCKING half is what
    /// [`Registry::quest_pre_success_pending`] reports: the delivery seam waits for the queue to
    /// drain and then completes ITS OWN suspended task through
    /// [`Registry::bring_resume_walk`] (⭐ TD-Q01: только свою — `629330` меняет поля
    /// одного `this`, массового закрытия пары item/who у оригинала нет).
    ///
    /// ⭐ **TD-Q02:** ожидание — ЖЕТОН конкретного акта, а не пустая очередь. Если у квеста
    /// поля `on pre_success` нет (`runAct` не создал акт — `sub_625870` выходит, не поставив
    /// ничего), ждать нечего, и заявка в `pending` не попадает вовсе.
    ///
    /// ⭐ **KDR-104:** the `Quest+100` recording that `sub_625B20` does before the act check lives
    /// in [`Registry::note_bring_finder`] — in the port the finder half runs at talk time, at the
    /// walk position of the BringSignal subscriber (before the remind subscriber), which is what
    /// makes the recording able to suppress the remind of the SAME talk. This method keeps only
    /// the act half.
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
            // Поля нет — акта не будет, и ждать нечего: `sub_625B20` в этом случае не ждёт.
            if self.quest(id).act(QuestHook::PreSuccess).is_none() {
                continue;
            }
            let token: PreSuccessToken = std::rc::Rc::new(std::cell::Cell::new(false));
            self.quest_pre_success_pending.push((id, token.clone()));
            self.quest_queue_act(id, QuestHook::PreSuccess, Some(token));
        }
    }

    /// The quests whose `on pre_success` has been queued and whose delivery must wait for it —
    /// парой с жетоном завершения их актов (⭐ TD-Q02). Пусто значит: ждать нечего, все СВОИ
    /// pre_success-акты завершились, — даже если в очереди ещё играет ЧУЖОЙ акт.
    ///
    /// The explicit form of the original's stack coroutine: nothing here re-enters the scheduler, so
    /// the caller that owns the scheduler is the one that has to wait.
    #[must_use]
    pub fn quest_pre_success_pending(&self) -> &[(QuestId, PreSuccessToken)] {
        &self.quest_pre_success_pending
    }

    /// Forget the pending `pre_success` list once the scheduler has drained it.
    pub fn quest_pre_success_clear(&mut self) {
        self.quest_pre_success_pending.clear();
    }

    /// ⭐ **TD-Q02.** Снять с ожидания тех, чей жетон взведён обёрткой акта: их pre_success
    /// завершился, выдача может идти, пока остальные ещё ждут.
    pub fn quest_pre_success_retain_undone(&mut self) {
        self.quest_pre_success_pending
            .retain(|(_, done)| !done.get());
    }

    // -- qsend ---------------------------------------------------------------

    /// `qsend(<quest>, <message>)`. ≙ `Quest::onMessage`, `sub_626060`, `switch` over codes 0..=5.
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
    /// ⚠️ The asymmetry is easy to drop: a "completed" message does NOT overwrite a slot that
    /// already reads `Failed` (`if (*(this+n) != 2)`), a "failed" message overwrites `Completed`
    /// unconditionally.
    ///
    /// [ДАН] Only three of the six occur in the live campaign — `quest_task_completed` 22,
    /// `quest_task_failed` 5, `quest_start_task_completed` 4, 31 calls in all. The other three are
    /// built because the engine dispatches them, not because the campaign needs them.
    ///
    /// ⚠️ The message goes STRAIGHT to the quest's mirror, not through the task: a `stub` task can
    /// never publish anything, and six shipped quests are driven this way and no other.
    pub fn quest_message(&mut self, id: QuestId, message: QuestMsg) {
        let (slot, value) = match message {
            QuestMsg::TaskCompleted => (QuestTaskSlot::Main, TaskState::Completed),
            QuestMsg::TaskFailed => (QuestTaskSlot::Main, TaskState::Failed),
            QuestMsg::StartTaskCompleted => (QuestTaskSlot::Start, TaskState::Completed),
            QuestMsg::StartTaskFailed => (QuestTaskSlot::Start, TaskState::Failed),
            QuestMsg::EndTaskCompleted => (QuestTaskSlot::End, TaskState::Completed),
            QuestMsg::EndTaskFailed => (QuestTaskSlot::End, TaskState::Failed),
        };
        // `[ПСК]` cases 0 and 3 only: neither `quest_end_task_*` nor `quest_start_task_failed`
        // touches `end_task`.
        if slot == QuestTaskSlot::Main {
            if let Some(end) = self.quest(id).tasks[QuestTaskSlot::End.index()] {
                self.task_set_enabled(end, true);
            }
        }
        // `[ПСК]` case 1 only.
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

    /// `qsend` addressed by name. ≙ `SendQuestMessageAct::execute` (`0x634770`), which starts with
    /// `test ecx, ecx; je done`: an act that named a quest nobody declared is a silent no-op forever,
    /// and the port keeps that rather than logging every frame.
    pub fn quest_message_by_name(&mut self, quest: &str, message: QuestMsg) -> bool {
        match self.quest_by_name(quest) {
            Some(id) => {
                self.quest_message(id, message);
                true
            }
            None => false,
        }
    }

    /// Apply every `qsend` the act log has produced since `from`, and return how many events were
    /// consumed. The seam a scheduler owner calls once a frame.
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

    // -- predicates ----------------------------------------------------------

    /// What one `completed`/`started`/`passed`/`not_started`/`failed` node answers.
    /// ≙ `QuestCondition::eval`, `sub_62DFA0`, whose five branches are (with `q` possibly null):
    ///
    /// | kind | formula | set of states |
    /// |---|---|---|
    /// | 0 | `s == 6` | `{Completed}` |
    /// | 1 | `q == null \|\| s == 0` | `{no quest, NotStarted}` |
    /// | 2 | `q != null && s != 0` | everything but `NotStarted` |
    /// | 3 | `q != null && (s==6 \|\| s==4 \|\| s==3)` | `{Completed, Failed, Passed}` |
    /// | 4 | `q != null && (s==3 \|\| s==4)` | `{Passed, Failed}` |
    ///
    /// ⚠️ **`passed` is not the state `Passed`.** The predicate is "finished with any outcome" and
    /// covers `Completed`, `Failed` and `Passed`; the STATE `Passed` is the one specific outcome
    /// "closed without a proper hand-in". 52 shipped `depends_on : passed(...)` fields turn on the
    /// difference.
    ///
    /// ⚠️ **Which keyword carries which kind number is recon UNRESOLVED 1** — the formulas are
    /// measured, the mapping is not. The port maps kind 4 to `failed(<quest>)` rather than to
    /// `notcompleted(<quest>)`, and that is a correction to the recon report, backed by two
    /// measurements: `notcompleted` is token **91** and takes a TASK EXPRESSION, and [ДАН] all
    /// seven of its live uses are `notcompleted(eliminate(...))`, never a quest name. `failed` is
    /// token 74, takes a quest name, and occurs **0** times in live data — so nothing in the shipped
    /// campaign can tell the two readings apart either way.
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

    /// The quest's state changed: re-derive every predicate node that names it.
    ///
    /// ≙ the late binding through `PoL::QuestRef` (`sub_5D1B80`): the ref subscribes to the quest,
    /// and every `QuestCondition` built over that ref is re-evaluated and republishes. The port's
    /// index is keyed by NAME for the same reason the original's map is — a predicate may be written
    /// before the quest it names is declared, in another file.
    fn quest_publish_state(&mut self, id: QuestId) {
        let key = self.quests()[id.index()].name.to_ascii_lowercase();
        for node in self.quest_pred_leaves(&key) {
            self.cond_recompute(node);
        }
    }
}
