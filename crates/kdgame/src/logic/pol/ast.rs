//! Синтаксическое дерево `.act`: то, что строит [`super::parse()`] и читают все модули `PoL::`.
//! Оригинал — двухпроходная грамматика ANTLR 2.7: проход один (`ActScriptParser`, `script` =
//! `sub_6105E0`) строит дерево с корнями поддеревьев — «мнимыми» токенами 4..=125 (`ACT_DEFINE`,
//! `TRIGGER_DEFINE`, `SEQUENTIAL_ACT`, `SAY_ACT`, `OR_COND`, …); проход два (`ActTreeParser`,
//! `sub_5EA860`) создаёт рантайм-объекты `PoL::*`. Модуль — выход прохода один. Узел несёт номер
//! мнимого токена оригинала (`Node`, столбец `node` таблиц сигнатур) — дамп сверяется с
//! `off_7097F8` (264 записи).
//!
//! # Два оператора, одно написание, два смысла
//!
//! `&` и `|` по разные стороны `:` значат разное, и дерево различает это ТИПАМИ, не флагом: слева —
//! условие ([`CondExpr::And`]/[`CondExpr::Or`], обычная логика без памяти), справа — акт
//! ([`ActExpr::Sequential`]/[`ActExpr::Parallel`], ВРЕМЕННАЯ композиция: один за другим /
//! одновременно). `ActExpr` и `CondExpr` — разные enum, взаимно неподставимые.

/// Операнд теста счётчика или аргумента глагола: выражений в языке нет, только идентификаторы и числа.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operand {
    /// `IDENTIFIER` (token 165) — a counter, quest, entity, zone or phrase name.
    Ident(String),
    /// `INTEGER` (token 166). The sign is part of the literal: `exp(-500)` lexes as one token.
    Int(i64),
}

impl Operand {}

/// Один аргумент глагола.
/// Лексем аргумента три — `IDENTIFIER`, число, `STRING` — и два места вложенного выражения
/// (`sscene(actExpr)`, `report(actExpr)`, `completed(taskExpr)`).
/// `Str` в данных не встречается: принимает его только `print`, а `print` в `.act` нет.
#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Ident(String),
    Int(i64),
    /// `FLOATTYPE` (token 245). Accepted only by `wait`, `cam`/`camspline` and `inc`/`dec`.
    Float(f64),
    /// `STRING` (token 246), `print` only.
    Str(String),
    QuestMsg(QuestMsg),
    Act(Box<ActExpr>),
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

/// Шесть сообщений `qsend`, токены 239..=244.
/// ⚠️ Шесть, а не два: таблица имён токенов рекона даёт `quest_task_*`, `quest_start_task_*`,
/// `quest_end_task_*`, у каждого половины `completed`/`failed`.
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

// action expressions -- the right-hand side of `:`

/// Выражение акта: правая часть триггера, поля `on <hook>` квеста или именованного акта. ≙
/// `sub_5FE970` (обёртка) → `sub_60F270` (`|`) → `sub_617CD0` (`&`) → `sub_60FC40` (скобки). ⚠️ `&`
/// связывает ТУЖЕ `|`, оба ПРАВОассоциативны: `a & b | c & d` = `Parallel(Sequential(a, b),
/// Sequential(c, d))`, `a & b & c` = `Sequential(a, Sequential(b, c))`. Вложенность наблюдаема:
/// обратная разберёт все файлы кампании и сыграет её в неверном порядке.
#[derive(Debug, Clone, PartialEq)]
pub enum ActExpr {
    /// `|` — `PARALLEL_ACT` (node 6): start both, finish when the last TERMINATING child does.
    Parallel(Box<ActExpr>, Box<ActExpr>),
    /// `&` — `SEQUENTIAL_ACT` (node 7): run the left one, then the right one.
    Sequential(Box<ActExpr>, Box<ActExpr>),
    Verb(ActVerb),
    Ref(ActRef),
}

/// `IDENT [ "(" (IDENT|INTEGER) { "," (IDENT|INTEGER) } ")" ]` на месте акта — вызов именованного
/// акта ≙ `sub_616A60` → `sub_608970`.
/// В данных все ссылки голые; список аргументов — грамматика, которой данные не пользуются.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActRef {
    pub name: String,
    pub args: Vec<Operand>,
}

/// Встроенный глагол акта с проверенной арностью.
/// Арность и типы — из [`super::parse::ACT_VERBS`] (строка на правило 46-стороннего диспетчера
/// `sub_6030B0`); несовпавший вызов — ошибка разбора, объявление отбрасывается (как у оригинала,
/// молча).
#[derive(Debug, Clone, PartialEq)]
pub struct ActVerb {
    pub kind: ActVerbKind,
    pub args: Vec<Arg>,
}

impl ActVerb {
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn ident(&self, index: usize) -> Option<&str> {
        self.args.get(index)?.as_ident()
    }

    #[must_use]
    #[cfg(test)]
    pub fn int(&self, index: usize) -> Option<i64> {
        self.args.get(index)?.as_int()
    }
}

/// Какой глагол акта; doc варианта — имя мнимого токена в `off_7097F8`.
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
    /// Не глагол скрипта: событие журнала «тело X вступило в отряд» (≙ событие состава kind 9,
    /// `sub_556470`), которым `add_hero` поднимает `hero(X)` только по реальному вступлению.
    HeroJoined,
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
    /// `kdr_face(who, target)` — глагол порта: все тела `who` поворачиваются к телу `target`
    /// ([`crate::logic::pol::act_port`]).
    KdrFace,
    /// `kdr_place(who, x, y)` — глагол порта: тела `who` по очереди на свободные клетки столбцов
    /// по пять от `(x, y)`.
    KdrPlace,
    /// `kdr_surround(who, target)` — глагол порта: тела `who` идут шагом к шести клеткам вокруг
    /// `target`.
    KdrSurround,
    /// `kdr_runto(who, target)` — глагол порта: `who` бежит к клетке тела `target` или к месту его
    /// смерти.
    KdrRunTo,
    /// `kdr_vanish(who, heroes|traders)` — глагол порта: `disappear(who)` плюс запись имени в список
    /// убитых героев или торговцев — тело больше не расставляется до конца партии.
    KdrVanish,
}

// condition expressions -- the left-hand side of `:`

/// Выражение условия (или сигнала): левая часть триггера, поля `remind`/`depends_on` квеста или
/// клаузы счётчика. ≙ `sub_604680` (обёртка) → `sub_60EEF0` (`|`) → `sub_6008C0` (`&`) →
/// `sub_60FF70` (скобки).
/// Приоритет как у [`ActExpr`]; здесь булева логика без памяти (`AND_COND` 72 / `OR_COND` 71).
#[derive(Debug, Clone, PartialEq)]
pub enum CondExpr {
    /// `|` — `OR_COND` (71).
    Or(Box<CondExpr>, Box<CondExpr>),
    /// `&` — `AND_COND` (72).
    And(Box<CondExpr>, Box<CondExpr>),
    /// A built-in predicate or signal: `context(...)`, `on_talk(...)`, `passed(...)`, …
    Verb(CondVerb),
    /// Голое имя (`REF_COND`, 84) или сравнение со счётчиком: `counter_x > 5` — сравнение,
    /// `counter_x` — ссылка.
    /// ⚠️ Диспетчер `sub_603840` пускает сюда и INTEGER, так что `5 > counter_x` синтаксически
    /// законно (в данных нет).
    Test {
        left: Operand,
        compare: Option<(RelOp, Operand)>,
    },
}

/// Шесть операторов сравнения, токены 167..=171 плюс `=`.
/// ⚠️ `==` нет: равенство — одиночное `=` (токен 127, `EQUALS`), та же лексема, что открывает тело
/// объявления.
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

/// Встроенный глагол условия/сигнала с проверенной арностью; строки — [`super::parse::COND_VERBS`]
/// из 20-стороннего диспетчера `sub_603840`.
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

/// Какой глагол условия.
/// ⚠️ Шесть `on_*` — СИГНАЛЫ, не состояния: оригинал поднимает их в 1, уведомляет и роняет в 0 в
/// том же вызове (`sub_62E2A0`); два сигнала через `&` не совпадают.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CondVerbKind {
    /// `completed(<quest>)` → `COMPLETED_QUEST_COND` (73)
    CompletedQuest,
    /// `failed(<quest>)` → `FAILED_QUEST_COND` (74)
    FailedQuest,
    /// `started(<quest>)` → `STARTED_QUEST_COND` (75)
    StartedQuest,
    /// `passed(<quest>)` → `PASSED_QUEST_COND` (76). ⚠️ `passed` ≠ `completed`: «закончен с любым исходом».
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

// task expressions -- the completion criterion of a quest

/// Выражение задачи ≙ `sub_61A400` → `sub_61AFF0`. ⚠️ Это НЕ операторное выражение, а голый СПИСОК
/// примитивов без разделителей и скобок, выполнить надо каждый: `task : dead(andre) dead(max)
/// dead(rocky) dead(aaron);` (`_tom.act:65`). Цикл `sub_61AFF0` принимает только токены 157..=190,
/// `(` (155) вне окна — задача в скобках в оригинале ошибка синтаксиса.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskExpr {
    pub parts: Vec<TaskPrim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskPrim {
    Verb(TaskVerb),
    /// `REF_TASK` (64): a reference to a task declared by name.
    Ref(String),
}

/// A built-in task verb. Rows: [`super::parse::TASK_VERBS`], dispatcher `sub_603F90`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskVerb {
    pub kind: TaskVerbKind,
    pub args: Vec<String>,
}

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

// declarations

/// Объявление верхнего уровня.
/// Все шесть видов живут в одном пространстве имён на все `.act`: оригинал разбирает весь каталог в
/// один реестр и разрешает имена отдельным проходом (`sub_5C8420`),
/// так что файл может ссылаться на имя из другого файла, до или после него.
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
    /// Объявленное имя. При разрешении имена сравниваются без учёта регистра (`sub_5C97D0` приводит
    /// ключ к нижнему), хранятся как написано.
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

/// Виды объявлений; `trigger` и `strigger` считаются отдельно — это два мнимых токена (94 и 95) и
/// два класса рантайма.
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
    /// `= N`. Нет ни у одного счётчика кампании, поэтому начальное значение обязан давать рантайм,
    /// а не догадка отсюда.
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

/// Один разобранный `.act`: уцелевшие объявления и заметка о каждом отброшенном. ОТСТУПЛЕНИЕ:
/// оригинал отбрасывает битое объявление в полной тишине (`Parser::reportError` = `nullsub_2`,
/// диагностических строк ANTLR в образе нет); порт сохраняет РЕКАВЕРИ (объявление отброшено, разбор
/// идёт дальше), но записывает отброшенное в [`Self::skipped`] для лога: потеря данных без следа —
/// дефект, за который проект уже платил.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Script {
    pub decls: Vec<Decl>,
    pub skipped: Vec<Skipped>,
}

impl Script {
    /// Файл целиком из комментариев и пробелов? Таких 35 из 53.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn is_empty(&self) -> bool {
        self.decls.is_empty() && self.skipped.is_empty()
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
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
    /// Что ожидалось и что найдено, словами порта (оригинал не печатает ничего, сверять не с чем).
    pub message: String,
    /// How many tokens the recovery threw away, the first offending one included.
    pub dropped_tokens: usize,
}
