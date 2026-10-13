//! Сборка дерева актов: `ActResolver`, `ActMap`, `build*` и ключевые слова глаголов.

use super::*;

/// Поиск `REF_ACT`-имён для [`build()`]; имена сравниваются без учёта регистра (оригинал приводит
/// ключ к нижнему, `sub_5C97D0`).
pub trait ActResolver {
    fn resolve(&self, name: &str) -> Option<&ActExpr>;
}

#[derive(Debug, Clone, Copy, Default)]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub struct NoActs;

impl ActResolver for NoActs {
    fn resolve(&self, _name: &str) -> Option<&ActExpr> {
        None
    }
}

/// Простейший реестр: именованные акты в карте.
#[derive(Debug, Clone, Default)]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub struct ActMap {
    pub(super) by_name: HashMap<String, ActExpr>,
}

impl ActMap {
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn new() -> Self {
        Self::default()
    }

    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn insert(&mut self, name: &str, action: ActExpr) {
        self.by_name.insert(name.to_lowercase(), action);
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
}

impl ActResolver for ActMap {
    fn resolve(&self, name: &str) -> Option<&ActExpr> {
        self.by_name.get(&name.to_lowercase())
    }
}

/// Превращает разобранное выражение в дерево объектов для планировщика.
///
/// Цепочки `&` и `|` СПЛЮЩИВАЮТСЯ в один составной акт (как `vector<Act*>` оригинала); поведение
/// кадр в кадр то же,
/// но защита `sub_633BC0` считает тех же детей, что и оригинал.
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

/// Ключевое слово глагола. `match` расписан намеренно: новый `ActVerbKind` не скомпилируется без имени;
/// тест сверяет каждую ветку с `KEYWORDS`.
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
        ActVerbKind::HeroJoined => "hero_joined",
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
        ActVerbKind::KdrFace => "kdr_face",
        ActVerbKind::KdrPlace => "kdr_place",
        ActVerbKind::KdrSurround => "kdr_surround",
        ActVerbKind::KdrRunTo => "kdr_runto",
        ActVerbKind::KdrVanish => "kdr_vanish",
    }
}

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
