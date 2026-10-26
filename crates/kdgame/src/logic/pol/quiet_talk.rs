//! YOLO «Квесты без разговоров» (`port.yolo.quiet_quests`): какие цепочки актов молчат.
//!
//! {ВЫВ решение владельца} У оригинала такого понятия нет: реплика `say` всегда открывает окно и ждёт игрока ([`super::act_say`]). С галкой молчит «квестовый разговор» — цепочка, которую завёл щелчок игрока по персонажу ([`super::runtime::PolRuntime::talk`]) и её выдачи (`bring`), если она про квест:
//! * это обработчик квеста (`on start`, `on success`, `on remind`, …), или
//! * в ней есть запись журнала или сигнал квесту (`addrec`, `eraserec`, `qsend`), или
//! * триггер назван напоминанием (`…remind…`): у КДР напоминания — отдельные триггеры `<квест>_remind_trigger` с одной репликой.
//!
//! Не молчат: цепочка, где персонаж вступает в отряд (`add_hero`, `force_add_hero`), и реплики внутри катсцены `sscene(...)` (их проматывает YOLO «Промотка катсцен»). Всё, кроме показа реплик, идёт как обычно: предметы, опыт, журнал, вопрос «отдать?».
//!
//! Разбор — по телу акта и актам, на которые оно ссылается по имени, включая тела `sscene(...)`.

use super::act::QuietKind;
use super::ast::{ActExpr, ActVerbKind, Arg, QuestHook};
use super::registry::Registry;

/// Что нашлось в цепочке.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChainScan {
    /// `addrec`.
    pub adds_record: bool,
    /// `eraserec`.
    pub erases_record: bool,
    /// `qsend`.
    pub signals_quest: bool,
    /// `add_hero` / `force_add_hero`.
    pub recruits: bool,
}

impl Registry {
    /// Пройти тело акта вместе с актами, на которые оно ссылается по имени, и с телами `sscene(...)`.
    #[must_use]
    pub fn scan_chain(&self, body: &ActExpr) -> ChainScan {
        let mut scan = ChainScan::default();
        let mut stack: Vec<&ActExpr> = vec![body];
        let mut visited = std::collections::BTreeSet::new();
        while let Some(expr) = stack.pop() {
            match expr {
                ActExpr::Parallel(left, right) | ActExpr::Sequential(left, right) => {
                    stack.push(left);
                    stack.push(right);
                }
                ActExpr::Verb(verb) => {
                    match verb.kind {
                        ActVerbKind::AddRec => scan.adds_record = true,
                        ActVerbKind::EraseRec => scan.erases_record = true,
                        ActVerbKind::QSend => scan.signals_quest = true,
                        ActVerbKind::AddHero | ActVerbKind::ForceAddHero => scan.recruits = true,
                        _ => {}
                    }
                    for arg in &verb.args {
                        if let Arg::Act(inner) = arg {
                            stack.push(inner);
                        }
                    }
                }
                ActExpr::Ref(reference) => {
                    if let Some(act) = self.act_by_name(&reference.name) {
                        if visited.insert(act.index()) {
                            stack.push(&self.act(act).body);
                        }
                    }
                }
            }
        }
        scan
    }
}

/// Молчит ли цепочка разговора и какую строку тогда пишет в ленту; `None` — цепочка не про квест или персонаж вступает в отряд, реплики показываются.
#[must_use]
pub fn chain_kind(
    hook: Option<QuestHook>,
    trigger_name: &str,
    scan: ChainScan,
) -> Option<QuietKind> {
    if scan.recruits {
        return None;
    }
    if let Some(hook) = hook {
        return Some(match hook {
            QuestHook::Start => QuietKind::Got,
            QuestHook::Success | QuestHook::CompletedOnStart => QuietKind::Done,
            QuestHook::Remind => QuietKind::Remind,
            QuestHook::Failure | QuestHook::FailedOnStart => QuietKind::Failed,
            // Реплика «нашёл» перед вопросом «отдать?»: строку напишет `on success`.
            QuestHook::PreSuccess => QuietKind::NoLine,
        });
    }
    if scan.erases_record {
        Some(QuietKind::Done)
    } else if scan.adds_record {
        Some(QuietKind::Got)
    } else if trigger_name.to_ascii_lowercase().contains("remind") {
        Some(QuietKind::Remind)
    } else if scan.signals_quest {
        Some(QuietKind::Updated)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quest_hook_is_quiet_unless_it_recruits() {
        let plain = ChainScan::default();
        assert_eq!(
            chain_kind(Some(QuestHook::Start), "q on start", plain),
            Some(QuietKind::Got)
        );
        assert_eq!(
            chain_kind(Some(QuestHook::Success), "q on success", plain),
            Some(QuietKind::Done)
        );
        assert_eq!(
            chain_kind(Some(QuestHook::Remind), "q on remind", plain),
            Some(QuietKind::Remind)
        );
        let recruit = ChainScan {
            recruits: true,
            ..plain
        };
        assert_eq!(
            chain_kind(Some(QuestHook::Start), "q on start", recruit),
            None
        );
    }

    #[test]
    fn a_trigger_is_quiet_only_when_it_is_about_a_quest() {
        let plain = ChainScan::default();
        assert_eq!(
            chain_kind(None, "beyker_otp", plain),
            None,
            "простая реплика по щелчку показывается"
        );
        assert_eq!(
            chain_kind(None, "samlee___0_remind_trigger", plain),
            Some(QuietKind::Remind)
        );
        let starts = ChainScan {
            adds_record: true,
            ..plain
        };
        assert_eq!(
            chain_kind(None, "samlee___0_start_trigger", starts),
            Some(QuietKind::Got)
        );
        let ends = ChainScan {
            adds_record: true,
            erases_record: true,
            ..plain
        };
        assert_eq!(chain_kind(None, "x", ends), Some(QuietKind::Done));
    }
}
