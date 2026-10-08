//! Где лежит `system.cfg` порта — ЕДИНОЕ место для игры (`kdgame`) и `Options`.
//!
//! Оригинал (`sub_48F270`: `SHGetSpecialFolderLocation(CSIDL_APPDATA)` + `"KDRemaster"` +
//! `"system.cfg"`) пишет в `%APPDATA%\KDRemaster\system.cfg`, общий с `Options.exe` и ремастером.
//! Порт (решение владельца {ОТСТ}) держит СВОЙ файл, отдельный от ремастера, В КАТАЛОГЕ ИГРЫ:
//! `<каталог игры>/kdr_config/system.cfg`. Подкаталог нужен потому, что в каталоге игры уже лежит
//! стоковый рукотворный `system.cfg` (47 байт), его порт не трогает.
//!
//! Порядок выбора каталога ([`resolve_config_dir`]):
//! 1. **Каталог игры** `<корень>/kdr_config` — основной путь: корень известен и в него можно писать
//!    (каталог создаётся при первом запуске).
//! 2. Профильный каталог ремастера ([`profile_config_dir`]) — ЗАПАСНОЙ: корень неизвестен или недоступен
//!    на запись (игра на диске только для чтения).
//!
//! Переопределения через окружение НЕТ: конфиг везде один — из каталога игры. Тесты читают тот же
//! `kdr_config/system.cfg`, что и игра (если файла нет — умолчания реестра), а запись в тестах
//! заблокирована охранником `kdgame::core::config` (запись включает только настоящий запуск игры).
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Подкаталог `system.cfg` порта внутри каталога игры.
pub const CONFIG_SUBDIR: &str = "kdr_config";

/// Профильный каталог ремастера (куда `sub_48F270` приводит путь): Windows `%APPDATA%\KDRemaster`;
/// macOS `~/Library/Application Support/KDRemaster`; прочие Unix `$XDG_CONFIG_HOME/KDRemaster`, иначе
/// `~/.config/KDRemaster`. Источник разовой миграции и запасной путь порта.
#[must_use]
pub fn profile_config_dir() -> PathBuf {
    platform_config_dir()
}

#[cfg(target_os = "windows")]
fn platform_config_dir() -> PathBuf {
    let appdata = std::env::var_os("APPDATA").unwrap_or_else(|| OsString::from("."));
    PathBuf::from(appdata).join("KDRemaster")
}

#[cfg(target_os = "macos")]
fn platform_config_dir() -> PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_else(|| OsString::from("."));
    PathBuf::from(home)
        .join("Library")
        .join("Application Support")
        .join("KDRemaster")
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn platform_config_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        return PathBuf::from(xdg).join("KDRemaster");
    }
    let home = std::env::var_os("HOME").unwrap_or_else(|| OsString::from("."));
    PathBuf::from(home).join(".config").join("KDRemaster")
}

/// `<корень>/kdr_config`, если его можно создать и в него можно писать; иначе `None`.
#[must_use]
pub fn game_config_dir(game_root: &Path) -> Option<PathBuf> {
    let dir = game_root.join(CONFIG_SUBDIR);
    std::fs::create_dir_all(&dir).ok()?;
    // Запись «на пробу»: флаг «только для чтения» на каталоге не отвечает за права на диске
    // (смонтированный read-only том, чужой владелец).
    let probe = dir.join(".kdr_write_probe");
    std::fs::write(&probe, b"").ok()?;
    let _ = std::fs::remove_file(&probe);
    Some(dir)
}

/// Каталог `system.cfg`: `<корень>/kdr_config` (основной) > профиль ремастера (запасной).
#[must_use]
pub fn resolve_config_dir(game_root: Option<&Path>) -> PathBuf {
    game_root
        .and_then(game_config_dir)
        .unwrap_or_else(profile_config_dir)
}

/// Это корень игры: рядом `kdgame.exe` и каталог `Data` (VFS монтирует паки оттуда).
#[must_use]
pub fn is_game_root(path: &Path) -> bool {
    path.join("kdgame.exe").is_file() && path.join("Data").is_dir()
}

/// Где искать игру, когда запуск корень не сообщил (`Options`, тесты): `KDR_GAME_DIR` > текущий
/// каталог > каталог исполняемого файла > известное место разработчика (macOS). Тот же порядок,
/// что у `kdgame::shell::app`. `None` — не нашли.
#[must_use]
pub fn discover_game_root() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("KDR_GAME_DIR") {
        return Some(PathBuf::from(dir));
    }
    let current = std::env::current_dir().ok();
    let exe_parent = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf));
    let mounted = if cfg!(target_os = "macos") {
        Some(PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
    } else {
        None
    };
    [current, exe_parent, mounted]
        .into_iter()
        .flatten()
        .find(|path| is_game_root(path))
}

/// [`resolve_config_dir`]`.join("system.cfg")` — файл, который читает и пишет и игра, и `Options`.
#[must_use]
pub fn config_path(game_root: Option<&Path>) -> PathBuf {
    resolve_config_dir(game_root).join("system.cfg")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kdr-paths-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_writable_game_root_wins_and_the_subdir_is_created() {
        let root = scratch("root");
        assert_eq!(resolve_config_dir(Some(&root)), root.join(CONFIG_SUBDIR));
        assert!(root.join(CONFIG_SUBDIR).is_dir());
        assert_eq!(
            config_path(Some(&root)),
            root.join(CONFIG_SUBDIR).join("system.cfg")
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_unusable_root_falls_back_to_the_profile() {
        let blocker = scratch("blocker").join("file");
        std::fs::write(&blocker, b"not a dir").unwrap();
        assert_eq!(resolve_config_dir(Some(&blocker)), profile_config_dir());
        assert_eq!(resolve_config_dir(None), profile_config_dir());
    }
}
