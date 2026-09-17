//! TD-Q07: контракт задач kill(X)/dead(X). Снято с 6279B0/627D40/627CD0 (стоковый движок
//! 1.64, дизассемблер); НЕ запись запуска оригинала. Аудит:
//! docs/audit/2026-09-12-top-down-parity.md §8 TD-Q07; проба-источник:
//! docs/audit/probes/2026-09-13-death-tasks.rs (перенесена дословно, KDR-147 волна 1).
//!
//! Контракт: `kill(X)` — именованная жертва (НЕ фракция): собственный kill-сигнал
//! завершает, чужая смерть (dead) фейлит, если ещё не завершена. `dead(X)` подписан
//! ТОЛЬКО на dead-сигнал: kill его не завершает. Внутреннее состояние пишется и при
//! выключенной задаче; успешный kill не превращается в failed от следующего dead.

use kdgame::logic::pol::{
    parse::parse_str,
    quest::QuestState,
    registry::{Registry, RegistryBuilder},
    signal::SignalKind,
};

fn build(task: &str) -> Registry {
    let mut b = RegistryBuilder::new();
    let parsed = parse_str(&format!(
        "quest q = task: {task}; end_task: talk(giver); holder: giver;."
    ));
    assert!(
        parsed.skipped.is_empty(),
        "probe script must parse: {:?}",
        parsed.skipped
    );
    b.add_file("probe.act", parsed);
    let registry = b.build();
    assert_eq!(
        registry.quest_state("q"),
        Some(QuestState::Started),
        "probe precondition"
    );
    registry
}

#[test]
fn kill_task_completes_on_named_player_kill() {
    let mut r = build("kill(victim)");
    r.signal(SignalKind::Kill, "victim");
    assert_eq!(
        r.quest_state("q"),
        Some(QuestState::TaskDone),
        "627D40: named kill completes the task; this is not a faction lookup"
    );
}

#[test]
fn kill_task_fails_when_the_named_victim_dies_without_the_kill_signal() {
    let mut r = build("kill(victim)");
    r.signal(SignalKind::Dead, "victim");
    assert_eq!(
        r.quest_state("q"),
        Some(QuestState::ReadyToFail),
        "627CD0 flag=0: another death fails the requested kill"
    );
}

#[test]
fn dead_task_waits_for_dead_signal_not_earlier_kill_signal() {
    let mut r = build("dead(victim)");
    r.signal(SignalKind::Kill, "victim");
    assert_eq!(
        r.quest_state("q"),
        Some(QuestState::Started),
        "6279B0 flag=1 subscribes to kind1 only; kind0 must not complete dead(X)"
    );
}
