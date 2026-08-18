//! The `.act` syntax tree: what [`super::parse`] builds and what every later `PoL::` task reads.
//!
//! The original is a two-pass ANTLR 2.7 grammar. Pass one (`ActScriptParser`, rule `script` =
//! `sub_6105E0`) builds a tree whose subtree roots are ANTLR "imaginary" tokens 4..=125 —
//! `ACT_DEFINE`, `TRIGGER_DEFINE`, `SEQUENTIAL_ACT`, `SAY_ACT`, `OR_COND`, … — and pass two
//! (`ActTreeParser`, `sub_5EA860`) walks that tree and allocates the runtime `PoL::*` objects.
//! This module is pass one's output only: no runtime object is created here, exactly as in the
//! original.
//!
//! Every node carries the original's imaginary-token number in [`Node`] / the `node` column of the
//! signature tables, so a dump of this tree is directly diffable against the original's numbering
//! (`off_7097F8`, 264 entries). Recon: `docs/audit/recon-script-01-grammar.md` §2.1, §2.8.
//!
//! # Two operators, one spelling, two meanings
//!
//! `&` and `|` mean different things on the two sides of `:`, and the tree says so with TYPES, not
//! with a flag:
//!
//! * left of `:` — a condition. [`CondExpr::And`] / [`CondExpr::Or`] are ordinary boolean logic
//!   with no memory.
//! * right of `:` — an action. [`ActExpr::Sequential`] / [`ActExpr::Parallel`] are TEMPORAL
//!   composition: run one after the other, or run them at once.
//!
//! Mixing the two up is exactly the kind of mistake a "works on the corpus" parser hides, which is
//! why `ActExpr` and `CondExpr` are separate enums that cannot be substituted for one another.

/// An operand of a counter test or of a verb argument: the language has no expressions, only
/// identifiers and numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operand {
    /// `IDENTIFIER` (token 165) — a counter, quest, entity, zone or phrase name.
    Ident(String),
    /// `INTEGER` (token 166). The sign is part of the literal: `exp(-500)` lexes as one token.
    Int(i64),
}

impl Operand {
    /// The identifier, when this operand is one.
    #[must_use]
    pub fn as_ident(&self) -> Option<&str> {
        match self {
            Operand::Ident(name) => Some(name),
            Operand::Int(_) => None,
        }
    }

    /// The integer, when this operand is one.
    #[must_use]
    pub fn as_int(&self) -> Option<i64> {
        match self {
            Operand::Int(value) => Some(*value),
            Operand::Ident(_) => None,
        }
    }
}

/// One argument of a verb.
///
/// The language has exactly three argument LEXEMES — `IDENTIFIER`, a number and `STRING` — and two
/// places where a whole expression nests inside a verb (`sscene(actExpr)`, `report(actExpr)` and
/// `completed(taskExpr)`). `Str` never occurs in shipped data: `print` is the only verb that
/// accepts it and no shipped file calls `print`.
#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Ident(String),
    Int(i64),
    /// `FLOATTYPE` (token 245). Accepted only by `wait`, `cam`/`camspline` and `inc`/`dec`.
    Float(f64),
    /// `STRING` (token 246), `print` only.
    Str(String),
    /// The second argument of `qsend` — one of six fixed keywords, not a free identifier.
    QuestMsg(QuestMsg),
    /// A nested action expression: `sscene(...)`, `report(...)`.
    Act(Box<ActExpr>),
    /// A nested task expression: `completed(eliminate(f,lvl))`, `notcompleted(...)`.
    Task(TaskExpr),
}

impl Arg {
    #[must_use]
    pub fn as_ident(&self) -> Option<&str> {
        match self {
            Arg::Ident(name) => Some(name),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_int(&self) -> Option<i64> {
        match self {
            Arg::Int(value) => Some(*value),
            _ => None,
        }
    }

    /// The argument as a number, whichever of the two numeric lexemes it arrived as.
    #[must_use]
    pub fn as_number(&self) -> Option<f64> {
        match self {
            #[allow(clippy::cast_precision_loss)]
            Arg::Int(value) => Some(*value as f64),
            Arg::Float(value) => Some(*value),
            _ => None,
        }
    }
}

/// The six `qsend` messages, tokens 239..=244.
///
/// ⚠️ There are six, not two: the recon corpus' token-name table names `quest_task_*`,
/// `quest_start_task_*` and `quest_end_task_*`, each with a `completed`/`failed` half.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestMsg {
    /// `quest_task_completed`, token 239.
    TaskCompleted,
    /// `quest_task_failed`, token 240.
    TaskFailed,
    /// `quest_start_task_completed`, token 241.
    StartTaskCompleted,
    /// `quest_start_task_failed`, token 242.
    StartTaskFailed,
    /// `quest_end_task_completed`, token 243.
    EndTaskCompleted,
    /// `quest_end_task_failed`, token 244.
    EndTaskFailed,
}

// ---------------------------------------------------------------------------
// action expressions -- the right-hand side of `:`
// ---------------------------------------------------------------------------

/// An action expression: the right-hand side of a trigger, of an `on <hook>` quest field or of a
/// named act.
///
/// ≙ `sub_5FE970` (wrapper) → `sub_60F270` (`|`) → `sub_617CD0` (`&`) → `sub_60FC40` (parens).
///
/// ⚠️ `&` binds TIGHTER than `|` and both are RIGHT-associative, so `a & b | c & d` parses as
/// `Parallel(Sequential(a, b), Sequential(c, d))` and `a & b & c` as
/// `Sequential(a, Sequential(b, c))`. The nesting is the observable part: getting it backwards
/// still parses every shipped file, and still runs the campaign in the wrong order.
#[derive(Debug, Clone, PartialEq)]
pub enum ActExpr {
    /// `|` — `PARALLEL_ACT` (node 6): start both, finish when the last TERMINATING child does.
    Parallel(Box<ActExpr>, Box<ActExpr>),
    /// `&` — `SEQUENTIAL_ACT` (node 7): run the left one, then the right one.
    Sequential(Box<ActExpr>, Box<ActExpr>),
    /// A built-in verb: `say(...)`, `wait(...)`, `run(...)`, …
    Verb(ActVerb),
    /// `REF_ACT` (node 25): a reference to an act declared by name, possibly in another file.
    Ref(ActRef),
}

/// `IDENT [ "(" (IDENT|INTEGER) { "," (IDENT|INTEGER) } ")" ]` in action position — a call of a
/// named act. ≙ `sub_616A60` → `sub_608970`.
///
/// Every reference in shipped data is bare (no parentheses); the argument list is grammar the data
/// never uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActRef {
    pub name: String,
    pub args: Vec<Operand>,
}

/// A built-in action verb with its already-arity-checked arguments.
///
/// The arity and the argument types come from [`super::parse::ACT_VERBS`], one row per rule of the
/// original's 46-way dispatcher `sub_6030B0`; a call that does not match its row is a parse error
/// and its declaration is dropped, which is what the original does too (silently).
#[derive(Debug, Clone, PartialEq)]
pub struct ActVerb {
    pub kind: ActVerbKind,
    pub args: Vec<Arg>,
}

impl ActVerb {
    /// Argument `index` as an identifier.
    #[must_use]
    pub fn ident(&self, index: usize) -> Option<&str> {
        self.args.get(index)?.as_ident()
    }

    /// Argument `index` as an integer.
    #[must_use]
    pub fn int(&self, index: usize) -> Option<i64> {
        self.args.get(index)?.as_int()
    }
}

/// Which action verb. The doc of each variant is its imaginary-token name in `off_7097F8`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActVerbKind {
    /// `walk` → `WALK_ACT` (8)
    Walk,
    /// `run` → `RUN_ACT` (10)
    Run,
    /// `crawl` → `CRAWL_ACT` (12)
    Crawl,
    /// `walkz` → `WALKZ_ACT` (9)
    WalkZ,
    /// `runz` → `RUNZ_ACT` (11)
    RunZ,
    /// `crawlz` → `CRAWLZ_ACT` (13)
    CrawlZ,
    /// `level` → `LEVEL_ACT` (14)
    Level,
    /// `wingame` → `WINGAME_ACT` (15)
    WinGame,
    /// `loosegame` → `LOOSEGAME_ACT` (16)
    LooseGame,
    /// `wait` → `WAIT_ACT` (17)
    Wait,
    /// `qsend` → `QSEND_ACT` (18)
    QSend,
    /// `sscene` → `SSCENE_ACT` (19)
    SScene,
    /// `inc` → `INC_ACT` (20)
    Inc,
    /// `dec` → `DEC_ACT` (21)
    Dec,
    /// `camfocus` → `CAMFOCUS_ACT` (22)
    CamFocus,
    /// `enable_counter` → `ENABLECOUNTER_ACT` (23)
    EnableCounter,
    /// `disable_counter` → `DISABLECOUNTER_ACT` (24)
    DisableCounter,
    /// `exp` → `EXP_ACT` (26)
    Exp,
    /// `money` → `MONEY_ACT` (27)
    Money,
    /// `report` → `REPORT_ACT` (28)
    Report,
    /// `pulse` → `PULSE_ACT` (29)
    Pulse,
    /// `give` → `GIVE_ACT` (30)
    Give,
    /// `add` → `ADD_ACT` (31)
    Add,
    /// `reset` → `RESET_ACT` (32)
    Reset,
    /// `add_rank` → `ADDRANK_ACT` (33)
    AddRank,
    /// `add_hero` → `ADDHERO_ACT` (34)
    AddHero,
    /// `remove_hero` → `REMOVEHERO_ACT` (35)
    RemoveHero,
    /// `phase` → `PHASE_ACT` (36)
    Phase,
    /// `force_add_hero` → `FORCEADDHERO_ACT` (37)
    ForceAddHero,
    /// `enable_level` → `ENABLELEVEL_ACT` (38)
    EnableLevel,
    /// `disable_level` → `DISABLELEVEL_ACT` (39)
    DisableLevel,
    /// `disappear` → `DISAPPEAR_ACT` (40)
    Disappear,
    /// `camset` → `CAMSET_ACT` (41)
    CamSet,
    /// `camspline` → `CAMSPLINE_ACT` (42)
    CamSpline,
    /// `cam` → `CAMSPLINE_ACT` (42) as well: the two keywords share one rule.
    Cam,
    /// `movie` → `MOVIE_ACT` (43)
    Movie,
    /// `spawn` → `SPAWN_ACT` (44)
    Spawn,
    /// `spawnz` → `SPAWN_ACT` (44), the zone-placed spelling.
    SpawnZ,
    /// `destruct` → `DESTRUCT_ACT` (45)
    Destruct,
    /// `shoot` → `SHOOT_ACT` (46)
    Shoot,
    /// `die` → `DIE_ACT` (47)
    Die,
    /// `kill` → `KILL_ACT` (48). ⚠️ TWO arguments here; the TASK `kill` takes ONE.
    Kill,
    /// `addrec` → `ADDRECORD_ACT` (49)
    AddRec,
    /// `eraserec` → `ERASERECORD_ACT` (50)
    EraseRec,
    /// `say` → `SAY_ACT` (51)
    Say,
    /// `open` → `OPEN_ACT` (52)
    Open,
    /// `close` → `CLOSE_ACT` (53)
    Close,
    /// `add_news` → `ADDNEWS_ACT` (54)
    AddNews,
    /// `camfollow` → `CAMFOLLOW_ACT` (55)
    CamFollow,
    /// `alignment` → `ALIGNMENT_ACT` (56)
    Alignment,
    /// `print` → `PRINT_ACT` (263)
    Print,
}

// ---------------------------------------------------------------------------
// condition expressions -- the left-hand side of `:`
// ---------------------------------------------------------------------------

/// A condition (or signal) expression: the left-hand side of a trigger, a `remind`/`depends_on`
/// quest field, or a counter clause.
///
/// ≙ `sub_604680` (wrapper) → `sub_60EEF0` (`|`) → `sub_6008C0` (`&`) → `sub_60FF70` (parens).
///
/// Same precedence as [`ActExpr`]: `&` binds tighter, both right-associative. Same spelling,
/// different meaning — this side is boolean logic with no memory (`AND_COND` 72 / `OR_COND` 71).
#[derive(Debug, Clone, PartialEq)]
pub enum CondExpr {
    /// `|` — `OR_COND` (71).
    Or(Box<CondExpr>, Box<CondExpr>),
    /// `&` — `AND_COND` (72).
    And(Box<CondExpr>, Box<CondExpr>),
    /// A built-in predicate or signal: `context(...)`, `on_talk(...)`, `passed(...)`, …
    Verb(CondVerb),
    /// A bare name (`REF_COND`, 84) or a comparison against a counter.
    ///
    /// `counter_x > 5` is the comparison form; `counter_x` alone is the reference form, whose
    /// truth is the counter/condition it names. ⚠️ The dispatcher `sub_603840` sends INTEGER here
    /// too, so `5 > counter_x` is syntactically legal — the corpus contains none.
    Test {
        left: Operand,
        compare: Option<(RelOp, Operand)>,
    },
}

/// The six comparison operators, tokens 167..=171 plus `=`.
///
/// ⚠️ There is no `==`: equality is the single `=` (token 127, `EQUALS`), the same lexeme that
/// introduces a declaration body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelOp {
    /// `>` — `GREATER_COND` (78)
    Greater,
    /// `<` — `LESS_COND` (79)
    Less,
    /// `=` — `EQUAL_COND` (80)
    Equal,
    /// `<=` — `LESSEQUAL_COND` (81)
    LessEqual,
    /// `>=` — `GREATEREQUAL_COND` (82)
    GreaterEqual,
    /// `!=` — `NOTEQUAL_COND` (83)
    NotEqual,
}

/// A built-in condition/signal verb with its arity-checked arguments.
/// Rows: [`super::parse::COND_VERBS`], from the 20-way dispatcher `sub_603840`.
#[derive(Debug, Clone, PartialEq)]
pub struct CondVerb {
    pub kind: CondVerbKind,
    pub args: Vec<Arg>,
}

impl CondVerb {
    #[must_use]
    pub fn ident(&self, index: usize) -> Option<&str> {
        self.args.get(index)?.as_ident()
    }

    #[must_use]
    pub fn int(&self, index: usize) -> Option<i64> {
        self.args.get(index)?.as_int()
    }
}

/// Which condition verb.
///
/// ⚠️ The six `on_*` entries are SIGNALS, not states: the original raises them to 1, notifies, and
/// drops them back to 0 in the same call (`sub_62E2A0`). Two signals joined by `&` never coincide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CondVerbKind {
    /// `completed(<quest>)` → `COMPLETED_QUEST_COND` (73)
    CompletedQuest,
    /// `failed(<quest>)` → `FAILED_QUEST_COND` (74)
    FailedQuest,
    /// `started(<quest>)` → `STARTED_QUEST_COND` (75)
    StartedQuest,
    /// `passed(<quest>)` → `PASSED_QUEST_COND` (76). ⚠️ `passed` ≠ `completed`: "finished with any
    /// outcome".
    PassedQuest,
    /// `not_started(<quest>)` → `NOTSTARTED_QUEST_COND` (77)
    NotStartedQuest,
    /// `hero(<name>)` → `HAVEHERO_COND` (85)
    Hero,
    /// `nohero(<name>)` → `NOHERO_COND` (86)
    NoHero,
    /// `episode(N)` → `EPISODE_COND` (87)
    Episode,
    /// `context(<level>[, <phase>])` → `CONTEXT_COND` (88). The second argument is the PHASE.
    Context,
    /// `completed(<taskExpr>)` → `COMPLETED_TASK_COND` (89)
    CompletedTask,
    /// `failed(<taskExpr>)` → `FAILED_TASK_COND` (90)
    FailedTask,
    /// `notcompleted(<taskExpr>)` → `NOTCOMPLETED_TASK_COND` (91)
    NotCompletedTask,
    /// `alive(<name>)` → `ALIVE_COND` (92)
    Alive,
    /// `dead(<name>)` → `DEAD_COND` (93)
    Dead,
    /// `on_kill(<name>)` → `ONKILL_SIGNAL` (118)
    OnKill,
    /// `on_dead(<name>)` → `ONDEAD_SIGNAL` (119)
    OnDead,
    /// `on_use(<name>[, <who>])` → `ONUSE_SIGNAL` (120)
    OnUse,
    /// `on_talk(<name>)` → `ONTALK_SIGNAL` (121)
    OnTalk,
    /// `on_start_turn` → `ONSTURN_SIGNAL` (122). No parentheses.
    OnStartTurn,
    /// `on_end_turn` → `ONETURN_SIGNAL` (123). No parentheses.
    OnEndTurn,
    /// `on_leave_level(<level>[, <who>])` → `ONLEAVELEVEL_SIGNAL` (124)
    OnLeaveLevel,
}

// ---------------------------------------------------------------------------
// task expressions -- the completion criterion of a quest
// ---------------------------------------------------------------------------

/// A task expression. ≙ `sub_61A400` → `sub_61AFF0`.
///
/// ⚠️ This is NOT an operator expression: it is a bare LIST of primitives with no separator and no
/// parentheses, and every member must be satisfied —
/// `task : dead(andre) dead(max) dead(rocky) dead(aaron);` (`_tom.act:65`). The loop rule
/// `sub_61AFF0` accepts tokens 157..=190 only, and `(` (155) is outside that window, so a
/// parenthesised task expression is a syntax error in the original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskExpr {
    pub parts: Vec<TaskPrim>,
}

/// One member of a [`TaskExpr`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskPrim {
    /// A built-in task verb.
    Verb(TaskVerb),
    /// `REF_TASK` (64): a reference to a task declared by name.
    Ref(String),
}

/// A built-in task verb. Rows: [`super::parse::TASK_VERBS`], dispatcher `sub_603F90`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskVerb {
    pub kind: TaskVerbKind,
    /// Always identifiers: no task verb takes a number.
    pub args: Vec<String>,
}

/// Which task verb.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TaskVerbKind {
    /// `bring(<item>, <who>)` → `BRING_TASK` (59)
    Bring,
    /// `bring2(<item>, <who>)` → `BRING2_TASK` (60)
    Bring2,
    /// `kill(<who>)` → `KILL_TASK` (61). ⚠️ ONE argument; the ACTION `kill` takes two.
    Kill,
    /// `dead(<who>)` → `DEAD_TASK` (62)
    Dead,
    /// `stub` → `STUB_TASK` (63). No parentheses.
    Stub,
    /// `alive(<who>)` → `ALIVE_TASK` (65)
    Alive,
    /// `talk(<who>)` → `TALK_TASK` (66)
    Talk,
    /// `talk2(<who>)` → `TALK2_TASK` (67)
    Talk2,
    /// `eliminate(<faction>, <level>)` → `ELIMINATE_TASK` (68)
    Eliminate,
}

// ---------------------------------------------------------------------------
// declarations
// ---------------------------------------------------------------------------

/// One top-level declaration.
///
/// All six live in one namespace shared by every `.act` file: the original parses the whole
/// directory into a single registry and resolves names in a separate pass afterwards
/// (`sub_5C8420`), so a file may reference a name declared in another file, before or after it.
#[derive(Debug, Clone, PartialEq)]
pub enum Decl {
    /// `counter NAME;` → `COUNTER_DEFINE` (111)
    Counter(CounterDef),
    /// `condition NAME = <cond>;` → `COND_DEFINE` (69). Never used in live shipped data.
    Condition(ConditionDef),
    /// `task [NAME] = <task>;` → `TASK_DEFINE` (57). Never used at top level in shipped data.
    Task(TaskDef),
    /// `trigger`/`strigger NAME = <cond> : <act>;` → `TRIGGER_DEFINE` (94) / `STRIGGER_DEFINE` (95)
    Trigger(TriggerDef),
    /// `quest NAME = <fields> .` → `QUEST_DEFINE` (96)
    Quest(QuestDef),
    /// `NAME = <act>;` → `ACT_DEFINE` (4)
    Act(ActDef),
}

impl Decl {
    /// The declared name. Names are matched case-insensitively when resolved (`sub_5C97D0`
    /// lowercases the key), but stored here exactly as written.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        match self {
            Decl::Counter(def) => Some(&def.name),
            Decl::Condition(def) => Some(&def.name),
            Decl::Task(def) => def.name.as_deref(),
            Decl::Trigger(def) => Some(&def.name),
            Decl::Quest(def) => Some(&def.name),
            Decl::Act(def) => Some(&def.name),
        }
    }

    /// Which of the six kinds this is — the axis the corpus gate counts along.
    #[must_use]
    pub fn kind(&self) -> DeclKind {
        match self {
            Decl::Counter(_) => DeclKind::Counter,
            Decl::Condition(_) => DeclKind::Condition,
            Decl::Task(_) => DeclKind::Task,
            Decl::Trigger(def) if def.saved => DeclKind::Strigger,
            Decl::Trigger(_) => DeclKind::Trigger,
            Decl::Quest(_) => DeclKind::Quest,
            Decl::Act(_) => DeclKind::Act,
        }
    }
}

/// The declaration kinds, counted separately for `trigger` and `strigger` because those are two
/// different imaginary tokens (94 and 95) and two different runtime classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DeclKind {
    Counter,
    Condition,
    Task,
    Trigger,
    Strigger,
    Quest,
    Act,
}

/// `counter [disabled] NAME [= INTEGER] { (inc|dec) : <cond> ; } ;` ≙ `sub_604F30`.
#[derive(Debug, Clone, PartialEq)]
pub struct CounterDef {
    pub name: String,
    /// `counter disabled X` — `COUNTER_DISABLED` (114). Zero occurrences in shipped data.
    pub disabled: bool,
    /// `= N`. Absent in every shipped counter, which is why the initial value must come from the
    /// runtime and not from a guess made here.
    pub initial: Option<i64>,
    /// `inc :`/`dec :` clauses — `INC_COUNTER` (112) / `DEC_COUNTER` (113). Zero in shipped data.
    pub clauses: Vec<CounterClause>,
}

/// One `inc :`/`dec :` clause of a counter.
#[derive(Debug, Clone, PartialEq)]
pub struct CounterClause {
    /// `true` for `inc`, `false` for `dec`.
    pub increment: bool,
    pub condition: CondExpr,
}

/// `condition NAME = <cond> ;` ≙ `sub_6042C0`.
#[derive(Debug, Clone, PartialEq)]
pub struct ConditionDef {
    pub name: String,
    pub condition: CondExpr,
}

/// `task [NAME] = <task> ;` ≙ `sub_619AF0`. The name is optional in the grammar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDef {
    pub name: Option<String>,
    pub task: TaskExpr,
}

/// `trigger`/`strigger NAME = <cond> : <act> ;` ≙ `sub_61B200`.
#[derive(Debug, Clone, PartialEq)]
pub struct TriggerDef {
    pub name: String,
    /// `true` for `strigger` — the "saved" variant, which fires once and remembers it.
    pub saved: bool,
    pub condition: CondExpr,
    pub action: ActExpr,
}

/// `NAME = <act> ;` ≙ `sub_5FE5C0` — a named act, referenced from triggers and other acts.
#[derive(Debug, Clone, PartialEq)]
pub struct ActDef {
    pub name: String,
    pub action: ActExpr,
}

/// `quest NAME [disabled] = <fields> .` ≙ `sub_611300`.
#[derive(Debug, Clone, PartialEq)]
pub struct QuestDef {
    pub name: String,
    /// `QUEST_DISABLED` (101). Zero occurrences in shipped data.
    pub disabled: bool,
    /// The fields in source order; the grammar imposes no order and allows repeats.
    pub fields: Vec<QuestField>,
}

/// One field of a quest body. ≙ the 13-way dispatcher `sub_614470`.
#[derive(Debug, Clone, PartialEq)]
pub enum QuestField {
    /// `task :` — `QUEST_TASK_DEFINE` (97): the completion criterion.
    Task(TaskExpr),
    /// `start_task :` — `QUEST_START_TASK_DEFINE` (98): what hands the quest out.
    StartTask(TaskExpr),
    /// `end_task :` — `QUEST_END_TASK_DEFINE` (99): what closes it.
    EndTask(TaskExpr),
    /// `remind :` — `QUEST_REMIND_TASK_DEFINE` (100).
    Remind(CondExpr),
    /// `holder :` — `QUEST_HOLDER_DEFINE` (102): the character who owns the quest.
    Holder(String),
    /// `depends_on :` — `QUEST_DEPENDENCY` (110).
    DependsOn(CondExpr),
    /// `on <hook> :` — one of the seven handler fields.
    On(QuestHook, ActExpr),
}

/// Which `on` handler. ⚠️ Seven, not six: `pre_success` is real and has 9 live occurrences.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QuestHook {
    /// `on start` — `QUEST_ON_START_ACT` (103)
    Start,
    /// `on success` — `QUEST_ON_SUCCEED_ACT` (104)
    Success,
    /// `on failure` — `QUEST_ON_FAIL_ACT` (105)
    Failure,
    /// `on remind` — `QUEST_ON_REMIND_ACT` (106)
    Remind,
    /// `on complons` / `on completed_on_start` — `QUEST_ON_COMPLETED_ON_START_ACT` (107): the task
    /// was already satisfied when the quest was handed out.
    CompletedOnStart,
    /// `on failons` / `on failed_on_start` — `QUEST_ON_FAILED_ON_START_ACT` (108).
    FailedOnStart,
    /// `on pre_success` — `QUEST_ON_PRE_SUCCEED` (109).
    PreSuccess,
}

// ---------------------------------------------------------------------------
// the parsed file
// ---------------------------------------------------------------------------

/// One parsed `.act` file: the declarations that survived, and a note per declaration that did not.
///
/// ⚠️ **Deliberate divergence, argued in [`super::parse`]:** the original drops a malformed
/// declaration in complete silence (`Parser::reportError` is `nullsub_2`, and the image holds no
/// ANTLR diagnostic string at all). The port keeps the original's RECOVERY — the declaration is
/// dropped, parsing continues with the next one — but records what it dropped in [`Self::skipped`]
/// so the port can log it. Losing data with no trace is a defect this project has paid for before.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Script {
    pub decls: Vec<Decl>,
    pub skipped: Vec<Skipped>,
}

impl Script {
    /// Is this file entirely comment and whitespace? 35 of the 53 shipped files are.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.decls.is_empty() && self.skipped.is_empty()
    }

    /// How many declarations of one kind this file holds — the corpus gate's unit of measure.
    #[must_use]
    pub fn count(&self, kind: DeclKind) -> usize {
        self.decls.iter().filter(|decl| decl.kind() == kind).count()
    }
}

/// A declaration the parser dropped, with enough context to log it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    /// 1-based line of the token that failed to match.
    pub line: u32,
    /// 1-based column of that token.
    pub column: u32,
    /// What was expected and what was found, in the port's own words — the original prints
    /// nothing, so nothing here can be diffed against it.
    pub message: String,
    /// How many tokens the recovery threw away, the first offending one included.
    pub dropped_tokens: usize,
}
