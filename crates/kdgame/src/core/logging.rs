//! Лог запуска в файл: `<каталог игры>/kdrport_logs/kdrport_ГГГГ-ММ-ДД_ЧЧ-ММ-СС.log`.
//!
//! Решение порта {ОТСТ} (владельца): лог нужен бета-тестерам, и просить их перенаправлять вывод в
//! файл руками нельзя; прежние `run.log`/`bgrun.log` перезаписывались каждым запуском. Теперь КАЖДЫЙ
//! запуск `kdrport` пишет свой файл с датой-временем в имени, и `kdrport_logs/` можно просто прислать целиком.
//!
//! # Как перехватывается вывод
//!
//! Строк вывода тысячи (макрос `eprintln!` крейта плюс `eprintln!` нижних крейтов — `skin_ui`,
//! `muffle`, `vis` …), к тому же stderr пишут `wgpu` и обработчик паники, а крах драйвера не
//! оставляет ни строки. Поэтому перехват — НА УРОВНЕ ПРОЦЕССА, без `unsafe` и без своих зависимостей
//! от платформы: `kdr` при старте запускает САМ СЕБЯ дочерним процессом с переменной
//! [`CHILD_ENV`], забирает его stdout и stderr через пайпы и дописывает каждый кусок и в файл, и в
//! свою консоль (запуск из терминала выглядит как раньше). Когда ребёнок кончился — в конец файла
//! пишется итог: код выхода или сигнал, длительность. Ребёнок (`CHILD_ENV` задана) идёт обычным
//! путём ([`crate::shell::app::run`]).
//!
//! Родитель до рождения ребёнка читает ДВЕ вещи: `-nolog` из командной строки и ключ
//! [`ENABLED_KEY`] (`port.log.enabled`, умолчание `1`) из `kdrport_config/system.cfg`. Любой отказ —
//! логи выключены, каталог `kdrport_logs/` недоступен на запись, ребёнка не удалось запустить — отдаёт
//! `None`: игра идёт без файла, как раньше, а причина уходит в консоль. Падать из-за лога нельзя.
//!
//! Хранится [`KEEP_LOGS`] последних файлов `kdrport_*.log`; остальные удаляются при старте.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::core::cli::LaunchOptions;
use crate::core::config::{self, SystemConfig};

/// Ключ `system.cfg` порта: писать ли лог в файл (`1` — да, умолчание; `0` — запуск без файла).
pub const ENABLED_KEY: &str = config::LOG_ENABLED_KEY;

/// Переменная окружения ребёнка: в ней путь файла лога, родитель её выставляет.
pub const CHILD_ENV: &str = "KDR_LOG_CHILD";

/// Сколько последних файлов `kdrport_*.log` оставлять.
pub const KEEP_LOGS: usize = 20;

/// Подкаталог каталога игры с логами (там же лежат снимки сцены `F11`).
pub const LOGS_SUBDIR: &str = options::paths::LOGS_SUBDIR;

/// Включён ли лог по тексту `system.cfg`: нет ключа — включён.
#[must_use]
pub fn enabled_in(config_text: Option<&str>) -> bool {
    config_text
        .map(SystemConfig::parse)
        .and_then(|config| config.get_int(ENABLED_KEY))
        .is_none_or(|value| value != 0)
}

/// Имя файла лога из даты-времени и номера повтора (`0` — без суффикса).
#[must_use]
pub fn file_name(stamp: &str, attempt: u32) -> String {
    if attempt == 0 {
        format!("kdrport_{stamp}.log")
    } else {
        format!("kdrport_{stamp}_{}.log", attempt + 1)
    }
}

/// Пояс процесса, снятый первым вызовом [`local_offset`]: `time` отдаёт пояс только пока поток один, поэтому [`crate::run`] спрашивает его до первого потока, а позже берётся запомненный.
static LOCAL_OFFSET: std::sync::OnceLock<Option<time::UtcOffset>> = std::sync::OnceLock::new();

/// Местный пояс процесса; `None` — не определился (первый вызов пришёлся на несколько потоков).
pub fn local_offset() -> Option<time::UtcOffset> {
    *LOCAL_OFFSET.get_or_init(|| time::UtcOffset::current_local_offset().ok())
}

/// Сейчас по местному времени ([`local_offset`]); пояс неизвестен — UTC.
#[must_use]
pub fn local_now() -> time::OffsetDateTime {
    let now = time::OffsetDateTime::now_utc();
    local_offset().map_or(now, |offset| now.to_offset(offset))
}

/// `ГГГГ-ММ-ДД_ЧЧ-ММ-СС` местного времени; пояс не определился (или потоков уже несколько) — UTC.
#[must_use]
pub fn local_stamp() -> (String, &'static str) {
    let now = local_now();
    let zone = if local_offset().is_some() {
        "местное"
    } else {
        "UTC"
    };
    let format = time::macros::format_description!("[year]-[month]-[day]_[hour]-[minute]-[second]");
    (
        now.format(&format).unwrap_or_else(|_| "unknown".into()),
        zone,
    )
}

/// Создаёт новый файл лога в `logs_dir`; занятое имя — следующий номер.
fn create_log_file(logs_dir: &Path, stamp: &str) -> std::io::Result<(File, PathBuf)> {
    std::fs::create_dir_all(logs_dir)?;
    for attempt in 0..1000 {
        let path = logs_dir.join(file_name(stamp, attempt));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((file, path)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::other(
        "не нашлось свободного имени файла лога",
    ))
}

/// Удаляет самые старые `kdrport_*.log` (и прежние `kdr_*.log`), оставляя [`KEEP_LOGS`] (имя несёт дату,
/// значит порядок имён — порядок времени; прежние `kdr_` сортируются раньше). Возвращает число удалённых.
fn rotate(logs_dir: &Path, keep: usize) -> usize {
    let Ok(entries) = std::fs::read_dir(logs_dir) else {
        return 0;
    };
    let mut names: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    (name.starts_with("kdrport_") || name.starts_with("kdr_"))
                        && name.ends_with(".log")
                })
        })
        .collect();
    names.sort();
    let excess = names.len().saturating_sub(keep);
    names
        .iter()
        .take(excess)
        .filter(|path| std::fs::remove_file(path).is_ok())
        .count()
}

/// Шапка файла: что нужно знать, получив лог от игрока.
fn header(
    log_path: &Path,
    root: &Path,
    zone: &str,
    stamp: &str,
    args: &[String],
    removed: usize,
) -> String {
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    let mut text = String::new();
    text.push_str("=== kdrport: лог запуска ===\n");
    text.push_str(&format!(
        "версия порта: {} ({profile}), {}/{}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    text.push_str(&format!("запуск: {stamp} ({zone} время)\n"));
    text.push_str(&format!("каталог игры: {}\n", root.display()));
    text.push_str(&format!("system.cfg: {}\n", config::file_path().display()));
    text.push_str(&format!(
        "настройки порта (port.*, клавиши): {}\n",
        config::port_file_path().map_or_else(
            || "в system.cfg игры (общего port.cfg ещё нет)".to_owned(),
            |path| path.display().to_string()
        )
    ));
    text.push_str(&format!("лог: {}\n", log_path.display()));
    text.push_str(&format!("аргументы: {}\n", args.join(" ")));
    text.push_str(&format!(
        "{ENABLED_KEY}=1 (выключить: -nolog или {ENABLED_KEY} \"0\" в system.cfg); хранится последних {KEEP_LOGS}, удалено старых: {removed}\n"
    ));
    text.push_str("видеокарта: строка «GPU adapter» ниже, её пишет окно при старте\n");
    text.push_str("=== конец шапки ===\n");
    text
}

/// Общий приёмник: файл (под замком, чтобы куски stdout и stderr не рвали друг друга).
type Sink = Arc<Mutex<File>>;

/// Переливает пайп ребёнка в файл и в консоль родителя. `to_stderr` — куда зеркалить.
fn pump(
    mut pipe: impl Read + Send + 'static,
    sink: Sink,
    to_stderr: bool,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut buffer = [0_u8; 8192];
        loop {
            let count = match pipe.read(&mut buffer) {
                Ok(0) | Err(_) => return,
                Ok(count) => count,
            };
            let chunk = &buffer[..count];
            if let Ok(mut file) = sink.lock() {
                let _ = file.write_all(chunk);
            }
            // Консоль родителя: ошибка записи (закрытый терминал) логу не мешает.
            if to_stderr {
                let mut out = std::io::stderr().lock();
                let _ = out.write_all(chunk);
                let _ = out.flush();
            } else {
                let mut out = std::io::stdout().lock();
                let _ = out.write_all(chunk);
                let _ = out.flush();
            }
        }
    })
}

/// Описание конца ребёнка для итоговой строки.
fn describe_exit(status: std::process::ExitStatus) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return format!("убит сигналом {signal} (крах процесса)");
        }
    }
    match status.code() {
        Some(code) => format!("код выхода {code}"),
        None => "завершён без кода".to_owned(),
    }
}

/// Точка входа ПРОЦЕССА-РОДИТЕЛЯ: `Some(код)` — ребёнок отыграл, лог записан, `kdr` надо завершить
/// этим кодом; `None` — лог не нужен или невозможен, играть в этом же процессе.
pub fn run_logged_parent() -> Option<i32> {
    if std::env::var_os(CHILD_ENV).is_some() {
        return None;
    }
    let options = LaunchOptions::from_env();
    if options.no_log {
        return None;
    }
    let root = crate::core::game_dir::base_dir();
    config::set_game_root(&root);
    // Читается ТОЛЬКО файл, без `SystemConfig::load`: миграция профиля и прочие побочные действия — дело настоящего запуска. Ключ порта: из общего `port.cfg`, если он есть, иначе из `system.cfg` игры.
    let config_text = config::port_file_path()
        .or_else(|| Some(config::file_path()))
        .and_then(|path| std::fs::read_to_string(path).ok());
    if !enabled_in(config_text.as_deref()) {
        return None;
    }
    let (stamp, zone) = local_stamp();
    let logs_dir = root.join(LOGS_SUBDIR);
    let (file, log_path) = match create_log_file(&logs_dir, &stamp) {
        Ok(created) => created,
        Err(error) => {
            eprintln!(
                "kdrport: лог в файл не пишется ({}: {error}); игра идёт с выводом только в консоль",
                logs_dir.display()
            );
            return None;
        }
    };
    let removed = rotate(&logs_dir, KEEP_LOGS);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let sink: Sink = Arc::new(Mutex::new(file));
    if let Ok(mut file) = sink.lock() {
        let _ = file.write_all(header(&log_path, &root, zone, &stamp, &args, removed).as_bytes());
    }
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => {
            eprintln!("kdrport: лог не пишется: путь исполняемого файла неизвестен ({error})");
            return None;
        }
    };
    let started = Instant::now();
    let spawned = Command::new(exe)
        .args(&args)
        .env(CHILD_ENV, &log_path)
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(error) => {
            eprintln!("kdrport: лог не пишется: дочерний процесс не запустился ({error})");
            return None;
        }
    };
    let mut pumps = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        pumps.push(pump(stdout, Arc::clone(&sink), false));
    }
    if let Some(stderr) = child.stderr.take() {
        pumps.push(pump(stderr, Arc::clone(&sink), true));
    }
    let status = child.wait();
    for handle in pumps {
        let _ = handle.join();
    }
    let seconds = started.elapsed().as_secs_f64();
    let (summary, code) = match status {
        Ok(status) => (describe_exit(status), status.code().unwrap_or(1)),
        Err(error) => (format!("ожидание процесса не удалось: {error}"), 1),
    };
    if let Ok(mut file) = sink.lock() {
        let _ = writeln!(
            file,
            "=== kdrport: процесс завершён: {summary}, работал {seconds:.1} с ==="
        );
    }
    eprintln!("kdrport: лог записан: {}", log_path.display());
    Some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_is_on_unless_the_config_says_zero() {
        assert!(enabled_in(None));
        assert!(enabled_in(Some("game.anispeed \"1.5\"\r\n")));
        assert!(enabled_in(Some("port.log.enabled \"1\"\r\n")));
        assert!(!enabled_in(Some("port.log.enabled \"0\"\r\n")));
    }

    #[test]
    fn file_names_carry_the_stamp_and_a_suffix_on_collision() {
        assert_eq!(
            file_name("2026-10-08_13-05-09", 0),
            "kdrport_2026-10-08_13-05-09.log"
        );
        assert_eq!(
            file_name("2026-10-08_13-05-09", 1),
            "kdrport_2026-10-08_13-05-09_2.log"
        );
    }

    #[test]
    fn a_taken_name_gets_the_next_number_and_old_files_are_rotated() {
        let dir = std::env::temp_dir().join(format!("kdr_logging_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (_, first) = create_log_file(&dir, "2026-10-08_13-05-09").unwrap();
        let (_, second) = create_log_file(&dir, "2026-10-08_13-05-09").unwrap();
        assert_ne!(first, second);
        assert!(second.to_string_lossy().ends_with("_2.log"));
        for day in 1..=5 {
            create_log_file(&dir, &format!("2026-09-0{day}_00-00-00")).unwrap();
        }
        std::fs::write(dir.join("kdr_2026-10-30_00-00-00.log"), b"x").unwrap();
        std::fs::write(dir.join("kdr_snapshot_001.png"), b"x").unwrap();
        // Восемь логов (один прежний `kdr_*.log` — старше любого `kdrport_` по имени), оставляем три:
        // пять самых старых удалены, чужие файлы целы.
        assert_eq!(rotate(&dir, 3), 5);
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "kdr_snapshot_001.png",
                "kdrport_2026-09-05_00-00-00.log",
                "kdrport_2026-10-08_13-05-09.log",
                "kdrport_2026-10-08_13-05-09_2.log",
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_local_stamp_has_the_documented_shape() {
        let (stamp, _) = local_stamp();
        assert_eq!(stamp.len(), "2026-10-08_13-05-09".len());
        assert_eq!(stamp.as_bytes()[4], b'-');
        assert_eq!(stamp.as_bytes()[10], b'_');
        assert!(!stamp.contains(':'));
    }
}
