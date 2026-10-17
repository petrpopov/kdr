//! Итог уже исполненных глаголов героя (`add_hero`, `force_add_hero`, `remove_hero`) по состоянию
//! реестра: из него восстанавливается список допущенных героев для сейвов порта, в которых этот
//! список не записан или записан сборкой, где он протекал между партиями
//! ([`crate::logic::saves::apply`]).
//!
//! # Почему по состоянию реестра можно
//!
//! `{ДИЗ}` у таблицы допущенных (`QuestServer + 0x8C`) один писатель — акт героя `PoL::HeroAct`
//! `sub_5D11E0`: ветка «добавить» (`add_hero`/`force_add_hero`) зовёт `sub_5C9640` (`+1`), ветка
//! «убрать» (`remove_hero`) — `sub_5CA730` (`-1`), обе под байтом `+9`, равным `1` у обеих фабрик.
//! Запись идёт в НАЧАЛЕ акта, до вопроса игроку, и отказом не отменяется. Значит счётчик имени —
//! это сумма `+1/-1` по всем исполненным глаголам с этим именем, и порядок не важен.
//!
//! # Что считается исполненным — `{ВЫВ решение порта}`
//!
//! Сейв хранит не журнал исполненных актов, а состояние узлов, поэтому сумма берётся по узлам,
//! чей акт ЗАВЕДОМО отыграл:
//! * квест — по таблице переходов `0x709E48` ([`super::quest::TRANSITIONS`]): какие ребра уже
//!   пройдены, видно по конечному состоянию и флагу `short_circuit` ([`executed_hooks`]);
//! * триггер с отметкой «сработал» (`Trigger + 29`) — его акт, ОДИН раз. Для `strigger` это точно.
//!   Повторяемый `trigger` мог сработать больше раза; в кампании такие узлы с глаголом героя — только
//!   `team_*_in_again` из `_rejoining.act` (`remove_hero`), и после первого срабатывания герой уже
//!   вне отряда, а условие требует `hero(X)` — второй раз он не набегает;
//! * именованный акт по ссылке раскрывается столько раз, сколько он назван.
//!
//! `on remind` не считается: напоминание повторяется, и глаголов героя в нём кампания не держит.

use super::ast::{ActExpr, ActVerbKind, Arg, QuestHook};
use super::quest::QuestState;
use super::registry::{ActId, Registry};
use std::collections::BTreeMap;

/// Какие поля-обработчики квеста уже отыграли, если он стоит в `state`. `short_circuit` — флаг
/// `+96`: квест закрыт «на выдаче» (`ReadyToPass → TaskDone`, `on complons`), и `on success` на
/// ребре `TaskDone → Completed` молчит (`{ПСК}` `0x625C00`).
#[must_use]
pub fn executed_hooks(state: QuestState, short_circuit: bool) -> &'static [QuestHook] {
    match (state, short_circuit) {
        (QuestState::Started | QuestState::ReadyToFail, _) | (QuestState::TaskDone, false) => {
            &[QuestHook::Start]
        }
        (QuestState::TaskDone | QuestState::Completed, true) => &[QuestHook::CompletedOnStart],
        (QuestState::Completed, false) => {
            &[QuestHook::Start, QuestHook::PreSuccess, QuestHook::Success]
        }
        (QuestState::Failed, _) => &[QuestHook::Start, QuestHook::Failure],
        (QuestState::Passed, _) => &[QuestHook::FailedOnStart],
        (
            QuestState::NotStarted
            | QuestState::ReadyToPass
            | QuestState::ReadyToPassBad
            | QuestState::Destroyed,
            _,
        ) => &[],
    }
}

impl Registry {
    /// Сумма глаголов героя по уже исполненным актам: `sys_id` → счётчик, каким его оставили бы
    /// `sub_5C9640`/`sub_5CA730`. Нулевые итоги выброшены. Правила — в доке модуля.
    #[must_use]
    pub fn executed_hero_tally(&self) -> BTreeMap<String, i32> {
        let mut tally = BTreeMap::new();
        for slot in self.quests() {
            for &hook in executed_hooks(slot.node.state, slot.node.short_circuit) {
                if let Some(act) = slot.node.act(hook) {
                    self.tally_act(act, &mut tally, &mut Vec::new());
                }
            }
        }
        for trigger in &self.triggers {
            if let (true, Some(act)) = (trigger.fired, trigger.act) {
                self.tally_act(act, &mut tally, &mut Vec::new());
            }
        }
        tally.retain(|_, count| *count != 0);
        tally
    }

    /// Пройти тело акта `act`; `path` — цепочка раскрытых ссылок (защита от кольца имён).
    fn tally_act(&self, act: ActId, tally: &mut BTreeMap<String, i32>, path: &mut Vec<ActId>) {
        if path.contains(&act) {
            return;
        }
        path.push(act);
        self.tally_expr(&self.act(act).body, tally, path);
        path.pop();
    }

    fn tally_expr(&self, expr: &ActExpr, tally: &mut BTreeMap<String, i32>, path: &mut Vec<ActId>) {
        match expr {
            ActExpr::Parallel(left, right) | ActExpr::Sequential(left, right) => {
                self.tally_expr(left, tally, path);
                self.tally_expr(right, tally, path);
            }
            ActExpr::Verb(verb) => {
                let delta = match verb.kind {
                    ActVerbKind::AddHero | ActVerbKind::ForceAddHero => 1,
                    ActVerbKind::RemoveHero => -1,
                    _ => return,
                };
                if let Some(name) = verb
                    .args
                    .first()
                    .and_then(Arg::as_ident)
                    .filter(|name| !name.is_empty())
                {
                    *tally.entry(name.to_owned()).or_insert(0) += delta;
                }
            }
            ActExpr::Ref(reference) => {
                if let Some(act) = self.act_by_name(&reference.name) {
                    self.tally_act(act, tally, path);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::ast::QuestMsg;
    use super::super::parse::parse_str;
    use super::super::registry::RegistryBuilder;
    use super::*;

    fn registry(source: &str) -> Registry {
        let mut builder = RegistryBuilder::new();
        builder.add_file("probe.act", parse_str(source));
        builder.build()
    }

    const CAMPAIGN: &str = "\
quest add_jerom =
\ttask : talk(jerom);
\ton success : add_hero(jerom);
.
quest add_tony =
\ttask : talk(tony);
\ton success : add_hero(tony);
.
quest job_revenge =
\ttask : talk(boss);
\tstart_task : talk(gill);
\ton start : remove_hero(job);
\ton success : force_add_hero(job);
.
prison_job_act = remove_hero(job) & disappear(job) & spawnz(job) & force_add_hero(job).
strigger job_join = on_talk(job) : add_hero(job).
strigger prison_job = on_talk(warden) : prison_job_act.
strigger never = on_talk(nobody) : add_hero(ghost).
";

    /// Закрытый квест с `add_hero(X)` в `on success` даёт `X = 1`; ещё не закрытый — ничего.
    #[test]
    fn a_completed_recruiting_quest_counts_and_an_open_one_does_not() {
        let mut registry = registry(CAMPAIGN);
        assert!(
            registry.executed_hero_tally().is_empty(),
            "ничего не исполнено"
        );
        assert!(registry.quest_message_by_name("add_jerom", QuestMsg::TaskCompleted));
        assert_eq!(
            registry.quest_state("add_jerom"),
            Some(QuestState::Completed)
        );
        let tally = registry.executed_hero_tally();
        assert_eq!(tally.get("jerom"), Some(&1));
        assert_eq!(tally.get("tony"), None, "add_tony не закрыт");
    }

    /// Сработавший `strigger` считается, несработавший — нет; именованный акт по ссылке
    /// раскрывается, и пара «убрать — вернуть» сцены тюрьмы гасит сама себя.
    #[test]
    fn fired_triggers_count_through_named_acts() {
        let mut registry = registry(CAMPAIGN);
        for trigger in &mut registry.triggers {
            trigger.fired = matches!(trigger.name.as_str(), "job_join" | "prison_job");
        }
        let tally = registry.executed_hero_tally();
        assert_eq!(tally.get("job"), Some(&1), "+1 вербовка, -1 +1 тюрьма");
        assert_eq!(tally.get("ghost"), None);
    }

    /// Уже выданный, но не закрытый квест отыграл только `on start`: `remove_hero` без пары.
    #[test]
    fn a_started_quest_counts_only_its_start_hook() {
        assert_eq!(
            executed_hooks(QuestState::Started, false),
            [QuestHook::Start]
        );
        assert_eq!(
            executed_hooks(QuestState::Completed, true),
            [QuestHook::CompletedOnStart],
            "закрыт на выдаче: on success молчит (0x625C00)"
        );
        assert!(executed_hooks(QuestState::NotStarted, false).is_empty());
        let mut registry = registry(CAMPAIGN);
        for trigger in &mut registry.triggers {
            trigger.fired = trigger.name == "job_join";
        }
        let id = registry.quest_by_name("job_revenge").expect("квест");
        registry.quests[id.index()].node.state = QuestState::Started;
        assert_eq!(registry.executed_hero_tally().get("job"), None, "1 - 1 = 0");
        registry.quests[id.index()].node.state = QuestState::Completed;
        assert_eq!(registry.executed_hero_tally().get("job"), Some(&1));
    }
}
