//! Приёмочные тесты прогонщика: пилотные сценарии прогоняются ЦЕЛИКОМ, как их прогоняет
//! бин `kdr-harness`. Требуют реальных данных игры (`KDR_GAME_DIR`); без корпуса — тихий
//! пропуск, как у остальных реал-дата тестов workspace.
use std::path::PathBuf;

fn game_dir() -> PathBuf {
    kdr_test_paths::var(kdr_test_paths::GAME_DIR).expect("corpus_available() проверил KDR_GAME_DIR")
}

fn corpus_available() -> bool {
    let Some(dir) = kdr_test_paths::game_dir() else {
        return false;
    };
    let maps = dir.join("Data_unpacked/kdr_maps/Maps");
    if maps.is_dir() {
        return true;
    }
    panic!(
        "KDR_GAME_DIR задан явно ({:?}), но это не похоже на установку игры",
        dir
    );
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

/// Честная скорость тиков: `wait 200 ticks` на загруженном уровне обязан стоить только CPU, а не
/// 200 × 16 мс wall-clock (иначе где-то в цикле спят).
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

/// Зрение группы: подкоманда police видит врага одним глазом группы.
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

/// КДР ремастер: у `kdgame.exe` «Помощника» нет — новая игра из меню и F1 не открывают ни одного
/// окна подсказки даже с живыми окнами (`-helper`).
#[test]
fn remaster_has_no_helper() {
    run_pilot("kdr_no_helper.kdr", true);
}

/// KDR-104: Тролль в первом разговоре с деньгами — выдача, реплика `on pre_success`, вопрос
/// «отдать?». Сценарий не был подключён ни к одному тесту, и регрессия `f6c4948d`
/// (`settle_bring_claims` снимал заявку задания, выданного этим же разговором) прошла незамеченной.
#[test]
fn kdr104_bring_order_passes() {
    run_pilot("kdr104_bring_order.kdr", true);
}

/// KDR-8: выход с уровня — вход/выход из боя, вопрос «выйти на уровень?» на стыке, N и Y.
/// Сценарий не был подключён, и слияние A1 (a833d5c1: при непустой очереди актов форма игрока не
/// тикается) сделало его красным незамеченным: Enter жался под стартовой сценой china_town.
#[test]
fn kdr8_exit_passes() {
    run_pilot("kdr8_exit.kdr", true);
}

/// Модальное окно реплики слепит курсор над миром: над телом под окном — стрелка без подсказки.
#[test]
fn kdr_modal_cursor_passes() {
    run_pilot("kdr_modal_cursor.kdr", true);
}

/// KDR-87: разговор с первого клика — вплотную, издалека, и при оборванном подходе вплотную.
#[test]
fn kdr87_talk_first_click_passes() {
    run_pilot("kdr87_talk_first_click.kdr", true);
}

/// KDR-98: банкомат кликом по полке, затем Тролль (-72) и Сам Ли — полный живой путь денег.
#[test]
fn kdr98_bring_after_atm_passes() {
    run_pilot("kdr98_bring_after_atm.kdr", true);
}

/// KDR-99: повторные разговоры и торговля — вопрос выдачи нарисован, окна закрываются; в конце
/// инварианты целостности (`expect consistent`).
#[test]
fn kdr99_window_reclose_passes() {
    run_pilot("kdr99_window_reclose.kdr", true);
}

/// YOLO «статистика игры»: убийство отрядом растёт в счёте партии во всех разбивках, F12/F3 показывают блок.
#[test]
fn yolo_game_stats_kill_passes() {
    run_pilot("yolo_game_stats_kill.kdr", true);
}

/// YOLO «статистика игры»: сданное задание журнала (samlee___0) — «Заданий выполнено» +1.
#[test]
fn yolo_game_stats_quest_passes() {
    run_pilot("yolo_game_stats_quest.kdr", true);
}

/// Ролики: три стартовые заставки, skip_film тем же вводом, что у игрока.
#[test]
fn films_passes() {
    run_pilot("films.kdr", true);
}

/// Детерминизм: тот же сценарий с `-rngseed`, запущенный ДВАЖДЫ (два процесса бина, как его и
/// запускает владелец), даёт ТОТ ЖЕ трейс событие в событие.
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
