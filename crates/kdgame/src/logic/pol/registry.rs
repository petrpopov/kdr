//! The object registry: one namespace for the whole campaign, and name resolution as a phase of
//! its own.
//!
//! ≙ the quest server singleton `dword_711328` (accessor `sub_5CA090`), which holds every
//! persistent `PoL::` object in a vector indexed by `id & 0xFFFFFF`, plus the name table that
//! produces those ids by hashing the name (`sub_6237B0` → `sub_5CAB90`). Recon:
//! `docs/audit/recon-script-02-triggers.md` §2.0, §2.8, §2.9.
//!
//! # Why name resolution is a separate phase
//!
//! Because a forward reference is NORMAL in the shipped data, not an edge case. The original
//! derives an object's id from the HASH of its name, so a reference can hand out the id of an
//! object that does not exist yet and the object drops into that same slot later. `strigger
//! bartolomiu_2_pass` refers to a quest declared below it; `__sys.act` refers to acts declared in
//! other files entirely.
//!
//! The port therefore walks the campaign twice: pass one gives every declared name a slot, pass two
//! builds the bodies and resolves every reference against the now-complete name table. There is one
//! namespace for all files, and the files are visited in sorted order, because the original
//! enumerates `scripts/acts/` and `std::sort`s the list before parsing any of it.
//!
//! # A broken reference is not fatal
//!
//! A name that resolves to nothing is recorded in [`Registry::unresolved`] and the reference is
//! made permanently false — the same shape the parser uses for a malformed declaration
//! ([`crate::logic::pol::ast::Script::skipped`]). Losing the campaign because one identifier is
//! misspelled is worse than running it with one dead trigger.
//!
//! # What is deliberately NOT here
//!
//! * **The quest state machine** — session B. Quests get a slot and keep their parsed body verbatim.
//! * **Act execution and the scheduler** — task A4. An act body is stored as its syntax tree and
//!   handed to whoever runs it; a fired trigger only queues [`FiredAct`].
//! * **Saving** — the original serialises `Trigger.fired` and `Counter.value`; the port has no save
//!   files, and the plan lists reproducing that now as exactly the 2026-08-08 audit defect.

use std::collections::{BTreeMap, BTreeSet};

use super::cond::{CondId, CondKind, CondNode, QuestPred, Subscriber, TaskPred};
use super::counter::{CounterId, CounterNode, COUNTER_INITIAL_DEFAULT};
use super::signal::{SignalKind, SignalSpec};
use crate::logic::pol::ast::{
    ActExpr, Arg, CondExpr, CondVerb, CondVerbKind, CounterDef, Decl, DeclKind, Operand, QuestDef,
    Script, TaskExpr, TriggerDef,
};

/// Index of a trigger in the [`Registry`] arena. ≙ persistent type 22.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TriggerId(pub(super) u32);

/// Index of an act body — a named `NAME = <act>;` or the right-hand side of a trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActId(pub(super) u32);

/// Index of a quest. A slot and a parsed body; the machine that drives it is session B.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QuestId(pub(super) u32);

/// Index of a top-level named task. Zero shipped occurrences at top level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskId(pub(super) u32);

impl TriggerId {
    /// The arena index.
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

impl ActId {
    /// The arena index.
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// One trigger. ≙ `PoL::Trigger`, constructor `0x626250`, callback `0x6265D0`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerNode {
    /// The declared name, as written.
    pub name: String,
    /// `+12` — the condition it watches. `None` only if the declaration was so broken that no
    /// condition could be built, which the parser does not currently produce.
    pub condition: Option<CondId>,
    /// `+16` — the act to run.
    pub act: Option<ActId>,
    /// `+28` — `true` for `strigger`, `false` for `trigger`. The flag reaches the constructor from
    /// the parse rule `sub_5F6730`, which passes 1 for token 95 and 0 for token 94.
    pub single_shot: bool,
    /// `+29` — "has fired". Set on the first rising edge and never cleared except by a full
    /// registry reset. For a `trigger` it is bookkeeping; for a `strigger` it is the whole point.
    pub fired: bool,
}

/// A trigger fired and wants its act run. The queue whoever owns the scheduler drains.
///
/// The act is NOT run here. Running it is the scheduler's job (task A4), and the seam is deliberate:
/// the original starts the act inside the notification chain, so the queue must be drained by the
/// same call stack that emitted the event, not a frame later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiredAct {
    pub trigger: TriggerId,
    /// The trigger's name, so a log line can be written without a second lookup.
    pub name: String,
    pub act: Option<ActId>,
}

/// A stored act body: a named act, or the right-hand side of one trigger.
#[derive(Debug, Clone, PartialEq)]
pub struct ActBody {
    /// The declared name, lower-cased. `None` for a trigger's inline body.
    pub name: Option<String>,
    /// Who this body belongs to — the act's own name, or the name of the trigger it hangs off.
    /// Only ever used for logging and for the record a broken reference leaves behind.
    pub owner: String,
    /// Which file it came from.
    pub file: String,
    pub body: ActExpr,
}

/// A quest slot. Session B fills in the state machine; this keeps the parsed declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct QuestSlot {
    pub name: String,
    pub file: String,
    pub def: QuestDef,
}

/// A top-level named task slot. Session B gives it behaviour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskSlot {
    pub name: String,
    pub file: String,
    pub task: TaskExpr,
}

/// What kind of name failed to resolve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RefKind {
    /// A counter named on one side of a comparison.
    Counter,
    /// A bare name in condition position (`REF_COND`).
    Condition,
    /// A named act used inside an act body (`REF_ACT`).
    Act,
    /// A quest named by `passed(...)` and friends.
    Quest,
    /// A task named inside a task expression (`REF_TASK`).
    Task,
}

/// One reference that pointed at nothing, kept so the port can log what it lost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnresolvedRef {
    /// The file holding the reference.
    pub file: String,
    /// The declaration holding it.
    pub owner: String,
    /// The name that resolved to nothing, as written.
    pub name: String,
    pub kind: RefKind,
}

/// Two declarations of one name.
///
/// The later declaration wins the NAME — the original's id is the hash of the name, so the second
/// object takes over the registry slot — but BOTH objects go on living and working, because each is
/// wired to its own condition. Shipped data does this exactly once, and across two files:
/// `strigger kill_lil` in `__sys.act` and again in `_trade_co.act`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateName {
    pub file: String,
    pub name: String,
    pub kind: DeclKind,
}

/// Everything the campaign's `.act` files declare, plus the graph they form.
///
/// Build one with [`RegistryBuilder`]; there is no way to add a file afterwards, because resolution
/// is a phase and a phase that has already run cannot see a file that arrives later.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Registry {
    pub(super) conditions: Vec<CondNode>,
    pub(super) counters: Vec<CounterNode>,
    triggers: Vec<TriggerNode>,
    acts: Vec<ActBody>,
    quests: Vec<QuestSlot>,
    tasks: Vec<TaskSlot>,

    counter_names: BTreeMap<String, CounterId>,
    condition_names: BTreeMap<String, CondId>,
    trigger_names: BTreeMap<String, TriggerId>,
    act_names: BTreeMap<String, ActId>,
    quest_names: BTreeMap<String, QuestId>,
    task_names: BTreeMap<String, TaskId>,

    signal_leaves: BTreeMap<SignalKind, Vec<CondId>>,
    context_leaves: Vec<CondId>,
    episode_leaves: Vec<CondId>,
    hero_leaves: Vec<CondId>,
    alive_leaves: Vec<CondId>,

    level: String,
    phase: i32,
    episode: i32,
    heroes: BTreeSet<String>,
    corpses: BTreeSet<String>,

    files: Vec<String>,
    unresolved: Vec<UnresolvedRef>,
    duplicates: Vec<DuplicateName>,
    pending: Vec<FiredAct>,
}

/// Where a reference is being built, for the record a failure leaves behind.
struct Where {
    file: String,
    owner: String,
}

/// The object pass one made for one declaration, handed to pass two.
///
/// It travels by position rather than by name on purpose: with a name declared twice the name table
/// points at the LAST object, and pass two has to fill in the one it actually made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    Counter(CounterId),
    Condition(CondId),
    Trigger(TriggerId),
    Quest(QuestId),
    Act(ActId),
    Task(TaskId),
}

/// Collects the parsed files and turns them into a [`Registry`].
///
/// ≙ `Shell`'s script load (`sub_5C8420`): enumerate `scripts/acts/`, `std::sort` the list, parse
/// every file into ONE namespace, resolve afterwards. Nothing is re-read per level or on "new
/// game".
#[derive(Debug, Clone, Default)]
pub struct RegistryBuilder {
    files: Vec<(String, Script)>,
}

impl RegistryBuilder {
    /// An empty builder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add one parsed file. Order does not matter: [`Self::build`] sorts by file name.
    pub fn add_file(&mut self, name: impl Into<String>, script: Script) -> &mut Self {
        self.files.push((name.into(), script));
        self
    }

    /// Declare every name, then build every body, then compute the graph once, quietly.
    #[must_use]
    pub fn build(mut self) -> Registry {
        self.files.sort_by(|left, right| left.0.cmp(&right.0));

        let mut registry = Registry {
            files: self.files.iter().map(|(name, _)| name.clone()).collect(),
            ..Registry::default()
        };

        let mut slots = Vec::new();
        for (file, script) in &self.files {
            for decl in &script.decls {
                slots.push(registry.declare(file, decl));
            }
        }
        let mut slots = slots.into_iter();
        for (file, script) in &self.files {
            for decl in &script.decls {
                let slot = slots.next().flatten();
                registry.construct(file, decl, slot);
            }
        }
        registry.resolve_act_refs();
        registry.cond_init_all();
        registry
    }
}

/// The key a name is looked up by. The original lower-cases it (`sub_5C97D0`), so `Husky` and
/// `husky` are one object.
fn key(name: &str) -> String {
    name.to_ascii_lowercase()
}

/// A script integer as a counter value. The language's literals are `i64` in the tree and `i32` in
/// the engine; nothing in shipped data comes close to the edge, and saturating is the reading that
/// cannot silently wrap a big number into a small one.
fn as_value(value: i64) -> i32 {
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

impl Registry {
    // -- what the rest of the port reads ------------------------------------

    /// The files that went into this registry, in the order they were visited.
    #[must_use]
    pub fn files(&self) -> &[String] {
        &self.files
    }

    /// Every reference that pointed at nothing.
    #[must_use]
    pub fn unresolved(&self) -> &[UnresolvedRef] {
        &self.unresolved
    }

    /// Every name declared twice. The later declaration owns the slot.
    #[must_use]
    pub fn duplicates(&self) -> &[DuplicateName] {
        &self.duplicates
    }

    /// How many triggers the campaign declares.
    #[must_use]
    pub fn trigger_count(&self) -> usize {
        self.triggers.len()
    }

    /// How many counters, the anonymous constants of comparisons included.
    #[must_use]
    pub fn counter_count(&self) -> usize {
        self.counters.len()
    }

    /// How many condition nodes the graph holds.
    #[must_use]
    pub fn condition_count(&self) -> usize {
        self.conditions.len()
    }

    /// How many quests are declared.
    #[must_use]
    pub fn quest_count(&self) -> usize {
        self.quests.len()
    }

    /// A counter by name, case-insensitively.
    #[must_use]
    pub fn counter_by_name(&self, name: &str) -> Option<CounterId> {
        self.counter_names.get(&key(name)).copied()
    }

    /// A trigger by name, case-insensitively.
    #[must_use]
    pub fn trigger_by_name(&self, name: &str) -> Option<TriggerId> {
        self.trigger_names.get(&key(name)).copied()
    }

    /// A named act by name — the lookup `REF_ACT` needs at run time.
    #[must_use]
    pub fn act_by_name(&self, name: &str) -> Option<ActId> {
        self.act_names.get(&key(name)).copied()
    }

    /// A quest by name.
    #[must_use]
    pub fn quest_by_name(&self, name: &str) -> Option<QuestId> {
        self.quest_names.get(&key(name)).copied()
    }

    /// One trigger.
    #[must_use]
    pub fn trigger(&self, id: TriggerId) -> &TriggerNode {
        &self.triggers[id.index()]
    }

    /// One act body.
    #[must_use]
    pub fn act(&self, id: ActId) -> &ActBody {
        &self.acts[id.index()]
    }

    /// Every quest slot, for session B.
    #[must_use]
    pub fn quests(&self) -> &[QuestSlot] {
        &self.quests
    }

    /// Every top-level named task, for session B.
    #[must_use]
    pub fn tasks(&self) -> &[TaskSlot] {
        &self.tasks
    }

    /// The acts of triggers that fired and have not been collected yet.
    #[must_use]
    pub fn fired(&self) -> &[FiredAct] {
        &self.pending
    }

    /// Take the acts of triggers that fired since the last call.
    ///
    /// The scheduler drains this inside the same call that emitted the event; nothing here is meant
    /// to survive to the next frame.
    pub fn take_fired(&mut self) -> Vec<FiredAct> {
        std::mem::take(&mut self.pending)
    }

    // -- world state, read by the leaves ------------------------------------

    /// The level `context(...)` is currently comparing itself against, lower-cased.
    #[must_use]
    pub fn level(&self) -> &str {
        &self.level
    }

    /// The phase — the SECOND argument of `context(level, phase)`.
    #[must_use]
    pub fn phase(&self) -> i32 {
        self.phase
    }

    /// The episode `episode(N)` compares itself against.
    #[must_use]
    pub fn episode(&self) -> i32 {
        self.episode
    }

    /// Is this character one of `hero(X)`'s?
    #[must_use]
    pub fn is_hero(&self, name: &str) -> bool {
        self.heroes.contains(&key(name))
    }

    /// Is this character alive? Unknown means alive.
    #[must_use]
    pub fn is_alive(&self, name: &str) -> bool {
        !self.corpses.contains(&key(name))
    }

    pub(super) fn store_context(&mut self, level: &str, phase: i32) {
        self.level = level.to_owned();
        self.phase = phase;
    }

    pub(super) fn store_episode(&mut self, episode: i32) {
        self.episode = episode;
    }

    pub(super) fn store_hero(&mut self, name: &str, present: bool) {
        if present {
            self.heroes.insert(name.to_owned());
        } else {
            self.heroes.remove(name);
        }
    }

    pub(super) fn store_alive(&mut self, name: &str, alive: bool) {
        if alive {
            self.corpses.remove(name);
        } else {
            self.corpses.insert(name.to_owned());
        }
    }

    pub(super) fn context_leaves(&self) -> &[CondId] {
        &self.context_leaves
    }

    pub(super) fn episode_leaves(&self) -> &[CondId] {
        &self.episode_leaves
    }

    pub(super) fn hero_leaves(&self) -> &[CondId] {
        &self.hero_leaves
    }

    pub(super) fn alive_leaves(&self) -> &[CondId] {
        &self.alive_leaves
    }

    pub(super) fn signal_leaves(&self, kind: SignalKind) -> &[CondId] {
        self.signal_leaves.get(&kind).map_or(&[], Vec::as_slice)
    }

    // -- the trigger callback ----------------------------------------------

    /// The condition under this trigger published a new state. ≙ `0x6265D0`.
    ///
    /// Three lines in the original and all three matter:
    ///
    /// * the callback runs only on a CHANGE, so `value == true` is a RISING edge — nothing happens
    ///   when the condition falls back;
    /// * a `trigger` fires on every rising edge, forever;
    /// * a `strigger` fires while its "has fired" flag is clear, i.e. exactly once.
    pub(super) fn trigger_notify(&mut self, id: TriggerId, value: bool) {
        if !value {
            return;
        }
        let node = &mut self.triggers[id.index()];
        if node.fired && node.single_shot {
            return;
        }
        node.fired = true;
        let fired = FiredAct {
            trigger: id,
            name: node.name.clone(),
            act: node.act,
        };
        self.pending.push(fired);
    }

    // -- pass one: give every declaration a slot ----------------------------

    /// Give one declaration its object and put its name in the table.
    ///
    /// ⚠️ One object per DECLARATION, not per name. A name declared twice really does produce two
    /// objects in the original — the id is the hash of the name, so the second constructor's object
    /// takes over the name's slot, but the first one is still alive and still subscribed to its own
    /// condition, and it still fires. Shipped data does this once, across two files:
    /// `strigger kill_lil` is declared in `__sys.act` and again in `_trade_co.act`, with different
    /// conditions and different acts, and killing `lil` has to run both.
    ///
    /// Collapsing the two into one slot — the obvious reading of "a registry" — would have silently
    /// dropped one of them, which is why [`Registry::duplicates`] records every collision.
    fn declare(&mut self, file: &str, decl: &Decl) -> Option<Slot> {
        let raw = decl.name()?;
        let name = key(raw);
        let slot = match decl {
            Decl::Counter(def) => {
                let initial = def.initial.map_or(COUNTER_INITIAL_DEFAULT, as_value);
                let id = CounterId(self.counters.len() as u32);
                self.counters
                    .push(CounterNode::declared(name.clone(), initial));
                let displaced = self.counter_names.insert(name, id);
                self.note_if_duplicate(displaced, file, raw, decl.kind());
                Slot::Counter(id)
            }
            Decl::Condition(_) => {
                // An alias node, so that a reference made before the body is built still has an id
                // to point at. ≙ the original's hash-derived id, which exists before the object.
                let id = self.push_cond(CondKind::Ref { target: None });
                let displaced = self.condition_names.insert(name, id);
                self.note_if_duplicate(displaced, file, raw, decl.kind());
                Slot::Condition(id)
            }
            Decl::Trigger(def) => {
                let id = TriggerId(self.triggers.len() as u32);
                self.triggers.push(TriggerNode {
                    name: def.name.clone(),
                    condition: None,
                    act: None,
                    single_shot: def.saved,
                    fired: false,
                });
                let displaced = self.trigger_names.insert(name, id);
                self.note_if_duplicate(displaced, file, raw, decl.kind());
                Slot::Trigger(id)
            }
            Decl::Quest(def) => {
                let id = QuestId(self.quests.len() as u32);
                self.quests.push(QuestSlot {
                    name: def.name.clone(),
                    file: file.to_owned(),
                    def: def.clone(),
                });
                let displaced = self.quest_names.insert(name, id);
                self.note_if_duplicate(displaced, file, raw, decl.kind());
                Slot::Quest(id)
            }
            Decl::Act(def) => {
                let id = ActId(self.acts.len() as u32);
                self.acts.push(ActBody {
                    name: Some(name.clone()),
                    owner: def.name.clone(),
                    file: file.to_owned(),
                    body: def.action.clone(),
                });
                let displaced = self.act_names.insert(name, id);
                self.note_if_duplicate(displaced, file, raw, decl.kind());
                Slot::Act(id)
            }
            Decl::Task(def) => {
                let id = TaskId(self.tasks.len() as u32);
                self.tasks.push(TaskSlot {
                    name: name.clone(),
                    file: file.to_owned(),
                    task: def.task.clone(),
                });
                let displaced = self.task_names.insert(name, id);
                self.note_if_duplicate(displaced, file, raw, decl.kind());
                Slot::Task(id)
            }
        };
        Some(slot)
    }

    /// `BTreeMap::insert` returns the id it displaced; a displaced id is a name declared twice.
    fn note_if_duplicate<T>(
        &mut self,
        displaced: Option<T>,
        file: &str,
        name: &str,
        kind: DeclKind,
    ) {
        if displaced.is_some() {
            self.duplicates.push(DuplicateName {
                file: file.to_owned(),
                name: name.to_owned(),
                kind,
            });
        }
    }

    // -- pass two: build the bodies -----------------------------------------

    fn construct(&mut self, file: &str, decl: &Decl, slot: Option<Slot>) {
        match (decl, slot) {
            (Decl::Counter(def), Some(Slot::Counter(id))) => {
                self.construct_counter(file, def, id);
            }
            (Decl::Condition(def), Some(Slot::Condition(alias))) => {
                let site = Where {
                    file: file.to_owned(),
                    owner: def.name.clone(),
                };
                let root = self.build_cond(&site, &def.condition);
                self.conditions[alias.index()].kind = CondKind::Ref { target: Some(root) };
                self.subscribe_cond(root, Subscriber::Cond(alias));
            }
            (Decl::Trigger(def), Some(Slot::Trigger(id))) => {
                self.construct_trigger(file, def, id);
            }
            // An anonymous top-level `task = ...;` — the grammar allows it, shipped data has none.
            (Decl::Task(def), None) => self.tasks.push(TaskSlot {
                name: String::new(),
                file: file.to_owned(),
                task: def.task.clone(),
            }),
            // Quests keep their parsed body until session B; a quest's `remind` and `depends_on`
            // conditions are not built here on purpose, because the machine that would read them
            // does not exist yet and a live node with no reader is the 2026-08-08 defect.
            _ => {}
        }
    }

    fn construct_counter(&mut self, file: &str, def: &CounterDef, id: CounterId) {
        let site = Where {
            file: file.to_owned(),
            owner: def.name.clone(),
        };
        for clause in &def.clauses {
            let gate = self.build_cond(&site, &clause.condition);
            let node = &mut self.counters[id.index()];
            if clause.increment {
                node.inc_gate = Some(gate);
            } else {
                node.dec_gate = Some(gate);
            }
        }
        if def.disabled {
            // `counter disabled X` — zero shipped occurrences. A closed gate is the port's reading
            // of "disabled": the original's `Inc`/`Dec` are the only places the flag can act.
            let closed = self.push_cond(CondKind::Const(false));
            let node = &mut self.counters[id.index()];
            node.inc_gate = Some(closed);
            node.dec_gate = Some(closed);
        }
    }

    fn construct_trigger(&mut self, file: &str, def: &TriggerDef, id: TriggerId) {
        let site = Where {
            file: file.to_owned(),
            owner: def.name.clone(),
        };
        let root = self.build_cond(&site, &def.condition);
        let act = ActId(self.acts.len() as u32);
        self.acts.push(ActBody {
            name: None,
            owner: def.name.clone(),
            file: file.to_owned(),
            body: def.action.clone(),
        });

        let node = &mut self.triggers[id.index()];
        node.condition = Some(root);
        node.act = Some(act);
        node.single_shot = def.saved;
        self.subscribe_cond(root, Subscriber::Trigger(id));
    }

    // -- building condition trees -------------------------------------------

    fn push_cond(&mut self, kind: CondKind) -> CondId {
        let id = CondId(self.conditions.len() as u32);
        match &kind {
            CondKind::Context { .. } => self.context_leaves.push(id),
            CondKind::Episode { .. } => self.episode_leaves.push(id),
            CondKind::Hero { .. } => self.hero_leaves.push(id),
            CondKind::Alive { .. } => self.alive_leaves.push(id),
            CondKind::Signal(spec) => self.signal_leaves.entry(spec.kind).or_default().push(id),
            _ => {}
        }
        self.conditions.push(CondNode::new(kind));
        id
    }

    fn subscribe_cond(&mut self, source: CondId, subscriber: Subscriber) {
        self.conditions[source.index()].subscribers.push(subscriber);
    }

    fn note_unresolved(&mut self, site: &Where, name: &str, kind: RefKind) {
        self.unresolved.push(UnresolvedRef {
            file: site.file.clone(),
            owner: site.owner.clone(),
            name: name.to_owned(),
            kind,
        });
    }

    /// Build one condition subtree and wire its subscriptions. ≙ the dispatcher `sub_5DA780` plus
    /// the constructors it calls, each of which subscribes to its own inputs.
    fn build_cond(&mut self, site: &Where, expr: &CondExpr) -> CondId {
        match expr {
            CondExpr::And(left, right) => {
                let left = self.build_cond(site, left);
                let right = self.build_cond(site, right);
                let id = self.push_cond(CondKind::And { left, right });
                self.subscribe_cond(left, Subscriber::Cond(id));
                self.subscribe_cond(right, Subscriber::Cond(id));
                id
            }
            CondExpr::Or(left, right) => {
                let left = self.build_cond(site, left);
                let right = self.build_cond(site, right);
                let id = self.push_cond(CondKind::Or { left, right });
                self.subscribe_cond(left, Subscriber::Cond(id));
                self.subscribe_cond(right, Subscriber::Cond(id));
                id
            }
            CondExpr::Verb(verb) => self.build_cond_verb(site, verb),
            CondExpr::Test { left, compare } => match compare {
                Some((op, right)) => {
                    let left = self.build_operand(site, left);
                    let right = self.build_operand(site, right);
                    let id = self.push_cond(CondKind::Compare {
                        op: *op,
                        left,
                        right,
                    });
                    self.counters[left.index()].subscribers.push(id);
                    self.counters[right.index()].subscribers.push(id);
                    id
                }
                None => self.build_bare_name(site, left),
            },
        }
    }

    /// One side of a comparison. A literal becomes a counter of its own, which is what the original
    /// does too: both sides are read through the `Counter` v-table, so both sides have to be
    /// objects (recon §2.5).
    fn build_operand(&mut self, site: &Where, operand: &Operand) -> CounterId {
        match operand {
            Operand::Int(value) => {
                let id = CounterId(self.counters.len() as u32);
                self.counters.push(CounterNode::constant(as_value(*value)));
                id
            }
            Operand::Ident(name) => match self.counter_names.get(&key(name)).copied() {
                Some(id) => id,
                None => {
                    self.note_unresolved(site, name, RefKind::Counter);
                    let id = CounterId(self.counters.len() as u32);
                    self.counters.push(CounterNode::constant(0));
                    id
                }
            },
        }
    }

    /// A bare name (or a bare number) in condition position — `REF_COND`, token 84.
    fn build_bare_name(&mut self, site: &Where, operand: &Operand) -> CondId {
        match operand {
            Operand::Int(value) => self.push_cond(CondKind::Const(*value != 0)),
            Operand::Ident(name) => match self.condition_names.get(&key(name)).copied() {
                Some(target) => {
                    let id = self.push_cond(CondKind::Ref {
                        target: Some(target),
                    });
                    self.subscribe_cond(target, Subscriber::Cond(id));
                    id
                }
                None => {
                    self.note_unresolved(site, name, RefKind::Condition);
                    self.push_cond(CondKind::Const(false))
                }
            },
        }
    }

    fn build_cond_verb(&mut self, site: &Where, verb: &CondVerb) -> CondId {
        let first = verb.ident(0).unwrap_or_default().to_ascii_lowercase();
        let second = verb.ident(1).map(str::to_ascii_lowercase);
        let kind = match verb.kind {
            CondVerbKind::CompletedQuest => self.quest_pred(site, QuestPred::Completed, &first),
            CondVerbKind::FailedQuest => self.quest_pred(site, QuestPred::Failed, &first),
            CondVerbKind::StartedQuest => self.quest_pred(site, QuestPred::Started, &first),
            CondVerbKind::PassedQuest => self.quest_pred(site, QuestPred::Passed, &first),
            CondVerbKind::NotStartedQuest => self.quest_pred(site, QuestPred::NotStarted, &first),
            CondVerbKind::CompletedTask => task_pred(TaskPred::Completed, verb),
            CondVerbKind::FailedTask => task_pred(TaskPred::Failed, verb),
            CondVerbKind::NotCompletedTask => task_pred(TaskPred::NotCompleted, verb),
            CondVerbKind::Hero => CondKind::Hero {
                name: first,
                negated: false,
            },
            CondVerbKind::NoHero => CondKind::Hero {
                name: first,
                negated: true,
            },
            CondVerbKind::Alive => CondKind::Alive {
                name: first,
                negated: false,
            },
            CondVerbKind::Dead => CondKind::Alive {
                name: first,
                negated: true,
            },
            CondVerbKind::Episode => CondKind::Episode {
                number: verb.int(0).map_or(0, as_value),
            },
            CondVerbKind::Context => CondKind::Context {
                level: first,
                phase: verb.int(1).map(as_value),
            },
            CondVerbKind::OnKill => signal(SignalKind::Kill, first, second),
            CondVerbKind::OnDead => signal(SignalKind::Dead, first, second),
            CondVerbKind::OnUse => signal(SignalKind::Use, first, second),
            CondVerbKind::OnTalk => signal(SignalKind::Talk, first, second),
            CondVerbKind::OnStartTurn => signal(SignalKind::StartTurn, first, second),
            CondVerbKind::OnEndTurn => signal(SignalKind::EndTurn, first, second),
            CondVerbKind::OnLeaveLevel => signal(SignalKind::LeaveLevel, first, second),
        };
        self.push_cond(kind)
    }

    /// A quest predicate node, plus the record if the quest it names does not exist. The node is
    /// built either way: session B decides what an unknown quest answers, not this pass.
    fn quest_pred(&mut self, site: &Where, pred: QuestPred, quest: &str) -> CondKind {
        if !self.quest_names.contains_key(quest) {
            self.note_unresolved(site, quest, RefKind::Quest);
        }
        CondKind::Quest {
            pred,
            quest: quest.to_owned(),
        }
    }

    // -- pass three: references inside act bodies ---------------------------

    /// Check every `REF_ACT` against the name table. Resolution itself happens at run time through
    /// [`Self::act_by_name`]; this pass exists so that a name pointing at nothing is FOUND at load,
    /// not on the evening the scene fails to play.
    fn resolve_act_refs(&mut self) {
        let mut missing = Vec::new();
        for act in &self.acts {
            let owner = act.owner.clone();
            let mut names = Vec::new();
            collect_act_refs(&act.body, &mut names);
            for name in names {
                if !self.act_names.contains_key(&key(&name)) {
                    missing.push((act.file.clone(), owner.clone(), name));
                }
            }
        }
        for (file, owner, name) in missing {
            self.unresolved.push(UnresolvedRef {
                file,
                owner,
                name,
                kind: RefKind::Act,
            });
        }
    }
}

/// A signal leaf's declaration. An absent key matches every emission, which is the original's rule
/// for `on_leave_level` with an empty string and the only possible rule for a signal with no
/// argument at all.
fn signal(kind: SignalKind, key: String, who: Option<String>) -> CondKind {
    CondKind::Signal(SignalSpec { kind, key, who })
}

/// A task predicate node. The task expression is kept verbatim for session B.
fn task_pred(pred: TaskPred, verb: &CondVerb) -> CondKind {
    let task = match verb.args.first() {
        Some(Arg::Task(task)) => task.clone(),
        _ => TaskExpr { parts: Vec::new() },
    };
    CondKind::Task { pred, task }
}

/// Every `REF_ACT` name inside one act body, in source order.
fn collect_act_refs(expr: &ActExpr, out: &mut Vec<String>) {
    match expr {
        ActExpr::Parallel(left, right) | ActExpr::Sequential(left, right) => {
            collect_act_refs(left, out);
            collect_act_refs(right, out);
        }
        ActExpr::Ref(reference) => out.push(reference.name.clone()),
        ActExpr::Verb(verb) => {
            for arg in &verb.args {
                if let Arg::Act(nested) = arg {
                    collect_act_refs(nested, out);
                }
            }
        }
    }
}
