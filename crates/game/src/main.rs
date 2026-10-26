//! KDRPort — final linked game binary. The executable stays thin; `kdgame` owns boot/menu logic.
//!
//! Перед игрой — поиск папки с установленной игрой (`options::game_dir`). Не нашли — окно выбора
//! папки (`gamepick`). Окно идёт ОТДЕЛЬНЫМ процессом (`kdrport --pick-game-dir`, этот же файл): два
//! оконных цикла подряд в одном процессе ОС не любят, а выбор нужен редко. Выбранный путь процесс
//! печатает одной строкой, родитель передаёт его игре через `KDR_GAME_DIR`.
//!
//! `kdrport --unpack-installer <файл установщика> <каталог>` — распаковать данные игры из
//! установщика (крейт `unpack`) без окна и без игры; готовый каталог добавляется в список
//! установок. Флагом этого же файла, а не отдельной программой: в поставке (zip/dmg) у
//! пользователя и так есть `kdrport`, лишний исполняемый файл — лишняя подпись и путаница.
//!
//! `kdrport --save-tool <команда> …` — проверка, запись, конвертация сейвов и каталог предметов для
//! окна настроек (`kdgame::save_tool`): окно настроек не собирает движок и зовёт эти команды.
use options::game_dir::{lookup, Lookup};
use std::path::Path;
use std::process::{Command, Stdio};

/// Флаг дочернего процесса с окном выбора (не флаг игры).
const PICK_FLAG: &str = "--pick-game-dir";
/// Флаг распаковки установщика (не флаг игры).
const UNPACK_FLAG: &str = "--unpack-installer";

fn main() {
    options::init_build_version!();
    if std::env::args().nth(1).as_deref() == Some(kdgame::save_tool::FLAG) {
        let args: Vec<String> = std::env::args().skip(2).collect();
        std::process::exit(kdgame::save_tool::main(&args));
    }
    if std::env::args().nth(1).as_deref() == Some(UNPACK_FLAG) {
        let args: Vec<String> = std::env::args().skip(2).collect();
        std::process::exit(unpack_installer(&args));
    }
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

/// `--unpack-installer <файл> <каталог>`: распаковка с ходом в stderr; 0 — игра распакована и
/// узнана, 1 — ошибка или игра не узнана, 2 — неверные аргументы.
fn unpack_installer(args: &[String]) -> i32 {
    let [installer, dest] = args else {
        eprintln!("использование: kdrport {UNPACK_FLAG} <файл установщика> <каталог игры>");
        return 2;
    };
    let (installer, dest) = (Path::new(installer), Path::new(dest));
    match unpack::identify(installer) {
        Ok(format) => eprintln!("{}: {format}", installer.display()),
        Err(error) => {
            eprintln!("{}: {error}", installer.display());
            return 1;
        }
    }
    let mut shown = u64::MAX;
    let mut on_progress = |p: &unpack::Progress| {
        let percent = (p.done * 100).checked_div(p.total).unwrap_or(0);
        if percent / 5 != shown / 5 || shown == u64::MAX {
            shown = percent;
            eprintln!("{percent:3}% {}", p.file);
        }
        true
    };
    let summary = match unpack::unpack(installer, dest, &mut on_progress) {
        Ok(summary) => summary,
        Err(error) => {
            eprintln!("не распаковано: {error}");
            return 1;
        }
    };
    let dest = std::fs::canonicalize(dest).unwrap_or_else(|_| dest.to_path_buf());
    eprintln!("{}", gamepick::unpacking::report(&summary, &dest));
    if !summary.skipped.is_empty() {
        eprintln!("не нужны порту и пропущены: {}", summary.skipped.join(", "));
    }
    if let Err(reason) = options::game_dir::validate_game_dir(&dest) {
        eprintln!("{}: {reason}", dest.display());
        return 1;
    }
    match options::game_dir::remember(&dest) {
        Ok(()) => eprintln!("каталог добавлен в список установок: {}", dest.display()),
        Err(error) => eprintln!("каталог не добавлен в список установок: {error}"),
    }
    println!("{}", dest.display());
    0
}
