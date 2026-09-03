//! Приёмочные тесты прогонщика: пилотные сценарии прогоняются ЦЕЛИКОМ, как их прогоняет
//! бин `kdr-harness`. Требуют реальных данных игры (`KDR_GAME_DIR`); без корпуса — тихий
//! пропуск, как у остальных реал-дата тестов workspace.
use std::path::PathBuf;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available() -> bool {
    let dir = game_dir();
    let maps = dir.join("Data_unpacked/kdr_maps/Maps");
    if dir.is_dir() && maps.is_dir() {
        return true;
    }
    if std::env::var_os("KDR_GAME_DIR").is_some() {
        panic!(
            "KDR_GAME_DIR задан явно ({:?}), но это не похоже на установку игры",
            dir
        );
    }
    false
}

fn scenario_text(name: &str) -> String {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(manifest.join("scenarios").join(name)).unwrap_or_else(|error| {
        panic!("сценарий {name} должен лежать в crates/harness/scenarios: {error}")
    })
}

fn run_pilot(name: &str, ok: bool) {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let text = scenario_text(name);
    let out = std::env::temp_dir().join(format!("kdr-harness-test-{name}-{}", std::process::id()));
    let outcome = kdr_harness::runner::run(&text, name, &out);
    assert!(
        outcome.ok == ok,
        "сценарий {name}: ожидался {}, отчёт:\n{}",
        if ok {
            "ПРОЙДЕН"
        } else {
            "ПРОВАЛЕН"
        },
        outcome.summary()
    );
}

/// Зрение группы (KDR-7): подкоманда police видит врага одним глазом группы.
#[test]
fn kdr7_group_vision_passes() {
    run_pilot("kdr7_group_vision.kdr", true);
}

/// Меню: кликами до старта уровня.
#[test]
fn menu_start_passes() {
    run_pilot("menu_start.kdr", true);
}

/// Торговля: прилавок, клик «buy», отказ по деньгам, закрытие.
#[test]
fn trade_round_passes() {
    run_pilot("trade_round.kdr", true);
}

/// Ролики: три стартовые заставки, skip_film тем же вводом, что у игрока.
#[test]
fn films_passes() {
    run_pilot("films.kdr", true);
}

/// Детерминизм: тот же сценарий с `-rngseed`, запущенный ДВАЖДЫ (два процесса бина, как
/// его и запускает владелец), даёт ТОТ ЖЕ трейс событие в событие. `seconds` выкидывается:
/// это плавающая сумма одинаковых слагаемых, к детерминизму игры отношения не имеет.
///
/// ⚠️ Внутри ОДНОГО процесса два прогона подряд НЕ обязаны совпадать: реестр кампании живёт
/// весь процесс (KDR-6), и счётчики триггеров второй прогон наследует от первого. Поэтому
/// здесь subprocess, а не второй вызов `run`.
#[test]
fn rerun_of_the_vision_pilot_repeats_the_trace() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let bin = PathBuf::from(env!("CARGO_BIN_EXE_kdr-harness"));
    let scenario = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("scenarios")
        .join("kdr7_group_vision.kdr");
    let mut traces = Vec::new();
    for run in 0..2 {
        let out =
            std::env::temp_dir().join(format!("kdr-harness-det-{run}-{}", std::process::id()));
        let status = std::process::Command::new(&bin)
            .args(["run", scenario.to_str().expect("путь в utf-8"), "--out"])
            .arg(&out)
            .env("KDR_GAME_DIR", game_dir())
            .status()
            .expect("запуск kdr-harness");
        assert!(status.success(), "прогон {run} провалился");
        let trace = std::fs::read_to_string(out.join("kdr7_group_vision").join("trace.jsonl"))
            .expect("trace.jsonl");
        traces.push(
            trace
                .lines()
                .map(|line| {
                    line.split(", ")
                        .filter(|field| !field.starts_with("\"seconds\""))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .collect::<Vec<_>>(),
        );
    }
    assert_eq!(
        traces[0], traces[1],
        "два прогона одного сценария с -rngseed обязаны совпадать событие в событие"
    );
}
