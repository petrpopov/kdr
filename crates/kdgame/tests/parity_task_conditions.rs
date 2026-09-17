//! TD-Q05a: условия completed/notcompleted/failed над ВЫРАЖЕНИЕМ задачи. Снято с
//! 62D5D0/62D840 (стоковый движок 1.64); НЕ запись запуска оригинала. Аудит:
//! docs/audit/2026-09-12-top-down-parity.md §4 TD-Q05; проба-источник:
//! docs/audit/probes/2026-09-12-top-down.rs (notcompleted-тест перенесён дословно,
//! KDR-147 волна 1).
//!
//! Контракт: условие строит НАСТОЯЩИЙ объект задачи (той же фабрикой, что `task :`
//! поля) и сравнивает его published-состояние с предикатом; публикация задачи
//! пересчитывает условие. Вечное false блокирует финал (`we_wiiiiin`), вербовку Тони
//! и интервалы транспорта.

use kdgame::logic::pol::{parse::parse_str, registry::RegistryBuilder, signal::SignalKind};

#[test]
fn notcompleted_task_condition_accepts_an_unfinished_task() {
    let mut builder = RegistryBuilder::new();
    builder.add_file(
        "probe.act",
        parse_str("counter n; trigger t = on_talk(npc) & notcompleted(dead(victim)) : inc(n);"),
    );
    let mut registry = builder.build();
    registry.set_alive("victim", true);
    registry.take_fired();
    registry.signal(SignalKind::Talk, "npc");
    let fired = registry.take_fired();
    assert!(
        fired.iter().any(|event| event.name == "t"),
        "TaskCondition должен сравнивать состояние незавершённой задачи с 0 (62D5D0/62D840), а не оставаться вечным false"
    );
}

#[test]
fn completed_task_condition_fires_only_after_the_task_completes() {
    let mut builder = RegistryBuilder::new();
    builder.add_file(
        "probe.act",
        parse_str("counter n; trigger t = on_talk(npc) & completed(dead(victim)) : inc(n);"),
    );
    let mut registry = builder.build();
    registry.set_alive("victim", true);
    registry.take_fired();
    registry.signal(SignalKind::Talk, "npc");
    let before = registry.take_fired();
    assert!(
        !before.iter().any(|event| event.name == "t"),
        "жертва жива — completed(dead(victim)) ложен"
    );
    registry.signal(SignalKind::Dead, "victim");
    registry.signal(SignalKind::Talk, "npc");
    let after = registry.take_fired();
    assert!(
        after.iter().any(|event| event.name == "t"),
        "после смерти жертвы completed(dead(victim)) истинен и триггер стреляет"
    );
}

#[test]
fn notcompleted_task_condition_releases_after_the_task_completes() {
    let mut builder = RegistryBuilder::new();
    builder.add_file(
        "probe.act",
        parse_str("counter n; trigger t = on_talk(npc) & notcompleted(dead(victim)) : inc(n);"),
    );
    let mut registry = builder.build();
    registry.set_alive("victim", true);
    registry.take_fired();
    registry.signal(SignalKind::Talk, "npc");
    assert!(
        registry.take_fired().iter().any(|event| event.name == "t"),
        "пока задача не завершена — триггер стреляет"
    );
    registry.signal(SignalKind::Dead, "victim");
    registry.signal(SignalKind::Talk, "npc");
    assert!(
        !registry
            .take_fired()
            .iter()
            .any(|event| event.name == "t"),
        "после завершения задачи notcompleted(...) отпускает — повторного выстрела нет"
    );
}

#[test]
fn notcompleted_eliminate_condition_is_true_while_nothing_was_eliminated() {
    // Живой контур финала: `context(final) & notcompleted(eliminate(s_service,final))`
    // (__sys.act, we_wiiiiin). Пока EliminateTask не построен как событийный автомат
    // (TD-Q05b, волна 3), его объект в условии существует и не завершён — условие
    // истинно, а не мёртво: после проводки автомата этот тест должен остаться зелёным
    // и одновременно определить стартовое состояние eliminate-условия.
    let mut builder = RegistryBuilder::new();
    builder.add_file(
        "probe.act",
        parse_str(
            "counter n; trigger t = on_talk(npc) & notcompleted(eliminate(s_service,final)) : inc(n);",
        ),
    );
    let mut registry = builder.build();
    registry.take_fired();
    registry.signal(SignalKind::Talk, "npc");
    assert!(
        registry.take_fired().iter().any(|event| event.name == "t"),
        "условие eliminate строит объект задачи и читает его состояние, а не вечный false"
    );
}
