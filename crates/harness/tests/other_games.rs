//! Сценарии на других играх движка (Власть Закона, КДР 1.8, КДР ремастер 2.1): бин `kdr-harness` запускается
//! отдельным процессом со своим `KDR_GAME_DIR` (игра процесса одна, а тесты одного бинаря делят
//! процесс). Нет каталога игры — тест пропускается.
use std::path::{Path, PathBuf};
use std::process::Command;

const VZ_DIR: &str = "/Volumes/T7/Games/PowerOfLawMissions";
const PC18_DIR: &str = "/Volumes/T7/Games/ParadiseCracked_1.8.0";
const KDR21_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster_2.1";

/// Прогон сценария на игре `game_dir`: `(прошёл ли, весь вывод бина)`; `None` — игры нет.
fn run_scenario(game_dir: &str, scenario: &str) -> Option<(bool, String)> {
    if !Path::new(game_dir).is_dir() {
        eprintln!("нет {game_dir} — пропуск");
        return None;
    }
    let scenario_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("scenarios")
        .join(scenario);
    let out = std::env::temp_dir().join(format!(
        "kdr-harness-other-{}-{}",
        scenario.replace('/', "_"),
        std::process::id()
    ));
    let output = Command::new(env!("CARGO_BIN_EXE_kdr-harness"))
        .arg("run")
        .arg(&scenario_path)
        .arg("--out")
        .arg(&out)
        .env("KDR_GAME_DIR", game_dir)
        .output()
        .expect("kdr-harness запускается");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Some((output.status.success(), text))
}

/// ВЗ: правки КДР (`kdrport_update/kdr/`, там свой `trigger inc_nturns`) к ВЗ не подключаются,
/// счётчик ходов растёт один раз за начало хода. До разделения `kdrport_update` по играм строк
/// было две.
#[test]
fn power_of_law_counts_a_turn_once() {
    let Some((ok, log)) = run_scenario(VZ_DIR, "vz/vz_turn_counter.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(
        log.contains("Власть Закона"),
        "игра определена как ВЗ:\n{log}"
    );
    assert_eq!(
        log.matches("trigger inc_nturns fired").count(),
        1,
        "inc_nturns срабатывает один раз за начало хода"
    );
}

/// КДР 1.8: штурм `specops`/`armored_vechicle` из `__sys.act` ремастера на h_house не
/// запускается — правки КДР к 1.8 не подключаются; очки хода есть (`kdrport_update/pc18/`),
/// герой ходит по клику и тратит их.
#[test]
fn preremaster_h_house_walks_and_has_no_remaster_assault() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_h_house_walk.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(log.contains("1.8"), "игра определена как 1.8:\n{log}");
    assert!(
        !log.contains("specops") && !log.contains("armored_vechicle"),
        "чужой штурм ремастера на 1.8"
    );
}

/// КДР ремастер 2.1: меню, новая игра, h_house. Игра определена как 2.1; все шрифты экранов, в
/// том числе новые `mila_s_n`/`smallest_n`/`smallest_nt`, читаются.
#[test]
fn remaster_2_1_starts_a_new_game() {
    let Some((ok, log)) = run_scenario(KDR21_DIR, "kdr21/kdr21_new_game.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(
        log.contains("ремастер 2.1"),
        "игра определена как 2.1:\n{log}"
    );
    assert!(
        !log.contains("interface font"),
        "шрифт интерфейса не прочитан:\n{log}"
    );
}

/// КДР 1.8 вне боя (`-sandbox`): очки хода видны, герой ходит по клику, очки не тратятся.
#[test]
fn preremaster_sandbox_walks_with_move_points_shown() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_h_house_walk_sandbox.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
}

/// КДР 1.8: переводчик старых таблиц (`kdrport_converted/`) — имя героя из колонки `name`
/// `people.txt`, Бартоломью выдаёт задание `start_game` репликой из `quests_1.txt`.
#[test]
fn preremaster_bartolomiu_gives_the_converted_quest() {
    let Some((ok, log)) = run_scenario(PC18_DIR, "pc18/pc18_h_house_quest.kdr") else {
        return;
    };
    assert!(ok, "сценарий провален:\n{log}");
    assert!(
        log.contains("kdr convert 1.8"),
        "слой перевода подключён:\n{log}"
    );
}
