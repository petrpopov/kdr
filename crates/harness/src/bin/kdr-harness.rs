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
use kdr_harness::runner::RunOutcome;
use std::path::{Path, PathBuf};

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

    let mut outcomes: Vec<RunOutcome> = Vec::new();
    for path in &scenarios {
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
        let outcome = kdr_harness::runner::run(&text, &name, &out_root.join(&name));
        println!("{}", outcome.summary());
        outcomes.push(outcome);
    }

    let failed = outcomes.iter().filter(|outcome| !outcome.ok).count();
    let single = outcomes.len() == 1;

    // Сводный индекс — для каталога; для одиночного прогона он лишний.
    if !single {
        let index = kdr_harness::html::index(&outcomes, &kdr_harness::html::now_utc_string());
        let index_path = out_root.join("index.html");
        if let Err(error) = std::fs::write(&index_path, index) {
            eprintln!("не записать {}: {error}", index_path.display());
        }
    }

    if failed == 0 {
        if single {
            println!(
                "отчёт: {}",
                out_root
                    .join(&outcomes[0].name)
                    .join("report.html")
                    .display()
            );
        } else {
            println!(
                "все {} сценариев пройдены; сводный отчёт: {}",
                outcomes.len(),
                out_root.join("index.html").display()
            );
        }
        std::process::exit(0);
    }
    // Подсказка по первому провалу — что случилось и куда смотреть.
    if let Some(bad) = outcomes.iter().find(|outcome| !outcome.ok) {
        let report = out_root.join(&bad.name).join("report.html");
        match bad.first_failure() {
            Some(step) => println!(
                "подсказка: сценарий `{}` сломался на строке {} (`{}`): {}\n           контекст провала, события трейса и состояние мира -- {}",
                bad.name, step.line_no, step.line, step.note, report.display()
            ),
            None => println!(
                "подсказка: сценарий `{}` не запустился: {}; подробности -- {}",
                bad.name,
                bad.fatal.as_deref().unwrap_or("причина не названа"),
                report.display()
            ),
        }
    }
    if !single {
        println!(
            "сводный отчёт ({} провалов): {}",
            failed,
            out_root.join("index.html").display()
        );
    }
    std::process::exit(1);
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
