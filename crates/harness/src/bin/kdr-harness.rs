//! CLI прогонщика: `kdr-harness run <сценарий.kdr> [--out <каталог>]`.
//!
//! Пример:
//! ```text
//! KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster \
//!     cargo run -p kdr-harness -- run harness/scenarios/menu_start.kdr
//! ```
//! Отчёты ложатся в `<out>/<имя сценария>/report.json` и `trace.jsonl`.
use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    if command != "run" {
        eprintln!("использование: kdr-harness run <сценарий.kdr> [--out <каталог>]");
        std::process::exit(2);
    }
    let Some(scenario_path) = args.next() else {
        eprintln!("не назван файл сценария");
        std::process::exit(2);
    };
    let mut out_dir: Option<PathBuf> = None;
    let mut rest: Vec<String> = args.collect();
    let mut index = 0;
    while index < rest.len() {
        if rest[index] == "--out" {
            if let Some(value) = rest.get(index + 1) {
                out_dir = Some(PathBuf::from(value));
            }
            rest.drain(index..=(index + 1).min(rest.len() - 1));
        } else {
            index += 1;
        }
    }
    let text = match std::fs::read_to_string(&scenario_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("не прочитать {scenario_path}: {error}");
            std::process::exit(2);
        }
    };
    let name = std::path::Path::new(&scenario_path)
        .file_stem()
        .map_or_else(
            || scenario_path.clone(),
            |stem| stem.to_string_lossy().to_string(),
        );
    let out_root = out_dir.unwrap_or_else(|| PathBuf::from("harness/scenarios/out"));
    let out = out_root.join(&name);

    let outcome = kdr_harness::runner::run(&text, &name, &out);
    println!("{}", outcome.summary());
    println!("отчёты: {}", out.join("report.json").display());
    std::process::exit(i32::from(!outcome.ok));
}
