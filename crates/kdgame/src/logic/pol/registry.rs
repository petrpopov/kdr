//! The object registry: one namespace for the whole campaign, one id counter, one vector of live
//! objects.
//!
//! ≙ the quest-server singleton `dword_711328` (accessor `sub_5CA090`) and the three containers it
//! reaches. Recon: `docs/audit/recon-script-07-object-registry.md`, with
//! `docs/audit/recon-script-02-triggers.md` §2.0, §2.8, §2.9 for the classes themselves.
//!
//! # The original keeps THREE containers, and two of them disagree
//!
//! | | what | where | key | duplicate policy |
//! |---|---|---|---|---|
//! | **T1** | the table of declared names | global `dword_71132C`: three dwords `begin`/`end`/`end_of_storage`, i.e. a `std::vector` kept SORTED and searched with `lower_bound` (`sub_5C7A40`, element stride 16) | `std::string`, lower-cased | inserted only when the name is absent — the FIRST declaration wins |
//! | **T2** | name → persistent id | the server's `+0x2C` hash map | `std::string`, case left alone | the node's id is overwritten with a freshly issued one — the LAST declaration wins |
//! | **T3** | every live object | the server's `+0x74` dense vector, indexed by `id & 0xFFFFFF` | the id | none possible, ids are unique |
//!
//! T1's policy is `sub_5CA2C0` byte for byte: [ДИЗ] `0x5CA3C8 cmp edi, [eax+4]` / `je` → insert,
//! then the two lengths, then `char_traits::compare`, and on EQUAL [ДИЗ] `0x5CA40B je 0x5CA4A4`
//! jumps past the whole insert block straight into the epilogue — no overwrite, no erase, no
//! second `lower_bound`. T2's is `sub_5CAB90`: the "found" branch (`add eax, 0x10`) and the
//! "created" branch (`add eax, 0xC`) both fall onto [ДИЗ] `0x5CAC28 mov [eax], edi`, `edi` being
//! the id just issued.
//!
//! ⚠️ **Which declaration kind travels through which container is UNRESOLVED** (R7 §3.1). The one
//! path proven end to end is the trigger rule — `sub_5F6730` → `sub_5F6DE0` → `sub_6237B0` →
//! `sub_5CAB90`, i.e. T2, i.e. last wins — so last wins is what the port does, campaign-wide.
//!
//! # The id is a counter, not a hash of the name
//!
//! ```text
//! 0x5CABC1  mov edi, [esi]        ; edi = server[0] -- the counter
//! 0x5CABCA  or  edi, 0x4000000    ; a kind tag in bit 26
//! 0x5CAC28  mov [eax], edi        ; the id goes into the name node
//! 0x5CAC2A  inc dword ptr [esi]   ; ++server[0]
//! ```
//!
//! [ДИЗ] `sub_5CAB90`. `sub_5CA620` then indexes T3 with `id & 0xFFFFFF` — with the ORDINAL — and
//! grows that vector to `(id & 0xFFFFFF) + 1` entries [ПСК]. The hash `h = c + 5*h` of
//! `sub_5CB3B0` is the STL container's own bucket hash: it never leaves the container and is not
//! an identifier. An earlier reading of this module ("the id is the hash of the name") was refuted
//! by those four instructions, and so was the explanation it gave for forward references.
//!
//! # Why name resolution is a separate phase
//!
//! Because a forward reference is NORMAL in the shipped data, not an edge case: `strigger
//! bartolomiu_2_pass` names a quest declared below it, and `__sys.act` names acts declared in other
//! files entirely.
//!
//! The original answers that with a DEFERRED LIST. `sub_5C8420` parses the whole of
//! `scripts/acts/` and only then walks a circular list, looking each entry's name up in T1
//! (`sub_5C97D0`) and patching it in (`sub_5CA0D0`) [ПСК 0x5C8420:225..265]. The port declares
//! every name in pass one and builds every body in pass two: the same "resolve afterwards" shape,
//! but it defers EVERY reference instead of only the ones that failed. There is one namespace for
//! all files, and the files are visited in sorted order, because the original enumerates
//! `scripts/acts/` and `std::sort`s the list before parsing any of it.
//!
//! ⚠️ Who puts entries on that deferred list is UNRESOLVED (R7 §3.5), and what exactly
//! `sub_5CA0D0` substitutes is UNRESOLVED (R7 §3.2). Rewriting the two passes into a deferred list
//! before those are answered would trade one guess for another.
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
use super::quest::QuestNode;
use super::signal::{BusLeaf, SignalKind, SignalSpec};
use super::task::{BringClaim, SuspendedBring, TaskNode};
use crate::logic::pol::ast::{
    ActExpr, Arg, CondExpr, CondVerb, CondVerbKind, CounterDef, Decl, DeclKind, Operand, QuestDef,
    Script, TaskExpr, TriggerDef,
};

/// A persistent object's number, campaign-wide. ≙ the id `sub_5CAB90` hands out.
///
/// ONE counter serves every kind: [ДИЗ] `0x5CABC1 mov edi, [esi]` reads `server[0]`, `0x5CAC2A inc
/// dword ptr [esi]` bumps it, and [ДИЗ] `0x5CABCA or edi, 0x4000000` puts a kind tag in bit 26
/// which `sub_5CA620` masks straight back off (`id & 0xFFFFFF`) to index T3. So an id is an
/// ORDINAL, and two objects of different kinds can never share one.
///
/// The port stores the ordinal alone, without the tag. That `or` is the only occurrence of
/// `0x4000000` in the whole image [ДИЗ], so the tag values of the other 31 factories are
/// UNRESOLVED (R7 §3.3/§3.4) — and the only place an id would ever be observable is a save file,
/// which the port does not write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectId(u32);

impl ObjectId {
    /// The index into the live-object vector. ≙ `id & 0xFFFFFF` of `sub_5CA620`.
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Where the port keeps a trigger's body. ≙ persistent type 22.
///
/// ⚠️ Not the object's identity: that is [`ObjectId`], and it comes from the one campaign-wide
/// counter. This is an index into the port's per-kind storage — the equivalent of the original's
/// raw `PoL::Trigger*`, which T3 holds under the object's id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TriggerId(pub(super) u32);

/// Where the port keeps an act body — a named `NAME = <act>;` or the right-hand side of a trigger.
/// See [`TriggerId`] for why this is storage and not identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActId(pub(super) u32);

/// Where the port keeps a quest: a slot and a parsed body; the machine that drives it is session B.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QuestId(pub(super) u32);

/// Where the port keeps a top-level named task. Zero shipped occurrences at top level.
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

impl QuestId {
    /// The arena index.
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

impl TaskId {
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
    /// Which trigger, or `None` when a QUEST handler queued the act. ≙ `Quest::runAct`
    /// (`sub_625870`), which puts its act on the very same queue `sub_5C2B60` a trigger uses.
    pub trigger: Option<TriggerId>,
    /// The trigger's name, or `"<quest> on <hook>"`, so a log line can be written without a second
    /// lookup.
    pub name: String,
    pub act: Option<ActId>,
    /// ⭐ **TD-Q02 (KDR-147).** Жетон завершения pre_success-акта: планировщик взводит его
    /// обёрткой [`super::act::PreSuccessMark`] в кадр, когда акт реально завершился, а
    /// [`super::runtime::PolRuntime::drain_pre_success`] снимает ожидание по взведённым
    /// жетонам — не по пустой очереди. `None` у всех остальных хуков и триггеров.
    pub token: Option<super::quest::PreSuccessToken>,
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

/// A quest slot: the parsed declaration and the live machine built out of it.
#[derive(Debug, Clone, PartialEq)]
pub struct QuestSlot {
    pub name: String,
    pub file: String,
    pub def: QuestDef,
    /// The ten-state machine. ≙ the `PoL::Quest` object itself; see [`super::quest`].
    pub(super) node: QuestNode,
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
/// **Both objects go on living and working.** ≙ the 32 factories at `0x61FD20`…`0x621B80`: each
/// does `operator new` and then `sub_5CA620(server, obj)`, which `AddRef`s the object into T3
/// [ПСК 0x5CA620, 0x620130]. The owner of a `PoL::` object is therefore that vector, not a name
/// table, and the loser of a collision keeps its id, keeps the subscription its constructor made,
/// and keeps firing. All it loses is reachability BY NAME.
///
/// Who loses depends on the container, and the two disagree: T1 drops the SECOND declaration
/// ([ДИЗ] `0x5CA40B je 0x5CA4A4` — past the insert block, no overwrite), T2 overwrites the FIRST
/// id with the second ([ДИЗ] `0x5CAC28`). Which kind goes through which is UNRESOLVED (R7 §3.1);
/// the port takes last wins, the policy of the only path proven end to end (the trigger rule
/// `sub_5F6730` → `sub_5F6DE0` → `sub_6237B0` → `sub_5CAB90`).
///
/// [ДАН] The shipped campaign declares a name twice FOUR times, and three of the four span two
/// kinds — which is why the port has one namespace and not one per kind:
///
/// | name | first | second |
/// |---|---|---|
/// | `jerom_join` | `__sys.act:8` `counter` | `__sys.act:147` `quest` |
/// | `big_bob_join` | `__sys.act:14` `counter` | `__sys.act:287` `quest` |
/// | `kill_lil` | `__sys.act:169` `strigger` | `_trade_co.act:16` `strigger` |
/// | `oilrill_in_team` | `__sys.act:376` `strigger` | `_rejoining.act:19` `counter` |
///
/// The golden table `crates/kdgame/oracle/gold/act_names.tsv` holds all 562 declarations and all
/// 558 names, counted from the shipped files by `tools/gen_gold_act_names.py`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateName {
    /// The file holding the SECOND declaration.
    pub file: String,
    /// The name, as the second declaration writes it.
    pub name: String,
    /// The kind of the second declaration.
    pub kind: DeclKind,
    /// The kind of the declaration that already held the name.
    pub previous: DeclKind,
}

impl DuplicateName {
    /// Do the two declarations differ in kind? Three of the four shipped collisions do.
    #[must_use]
    pub fn cross_kind(&self) -> bool {
        self.kind != self.previous
    }
}

/// One live `PoL::` object: what it is, and where the port keeps its body.
///
/// ≙ one entry of T3, the server's `+0x74` vector. The original stores a counted pointer there and
/// can only tell the kinds apart through the object's v-table (`typeId`, slot 3) — neither T1 nor
/// T3 carries a "kind" field, which is exactly why there is ONE namespace for the campaign and not
/// one per kind (R7 §2.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Object {
    /// Which declaration made it. ≙ what the v-table's `typeId` slot answers.
    pub kind: DeclKind,
    body: Body,
}

/// Which per-kind arena holds the object's body. ≙ the pointer T3 stores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Body {
    Counter(CounterId),
    Condition(CondId),
    Trigger(TriggerId),
    Quest(QuestId),
    Act(ActId),
    Task(TaskId),
}

/// Everything the campaign's `.act` files declare, plus the graph they form.
///
/// Build one with [`RegistryBuilder`]; there is no way to add a file afterwards, because resolution
/// is a phase and a phase that has already run cannot see a file that arrives later.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Registry {
    pub(super) conditions: Vec<CondNode>,
    pub(super) counters: Vec<CounterNode>,
    /// ⭐ KDR-147 P9 волна 1: `pub(super)` для сейва — `Trigger.fired` перезаписывается
    /// тихо, без нотификации (проект §2.1, §3.5: поимённо, по `name`).
    pub(super) triggers: Vec<TriggerNode>,
    acts: Vec<ActBody>,
    /// ⭐ KDR-147 P9 волна 1: `pub(super)` для сейва — узлы квестов читаются поиндексно
    /// (проект §2.1: порядок узлов детерминирован `RegistryBuilder::build`).
    pub(super) quests: Vec<QuestSlot>,
    tasks: Vec<TaskSlot>,

    /// ≙ T3, the server's `+0x74` vector: every live object, indexed by its id.
    objects: Vec<Object>,
    /// ≙ the name table, T1 and T2 collapsed into one. ONE namespace for the whole campaign,
    /// because neither of the original's tables has a kind field to separate one.
    ///
    /// The value is every declaration of the name in declaration order, not just the winner. The
    /// original does not need the list — its loser is unreachable by name and lives on only
    /// through T3 — but the port has no `typeId` dispatch at the call site, so
    /// [`Registry::last_named`] picks the last declaration OF THE REQUESTED KIND out of it. See
    /// [`Registry::counter_by_name`] for why that divergence is deliberate.
    names: BTreeMap<String, Vec<ObjectId>>,

    /// Every live task object. ≙ the `PoL::Task` instances the quests own; see [`super::task`].
    pub(super) task_nodes: Vec<TaskNode>,
    /// ⭐ N5: give-tract claims the task walk stopped on, awaiting the world's half. See
    /// [`super::task::Registry::take_bring_claims`].
    pub(super) bring_claims: Vec<BringClaim>,
    /// ⭐ N5: the claim the walk is suspended on — the listeners after it wait for the delivery's
    /// answer, exactly as the original's notify walk waits inside the modal give-question. See
    /// [`super::task::Registry::bring_resume_walk`].
    pub(super) bring_suspended: Option<SuspendedBring>,
    /// Quests marked as needing a recalculation, and whether somebody is already draining the list.
    /// ≙ nothing in the original, which simply re-enters `sub_625E10` on its own stack; see
    /// [`super::quest::QuestState`] for why the port spells that out.
    pub(super) quest_dirty: Vec<QuestId>,
    pub(super) quest_draining: bool,
    /// Quests whose `on pre_success` is queued and whose delivery is meant to wait for it —
    /// парой с ЖЕТОНОМ завершения их актов (⭐ TD-Q02): ожидание кончается взведённым
    /// жетоном СВОЕГО акта, а не пустой очереди.
    pub(super) quest_pre_success_pending: Vec<(QuestId, super::quest::PreSuccessToken)>,
    /// ⭐ **KDR-104.** The talk context, ≙ the pair `TaskDatabase+144` (a raise is walking its
    /// subscribers) / `+148` (the raise counter) of the one singleton `dword_7112C0` == `sub_5CF9E0()`:
    /// `sub_5D04B0` sets `+144 = 1` and increments `+148` before the walk and clears `+144` after;
    /// `sub_625B20` records the counter into `Quest+100` under the flag, `sub_625CF0` compares.
    /// `Some(n)` ≙ «идёт рассылка разговора №n»; `None` ≙ `+144 == 0`.
    pub(super) talk_context: Option<u64>,
    /// `completed(X)` / `passed(X)` / … nodes, by the lower-cased quest name they name. ≙ the
    /// `QuestRef` map at the server's `+128`, which exists for exactly the same reason: a predicate
    /// may name a quest declared later, or in another file.
    quest_pred_leaves: BTreeMap<String, Vec<CondId>>,
    /// `completed(<taskExpr>)` / `notcompleted(...)` / `failed(...)` nodes, by the task object
    /// they watch (arena index). ≙ `TaskCondition`'s own subscription (`62D5D0` через `625610`):
    /// задача опубликовала состояние — её условия пересчитаны (`62D840`). ⭐ TD-Q05a.
    pub(super) task_pred_leaves: BTreeMap<u32, Vec<CondId>>,

    /// ⭐ KDR-123: the bus, in subscription order — every signal-driven leaf the scripts built,
    /// conditions and tasks alike, in the order their constructors ran. The walk goes over the
    /// REVERSED list: the original's multimap inserts each new equal key before the lower bound
    /// ([ДИЗ] `sub_5CF650`), so the newest subscriber is dispatched first. See
    /// [`super::signal::Registry::signal_about`].
    pub(super) bus_leaves: Vec<BusLeaf>,
    context_leaves: Vec<CondId>,
    episode_leaves: Vec<CondId>,
    hero_leaves: Vec<CondId>,
    alive_leaves: Vec<CondId>,

    /// ⭐ KDR-147 P9 волна 1: зеркала мира (`level/phase/episode/heroes/corpses`) —
    /// `pub(super)` для сейва (проект §2.1 «убитые/живые — целиком»). Лоад пишет их
    /// НАПРЯМУЮ, без `set_context`/`set_hero`/`set_alive`: тихо, чтобы восстановление
    /// состояния не переигрывало триггеры и не просыпало граф (стрiggers с `fired`
    /// из сейва не должны сработать второй раз — тест-приёмка 2).
    pub(super) level: String,
    pub(super) phase: i32,
    pub(super) episode: i32,
    pub(super) heroes: BTreeSet<String>,
    pub(super) corpses: BTreeSet<String>,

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

/// Collects the parsed files and turns them into a [`Registry`].
///
/// ≙ `Shell`'s script load (`sub_5C8420`): enumerate `scripts/acts/`, `std::sort` the list, parse
/// every file into ONE namespace, resolve afterwards.
///
/// ⚠️ "Afterwards" is where the two shapes part company. The original walks a circular list of
/// DEFERRED references and looks each one up in T1 [ПСК 0x5C8420:225..265]; the port declares every
/// name in one pass and builds every body in the next. Who fills that list is UNRESOLVED (R7 §3.5).
///
/// ⚠️ "Nothing is re-read per level or on new game" is likewise not proven (R7 §3.6). What is
/// proven is that `sub_5C8420` is reached once, from the `Shell` constructor `sub_5C1BE0`, and that
/// the objects are not per level: a `strigger`'s "has fired" byte (`Trigger+29`) is cleared only by
/// the `Init` slot (R2 §2.9).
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

        // The object of each declaration travels to pass two BY POSITION, never by name: with a
        // name declared twice the name table answers with the LAST object, and pass two has to
        // fill in the one this very declaration made. ≙ the original, where the parse rule holds
        // the pointer its factory returned and never looks the name up again.
        let mut objects = Vec::new();
        for (file, script) in &self.files {
            for decl in &script.decls {
                objects.push(registry.declare(file, decl));
            }
        }
        let mut objects = objects.into_iter();
        for (file, script) in &self.files {
            for decl in &script.decls {
                let object = objects.next().flatten();
                registry.construct(file, decl, object);
            }
        }
        registry.resolve_act_refs();
        registry.cond_init_all();
        // ⭐ The quests come LAST and they have to: `Quest::reset` reads its `depends_on`
        // condition's raw value (`sub_625F00`: `enabled = *(cond+17)`), and that value only exists
        // once the whole graph has been settled once, quietly, by `cond_init_all`.
        registry.quest_reset_all();
        registry
    }
}

/// The key a name is looked up by, lower-cased.
///
/// ≙ `sub_5CA2C0` (insert) and `sub_5C97D0` (find), the two halves of the name table T1: both
/// lower-case the whole buffer first — [ДИЗ] `0x5CA330`, the loop `movsx ecx, byte [esi]` /
/// `call [0x6812a8]` (`tolower`) / `mov [edi], al`, and the same loop at `0x5C9840`. [ДАН] The
/// shipped data agrees: `Husky` and `husky` have to be one object.
///
/// ⚠️ **Lower-casing is NOT campaign-wide in the original.** The server's own name → id table (T2)
/// leaves the case alone: [ДИЗ] `sub_5CAB90` (`0x5CAB90`…`0x5CAC77`) contains no call to
/// `[0x6812a8]` at all, and `sub_5CB3B0` hashes the raw bytes of `data()`, so every name that
/// travels the trigger rule is case-SENSITIVE there. The port cannot split the two tables until
/// recon says which declaration kind lands in which (UNRESOLVED, R7 §3.1), so it lower-cases
/// everything and records the divergence here. [ДАН] All 558 names of the shipped campaign are
/// already lower-case — `crates/kdgame/oracle/gold/act_names.tsv` measures exactly that — so the
/// divergence has nothing in the shipped data to bite on.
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

    /// Every name declared twice. The later declaration owns the name; both objects live on.
    #[must_use]
    pub fn duplicates(&self) -> &[DuplicateName] {
        &self.duplicates
    }

    /// How many objects the campaign declared. ≙ the length T3 grows to, and the value the id
    /// counter `server[0]` reaches.
    #[must_use]
    pub fn object_count(&self) -> usize {
        self.objects.len()
    }

    /// One object by id. ≙ reading T3 at `id & 0xFFFFFF`.
    #[must_use]
    pub fn object(&self, id: ObjectId) -> &Object {
        &self.objects[id.index()]
    }

    /// The object a name resolves to, kind ignored — the LAST declaration, T2's policy.
    #[must_use]
    pub fn object_by_name(&self, name: &str) -> Option<ObjectId> {
        self.names.get(&key(name))?.last().copied()
    }

    /// Every declaration of one name, in declaration order. Longer than one entry exactly four
    /// times in the shipped campaign; see [`DuplicateName`].
    #[must_use]
    pub fn objects_named(&self, name: &str) -> &[ObjectId] {
        self.names.get(&key(name)).map_or(&[], Vec::as_slice)
    }

    /// The whole name table: every declared name with every object declared under it.
    ///
    /// ONE namespace, all kinds together — the shape the original has no choice about, its two
    /// name tables having no kind field between them (R7 §2.4).
    pub fn declared_names(&self) -> impl Iterator<Item = (&str, &[ObjectId])> {
        self.names
            .iter()
            .map(|(name, declared)| (name.as_str(), declared.as_slice()))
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

    /// The last declaration of `name` whose body `pick` accepts.
    ///
    /// ⚠️ **Divergence, stated once for all the `*_by_name` accessors below.** The original holds
    /// ONE object per name — T1 keeps the first, T2 the last — so a cross-kind collision really
    /// does hide one of the two objects behind the other's name, and a reference that then reads
    /// the wrong v-table is the original's problem, not something it guards against. The port
    /// searches the name's declarations backwards for one of the kind the caller is asking for, so
    /// `jerom_join` is still the counter for `inc(jerom_join)` and still the quest for
    /// `passed(jerom_join)`.
    ///
    /// Reproducing the original here would first mean deciding which of T1 and T2 a counter
    /// reference travels through, and that is UNRESOLVED (R7 §3.1). [ДАН] The shipped campaign
    /// rules out the collapsing readings anyway: `__sys.act:147` declares `quest jerom_join` and
    /// `:155`/`:159` then write `inc(jerom_join)` and `jerom_join > 0`, both AFTER it, against the
    /// counter declared at `:8`.
    fn last_named<T>(&self, name: &str, pick: impl Fn(Body) -> Option<T>) -> Option<T> {
        self.names
            .get(&key(name))?
            .iter()
            .rev()
            .find_map(|id| pick(self.objects[id.index()].body))
    }

    /// A counter by name, case-insensitively.
    #[must_use]
    pub fn counter_by_name(&self, name: &str) -> Option<CounterId> {
        self.last_named(name, |body| match body {
            Body::Counter(id) => Some(id),
            _ => None,
        })
    }

    /// A named condition by name — what `REF_COND` (token 84) resolves against.
    #[must_use]
    pub fn condition_by_name(&self, name: &str) -> Option<CondId> {
        self.last_named(name, |body| match body {
            Body::Condition(id) => Some(id),
            _ => None,
        })
    }

    /// A trigger by name, case-insensitively.
    #[must_use]
    pub fn trigger_by_name(&self, name: &str) -> Option<TriggerId> {
        self.last_named(name, |body| match body {
            Body::Trigger(id) => Some(id),
            _ => None,
        })
    }

    /// A named act by name — the lookup `REF_ACT` needs at run time.
    #[must_use]
    pub fn act_by_name(&self, name: &str) -> Option<ActId> {
        self.last_named(name, |body| match body {
            Body::Act(id) => Some(id),
            _ => None,
        })
    }

    /// A quest by name.
    #[must_use]
    pub fn quest_by_name(&self, name: &str) -> Option<QuestId> {
        self.last_named(name, |body| match body {
            Body::Quest(id) => Some(id),
            _ => None,
        })
    }

    /// A top-level named task by name — what `REF_TASK` (token 64) resolves against.
    #[must_use]
    pub fn task_by_name(&self, name: &str) -> Option<TaskId> {
        self.last_named(name, |body| match body {
            Body::Task(id) => Some(id),
            _ => None,
        })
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

    /// Write the `hero(X)` mirror.
    ///
    /// ⚠️ The key goes through [`key`], and it has to: [`Registry::is_hero`] reads a lower-cased
    /// key, and [`Registry::build_cond_verb`] lower-cases the name it stores in the leaf. Storing
    /// the name as written — which is what this did until 2026-08-18 — meant `store_hero("Husky")`
    /// followed by `is_hero("Husky")` answered `false`, forever, for any name with a capital in it.
    /// Nothing in the shipped campaign has one (R7 §5.10), so no test caught it.
    pub(super) fn store_hero(&mut self, name: &str, present: bool) {
        let name = key(name);
        if present {
            self.heroes.insert(name);
        } else {
            self.heroes.remove(&name);
        }
    }

    /// Write the `alive(X)` / `dead(X)` mirror. Keyed like [`Self::store_hero`], for the same
    /// reason.
    pub(super) fn store_alive(&mut self, name: &str, alive: bool) {
        let name = key(name);
        if alive {
            self.corpses.remove(&name);
        } else {
            self.corpses.insert(name);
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
            trigger: Some(id),
            name: node.name.clone(),
            act: node.act,
            token: None,
        };
        self.pending.push(fired);
    }

    /// Put one act on the queue whoever owns the scheduler drains. Used by the trigger callback and
    /// by [`super::quest`]'s handler fields, which in the original share one queue (`sub_5C2B60`).
    pub(super) fn push_fired(&mut self, fired: FiredAct) {
        self.pending.push(fired);
    }

    // -- what [`super::quest`] needs to reach --------------------------------

    /// Write a quest's machine back after it has been built or reset.
    pub(super) fn set_quest_node(&mut self, id: QuestId, node: QuestNode) {
        self.quests[id.index()].node = node;
    }

    /// One quest's machine, mutably.
    pub(super) fn quest_node_mut(&mut self, id: QuestId) -> &mut QuestNode {
        &mut self.quests[id.index()].node
    }

    /// The predicate nodes naming one quest, by its lower-cased name. ≙ looking the name up in the
    /// server's `QuestRef` map (`+128`) when a quest publishes.
    pub(super) fn quest_pred_leaves(&self, key: &str) -> Vec<CondId> {
        self.quest_pred_leaves.get(key).cloned().unwrap_or_default()
    }

    /// A quest's `remind` / `depends_on` condition tree.
    pub(super) fn build_quest_cond(&mut self, file: &str, owner: &str, expr: &CondExpr) -> CondId {
        let site = Where {
            file: file.to_owned(),
            owner: owner.to_owned(),
        };
        self.build_cond(&site, expr)
    }

    /// One `on <hook> :` body, stored in the same arena as a trigger's right-hand side so that
    /// `REF_ACT` inside it is checked by the same pass.
    pub(super) fn push_quest_act(&mut self, file: &str, owner: &str, body: ActExpr) -> ActId {
        let id = ActId(self.acts.len() as u32);
        self.acts.push(ActBody {
            name: None,
            owner: owner.to_owned(),
            file: file.to_owned(),
            body,
        });
        id
    }

    /// A `REF_TASK` that named nothing.
    pub(super) fn note_task_ref(&mut self, file: &str, owner: &str, name: &str) {
        self.unresolved.push(UnresolvedRef {
            file: file.to_owned(),
            owner: owner.to_owned(),
            name: name.to_owned(),
            kind: RefKind::Task,
        });
    }

    // -- pass one: give every declaration a slot ----------------------------

    /// Give one declaration its object, its id, and its entry in the name table.
    ///
    /// ⚠️ **One object per DECLARATION, not per name.** ≙ the 32 factories at `0x61FD20`…`0x621B80`:
    /// each does `operator new` and then `sub_5CA620(server, obj)`, which `AddRef`s the object into
    /// T3 [ПСК 0x620130, 0x5CA620]. The name table is only a second, weaker owner, so a name
    /// declared twice leaves two live objects, each still subscribed to its own condition and each
    /// still firing. Collapsing the two into one slot — the obvious reading of "a registry" — would
    /// silently drop one of them.
    ///
    /// [ДАН] The shipped campaign needs it: `strigger kill_lil` is declared in `__sys.act` and
    /// again in `_trade_co.act`, with different conditions and different acts, and killing `lil`
    /// has to run both. See [`DuplicateName`] for the other three collisions.
    fn declare(&mut self, file: &str, decl: &Decl) -> Option<ObjectId> {
        let raw = decl.name()?;
        let name = key(raw);
        let body = match decl {
            Decl::Counter(def) => {
                let initial = def.initial.map_or(COUNTER_INITIAL_DEFAULT, as_value);
                let id = CounterId(self.counters.len() as u32);
                self.counters
                    .push(CounterNode::declared(name.clone(), initial));
                Body::Counter(id)
            }
            Decl::Condition(_) => {
                // An alias node, so that a reference made before the body is built still has
                // something to point at.
                //
                // ⚠️ Reconstruction, not a measurement. The original has a class that looks like
                // the same idea -- `PoL::QuestRef` -- but its file in the corpus holds only a
                // destructor, `nullsub_1` and the scalar-deleting stub, i.e. a shell with no logic
                // of its own, and nothing proves it is what the deferred list carries (UNRESOLVED,
                // R7 §2.6). What IS proven is that the original never needs a placeholder id: the
                // name is resolved after the whole directory is parsed, by which time the real
                // object exists.
                let id = self.push_cond(CondKind::Ref { target: None });
                Body::Condition(id)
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
                Body::Trigger(id)
            }
            Decl::Quest(def) => {
                let id = QuestId(self.quests.len() as u32);
                self.quests.push(QuestSlot {
                    name: def.name.clone(),
                    file: file.to_owned(),
                    def: def.clone(),
                    node: QuestNode::default(),
                });
                Body::Quest(id)
            }
            Decl::Act(def) => {
                let id = ActId(self.acts.len() as u32);
                self.acts.push(ActBody {
                    name: Some(name.clone()),
                    owner: def.name.clone(),
                    file: file.to_owned(),
                    body: def.action.clone(),
                });
                Body::Act(id)
            }
            Decl::Task(def) => {
                let id = TaskId(self.tasks.len() as u32);
                self.tasks.push(TaskSlot {
                    name: name.clone(),
                    file: file.to_owned(),
                    task: def.task.clone(),
                });
                Body::Task(id)
            }
        };
        Some(self.register(file, raw, name, decl.kind(), body))
    }

    /// Put one freshly built object into T3 and its name into the table.
    ///
    /// The id comes from ONE campaign-wide counter — [ДИЗ] `0x5CABC1` reads `server[0]`, `0x5CAC2A`
    /// increments it — so no two objects share a number whatever their kinds. The vector is dense
    /// and grows to `(id & 0xFFFFFF) + 1` [ПСК 0x5CA620], which here is simply `push`.
    fn register(
        &mut self,
        file: &str,
        raw: &str,
        name: String,
        kind: DeclKind,
        body: Body,
    ) -> ObjectId {
        let previous = self
            .names
            .get(&name)
            .and_then(|declared| declared.last().copied());
        let id = ObjectId(self.objects.len() as u32);
        self.objects.push(Object { kind, body });
        self.names.entry(name).or_default().push(id);
        if let Some(previous) = previous {
            self.duplicates.push(DuplicateName {
                file: file.to_owned(),
                name: raw.to_owned(),
                kind,
                previous: self.objects[previous.index()].kind,
            });
        }
        id
    }

    // -- pass two: build the bodies -----------------------------------------

    fn construct(&mut self, file: &str, decl: &Decl, object: Option<ObjectId>) {
        let body = object.map(|id| self.objects[id.index()].body);
        match (decl, body) {
            (Decl::Counter(def), Some(Body::Counter(id))) => {
                self.construct_counter(file, def, id);
            }
            (Decl::Condition(def), Some(Body::Condition(alias))) => {
                let site = Where {
                    file: file.to_owned(),
                    owner: def.name.clone(),
                };
                let root = self.build_cond(&site, &def.condition);
                self.conditions[alias.index()].kind = CondKind::Ref { target: Some(root) };
                self.subscribe_cond(root, Subscriber::Cond(alias));
            }
            (Decl::Trigger(def), Some(Body::Trigger(id))) => {
                self.construct_trigger(file, def, id);
            }
            // An anonymous top-level `task = ...;` — the grammar allows it, shipped data has none.
            (Decl::Task(def), None) => self.tasks.push(TaskSlot {
                name: String::new(),
                file: file.to_owned(),
                task: def.task.clone(),
            }),
            (Decl::Quest(_), Some(Body::Quest(id))) => self.construct_quest(id, file),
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

    /// Add one condition node to the arena and index it by whichever leaf list it belongs to.
    ///
    /// ⚠️ A node built here gets NO [`ObjectId`] unless a declaration asked for it. In the original
    /// every subtree node is a `PoL::` object like any other — its factory calls `sub_5CA620`, so
    /// it takes a number and a slot in the live-object vector [ПСК 0x5CA620] — and the same holds
    /// for the constant counter a comparison wraps its literal in. The port numbers only the
    /// DECLARED objects, because the one place a number is observable is a save file and the port
    /// writes none. Nothing else follows from it: an anonymous node has no name, so it can neither
    /// collide with one nor be reached by one.
    fn push_cond(&mut self, kind: CondKind) -> CondId {
        let id = CondId(self.conditions.len() as u32);
        match &kind {
            CondKind::Context { .. } => self.context_leaves.push(id),
            CondKind::Episode { .. } => self.episode_leaves.push(id),
            CondKind::Hero { .. } => self.hero_leaves.push(id),
            CondKind::Alive { .. } => self.alive_leaves.push(id),
            CondKind::Signal(_) => self.bus_leaves.push(BusLeaf::Cond(id)),
            CondKind::Quest { quest, .. } => self
                .quest_pred_leaves
                .entry(quest.to_ascii_lowercase())
                .or_default()
                .push(id),
            // ⭐ TD-Q05a: индекс условий по объекту задачи, который они держат.
            CondKind::Task {
                node: Some(node), ..
            } => self.task_pred_leaves.entry(node.0).or_default().push(id),
            _ => {}
        }
        self.conditions.push(CondNode::new(kind));
        id
    }

    pub(super) fn subscribe_cond(&mut self, source: CondId, subscriber: Subscriber) {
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
            Operand::Ident(name) => match self.counter_by_name(name) {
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

    /// A task predicate node. ⭐ TD-Q05a (`62D5D0`): условие строит и держит НАСТОЯЩИЙ объект
    /// задачи — тем же [`Self::build_task`], что `task :` поля квестов. Без него
    /// `completed/notcompleted(...)` навсегда false, и живые триггеры (`we_wiiiiin`, вербовка
    /// Тони, интервалы транспорта) стоят на мёртвом предикате.
    fn task_pred(&mut self, site: &Where, pred: TaskPred, verb: &CondVerb) -> CondKind {
        let task = match verb.args.first() {
            Some(Arg::Task(task)) => task.clone(),
            _ => TaskExpr { parts: Vec::new() },
        };
        let node = self.build_task(&task, &site.owner, &site.file);
        // Объект условия — не собственность квеста, и никто не включит его в
        // `Quest::recalcEnabled`: рождается включённым. Иначе published-state стоит
        // в NotCompleted вечно, и 15 живых eliminate-условий кампании мертвы.
        if let Some(node) = node {
            self.task_nodes[node.index()].condition_owned = true;
            self.task_set_enabled(node, true);
        }
        CondKind::Task { pred, task, node }
    }

    /// A bare name (or a bare number) in condition position — `REF_COND`, token 84.
    fn build_bare_name(&mut self, site: &Where, operand: &Operand) -> CondId {
        match operand {
            Operand::Int(value) => self.push_cond(CondKind::Const(*value != 0)),
            Operand::Ident(name) => match self.condition_by_name(name) {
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
            CondVerbKind::CompletedTask => self.task_pred(site, TaskPred::Completed, verb),
            CondVerbKind::FailedTask => self.task_pred(site, TaskPred::Failed, verb),
            CondVerbKind::NotCompletedTask => self.task_pred(site, TaskPred::NotCompleted, verb),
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
        if self.quest_by_name(quest).is_none() {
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
    ///
    /// ⚠️ The original's post-parse pass does not only check — it SUBSTITUTES, calling `sub_5CA0D0`
    /// on whatever `sub_5C97D0` found [ПСК 0x5C8420:225..265]. What that substitution does is
    /// UNRESOLVED (R7 §3.2): Hex-Rays renders `sub_5CA0D0` as a varargs recursion over a linked
    /// list, which is a template walk rather than a readable "patch the pointer in". Until it is
    /// read, patching by name at run time is the honest stand-in and this pass is what makes a
    /// dangling name visible at load.
    fn resolve_act_refs(&mut self) {
        let mut missing = Vec::new();
        for act in &self.acts {
            let owner = act.owner.clone();
            let mut names = Vec::new();
            collect_act_refs(&act.body, &mut names);
            for name in names {
                if self.act_by_name(&name).is_none() {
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

/// A task predicate node. ⭐ TD-Q05a (`62D5D0`): условие строит и держит НАСТОЯЩИЙ объект
/// задачи — тем же [`Self::build_task`], что `task :` поля квестов. Без него
/// `completed/notcompleted(...)` навсегда false, и живые триггеры (`we_wiiiiin`, вербовка
/// Тони, интервалы транспорта) стоят на мёртвом предикате.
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
