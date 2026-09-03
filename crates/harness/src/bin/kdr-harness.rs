//! CLI прогонщика: `kdr-harness run <сценарий.kdr | каталог> [--all] [--out <каталог>]`.
//!
//! Примеры:
//! ```text
//! KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster \
//!     cargo run -p kdr-harness -- run harness/scenarios/menu_start.kdr
//! KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster \
//!     cargo run -p kdr-harness -- run harness/scenarios        # все *.kdr + index.html
//! ```
//! Отчёты ложатся в `<out>/<имя сценария>/`: `report.json`, `report.html` (по-человечески)
//! и `trace.jsonl`; при прогоне каталога рядом создаётся сводный `index.html`.
//!
//! # Изоляция прогонов каталога
//!
//! Каждый сценарий каталога запускается ОТДЕЛЬНЫМ процессом (re-exec этого же бинаря с
//! `run <файл> --out <подкаталог>`): реестр кампании и прочее состояние запуска живут
//! весь процесс (KDR-6), и без изоляции сценарии наследуют счётчики триггеров друг друга —
//! каталог перестаёт быть детерминированным. Родитель лишь ждёт exit-коды, читает отчёты
//! детей и собирает `index.html`.
use kdr_harness::html::IndexRow;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map_or_else(String::new, String::clone);
    if command != "run" {
        eprintln!(
            "использование: kdr-harness run <сценарий.kdr|каталог> [--all] [--out <каталог>]"
        );
        std::process::exit(2);
    }
    let all = args.iter().any(|arg| arg == "--all");
    args.retain(|arg| arg != "--all");
    let target = args.get(1).cloned().unwrap_or_else(|| {
        eprintln!("не назван файл сценария или каталог (или флаг --all)");
        std::process::exit(2);
    });

    // После чего гонять: один файл или все *.kdr каталога (по порядку имён).
    let target_path = PathBuf::from(&target);
    let scenarios: Vec<PathBuf> = if target_path.is_dir() {
        scenario_files(&target_path)
    } else if all {
        // `run файл.kdr --all` — гонять весь каталог, где файл лежит.
        let dir = target_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        scenario_files(&dir)
    } else {
        vec![target_path.clone()]
    };
    if scenarios.is_empty() {
        eprintln!("в {target} нет ни одного .kdr-сценария");
        std::process::exit(2);
    }

    let out_root = out_dir_from(&args).unwrap_or_else(|| PathBuf::from("harness/scenarios/out"));

    if scenarios.len() == 1 {
        // Одиночный прогон — в этом же процессе; изоляция нужна только каталогу, где
        // сценарии делят процесс между собой.
        let outcome = run_single(&scenarios[0], &out_root);
        println!("{}", outcome.summary());
        if outcome.ok {
            println!(
                "отчёт: {}",
                out_root.join(&outcome.name).join("report.html").display()
            );
            std::process::exit(0);
        }
        print_failure_hint(&out_root, &outcome);
        std::process::exit(1);
    }

    // Каталог: по процессу на сценарий — полная изоляция состояния запуска. Ребёнку
    // передаётся КОРЕНЬ отчётов: он сам, как и владелец руками, добавит имя сценария
    // (`out/<имя>/`), двойного вложения не возникает.
    let self_exe = std::env::current_exe().unwrap_or_else(|error| {
        eprintln!("не определить свой бинарник для re-exec: {error}");
        std::process::exit(2);
    });
    let mut rows: Vec<IndexRow> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    for path in &scenarios {
        let name = path.file_stem().map_or_else(
            || path.display().to_string(),
            |stem| stem.to_string_lossy().to_string(),
        );
        let status = Command::new(&self_exe)
            .args(["run", &path.to_string_lossy(), "--out"])
            .arg(&out_root)
            .status()
            .unwrap_or_else(|error| panic!("не запустить {} : {error}", self_exe.display()));
        let ok = status.success();
        if !ok {
            failed.push(name.clone());
        }
        rows.push(index_row(&name, ok, &out_root.join(&name)));
    }

    let index = kdr_harness::html::index(&rows, &kdr_harness::html::now_utc_string());
    let index_path = out_root.join("index.html");
    if let Err(error) = std::fs::write(&index_path, index) {
        eprintln!("не записать {}: {error}", index_path.display());
    }

    if failed.is_empty() {
        println!(
            "все {} сценариев пройдены (каждый -- отдельным процессом); сводный отчёт: {}",
            rows.len(),
            index_path.display()
        );
        std::process::exit(0);
    }
    println!(
        "провалены {} из {}: {}; сводный отчёт: {}",
        failed.len(),
        rows.len(),
        failed.join(", "),
        index_path.display()
    );
    std::process::exit(1);
}

/// Прогнать один файл в этом процессе (путь одиночного сценария).
fn run_single(path: &Path, out_root: &Path) -> kdr_harness::runner::RunOutcome {
    let name = path.file_stem().map_or_else(
        || path.display().to_string(),
        |stem| stem.to_string_lossy().to_string(),
    );
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("не прочитать {}: {error}", path.display());
            std::process::exit(2);
        }
    };
    kdr_harness::runner::run(&text, &name, &out_root.join(&name))
}

/// Подсказка по первому провалу — что случилось и куда смотреть (одиночный прогон).
fn print_failure_hint(out_root: &Path, outcome: &kdr_harness::runner::RunOutcome) {
    let report = out_root.join(&outcome.name).join("report.html");
    match outcome.first_failure() {
        Some(step) => println!(
            "подсказка: сценарий `{}` сломался на строке {} (`{}`): {}\n           контекст провала, события трейса и состояние мира -- {}",
            outcome.name, step.line_no, step.line, step.note, report.display()
        ),
        None => println!(
            "подсказка: сценарий `{}` не запустился: {}; подробности -- {}",
            outcome.name,
            outcome.fatal.as_deref().unwrap_or("причина не названа"),
            report.display()
        ),
    }
}

/// Сводка по дочернему прогону: exit-код плюс его отчёты. Отчёт мог не записаться
/// (ребёнка убили до записи) — тогда строка с нулями и пометкой «фатально».
fn index_row(name: &str, ok: bool, out_dir: &Path) -> IndexRow {
    let json = std::fs::read_to_string(out_dir.join("report.json")).unwrap_or_default();
    let events = std::fs::read_to_string(out_dir.join("trace.jsonl"))
        .map(|trace| trace.lines().count())
        .unwrap_or(0);
    IndexRow {
        name: name.to_owned(),
        ok,
        millis: json_number(&json, "millis").unwrap_or(0),
        ticks: json_number(&json, "ticks").unwrap_or(0),
        steps: json_count(&json, "command"),
        planned: json_number(&json, "planned").map(|planned| planned as usize),
        events,
        // Прогон не состоялся вовсе: провал без единого шага в отчёте.
        fatal: !ok && json.is_empty() || (!ok && json_count(&json, "command") == 0),
    }
}

/// Значение числового поля верхнего уровня `report.json` (`"ключ": число`). Строковые
/// значения в этом JSON экранируются (`\"`), поэтому шаблон `"ключ": ` с голой кавычкой
/// встречается только в настоящем ключе — ищем первое вхождение и читаем цифры.
fn json_number(json: &str, key: &str) -> Option<u64> {
    let needle = format!("\"{key}\": ");
    let start = json.find(&needle)? + needle.len();
    let tail = &json[start..];
    let end = tail
        .find(|ch: char| !ch.is_ascii_digit())
        .unwrap_or(tail.len());
    tail[..end].parse().ok()
}

/// Число вхождений `"ключ": ` — по одному на шаг отчёта (поле `command` есть только у шагов).
fn json_count(json: &str, key: &str) -> usize {
    let needle = format!("\"{key}\": ");
    json.match_indices(&needle).count()
}

/// Все `*.kdr` каталога по алфавиту — детерминированный порядок прогона.
fn scenario_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().map(|ext| ext == "kdr").unwrap_or(false))
        .collect();
    files.sort();
    files
}

/// Значение `--out <каталог>` из остатка аргументов, если есть.
fn out_dir_from(args: &[String]) -> Option<PathBuf> {
    args.iter()
        .position(|arg| arg == "--out")
        .and_then(|index| args.get(index + 1))
        .map(PathBuf::from)
}
