//! `PoL::Condition` and its subclasses: the nodes of the subscription graph.
//!
//! Recon: `docs/audit/recon-script-02-triggers.md` §2.2, §2.4, §2.6.
//!
//! # The one decision this module exists to enforce: there is no tick
//!
//! `PoL::Trigger` has 8 v-table slots, `PoL::Condition` 10, `PoL::Counter` 13, and **not one of
//! them is an Update / Tick / Step**. A frame has nothing to call. Instead every node subscribes to
//! its inputs' notification lists in its own constructor, and a change is PUSHED upward: a leaf
//! moves, its parents recompute, the trigger at the top fires — all inside the call that moved the
//! leaf.
//!
//! ⛔ Rewriting this as "walk all triggers once a frame and re-derive the condition" is not an
//! optimisation, it is a different language. A signal is an impulse that goes up and back down
//! inside one call ([`super::signal`]); a poll would miss every one of them.
//!
//! # Three booleans, not one
//!
//! ```text
//! +16  initial          value Init returns to
//! +17  internal_state   the raw computed value -- ALWAYS updated
//! +18  state            the published value -- updated only while enabled
//! +19  enabled
//! ```
//!
//! Parents read a child's `internal_state`, not its published `state` (`0x62BA50` reads `+17`),
//! while `Trigger` and the counter gates read the published `state` (`+18`). Folding the two into
//! one field silently disables `enable_counter` / `disable_counter` and changes what a save load
//! republishes. The port keeps all three.

use super::counter::CounterId;
use super::registry::{QuestId, Registry, TriggerId};
use super::signal::SignalSpec;
use super::task::{TaskNodeId, TaskState};
use crate::logic::pol::ast::{RelOp, TaskExpr};

/// Where the port keeps a condition node — an index into [`Registry`]'s condition arena. See
/// [`super::counter::CounterId`] for why the original's packed persistent id is not kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CondId(pub(super) u32);

impl CondId {
    /// The arena index.
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Who gets told when a condition publishes a new state. ≙ one node of the `+12` intrusive list.
///
/// The original stores a `boost::function<void(bool)>` per subscriber; the port stores the
/// subscriber's identity instead, because every subscriber the engine ever installs is either
/// another condition or a trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subscriber {
    /// A parent condition — `AndCondition` / `OrCondition` / a named-condition alias.
    Cond(CondId),
    /// A trigger. ≙ the subscription `Trigger`'s constructor installs on its condition.
    Trigger(TriggerId),
    /// A quest's `depends_on`. ≙ `Quest::setEnabled`, `sub_625A50`, which the quest's constructor
    /// hangs off the condition at `Quest+40`.
    QuestEnabled(QuestId),
    /// A quest's `remind`. ≙ `sub_625CD0` on the condition at `Quest+36`.
    QuestRemind(QuestId),
}

/// Which quest predicate. All five are answered by
/// [`Registry::quest_predicate`](super::quest), which holds the formulas and their proof.
///
/// ⚠️ `passed` ≠ `completed`: `completed` is strictly the `Completed` state, `passed` is "finished
/// with any outcome". 52 shipped conditions depend on the difference, which is why the two are
/// separate variants. And `passed` is not the STATE `Passed` either.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QuestPred {
    /// `completed(<quest>)` — token 73.
    Completed,
    /// `failed(<quest>)` — token 74.
    Failed,
    /// `started(<quest>)` — token 75.
    Started,
    /// `passed(<quest>)` — token 76.
    Passed,
    /// `not_started(<quest>)` — token 77.
    NotStarted,
}

/// Which task predicate. `completed`/`notcompleted`/`failed` над ВЫРАЖЕНИЕМ задачи —
/// объект задачи строит само условие (⭐ TD-Q05a, `62D5D0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TaskPred {
    /// `completed(<task>)` — token 89.
    Completed,
    /// `failed(<task>)` — token 90.
    Failed,
    /// `notcompleted(<task>)` — token 91.
    NotCompleted,
}

/// What a condition node computes.
///
/// One variant per class the condition dispatcher `sub_5DA780` builds, plus [`Self::Const`], which
/// has no original counterpart and is explained at its own doc.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CondKind {
    /// `a & b` — ≙ `PoL::AndCondition`, type 8, callback `0x62BA50`.
    ///
    /// No memory of the past whatsoever: the callback re-reads both children's current
    /// `internal_state`. "Both happened at some point" was refuted by reading the callback.
    And { left: CondId, right: CondId },
    /// `a | b` — ≙ `PoL::OrCondition`, type 13, callback `0x62B750`.
    Or { left: CondId, right: CondId },
    /// `nturns >= 5` — ≙ `PoL::CompareCondition`, type 9, `0x62F510`.
    ///
    /// Both sides are counters, always: a literal is wrapped in a constant counter, because both
    /// operands are read through the `Counter` v-table (slot 10). The comparison is SIGNED
    /// (`setg`/`setl`/`setge`/`setle` in the disassembly, not `seta`/`setb`).
    Compare {
        op: RelOp,
        left: CounterId,
        right: CounterId,
    },
    /// `context(<level>[, <phase>])` — ≙ `PoL::ContextCondition`, type 10.
    ///
    /// The second argument is the PHASE, not an episode and not an entrance number (spec §2.7); the
    /// original stores it as an `int` and tests it against `-1` to mean "omitted".
    Context { level: String, phase: Option<i32> },
    /// `episode(N)` — ≙ `PoL::EpisodeCondition`. Zero shipped occurrences.
    Episode { number: i32 },
    /// `hero(X)` / `nohero(X)` — ≙ `PoL::HeroCondition`, one class with an inversion flag.
    ///
    /// ⭐ W6-1 (разведка закрыла UNRESOLVED-5): оба ключевых слова строят один класс — правило
    /// `sub_5E31A0` (токен 85) → фабрика `sub_620BE0` и правило `sub_5E5BF0` (токен 86) → фабрика
    /// `sub_620F60` зовут ctor `sub_62D110(имя, флаг)` с флагом `+32`: 1 = `hero`, 0 = `nohero`;
    /// начальное значение задаёт ctor базы `sub_62F650` как `флаг == 0` — `hero` рождается
    /// false, `nohero` true. Класс подписан на шину TaskDatabase ТРИЖДЫ с ключом X
    /// (`sub_5CED20(bus, …, имя, kind)` в `sub_62D110`):
    ///
    /// * **kind 9 и kind 8** — «состав отряда изменился» (эмиттер `sub_556470`, наблюдатель
    ///   `SSceneMgrImp`, case 3: байт payload+4 выбирает kind 8 «покинул» / kind 9 «вступил»;
    ///   ключ эмиссии — sys_name бойца, dword-запись — его entity-id). Обработчик
    ///   `sub_62D510` НЕ доверяет событию: резолвит сущность X по entity-id из записи
    ///   (`sub_5C6A30` = таблица сущностей уровня) и перечитывает её сторону —
    ///   `sub_516670(e) == 4`. То есть истина условия — «тело X сейчас на стороне игрока
    ///   (код 4)», живое состояние, а не список имён.
    /// * **kind 1 = `on_dead(X)`** — обработчик `sub_62D4E0` кладёт `result = (флаг == 0)`
    ///   БЕЗ перечитывания мира: смерть X роняет `hero(X)` и поднимает `nohero(X)` всегда,
    ///   кем бы X ни был убит. Порт делает то же в [`Registry::set_alive`].
    ///
    /// Зеркало `heroes` порта кормят вступление/уход (`enter_level` из состава отряда, акты
    /// `add_hero`/`remove_hero`/`force_add_hero`) — события, которыми у оригинала ходят kind 8/9.
    Hero { name: String, negated: bool },
    /// `alive(X)` / `dead(X)` — ≙ `PoL::AliveCondition`, type 7, one class with an inversion flag.
    ///
    /// The original mirrors the entity's aliveness into its own byte and updates it by
    /// subscription; it never polls the entity. So does the port: [`Registry::set_alive`].
    Alive { name: String, negated: bool },
    /// One of the six `on_*` signals. Never re-derived — only ever driven by [`Registry::signal`],
    /// and only ever for the length of one impulse.
    Signal(SignalSpec),
    /// `completed`/`failed`/`started`/`passed`/`not_started` on a quest. ≙ `PoL::QuestCondition`,
    /// v-table `0x69A524`, evaluated by `sub_62DFA0`; the node is re-derived whenever the quest it
    /// names publishes a new state, and a quest nobody declared reads as `not_started` and nothing
    /// else.
    Quest { pred: QuestPred, quest: String },
    /// `completed`/`failed`/`notcompleted` on a task expression. ≙ `PoL::TaskCondition`:
    /// `62D5D0` строит и держит НАСТОЯЩИЙ объект задачи (той же фабрикой, что `task :` поля
    /// квестов), подписывается на смену его состояния и сравнивает published-state с кодом
    /// предиката; callback `62D840` повторяет сравнение при каждой публикации задачи.
    /// ⭐ TD-Q05a: `node` — построенный объект (`None` = пустое выражение: нет объекта —
    /// нет завершения, `notcompleted` читается истинным). До этого условие было вечным
    /// `None`/false и блокировало финал (`we_wiiiiin`), вербовку Тони и транспорт.
    Task {
        pred: TaskPred,
        task: TaskExpr,
        node: Option<TaskNodeId>,
    },
    /// A bare name in condition position — `REF_COND`, token 84: this node's truth is the named
    /// condition's truth. Zero shipped occurrences (no shipped file declares a `condition`).
    Ref { target: Option<CondId> },
    /// A constant. **No original counterpart** — the port uses it for exactly two things:
    ///
    /// * the closed gate of `counter disabled X` (zero shipped occurrences), and
    /// * a name that resolved to nothing, which is recorded in [`Registry::unresolved`] and made
    ///   permanently FALSE.
    ///
    /// The second one is a deliberate divergence. A name the original's table does not hold yields
    /// a NULL smart pointer — `sub_5C97D0` writes `*a1 = 0` when `lower_bound` lands on `end` or on
    /// a different string [ПСК] — and `AndCondition`'s callback reads a null child as TRUE
    /// ([ПСК 0x62BA50]: `if (left == 0 || left->internal_state != 0)`). Reproducing that would make
    /// a typo silently SATISFY a trigger. The port makes it false and writes it down instead.
    Const(bool),
}

/// One condition node. ≙ `PoL::Condition`, constructor `0x62F650`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CondNode {
    pub kind: CondKind,
    /// `+16`.
    pub initial: bool,
    /// `+17` — the raw computed value, always maintained.
    pub internal: bool,
    /// `+18` — the published value, which parents' triggers and counter gates read.
    pub state: bool,
    /// `+19` — the constructor sets it to 1.
    pub enabled: bool,
    /// `+12`, the notification list, in subscription order.
    pub(super) subscribers: Vec<Subscriber>,
}

impl CondNode {
    pub(super) fn new(kind: CondKind) -> Self {
        Self {
            kind,
            initial: false,
            internal: false,
            state: false,
            enabled: true,
            subscribers: Vec::new(),
        }
    }
}

/// The six comparison operators, signed. ≙ the jump table at `0x62F5B4`.
///
/// ⚠️ `=` in a condition is `==`, not an assignment: token `EQUAL_COND` (80) maps to opcode 4,
/// which is `sete`.
#[must_use]
pub fn compare(op: RelOp, left: i32, right: i32) -> bool {
    match op {
        RelOp::Greater => left > right,
        RelOp::Less => left < right,
        RelOp::GreaterEqual => left >= right,
        RelOp::LessEqual => left <= right,
        RelOp::Equal => left == right,
        RelOp::NotEqual => left != right,
    }
}

impl Registry {
    /// The node itself, for callers that need to look at its kind.
    #[must_use]
    pub fn condition(&self, id: CondId) -> &CondNode {
        &self.conditions[id.index()]
    }

    /// The PUBLISHED value — what a trigger and a counter gate see. ≙ `+18`.
    #[must_use]
    pub fn cond_state(&self, id: CondId) -> bool {
        self.conditions[id.index()].state
    }

    /// The RAW value — what a parent `And`/`Or` reads. ≙ `+17`.
    #[must_use]
    pub fn cond_internal(&self, id: CondId) -> bool {
        self.conditions[id.index()].internal
    }

    /// Work out what this node's value should be right now.
    ///
    /// `None` means "the node's value is not derivable here": a signal, whose value is only ever
    /// driven by an impulse. Task predicates ARE derivable (⭐ TD-Q05a): they read the published
    /// state of the task object the condition owns. Both cases leave the node exactly where it
    /// was — never silently false.
    #[must_use]
    fn cond_derive(&self, id: CondId) -> Option<bool> {
        match &self.conditions[id.index()].kind {
            CondKind::And { left, right } => {
                Some(self.cond_internal(*left) && self.cond_internal(*right))
            }
            CondKind::Or { left, right } => {
                Some(self.cond_internal(*left) || self.cond_internal(*right))
            }
            CondKind::Compare { op, left, right } => Some(compare(
                *op,
                self.counter_value(*left),
                self.counter_value(*right),
            )),
            CondKind::Context { level, phase } => Some(
                self.level().eq_ignore_ascii_case(level)
                    && phase.is_none_or(|wanted| wanted == self.phase()),
            ),
            CondKind::Episode { number } => Some(self.episode() == *number),
            CondKind::Hero { name, negated } => Some(self.is_hero(name) != *negated),
            CondKind::Alive { name, negated } => Some(self.is_alive(name) != *negated),
            CondKind::Ref { target } => Some(target.is_some_and(|id| self.cond_internal(id))),
            CondKind::Const(value) => Some(*value),
            CondKind::Quest { pred, quest } => Some(self.quest_predicate(*pred, quest)),
            // ⭐ TD-Q05a ≙ `62D5D0`: сравнение PUBLISHED-состояния (_enabled гейтит
            // публикацию — забанкованный при выключенной задаче факт виден условию только
            // после включения, как у оригинала).
            CondKind::Task { pred, node, .. } => Some(match pred {
                TaskPred::Completed => node
                    .is_some_and(|task| self.task_node(task).published() == TaskState::Completed),
                TaskPred::NotCompleted => !node
                    .is_some_and(|task| self.task_node(task).published() == TaskState::Completed),
                TaskPred::Failed => {
                    node.is_some_and(|task| self.task_node(task).published() == TaskState::Failed)
                }
            }),
            CondKind::Signal(_) => None,
        }
    }

    /// Re-derive one node and publish the result if it moved. ≙ the `onChildChanged` callbacks
    /// `0x62BA50` (and), `0x62B750` (or), `0x62F4F0` (compare).
    pub fn cond_recompute(&mut self, id: CondId) {
        if let Some(value) = self.cond_derive(id) {
            self.cond_set_internal(id, value);
        }
    }

    /// Write `internal`, and — only while enabled — publish it and notify. ≙ the tail every
    /// callback shares.
    pub(super) fn cond_set_internal(&mut self, id: CondId, value: bool) {
        {
            let node = &mut self.conditions[id.index()];
            if node.internal == value {
                return;
            }
            node.internal = value;
            if !node.enabled {
                return;
            }
            node.state = value;
        }
        self.notify_cond(id, value);
    }

    /// Up and straight back down, both halves notified. ≙ the signal handler body at `0x62E2A0`.
    ///
    /// A trigger woken by the rising edge has queued its act before the falling edge is sent.
    pub(super) fn cond_pulse(&mut self, id: CondId) {
        self.cond_set_internal(id, true);
        self.cond_set_internal(id, false);
    }

    /// Enable or disable publication. ≙ v-table hooks 8 and 9.
    ///
    /// ⚠️ Reconstruction: the recon round listed the two hooks but did not read their bodies. What
    /// is measured is the shape they serve — `internal` is computed unconditionally while `state`
    /// only follows it while enabled — and that re-enabling has to republish, because
    /// `Condition::Load` (`0x62F730`) explicitly notifies when the loaded `enabled` differs.
    pub fn cond_set_enabled(&mut self, id: CondId, enabled: bool) {
        let value = {
            let node = &mut self.conditions[id.index()];
            if node.enabled == enabled {
                return;
            }
            node.enabled = enabled;
            if !enabled || node.state == node.internal {
                return;
            }
            node.state = node.internal;
            node.internal
        };
        self.notify_cond(id, value);
    }

    /// Walk the notification list. ≙ `0x6295B0`.
    ///
    /// Subscription order is preservation-worthy: the original walks an intrusive list built by
    /// push-back, so subscribers run in the order they were constructed, which is the order the
    /// `.act` files were parsed in. A different order here is a different order of fired acts on
    /// one event.
    fn notify_cond(&mut self, id: CondId, value: bool) {
        let subscribers = self.conditions[id.index()].subscribers.clone();
        for subscriber in subscribers {
            match subscriber {
                Subscriber::Cond(parent) => self.cond_recompute(parent),
                Subscriber::Trigger(trigger) => self.trigger_notify(trigger, value),
                Subscriber::QuestEnabled(quest) => self.quest_set_enabled(quest, value),
                Subscriber::QuestRemind(quest) => self.quest_on_remind(quest, value),
            }
        }
    }

    /// Compute every condition once, quietly, children before parents. ≙ the constructor-time
    /// `Init` pass, which for `CompareCondition` is `0x62F500` → `0x62F510(this, 0)` — the zero
    /// being "do not notify".
    ///
    /// Creation order guarantees the child-before-parent order: a parent cannot be built before the
    /// children whose ids it stores.
    pub(super) fn cond_init_all(&mut self) {
        for index in 0..self.conditions.len() {
            let id = CondId(index as u32);
            if let Some(value) = self.cond_derive(id) {
                let node = &mut self.conditions[index];
                node.internal = value;
                if node.enabled {
                    node.state = value;
                }
            }
        }
    }

    // -- the world's side of the leaves -------------------------------------

    /// Enter a level, or change its phase. Recomputes every `context(...)` node WITH notification,
    /// which is how `strigger start_game = context(h_house,0) & hero(player) : ...` is meant to go
    /// off — not from a frame, but from the level change itself.
    pub fn set_context(&mut self, level: &str, phase: i32) {
        self.store_context(&level.to_ascii_lowercase(), phase);
        let nodes = self.context_leaves().to_vec();
        for id in nodes {
            self.cond_recompute(id);
        }
    }

    /// Change the episode. ⚠️ In the original a new episode ZEROES the phase (spec §2.7); doing
    /// that is the campaign layer's job (task C3), not this one's, so this only moves the episode.
    pub fn set_episode(&mut self, episode: i32) {
        self.store_episode(episode);
        let nodes = self.episode_leaves().to_vec();
        for id in nodes {
            self.cond_recompute(id);
        }
    }

    /// Add or remove a character from what `hero(X)` tests.
    ///
    /// The key is normalised once, inside [`Registry::store_hero`]. Normalising it here as well —
    /// which is what this did until 2026-08-18 — hid the fact that the store itself did not, and
    /// any other caller of the store wrote a key `hero(X)` could never find.
    pub fn set_hero(&mut self, name: &str, present: bool) {
        self.store_hero(name, present);
        let nodes = self.hero_leaves().to_vec();
        for id in nodes {
            self.cond_recompute(id);
        }
    }

    /// Mirror an entity's aliveness into `alive(X)` / `dead(X)`.
    ///
    /// Everyone is alive until told otherwise: nothing in a script can name an entity that never
    /// existed, and `dead(stream)` has to be false at the start of the game.
    ///
    /// ⭐ W6-1: смерть ОДНОВРЕМЕННО роняет `hero(X)`. У оригинала `PoL::HeroCondition` подписан
    /// на ту же эмиссию kind 1, что и зеркало живости, — третьей подпиской своего ctor'а
    /// `sub_62D110` (ключ = имя X), а его обработчик `sub_62D4E0` кладёт `hero := false` /
    /// `nohero := true` без перечитывания мира. Поэтому рон героя живёт здесь, в той же записи
    /// зеркала, куда пишет живость. Живой потребитель — `_rejoining.act`:
    /// `trigger team_X_out = nohero(X) & X_in_team > 0 : inc(X_angry)` обязан сработать и на
    /// гибель X, а не только на акт `remove_hero`. Возвращение к жизни героя НЕ поднимает:
    /// у оригинала `hero` поднимается только событием состава (kind 9) с перечитыванием
    /// стороны — в порту это `enter_level`/`apply_hero_verb`.
    pub fn set_alive(&mut self, name: &str, alive: bool) {
        self.store_alive(name, alive);
        let nodes = self.alive_leaves().to_vec();
        for id in nodes {
            self.cond_recompute(id);
        }
        if !alive {
            // ≙ подписка `sub_62D110` на kind 1 и обработчик `sub_62D4E0`.
            self.set_hero(name, false);
        }
    }
}
