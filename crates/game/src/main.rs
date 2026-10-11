//! KDRPort — final linked game binary. The executable stays thin; `kdgame` owns boot/menu logic.
//!
//! Перед игрой — поиск папки с установленной игрой (`options::game_dir`). Не нашли — окно выбора
//! папки (`gamepick`). Окно идёт ОТДЕЛЬНЫМ процессом (`kdrport --pick-game-dir`, этот же файл): два
//! оконных цикла подряд в одном процессе ОС не любят, а выбор нужен редко. Выбранный путь процесс
//! печатает одной строкой, родитель передаёт его игре через `KDR_GAME_DIR`.
use options::game_dir::{lookup, Lookup};
use std::process::{Command, Stdio};

/// Флаг дочернего процесса с окном выбора (не флаг игры).
const PICK_FLAG: &str = "--pick-game-dir";

fn main() {
    if std::env::args().nth(1).as_deref() == Some(PICK_FLAG) {
        match gamepick::run_window(lookup()) {
            Some(path) => {
                println!("{}", path.display());
                std::process::exit(0);
            }
            None => std::process::exit(1),
        }
    }
    // Ребёнок лога (`kdgame::core::logging`) корень уже получил от родителя.
    if std::env::var_os("KDR_LOG_CHILD").is_none() && !matches!(lookup(), Lookup::Found(_)) {
        let Some(path) = ask_game_dir() else {
            std::process::exit(1);
        };
        std::env::set_var("KDR_GAME_DIR", path);
    }
    std::process::exit(kdgame::run());
}

/// Окно выбора в дочернем процессе: выбранная папка или `None` («Выход», закрыли окно, не запустилось).
fn ask_game_dir() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let output = Command::new(exe)
        .arg(PICK_FLAG)
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let line = text.lines().next()?.trim();
    (!line.is_empty()).then(|| std::path::PathBuf::from(line))
}
