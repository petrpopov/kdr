//! Сборка дерева актов: `ActResolver`, `ActMap`, `build*` и ключевые слова глаголов.

use super::*;

// building acts out of the syntax tree

/// Where [`build`] looks up `REF_ACT` names.
///
/// The registry itself is another task; this is the seam. Names are matched case-insensitively,
/// because the original lowercases the key before the lookup (`sub_5C97D0`).
pub trait ActResolver {
    /// The action expression declared under `name`, if any.
    fn resolve(&self, name: &str) -> Option<&ActExpr>;
}

/// A resolver that knows nothing — the right one until the registry exists.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoActs;

impl ActResolver for NoActs {
    fn resolve(&self, _name: &str) -> Option<&ActExpr> {
        None
    }
}

/// The simplest possible registry: named acts in a map, keyed case-insensitively.
#[derive(Debug, Clone, Default)]
pub struct ActMap {
    pub(super) by_name: HashMap<String, ActExpr>,
}

impl ActMap {
    /// An empty map.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Declare a named act, replacing any earlier one of the same name.
    pub fn insert(&mut self, name: &str, action: ActExpr) {
        self.by_name.insert(name.to_lowercase(), action);
    }

    /// How many names are declared.
    #[must_use]
    pub fn len(&self) -> usize {
        self.by_name.len()
    }

    /// Are there no names at all?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
}

impl ActResolver for ActMap {
    fn resolve(&self, name: &str) -> Option<&ActExpr> {
        self.by_name.get(&name.to_lowercase())
    }
}

/// Turn a parsed action expression into the object tree the scheduler runs.
///
/// `&` and `|` chains are FLATTENED into one composite each, the way the original's `vector<Act*>`
/// holds them: the parser's tree is binary and right-associative, and nesting
/// `Sequential(a, Sequential(b, c))` would behave identically frame for frame — flattening only
/// makes the `sub_633BC0` guard count the same children the original counts.
#[must_use]
pub fn build(expr: &ActExpr, resolver: &dyn ActResolver) -> Box<dyn Act> {
    build_at(expr, resolver, 0)
}

pub(super) fn build_at(expr: &ActExpr, resolver: &dyn ActResolver, depth: usize) -> Box<dyn Act> {
    match expr {
        ActExpr::Sequential(..) => {
            let mut children = Vec::new();
            flatten(expr, resolver, depth, &mut children, true);
            Box::new(SequentialAct::new(children))
        }
        ActExpr::Parallel(..) => {
            let mut children = Vec::new();
            flatten(expr, resolver, depth, &mut children, false);
            Box::new(ParallelAct::new(children))
        }
        ActExpr::Verb(call) => build_verb(call, resolver, depth),
        ActExpr::Ref(reference) => match resolver.resolve(&reference.name) {
            Some(target) if depth < MAX_REF_DEPTH => build_at(target, resolver, depth + 1),
            _ => Box::new(UnresolvedRefAct {
                name: reference.name.clone(),
                started: false,
                done: false,
            }),
        },
    }
}

/// Collect one right-associative chain of the same operator into a flat child list.
pub(super) fn flatten(
    expr: &ActExpr,
    resolver: &dyn ActResolver,
    depth: usize,
    out: &mut Vec<Box<dyn Act>>,
    sequential: bool,
) {
    let halves = match expr {
        ActExpr::Sequential(left, right) if sequential => Some((left, right)),
        ActExpr::Parallel(left, right) if !sequential => Some((left, right)),
        _ => None,
    };
    match halves {
        Some((left, right)) => {
            flatten(left, resolver, depth, out, sequential);
            flatten(right, resolver, depth, out, sequential);
        }
        None => out.push(build_at(expr, resolver, depth)),
    }
}

pub(super) fn build_verb(call: &ActVerb, resolver: &dyn ActResolver, depth: usize) -> Box<dyn Act> {
    match (call.kind, nested(call)) {
        (ActVerbKind::SScene, Some(inner)) => {
            Box::new(SceneAct::new(build_at(inner, resolver, depth)))
        }
        (ActVerbKind::Report, Some(inner)) => {
            Box::new(ReportAct::new(build_at(inner, resolver, depth)))
        }
        _ => Box::new(LeafAct::new(call)),
    }
}

pub(super) fn nested(call: &ActVerb) -> Option<&ActExpr> {
    call.args.iter().find_map(|arg| match arg {
        Arg::Act(inner) => Some(inner.as_ref()),
        _ => None,
    })
}

// spelling

/// The call as the script writes it: `disappear(controller)`, `run(specops_2,28,36)`, `wingame`.
#[must_use]
pub fn call_text(kind: ActVerbKind, args: &[Arg]) -> String {
    let mut text = String::from(verb_keyword(kind));
    if !args.is_empty() {
        text.push('(');
        for (index, arg) in args.iter().enumerate() {
            if index > 0 {
                text.push(',');
            }
            text.push_str(&arg_text(arg));
        }
        text.push(')');
    }
    text
}

pub(super) fn arg_text(arg: &Arg) -> String {
    match arg {
        Arg::Ident(name) => name.clone(),
        Arg::Int(value) => value.to_string(),
        Arg::Float(value) => value.to_string(),
        Arg::Str(value) => format!("\"{value}\""),
        Arg::QuestMsg(msg) => quest_msg_keyword(*msg).to_owned(),
        Arg::Act(_) => "<act>".to_owned(),
        Arg::Task(_) => "<task>".to_owned(),
    }
}

/// The keyword that spells this verb.
///
/// Written out as a match on purpose: it is the one place in this module that has to name every
/// verb, so a verb added to [`ActVerbKind`] stops compiling here instead of quietly acquiring a
/// blank name. A unit test checks every arm against [`KEYWORDS`](super::lex::KEYWORDS), which is
/// the lexer's own table.
#[must_use]
pub const fn verb_keyword(kind: ActVerbKind) -> &'static str {
    match kind {
        ActVerbKind::Walk => "walk",
        ActVerbKind::Run => "run",
        ActVerbKind::Crawl => "crawl",
        ActVerbKind::WalkZ => "walkz",
        ActVerbKind::RunZ => "runz",
        ActVerbKind::CrawlZ => "crawlz",
        ActVerbKind::Level => "level",
        ActVerbKind::WinGame => "wingame",
        ActVerbKind::LooseGame => "loosegame",
        ActVerbKind::Wait => "wait",
        ActVerbKind::QSend => "qsend",
        ActVerbKind::SScene => "sscene",
        ActVerbKind::Inc => "inc",
        ActVerbKind::Dec => "dec",
        ActVerbKind::CamFocus => "camfocus",
        ActVerbKind::EnableCounter => "enable_counter",
        ActVerbKind::DisableCounter => "disable_counter",
        ActVerbKind::Exp => "exp",
        ActVerbKind::Money => "money",
        ActVerbKind::Report => "report",
        ActVerbKind::Pulse => "pulse",
        ActVerbKind::Give => "give",
        ActVerbKind::Add => "add",
        ActVerbKind::Reset => "reset",
        ActVerbKind::AddRank => "add_rank",
        ActVerbKind::AddHero => "add_hero",
        ActVerbKind::RemoveHero => "remove_hero",
        ActVerbKind::Phase => "phase",
        ActVerbKind::ForceAddHero => "force_add_hero",
        ActVerbKind::EnableLevel => "enable_level",
        ActVerbKind::DisableLevel => "disable_level",
        ActVerbKind::Disappear => "disappear",
        ActVerbKind::CamSet => "camset",
        ActVerbKind::CamSpline => "camspline",
        ActVerbKind::Cam => "cam",
        ActVerbKind::Movie => "movie",
        ActVerbKind::Spawn => "spawn",
        ActVerbKind::SpawnZ => "spawnz",
        ActVerbKind::Destruct => "destruct",
        ActVerbKind::Shoot => "shoot",
        ActVerbKind::Die => "die",
        ActVerbKind::Kill => "kill",
        ActVerbKind::AddRec => "addrec",
        ActVerbKind::EraseRec => "eraserec",
        ActVerbKind::Say => "say",
        ActVerbKind::Open => "open",
        ActVerbKind::Close => "close",
        ActVerbKind::AddNews => "add_news",
        ActVerbKind::CamFollow => "camfollow",
        ActVerbKind::Alignment => "alignment",
        ActVerbKind::Print => "print",
    }
}

/// The keyword of one `qsend` message, tokens 239..=244.
#[must_use]
pub const fn quest_msg_keyword(msg: QuestMsg) -> &'static str {
    match msg {
        QuestMsg::TaskCompleted => "quest_task_completed",
        QuestMsg::TaskFailed => "quest_task_failed",
        QuestMsg::StartTaskCompleted => "quest_start_task_completed",
        QuestMsg::StartTaskFailed => "quest_start_task_failed",
        QuestMsg::EndTaskCompleted => "quest_end_task_completed",
        QuestMsg::EndTaskFailed => "quest_end_task_failed",
    }
}
