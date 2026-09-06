//! `PoL::Task` and its subclasses — the completion criteria a quest is built out of.
//!
//! Recon: `docs/audit/recon-script-03-quests.md` §2.3, §2.4. Plan task B2.
//!
//! # A task is not a predicate, it is a latch fed by a signal
//!
//! `TalkTask`, `KillTask`, `BringTask` and `StubTask` override none of the persistence slots —
//! their slots 4/5/6 are 9- and 5-byte thunks straight into `PoL::Task` (`sub_6267B0`,
//! `sub_629580`, `sub_6267A0`) — so none of them holds any state of its own. All the state is the
//! base class's three fields, and it moves only when a signal pushes it. Nothing in the twelve-slot
//! v-table is a tick, and no frame calls a task.
//!
//! ```text
//! +16  internal   the raw state
//! +20  published  what the quest's mirror was last told
//! +24  enabled
//! ```
//!
//! `[ПСК]` The names are the original's own: `PoL::Task::dump` (`sub_622000`) prints `+20` under
//! `state[` and `+16` under `internal-state[`, out of the local table
//! `{"not completed", "completed", "failed"}` — which is where [`TaskState`] comes from too.
//!
//! # ⭐ Completion is recorded only while ENABLED; failure is recorded always
//!
//! The asymmetry is two functions and it decides how every quest with `start_task == end_task`
//! behaves. `[ПСК]` `0x628340`, the "completed" callback, is a single `if` around the whole body:
//!
//! ```text
//! if (this->enabled && this->internal != Completed) {
//!     if (this->published != Completed) { this->published = Completed; notify(Completed); }
//!     this->internal = Completed;
//! }
//! ```
//!
//! `[ПСК]` `0x628310`, the "failed" callback, writes `internal` OUTSIDE the gate:
//!
//! ```text
//! if (this->internal == NotCompleted) {
//!     if (this->enabled && this->published != Failed) { this->published = Failed; notify(Failed); }
//!     this->internal = Failed;
//! }
//! ```
//!
//! So a DISABLED task ignores a completion outright, but banks a failure and publishes it the
//! moment it is switched on ([`Registry::task_set_enabled`], ≙ `sub_624610`). Both halves matter:
//!
//! * without the gate on completion, `bartolomiu_2` would close itself the instant the player
//!   talked to Moru, because its `end_task` — a second, independent `talk(bartolomiu)` object —
//!   would have banked the conversation that HANDED the quest out and republished it on enable. The
//!   player would never have to report back;
//! * without the deferred publication on enable, a task that failed while switched off would stay
//!   silent forever, and the quest would never reach `ReadyToFail`.
//!
//! # What drives what
//!
//! The counts are objects the shipped campaign really builds, measured by
//! `tests/logic_pol_quest.rs`, not occurrences of a word in a file:
//!
//! | task | objects built | driven by |
//! |---|---|---|
//! | `talk(X)` | 181 | [`SignalKind::Talk`] keyed on `X` |
//! | `dead(X)` | 48 | [`SignalKind::Kill`] and [`SignalKind::Dead`], keyed on `X` — `KillTask` tags TWO signals (`sub_627D70`) |
//! | a multi-part field | 2 | its members, aggregated |
//! | `bring(item, who)` | 28 | [`SignalKind::Talk`] keyed on `who`, through the delivery walk of [`Registry::task_signal`] — N5; recon `docs/audit/recon-bring-tract.md` |
//! | `stub` | 6 | nothing, by design — the author drives it with `qsend` from a trigger |
//! | `kill(X)` as a TASK | 1 | ⚠️ **inert**, the argument is a FACTION, see [`TaskKind::KillFaction`] |
//! | `eliminate(faction, level)` | **0** | ⚠️ inert, and never built at all — see [`TaskKind::Eliminate`] |
//! | `talk2` / `bring2` / `alive` | **0** | not mapped, see [`TaskKind::Unmapped`] |
//!
//! So 231 of the 266 task objects the campaign builds are carried by a real event, and the 7 that
//! are not are `stub` (6, by design) and the single faction `kill`. An inert criterion
//! does not advance its quest by itself — which is what an unwired criterion should look like —
//! while `qsend` still moves it, and `qsend` is how the shipped campaign drives the quests whose
//! criteria it cannot express.

use std::collections::BTreeMap;

use super::ast::{TaskExpr, TaskPrim, TaskVerb, TaskVerbKind};
use super::quest::QuestTaskSlot;
use super::registry::{QuestId, Registry};
use super::signal::SignalKind;

/// How deep a `REF_TASK` chain is followed before the port gives up. Shipped data declares no
/// top-level task at all, so nothing in the campaign reaches even depth one.
pub const MAX_TASK_REF_DEPTH: usize = 16;

/// The three values a task can hold. ≙ the table `PoL::Task::dump` (`sub_622000`) prints from:
/// `{"not completed", "completed", "failed"}`, i.e. `0`, `1`, `2` in that order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TaskState {
    /// `0`.
    #[default]
    NotCompleted,
    /// `1`.
    Completed,
    /// `2`.
    Failed,
}

impl TaskState {
    /// The number the original stores and serialises.
    #[must_use]
    pub fn code(self) -> u32 {
        self as u32
    }

    /// The word `PoL::Task::dump` prints.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            TaskState::NotCompleted => "not completed",
            TaskState::Completed => "completed",
            TaskState::Failed => "failed",
        }
    }
}

/// Where the port keeps one task object — an index into [`Registry`]'s task arena.
///
/// ⚠️ Not [`super::registry::TaskId`]: that one indexes the top-level `task NAME = …;`
/// DECLARATIONS, of which the shipped campaign has none. This one is a live object, and a quest
/// with `start_task : talk(x); end_task : talk(x);` owns TWO of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskNodeId(pub(super) u32);

impl TaskNodeId {
    /// The arena index.
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Which class the original would have built for this criterion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskKind {
    /// `talk(X)` — ≙ `PoL::TalkTask`, v-table `0x69A1A0`. One signal (`+40`).
    Talk { who: String },
    /// `dead(X)` — ≙ `PoL::KillTask`, v-table `0x69A16C`. TWO signals (`+44`, `+48`), both tagged
    /// by `sub_627D70`; the port reads them as `on_kill` and `on_dead`, which are the only two
    /// death signals the bus has. [ДАН] 49 live occurrences and `X` is a BODY every time
    /// (`dead(lor)`, `dead(gill)`, `dead(stream)`).
    Dead { who: String },
    /// `kill(X)` **as a task** — the same `PoL::KillTask` class per the recon, but its argument is
    /// not a body.
    ///
    /// ⚠️ **Inert on purpose, and the coordinator's own measurement is why.** [ДАН] The task form
    /// occurs exactly ONCE in the whole live campaign — `quest syndicate_1 = … task :
    /// kill(mercenaries); holder : lor;` — and `mercenaries` is a FACTION out of
    /// `Scripts/Logic/alignment.txt`, not a `sys_id`. (The two-argument ACTION `kill(jerom,gate_1)`
    /// is a different verb entirely, 12 live uses; grammar recon §3.2 separates them by arity.)
    /// Nothing in `recon-script-03` says how `KillTask` decides that a faction member died, one
    /// occurrence is not enough to guess the rule from, and getting it wrong would break the first
    /// syndicate chain silently. Recorded, never completed, handed back for its own recon round.
    KillFaction { faction: String },
    /// `bring(item, who)` — ≙ `PoL::BringTask`, v-table `0x69A21C`. A signal plus the sub-object
    /// slot 8 hands out (`sub_6291C0` → `*(this+7)`), which is the half `on pre_success` listens
    /// to: `BringTaskDetails::ThingsFinder` / `ThingsTaker`.
    Bring { item: String, who: String },
    /// `eliminate(faction, level)` — ≙ `PoL::EliminateTask`, v-table `0x69A458`. The only task with
    /// state of its own: it overrides slots 4/5/6 and holds a `TaskDatabase::Connection`.
    ///
    /// ⚠️ Inert, like [`Self::KillFaction`] and for the same reason: both arguments are a faction
    /// and a map (`s_service,club_out`, `rich_guard,suburbia`, `police,gigamarket`,
    /// `army,crossroad`), and `recon-script-03` names the class and its database connection and
    /// takes the semantics no further. [`Registry::task_eliminate_done`] is the seam the recon round
    /// that settles it will call.
    ///
    /// ⭐ [ДАН] And it costs the live campaign NOTHING, which is measured rather than hoped:
    /// `eliminate(...)` appears 15 times in the campaign text, but every live one of them sits
    /// inside a `completed(...)` / `notcompleted(...)` condition. The only four real
    /// `task : eliminate(...)` fields are in `beyker.act`, and that entire file is one `/* … */`
    /// block. `tests/logic_pol_quest.rs` counts it: zero `Eliminate` task objects in the campaign.
    Eliminate { faction: String, level: String },
    /// `stub` — ≙ `PoL::StubTask`, v-table `0x69A124`. Every slot is the base stub: it can never
    /// finish by itself, and the author moves it with `qsend` from a trigger.
    Stub,
    /// A bare list of primitives, which is what a multi-part `task :` field is — ≙ `PoL::TaskList`,
    /// v-table `0x699FA0`, aggregated by `sub_627750`.
    List(Vec<TaskNodeId>),
    /// A task verb the recon never mapped to a class.
    ///
    /// ⚠️ **Deliberately inert, and it costs the campaign nothing.** [ДАН] `talk2`, `bring2` and
    /// `alive` occur **0 times** in the 18 live `.act` files (grammar recon §3.2: "`episode`
    /// `failed` `on_end_turn` `bring2` `talk2` — 0"; `alive` occurs 36 times and every one of them
    /// is a CONDITION, never a `task :` field). The image holds no `Talk2Task`, `Bring2Task` or
    /// `AliveTask` v-table either, so each of the three has to fold into one of the five classes
    /// above — but WHICH, and with what flag, is not measured, and guessing it is exactly the
    /// mistake the three prohibitions exist to stop. Recorded, never completed, reported.
    Unmapped { verb: TaskVerbKind },
    /// `REF_TASK` naming a task nobody declared. Inert, and recorded in
    /// [`Registry::unresolved`](super::registry::Registry::unresolved).
    Missing(String),
}

/// Who is told when a task publishes. ≙ the `NotifyFn<function<void(TaskState)>>` at `Task+12`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskSubscriber {
    /// One of a quest's three slots. ≙ `sub_625DC0` / `sub_625C70` / `sub_625A80`.
    Quest(QuestId, QuestTaskSlot),
    /// The `TaskList` this task is a member of. ≙ `sub_627750`.
    List(TaskNodeId),
}

/// One live task object. ≙ `PoL::Task`, the base every criterion shares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskNode {
    pub kind: TaskKind,
    /// `+16` — the raw state. Moved by a completion only while enabled, by a failure always.
    internal: TaskState,
    /// `+20` — what the subscribers were last told.
    published: TaskState,
    /// `+24`.
    enabled: bool,
    /// `+12`, in subscription order.
    subscribers: Vec<TaskSubscriber>,
}

impl TaskNode {
    fn new(kind: TaskKind) -> Self {
        Self {
            kind,
            internal: TaskState::NotCompleted,
            published: TaskState::NotCompleted,
            // The quest switches its three tasks on through `Quest::recalcEnabled` (`sub_6256A0`)
            // during its own reset, and `Task::setEnabled` only acts on a CHANGE — so starting off
            // is what lets that first call do anything at all.
            enabled: false,
            subscribers: Vec::new(),
        }
    }

    /// `+16` — the raw state, which a disabled task keeps accumulating failures into.
    #[must_use]
    pub fn internal(&self) -> TaskState {
        self.internal
    }

    /// `+20` — the state the quest's mirror holds.
    #[must_use]
    pub fn published(&self) -> TaskState {
        self.published
    }

    /// `+24`.
    #[must_use]
    pub fn enabled(&self) -> bool {
        self.enabled
    }
}

impl Registry {
    // -- reading ------------------------------------------------------------

    /// One task object.
    #[must_use]
    pub fn task_node(&self, id: TaskNodeId) -> &TaskNode {
        &self.task_nodes[id.index()]
    }

    /// How many task objects the campaign built. Larger than the number of `task :` fields, because
    /// a multi-part field builds a `TaskList` on top of its members.
    #[must_use]
    pub fn task_node_count(&self) -> usize {
        self.task_nodes.len()
    }

    /// Every task object, in construction order — what a coverage count is taken over.
    #[must_use]
    pub fn task_nodes(&self) -> &[TaskNode] {
        &self.task_nodes
    }

    /// Can this criterion ever complete on its own? `false` for `stub` (by design) and for the
    /// three the port deliberately leaves standing still: [`TaskKind::KillFaction`],
    /// [`TaskKind::Eliminate`], [`TaskKind::Unmapped`].
    #[must_use]
    pub fn task_is_driven(&self, id: TaskNodeId) -> bool {
        matches!(
            self.task_nodes[id.index()].kind,
            TaskKind::Talk { .. }
                | TaskKind::Dead { .. }
                | TaskKind::Bring { .. }
                | TaskKind::List(_)
        )
    }

    /// Every task verb the port could not map to a class, in construction order — the log line that
    /// keeps [`TaskKind::Unmapped`] from being an invisible hole.
    #[must_use]
    pub fn unmapped_tasks(&self) -> Vec<TaskVerbKind> {
        self.task_nodes
            .iter()
            .filter_map(|node| match node.kind {
                TaskKind::Unmapped { verb } => Some(verb),
                _ => None,
            })
            .collect()
    }

    // -- building -----------------------------------------------------------

    /// Build the object tree of one `task :` / `start_task :` / `end_task :` field.
    ///
    /// `None` for an empty expression, which the grammar allows and shipped data never writes. A
    /// field that is absent altogether is a different thing entirely and is worth `TaskState`
    /// `Completed` at reset — see [`Registry::quest_reset`](super::registry::Registry).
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
                // ⚠️ A bare LIST, not an operator expression: `task : dead(andre) dead(max);` has
                // no separator, and every member must be satisfied (`_tom.act:65`).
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
                        // ⚠️ Divergence, and one with nothing to bite on: the original resolves
                        // `REF_TASK` to the ONE object the declaration made, while the port builds
                        // a fresh object per reference. [ДАН] The shipped campaign declares no
                        // top-level `task` at all, so every `REF_TASK` in it is dangling anyway.
                        self.note_task_ref(file, owner, name);
                        self.push_task(TaskKind::Missing(name.clone()))
                    }
                }
            }
        }
    }

    pub(super) fn push_task(&mut self, kind: TaskKind) -> TaskNodeId {
        let id = TaskNodeId(self.task_nodes.len() as u32);
        match &kind {
            TaskKind::Talk { .. } => self
                .task_signal_leaves
                .entry(SignalKind::Talk)
                .or_default()
                .push(id),
            // ⭐ N5: `bring(item, who)` слушает ТОТ ЖЕ сигнал разговора, что и `talk(X)` —
            // только ключом ему служит второй аргумент (`sub_628740` подписывает `sub_629330`
            // на сигнал с именем `who`, [ДИЗ]).
            TaskKind::Bring { .. } => self
                .task_signal_leaves
                .entry(SignalKind::Talk)
                .or_default()
                .push(id),
            TaskKind::Dead { .. } => {
                for signal in [SignalKind::Kill, SignalKind::Dead] {
                    self.task_signal_leaves.entry(signal).or_default().push(id);
                }
            }
            _ => {}
        }
        self.task_nodes.push(TaskNode::new(kind));
        id
    }

    pub(super) fn subscribe_task(&mut self, id: TaskNodeId, subscriber: TaskSubscriber) {
        self.task_nodes[id.index()].subscribers.push(subscriber);
    }

    // -- the three ways a task moves ----------------------------------------

    /// Switch a task on or off. ≙ `Task::setEnabled`, `sub_624610`:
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
    /// The port has no separate signal object, so slot 11 is simply the `enabled` field this
    /// function writes — [`Registry::task_signal`] reads it directly.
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
        // ≙ `TaskList::setEnabled` (`sub_627290`), which walks its children and calls `sub_624610`
        // on each: a member of a list is switched on and off with the list.
        if let TaskKind::List(children) = self.task_nodes[id.index()].kind.clone() {
            for child in children {
                self.task_set_enabled(child, enabled);
            }
        }
        if let Some(state) = published {
            self.task_notify(id, state);
        }
    }

    /// The criterion was met. ≙ `0x628340` — ignored outright while the task is switched off.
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

    /// The criterion can no longer be met. ≙ `0x628310` — banked even while switched off, and
    /// published by [`Registry::task_set_enabled`] as soon as it is switched on.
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

    /// Re-derive a `TaskList` from its members. ≙ `sub_627750`: any failure fails the whole list,
    /// otherwise every member must be complete.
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

    /// Walk the notification list, in subscription order. ≙ `sub_6295B0`.
    fn task_notify(&mut self, id: TaskNodeId, state: TaskState) {
        let subscribers = self.task_nodes[id.index()].subscribers.clone();
        for subscriber in subscribers {
            match subscriber {
                TaskSubscriber::Quest(quest, slot) => self.quest_on_task_state(quest, slot, state),
                TaskSubscriber::List(parent) => self.task_recompute_list(parent),
            }
        }
    }

    // -- the world's side ---------------------------------------------------

    /// A signal reached the tasks. Called from [`Registry::signal_about`], right after the
    /// condition graph has seen the same impulse.
    ///
    /// ⚠️ The ORDER between the condition leaves and the tasks is not established — in the original
    /// both are subscribers of one signal object and run in construction order. It cannot matter for
    /// the shipped campaign: a trigger only QUEUES its act, so a `qsend` racing a task always lands
    /// after the task has already published, and `qsend` is idempotent on a state the task has
    /// already reached (`0x626060` writes `Completed` only over a non-`Failed` slot).
    ///
    /// # ⭐ N5: a `bring` claim SUSPENDS the walk at its position
    ///
    /// In the original every task holds one connection to the signal and the signal's notify walk
    /// (`sub_6295B0`) reaches them in subscription order; a `BringTask`'s connection handler is
    /// `sub_629330`, which asks the player the give-question (`sub_550A90`,
    /// `qqs_want_give_item`) — a MODAL call, so the walk literally stops inside the handler until
    /// the player answers. The listeners subscribed after the bring run only afterwards, and by
    /// then a "yes" has already completed the bring and — through the quest's own recalc —
    /// enabled the `end_task` whose talk completes the hand-in (`crazy_mary_1` closes on the
    /// SECOND conversation for exactly this reason).
    ///
    /// The port cannot block its walk on a question, so it does explicitly what the original does
    /// implicitly: the walk stops at the first claim, and
    /// [`Registry::bring_resume_walk`] runs the rest of the listener list the moment the delivery
    /// is answered. Recon: `docs/audit/recon-bring-tract.md` §3.2, §5.
    pub(super) fn task_signal(&mut self, kind: SignalKind, key: &str) {
        let listeners: Vec<TaskNodeId> = self
            .task_signal_leaves
            .get(&kind)
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .copied()
            .filter(|id| match &self.task_nodes[id.index()].kind {
                TaskKind::Talk { who } | TaskKind::Dead { who } => who.eq_ignore_ascii_case(key),
                TaskKind::Bring { who, .. } => {
                    kind == SignalKind::Talk && who.eq_ignore_ascii_case(key)
                }
                _ => false,
            })
            .collect();
        // ⭐ The original's walk cannot pass an ALIVE `bring` handler without the player answering
        // it, so the walk stops there; a resolved or switched-off handler returns without asking
        // (`sub_629330`'s opening gate) and the walk goes on to the NEXT listener — which is why
        // the scan below skips dead brings instead of stopping at the first `Bring` of the list
        // (samlee carries three bring quests at once: after the first is delivered, the next talk
        // must stop at the second, not sweep it done). On a `Talk` impulse only — that is the one
        // signal a `BringTask` subscribes to (`sub_628740` → `sub_5CED20(…, who, 3)`, [ДИЗ]).
        //
        // ⭐ **KDR-104:** the walk reaches the bring handler only AFTER the in-walk pump
        // (`sub_625B20`) has played the acts queued by the earlier subscribers — and it is that
        // pump which runs the hand-out scene's `inc` and switches the quest on. So the ENABLED
        // gate of `sub_629330` is read at the delivery, not at the impulse: the walk parks on the
        // first NOT-YET-SOLVED bring regardless of enabled, and
        // [`Registry::bring_claim_alive`] re-checks the gate when the claim is processed (the
        // port's stand-in for the walk position). Without this, the whole bring tract slipped to
        // the NEXT conversation: the claim never existed while the quest was still NotStarted.
        if kind == SignalKind::Talk {
            let position = listeners.iter().position(|id| {
                let node = &self.task_nodes[id.index()];
                matches!(node.kind, TaskKind::Bring { .. })
                    && node.internal() == TaskState::NotCompleted
            });
            if let Some(position) = position {
                let bring = listeners[position];
                let (before, after) = listeners.split_at(position);
                for id in before {
                    self.task_mark_completed(*id);
                }
                let after = after[1..].to_vec();
                if let TaskKind::Bring { item, who } = self.task_nodes[bring.index()].kind.clone() {
                    // The walk is already parked on an earlier, still-unanswered bring; the
                    // original cannot reach this (its modal question blocks every new impulse),
                    // so the port just lets this impulse pass without a second claim.
                    if self.bring_suspended.is_none() {
                        self.bring_claims.push(BringClaim {
                            task: bring,
                            item: item.clone(),
                            who,
                        });
                        self.bring_suspended = Some(SuspendedBring {
                            task: bring,
                            item,
                            remaining: after,
                        });
                        return;
                    }
                }
                for id in after {
                    // ⭐ KDR-104: следующая bring НЕ «пролетает» решённой — она не отвечала
                    // ни на этот импульс, ни на приостановленный; её заявка встанет, когда до
                    // неё дойдёт очередь выдач. Без этого повторный импульс при висящей
                    // заявке сметал следующую живую bring (регресс теста «sweep»).
                    if matches!(self.task_nodes[id.index()].kind, TaskKind::Bring { .. }) {
                        continue;
                    }
                    self.task_mark_completed(id);
                }
                return;
            }
        }
        for id in listeners {
            self.task_mark_completed(id);
        }
    }

    /// ⭐ The give-tract claims: the `bring` handlers the original would have run on a talk
    /// impulse, in walk order. Emitted by [`Registry::task_signal`] (and by
    /// [`Registry::bring_resume_walk`] for the brings that follow a delivered one) and drained by
    /// the owner of the frame — `PolRuntime::talk` — because everything after the claim (the
    /// carried-item scan, the give question, the removal) is the world's half. ≙ the modal
    /// give-tract of `sub_629330` blocking the signal walk; recon
    /// `docs/audit/recon-bring-tract.md` §3.2, §5.
    pub(super) fn take_bring_claims(&mut self) -> Vec<BringClaim> {
        std::mem::take(&mut self.bring_claims)
    }

    /// ⭐ **KDR-104.** По хотя бы одной из заявок отряд НЕСЁТ предмет — значит, этот разговор ещё
    /// заведёт реплику `on pre_success` или вопрос выдачи, и болтовне места нет.
    ///
    /// ≙ гейт болтовни `sub_5D04B0`: `sub_5CF9F0(target)` — «уже говорил в этом событии».
    /// У оригинала говорившего вставляет в множество `QuestServer+152` сам say-акт при
    /// исполнении (`sub_62FCD0` → `sub_5CECF0`, под флагом `+145`), а чистит множество
    /// `sub_473D30` в конце `sub_5D04B0`; прокачка `sub_625B20` исполняет реплику ДО гейта,
    /// поэтому фраза выдачи болтовню подавляет. Порт ставит реплику выдачи позже кадра, так что
    /// подавление — по предсказанию «фраза/вопрос будут»: заявка есть и предмет несем.
    #[must_use]
    pub(super) fn bring_claim_carried(&self, carried: &mut dyn FnMut(&str) -> bool) -> bool {
        self.bring_claims.iter().any(|claim| carried(&claim.item))
    }

    /// ⭐ **KDR-104.** The finder half of the talk walk, at the position the original gives it:
    /// the `BringSignal` subscriber (`sub_629260`) is connected by the task-field constructor
    /// BEFORE the remind condition is built, so for every `bring(item, <who>)` of this recipient
    /// the finder flag is scanned before the remind subscriber can fire.
    ///
    /// `carried` answers the Finder-act flag: money — «сумма <= кошелёк»
    /// (`[ДИЗ sub_628CB0 setle]`), a thing — the seven-slot scan. The flag gates the impulse
    /// (`[ДИЗ 0x6292fb: cmp [ebp+var_F0],0 … jz]`); the impulse's only listener is the quest's
    /// `sub_625B00` (mirror gate: start == Completed && main == NotCompleted), whose `sub_625B20`
    /// body RECORDS the raise counter into `Quest+100` before it looks at the act field
    /// (`[ДИЗ sub_625B20: if (byte[+144]) *(this+100) = dword[+148]]`) — the recording the
    /// remind gate (`sub_625CF0`) then reads. Only the act half is deferred to the delivery
    /// ([`Registry::quest_pre_success`], called by the delivery walk once the talk's own acts
    /// have played — the shape of the original's in-walk pump).
    pub(super) fn note_bring_finder(&mut self, who: &str, carried: &mut dyn FnMut(&str) -> bool) {
        let brings: Vec<(TaskNodeId, String)> = self
            .task_nodes
            .iter()
            .enumerate()
            .filter_map(|(index, node)| match &node.kind {
                TaskKind::Bring {
                    item,
                    who: want_who,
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

    /// The opening gate of `sub_629330`, re-read when the delivery reaches the question:
    /// `if (байт 24 == 0 || dword 16 != 0) return;` — switched-off or already solved.
    #[must_use]
    pub(super) fn bring_claim_alive(&self, task: TaskNodeId) -> bool {
        let node = &self.task_nodes[task.index()];
        node.enabled() && node.internal() == TaskState::NotCompleted
    }

    /// The walk a claim suspended, continued. `delivered` answers the give-question the original
    /// blocks on: `true` ≙ the player pressed «да», so the bring completes AT ITS WALK POSITION
    /// (the tail of `sub_629330` — the body of `0x628340`) before the listeners after it run;
    /// `false` ≙ «нет» или «неспросить» — the handler returns without completing, and the
    /// walk goes on exactly as it does in the original.
    ///
    /// ⭐ **KDR-104:** the walk stops at the NEXT alive bring the same way the original's does —
    /// its handler becomes the new suspension point with its own tail, and the listeners BETWEEN
    /// (в частности `end_task` сданного квеста) завершаются СЕЙЧАС, на позиции обхода, а не
    /// когда-нибудь потом. Без этого `samlee_notebook` (вторая bring после `samlee___0`) стоял
    /// вечно в `TaskDone`: его `end_task : talk(samlee)` не завершался никогда.
    pub(super) fn bring_resume_walk(&mut self, delivered: bool) {
        let Some(suspended) = self.bring_suspended.take() else {
            return;
        };
        if delivered {
            self.task_mark_completed(suspended.task);
        }
        let mut remaining = suspended.remaining.into_iter();
        while let Some(id) = remaining.next() {
            let node = &self.task_nodes[id.index()];
            let alive = node.enabled() && node.internal() == TaskState::NotCompleted;
            if let TaskKind::Bring { item, who } = self.task_nodes[id.index()].kind.clone() {
                if alive {
                    // Новая точка остановки обхода: вопрос встанет по этой заявке, а хвост
                    // после неё продолжится её ответом.
                    self.bring_claims.push(BringClaim {
                        task: id,
                        item: item.clone(),
                        who,
                    });
                    self.bring_suspended = Some(SuspendedBring {
                        task: id,
                        item,
                        remaining: remaining.collect(),
                    });
                    return;
                }
            }
            self.task_mark_completed(id);
        }
    }

    /// ⭐ Seam: `bring(item, who)` was delivered. Called from [`super::runtime`]'s delivery walk
    /// once the player answered «да» to `qqs_want_give_item` and the item has been taken from the
    /// squad's storages.
    ///
    /// The FOUND half — the `ThingsFinder` impulse `on pre_success` hangs off (`sub_625B00`
    /// subscribes to the sub-object slot 8 returns, not to the task) — is
    /// [`Registry::quest_pre_success`], called with the delivery's own task by the same walk. The
    /// half is task-scoped (each `BringTask` owns its `BringSignal`), so an `(item, who)` wrapper
    /// here would fire it once per matching task on every delivery of the pair.
    pub fn task_bring_taken(&mut self, item: &str, who: &str) {
        let ids = self.bring_tasks(item, who);
        for id in ids {
            self.task_mark_completed(id);
        }
    }

    /// ⭐ Seam: an `eliminate(faction, level)` criterion was met. Nothing calls it yet — the
    /// original answers it from a `TaskDatabase` the port has not reconstructed.
    pub fn task_eliminate_done(&mut self, faction: &str, level: &str) {
        let ids: Vec<TaskNodeId> = self
            .task_nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| match &node.kind {
                TaskKind::Eliminate {
                    faction: want_faction,
                    level: want_level,
                } => {
                    want_faction.eq_ignore_ascii_case(faction)
                        && want_level.eq_ignore_ascii_case(level)
                }
                _ => false,
            })
            .map(|(index, _)| TaskNodeId(index as u32))
            .collect();
        for id in ids {
            self.task_mark_completed(id);
        }
    }

    fn bring_tasks(&self, item: &str, who: &str) -> Vec<TaskNodeId> {
        self.task_nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| match &node.kind {
                TaskKind::Bring {
                    item: want_item,
                    who: want_who,
                } => want_item.eq_ignore_ascii_case(item) && want_who.eq_ignore_ascii_case(who),
                _ => false,
            })
            .map(|(index, _)| TaskNodeId(index as u32))
            .collect()
    }
}

/// Which class one parsed task verb builds.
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
        TaskVerbKind::Talk => TaskKind::Talk { who: first },
        // ⚠️ The two verbs build the same class in the original and are split here because their
        // ARGUMENTS are measurably different things: `dead(X)` names a body 49 times out of 49,
        // `kill(X)` names a faction in its single live use. See [`TaskKind::KillFaction`].
        TaskVerbKind::Dead => TaskKind::Dead { who: first },
        TaskVerbKind::Kill => TaskKind::KillFaction { faction: first },
        TaskVerbKind::Bring => TaskKind::Bring {
            item: first,
            who: second,
        },
        TaskVerbKind::Eliminate => TaskKind::Eliminate {
            faction: first,
            level: second,
        },
        TaskVerbKind::Stub => TaskKind::Stub,
        // See [`TaskKind::Unmapped`]: zero live occurrences, and no class in the image to fold them
        // into without guessing.
        TaskVerbKind::Talk2 | TaskVerbKind::Bring2 | TaskVerbKind::Alive => {
            TaskKind::Unmapped { verb: verb.kind }
        }
    }
}

/// ⭐ N5. One give-tract claim: the `bring` task the talk walk stopped on, plus the item and the
/// receiver its `sub_629330` handler would act on. See
/// [`Registry::take_bring_claims`](Registry::take_bring_claims).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct BringClaim {
    /// The task object whose handler claimed the walk — the one the delivery completes.
    pub task: TaskNodeId,
    /// The first argument of `bring(item, who)`.
    pub item: String,
    /// The second argument: the receiver the talk impulse was about.
    pub who: String,
}

/// ⭐ N5. The walk a claim suspended: the listeners the original's notify walk would only reach
/// once the give-question had been answered. See [`Registry::bring_resume_walk`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SuspendedBring {
    /// The task whose handler has the walk.
    pub task: TaskNodeId,
    /// The first argument of `bring(item, who)`.
    pub item: String,
    /// The listeners after the claim, in walk order.
    pub remaining: Vec<TaskNodeId>,
}

/// A map from signal to the tasks listening for it — the port's stand-in for the `Signal` object
/// each task holds a pointer to.
pub(super) type TaskSignalLeaves = BTreeMap<SignalKind, Vec<TaskNodeId>>;
