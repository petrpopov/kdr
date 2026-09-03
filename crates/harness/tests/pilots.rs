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
    assert_report_html(&out, name, &text, ok);
}

/// Рядом с report.json обязан лежать человекочитаемый report.html: с итогом, шагами и
/// командой сценария — проверка по содержимому, без браузера.
fn assert_report_html(out: &std::path::Path, name: &str, scenario_text: &str, ok: bool) {
    let html_path = out.join("report.html");
    let html = std::fs::read_to_string(&html_path).unwrap_or_else(|error| {
        panic!("report.html должен существовать рядом с report.json: {error}")
    });
    let verdict = if ok { "ПРОЙДЕН" } else { "ПРОВАЛ" };
    assert!(
        html.contains(verdict),
        "report.html сценария {name} должен называть итог {verdict}"
    );
    let first_command = scenario_text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .expect("сценарий не пуст");
    assert!(
        html.contains(first_command),
        "report.html сценария {name} должен показывать команду как в сценарии: {first_command}"
    );
    assert!(
        html.contains("Шаги по порядку"),
        "report.html сценария {name} должен содержать таблицу шагов"
    );
    assert!(
        !html.contains("http://") && !html.contains("https://"),
        "report.html сценария {name} должен быть самодостаточным (без внешних ссылок)"
    );
}

/// Честная скорость тиков: `wait 200 ticks` на загруженном уровне обязан стоить только
/// CPU, а не 200 × 16 мс wall-clock (иначе где-то в цикле спят). Замер берёт ИМЕННО шаг
/// ожидания: тяжёлый тик загрузки уровня живёт в предыдущем шаге и к циклу тиков отношения
/// не имеет. Фактически 200 тиков — доли секунды; порог ниже с 18-кратным запасом.
#[test]
fn wait_ticks_cost_cpu_time_not_wall_clock() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let text = concat!(
        "launch -level police_dept -rngseed 4242 -nointro\n",
        "wait screen game timeout 1800\n",
        "wait 200 ticks\n",
    );
    let out = std::env::temp_dir().join(format!("kdr-harness-speed-{}", std::process::id()));
    let outcome = kdr_harness::runner::run(text, "speed_probe", &out);
    assert!(
        outcome.ok,
        "проба скорости не прошла: {}",
        outcome.summary()
    );
    let wait_step = outcome
        .steps
        .iter()
        .find(|step| step.line == "wait 200 ticks")
        .expect("шаг wait 200 ticks исполнился");
    let wall_limit_ms = 200 * 16; // столько занял бы тик, если бы спал по wall-clock
    assert!(
        wait_step.millis < wall_limit_ms,
        "200 тиков заняли {} мс — это стеночное время (лимит {wall_limit_ms} мс): \
         в цикле тиков появились паузы",
        wait_step.millis
    );
}

/// `set_speed` реже семплирует условия ожиданий — прогон с ним проходит те же шаги.
#[test]
fn set_speed_keeps_the_pilot_passing() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    // Тот же пилот зрения, но условия ожиданий проверяются раз в 5 тиков. Ставится ПОСЛЕ
    // `launch`: первый шаг сценария — запуск игры, boot читает флаги из него.
    let text = scenario_text("kdr7_group_vision.kdr").replacen(
        "launch -level police_dept -rngseed 4242 -nointro\n",
        "launch -level police_dept -rngseed 4242 -nointro\nset_speed 5\n",
        1,
    );
    let out = std::env::temp_dir().join(format!("kdr-harness-setspeed-{}", std::process::id()));
    let outcome = kdr_harness::runner::run(&text, "set_speed_probe", &out);
    assert!(
        outcome.ok,
        "set_speed не должен менять исход прогона: {}",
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
