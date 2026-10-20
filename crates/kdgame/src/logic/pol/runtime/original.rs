//! Перенос скриптовой кампании из сейва оригинала (`logic_scr_scenes`, `logic_news`,
//! `logic_diary`) в живую среду порта.
//!
//! Оригинал хранит узлы ПО ИМЕНИ с типом и телом ([`crate::logic::saves::msav::scripts`]); порт
//! хранит счётчики и триггеры поимённо, а условия, квесты и задачи — поиндексно. Имя узла у
//! оригинала собирается из имени объявления и пути по дереву (`husky_revenge:start:0`,
//! `job_join_call:condition:right:left`); тот же путь можно пройти по реестру порта, и узлы
//! сопоставляются ПО ИМЕНИ, а не по порядку: скрипты КДР правят часть объявлений
//! (`__sys.act`, добавочный файл), порядок узлов у оригинала и у порта из-за этого разный.
//! Узел порта без пары в сейве остаётся свежим, узел сейва без пары в порте перечисляется.

use super::*;
use crate::logic::pol::cond::{CondId, CondKind};
use crate::logic::pol::counter::CounterNode;
use crate::logic::pol::journal::QuestEntry;
use crate::logic::pol::quest::{QuestState, QuestTaskSlot};
use crate::logic::pol::task::{TaskKind, TaskNodeId, TaskState, Watched};
use crate::logic::saves::msav::scripts::{kind, Campaign, Node};
use std::collections::{BTreeMap, HashMap};

/// Что перенесено.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct OriginalReport {
    pub counters: usize,
    pub triggers: usize,
    pub conditions: usize,
    pub quests: usize,
    pub tasks: usize,
    /// Сколько условий, квестов и задач порта не нашли пары в сейве (остались свежими).
    pub fresh: usize,
    /// Узлы сейва, у которых в порте нет пары, и узлы с несовпавшим классом: не ошибка.
    pub unmatched: Vec<String>,
}

fn state_of(code: u32) -> TaskState {
    match code {
        1 => TaskState::Completed,
        2 => TaskState::Failed,
        _ => TaskState::NotCompleted,
    }
}

fn quest_state_of(code: u32) -> QuestState {
    match code {
        1 => QuestState::Started,
        2 => QuestState::ReadyToPass,
        3 => QuestState::Passed,
        4 => QuestState::Failed,
        5 => QuestState::TaskDone,
        6 => QuestState::Completed,
        7 => QuestState::ReadyToFail,
        8 => QuestState::ReadyToPassBad,
        9 => QuestState::Destroyed,
        _ => QuestState::NotStarted,
    }
}

/// Класс узла оригинала, которым был бы условный узел порта; `None` — у такого вида нет
/// отдельного узла в потоке (константы порта).
fn original_kind(node: &CondKind) -> Option<u32> {
    use crate::logic::pol::signal::SignalKind;
    Some(match node {
        CondKind::Alive { .. } => kind::ALIVE_CONDITION,
        CondKind::And { .. } => kind::AND_CONDITION,
        CondKind::Compare { .. } => kind::COMPARE_CONDITION,
        CondKind::Context { .. } => kind::CONTEXT_CONDITION,
        CondKind::Episode { .. } => kind::EPISODE_CONDITION,
        CondKind::Hero { .. } => kind::HERO_CONDITION,
        CondKind::Or { .. } => kind::OR_CONDITION,
        CondKind::Quest { .. } => kind::QUEST_CONDITION,
        CondKind::Task { .. } => kind::TASK_CONDITION,
        CondKind::Signal(spec) => match spec.kind {
            SignalKind::LeaveLevel => kind::LEAVE_LEVEL_SIGNAL,
            SignalKind::Use if spec.who.is_some() => kind::ON_USE_SIGNAL,
            _ => kind::ON_TASK_DB_SIGNAL,
        },
        CondKind::Ref { .. } | CondKind::Const(_) => return None,
    })
}

/// Класс задачи оригинала для вида задачи порта; `None` — список (`TaskList`).
fn original_task_kind(node: &TaskKind) -> Option<u32> {
    Some(match node {
        TaskKind::Talk { .. } => kind::TALK_TASK,
        TaskKind::Dead { .. } | TaskKind::Kill { .. } => kind::KILL_TASK,
        TaskKind::Bring { .. } => kind::BRING_TASK,
        TaskKind::Eliminate { .. } => kind::ELIMINATE_TASK,
        TaskKind::Stub | TaskKind::Unmapped { .. } | TaskKind::Missing(_) => kind::STUB_TASK,
        TaskKind::List(_) => return None,
    })
}

/// Имена, под которыми оригинал держит узлы реестра порта.
#[derive(Default)]
struct Names {
    conditions: Vec<(usize, String)>,
    tasks: Vec<(usize, String)>,
}

impl PolRuntime {
    /// Пройти реестр порта от корней (триггеры, поля квестов) и назвать каждый узел так, как его
    /// назвал бы оригинал.
    fn original_names(&self) -> Names {
        let mut names = Names::default();
        let registry = &self.registry;
        for trigger in &registry.triggers {
            if let Some(root) = trigger.condition {
                self.name_condition(root, format!("{}:condition", trigger.name), &mut names);
            }
        }
        for slot in &registry.quests {
            let quest = &slot.node;
            if let Some(root) = quest.depends_on {
                self.name_condition(root, format!("{}:depends", slot.name), &mut names);
            }
            if let Some(root) = quest.remind {
                self.name_condition(root, format!("{}:remind", slot.name), &mut names);
            }
            for (field, label) in [
                (QuestTaskSlot::Start, "start"),
                (QuestTaskSlot::Main, "quest"),
                (QuestTaskSlot::End, "end"),
            ] {
                if let Some(task) = quest.tasks[field.index()] {
                    self.name_task(task, format!("{}:{label}", slot.name), &mut names);
                }
            }
        }
        names
    }

    fn name_condition(&self, id: CondId, name: String, names: &mut Names) {
        if names
            .conditions
            .iter()
            .any(|(index, _)| *index == id.index())
        {
            return;
        }
        names.conditions.push((id.index(), name.clone()));
        match &self.registry.conditions[id.index()].kind {
            CondKind::And { left, right } | CondKind::Or { left, right } => {
                self.name_condition(*left, format!("{name}:left"), names);
                self.name_condition(*right, format!("{name}:right"), names);
            }
            CondKind::Task {
                node: Some(task), ..
            } => self.name_task(*task, format!("{name}:task"), names),
            _ => {}
        }
    }

    /// Задача поля: список называется по полю, члены — `поле:i`; единственная задача поля у
    /// оригинала всё равно член списка из одного (`поле:0`).
    fn name_task(&self, id: TaskNodeId, base: String, names: &mut Names) {
        match &self.registry.task_nodes[id.index()].kind {
            TaskKind::List(members) => {
                for (position, member) in members.iter().enumerate() {
                    names
                        .tasks
                        .push((member.index(), format!("{base}:{position}")));
                }
            }
            _ => names.tasks.push((id.index(), format!("{base}:0"))),
        }
    }

    /// Записать состояние кампании оригинала поверх свежесобранного реестра. Запись тихая — как
    /// [`Self::apply_save`]: ничего не пересчитывается и не уведомляется.
    ///
    /// # Errors
    /// Тело узла не той длины, какую пишет оригинал.
    pub fn apply_original(&mut self, campaign: &Campaign<'_>) -> Result<OriginalReport, String> {
        let mut report = OriginalReport::default();
        let by_name: HashMap<&str, &Node<'_>> = campaign
            .nodes
            .iter()
            .map(|node| (node.name.as_str(), node))
            .collect();
        let mut used = std::collections::HashSet::<&str>::new();

        for node in &campaign.nodes {
            match node.kind {
                kind::COUNTER if !node.name.contains(':') => {
                    let Some(word) = node.words().and_then(|w| w.first().copied()) else {
                        continue;
                    };
                    if let Some(id) = self.registry.counter_by_name(&node.name) {
                        let counter: &mut CounterNode = &mut self.registry.counters[id.index()];
                        counter.value = word as i32;
                        report.counters += 1;
                        used.insert(node.name.as_str());
                    }
                }
                kind::TRIGGER => {
                    let Some(word) = node.words().and_then(|w| w.first().copied()) else {
                        continue;
                    };
                    if let Some(id) = self.registry.trigger_by_name(&node.name) {
                        self.registry.triggers[id.index()].fired = word != 0;
                        report.triggers += 1;
                        used.insert(node.name.as_str());
                    }
                }
                _ => {}
            }
        }

        let names = self.original_names();
        let mut seen_conditions = 0;
        for (index, name) in &names.conditions {
            let Some(node) = by_name.get(name.as_str()) else {
                continue;
            };
            if original_kind(&self.registry.conditions[*index].kind) != Some(node.kind) {
                report.unmatched.push(format!("{name} (другой класс)"));
                continue;
            }
            let Some(words) = node.words().filter(|w| w.len() == 4) else {
                return Err(format!("тело условия {name} не из четырёх слов"));
            };
            // Слова: 0, internal, enabled, state (`sub_62F7C0`); `initial` оригинал не пишет.
            let cond = &mut self.registry.conditions[*index];
            cond.internal = words[1] != 0;
            cond.enabled = words[2] != 0;
            cond.state = words[3] != 0;
            report.conditions += 1;
            used.insert(node.name.as_str());
            seen_conditions += 1;
        }
        report.fresh += self
            .registry
            .conditions
            .iter()
            .filter(|node| original_kind(&node.kind).is_some())
            .count()
            .saturating_sub(seen_conditions);

        for slot in &mut self.registry.quests {
            let Some(node) = by_name
                .get(slot.name.to_lowercase().as_str())
                .filter(|node| node.kind == kind::QUEST)
            else {
                report.fresh += 1;
                continue;
            };
            let Some(words) = node.words().filter(|w| w.len() == 6) else {
                return Err(format!("тело квеста {} не из шести слов", node.name));
            };
            // Слова: enabled, state, три зеркала задач, «короткий путь сыгран» (`sub_626150`).
            let quest = &mut slot.node;
            quest.enabled = words[0] != 0;
            quest.state = quest_state_of(words[1]);
            quest.task_states = [state_of(words[2]), state_of(words[3]), state_of(words[4])];
            quest.short_circuit = words[5] != 0;
            report.quests += 1;
            used.insert(node.name.as_str());
        }

        for (index, name) in &names.tasks {
            let Some(node) = by_name.get(name.as_str()) else {
                report.fresh += 1;
                continue;
            };
            if original_task_kind(&self.registry.task_nodes[*index].kind) != Some(node.kind) {
                report.unmatched.push(format!("{name} (другой класс)"));
                continue;
            }
            let words = node
                .words()
                .filter(|w| w.len() >= 3)
                .ok_or_else(|| format!("тело задачи {name} короче трёх слов"))?;
            let task = &mut self.registry.task_nodes[*index];
            task.restore_state(state_of(words[0]), state_of(words[1]), words[2] != 0);
            if node.kind == kind::ELIMINATE_TASK {
                task.watched = eliminate_names(node)?
                    .into_iter()
                    .map(|name| Watched { name, entity: None })
                    .collect();
            }
            report.tasks += 1;
            used.insert(node.name.as_str());
        }

        // Что в сейве осталось без пары в порте: только узлы, состояние которых что-то значит.
        let mut left: BTreeMap<u32, usize> = BTreeMap::new();
        for node in &campaign.nodes {
            let meaningful = matches!(
                node.kind,
                kind::QUEST
                    | kind::BRING_TASK..=kind::TALK_TASK
                    | kind::ALIVE_CONDITION..=kind::ON_TASK_DB_SIGNAL
                    | kind::TRIGGER
            ) || (node.kind == kind::COUNTER && !node.name.contains(':'));
            if meaningful && !used.contains(node.name.as_str()) {
                *left.entry(node.kind).or_default() += 1;
                if report.unmatched.len() < 40 {
                    report.unmatched.push(node.name.clone());
                }
            }
        }
        Ok(report)
    }

    /// Дневник и ключи квестов (`logic_diary` + первый раздел потока).
    pub fn apply_original_journal(
        &mut self,
        last_id: i32,
        records: Vec<crate::logic::pol::journal::Record>,
        campaign: &Campaign<'_>,
    ) {
        let keys = campaign
            .keys
            .iter()
            .map(|key| {
                (
                    key.key.to_lowercase(),
                    QuestEntry {
                        theme_id: key.theme_id,
                        entry_id: key.entry_id,
                    },
                )
            })
            .collect();
        // `sub_5C2A50`: сброс кампании `sub_5C2970` (журнал — `sub_5CBCF0`) до чтения ключей.
        self.journal.clear();
        self.journal.restore(last_id, records, keys);
    }

    /// Новости (`logic_news`): оригинал хранит имена, тексты берутся из таблицы и локали.
    ///
    /// # Errors
    /// Название новости, которой нет в таблице.
    pub fn apply_original_news(&mut self, names: &[String]) -> Result<(), String> {
        let (Some(table), locale2) = (self.data.news.as_ref(), &self.data.locale2) else {
            return Err("таблица новостей не загружена".to_owned());
        };
        let mut pool = NewsPool::new();
        for name in names {
            pool.add(table, locale2, name)
                .map_err(|error| error.to_string())?;
        }
        self.news.restore(pool.items().to_vec());
        Ok(())
    }

    /// Зеркала мира: уровень, фаза, эпизод, мёртвые по имени и бойцы отряда.
    pub fn apply_original_world(
        &mut self,
        level: &str,
        phase: i32,
        episode: i32,
        corpses: impl IntoIterator<Item = String>,
        heroes: impl IntoIterator<Item = String>,
    ) {
        self.registry.level = level.to_owned();
        self.registry.phase = phase;
        self.registry.episode = episode;
        self.registry.corpses = corpses
            .into_iter()
            .map(|name| name.to_lowercase())
            .collect();
        self.registry.heroes = heroes.into_iter().map(|name| name.to_lowercase()).collect();
        self.level = (!level.is_empty()).then(|| level.to_owned());
    }
}

/// Имена наблюдаемых тел `EliminateTask` (`sub_62D070`): `[internal, published, enabled]`, слово
/// `+64`, число записей, на запись строка и слово номера тела.
fn eliminate_names(node: &Node<'_>) -> Result<Vec<String>, String> {
    use crate::logic::saves::msav::fields::Fields;
    let mut fields = Fields::new(node.payload, "EliminateTask");
    let mut take = || -> Result<Vec<String>, crate::logic::saves::SaveError> {
        for _ in 0..4 {
            fields.u32()?;
        }
        let count = fields.u32()? as usize;
        let mut names = Vec::with_capacity(count);
        for _ in 0..count {
            names.push(fields.string()?);
            fields.u32()?;
        }
        fields.finish()?;
        Ok(names)
    };
    take().map_err(|error| format!("{}: {error}", node.name))
}
