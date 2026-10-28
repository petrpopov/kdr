//! Где лежит `system.cfg` порта — ЕДИНОЕ место для игры (`kdgame`) и `Options`.
//!
//! Оригинал (`sub_48F270`: `SHGetSpecialFolderLocation(CSIDL_APPDATA)` + `"KDRemaster"` +
//! `"system.cfg"`) пишет в `%APPDATA%\KDRemaster\system.cfg`, общий с `Options.exe` и ремастером.
//! Порт (решение владельца {ОТСТ}) держит СВОЙ файл, отдельный от ремастера, В КАТАЛОГЕ ИГРЫ:
//! `<каталог игры>/kdrport_config/system.cfg`. Подкаталог нужен потому, что в каталоге игры уже лежит
//! стоковый рукотворный `system.cfg` (47 байт), его порт не трогает.
//!
//! Порядок выбора каталога ([`resolve_config_dir`]):
//! 1. **Каталог игры** `<корень>/kdrport_config` — основной путь: корень известен и в него можно писать
//!    (каталог создаётся при первом запуске).
//! 2. Профильный каталог ремастера ([`profile_config_dir`]) — ЗАПАСНОЙ: корень неизвестен или недоступен
//!    на запись (игра на диске только для чтения).
//!
//! Переопределения через окружение НЕТ: конфиг везде один — из каталога игры. Тесты читают тот же
//! `kdrport_config/system.cfg`, что и игра (если файла нет — умолчания реестра), а запись в тестах
//! заблокирована охранником `kdgame::core::config` (запись включает только настоящий запуск игры).
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Подкаталог `system.cfg` порта внутри каталога игры.
pub const CONFIG_SUBDIR: &str = "kdrport_config";
/// Подкаталог добавочных файлов порта (`kdrport_update/`).
pub const UPDATE_SUBDIR: &str = "kdrport_update";
/// Подкаталог HD-картинок интерфейса (`kdrport_hd/`): внутри подкаталоги по играм, как у `kdrport_update`.
pub const HD_SUBDIR: &str = "kdrport_hd";
/// Подкаталог журналов запуска и снимков сцены.
pub const LOGS_SUBDIR: &str = "kdrport_logs";
/// Прежние имена (до переименования порта в KDRPort): при старте переносятся на новые.
pub const LEGACY_CONFIG_SUBDIR: &str = "kdr_config";
pub const LEGACY_UPDATE_SUBDIR: &str = "kdr_update";
/// Каталог журналов у прежних версий был общим словом `logs`: он переносится, только если там одни
/// файлы порта ([`looks_like_port_logs`]) — каталог с таким именем мог завести и кто-то другой.
pub const LEGACY_LOGS_SUBDIR: &str = "logs";
/// Прежний кэш материализации паков: не переносится, а удаляется (кэш пересоздаётся сам).
pub const LEGACY_CACHE_SUBDIR: &str = ".kdr_vfs_cache";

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

/// `<корень>/kdrport_config`, если его можно создать и в него можно писать; иначе `None`.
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

/// Каталог `system.cfg`: `<корень>/kdrport_config` (основной) > профиль ремастера (запасной).
#[must_use]
pub fn resolve_config_dir(game_root: Option<&Path>) -> PathBuf {
    game_root
        .and_then(game_config_dir)
        .unwrap_or_else(profile_config_dir)
}

pub use crate::game_dir::is_game_root;

/// Где искать игру, когда запуск корень не сообщил (`Options`, тесты): общий поиск
/// [`crate::game_dir::find_game_root`] — `KDR_GAME_DIR`, последняя выбранная установка, папка
/// программы, текущая папка; каждый кандидат проверяется, как при старте игры. `None` — не нашли.
#[must_use]
pub fn discover_game_root() -> Option<PathBuf> {
    crate::game_dir::find_game_root()
}

/// Переносит `<root>/<old>` в `<root>/<new>`, если старая папка есть, а новой нет. `true` — перенесли.
/// Обе на месте или нет старой — ничего не трогает; отказ ОС (занято, чужие права) — тоже `false`:
/// запуск из-за миграции падать не должен.
pub fn migrate_dir(root: &Path, old: &str, new: &str) -> bool {
    let (from, to) = (root.join(old), root.join(new));
    from.is_dir() && !to.exists() && std::fs::rename(&from, &to).is_ok()
}

/// Каталог `logs` принадлежит порту: в нём есть файлы и ВСЕ они названы по-портовому (`kdr_…`).
#[must_use]
pub fn looks_like_port_logs(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut any = false;
    for entry in entries.filter_map(Result::ok) {
        any = true;
        if !entry.file_name().to_string_lossy().starts_with("kdr_") {
            return false;
        }
    }
    any
}

/// Каталог `kdr_config` принадлежит порту: в нём только файлы настроек порта (`system.cfg`,
/// `keys.cfg`, `launcher.cfg`, проба записи) и служебные файлы macOS (`._*`, `.DS_Store`).
#[must_use]
pub fn looks_like_port_config(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.filter_map(Result::ok).all(|entry| {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        entry.path().is_file()
            && (name.starts_with("._")
                || name.ends_with(".cfg")
                || name == ".ds_store"
                || name == ".kdr_write_probe")
    })
}

/// Переносит папки порта со старых имён на новые (`kdr_config` → `kdrport_config`, только если в нём
/// одни файлы настроек порта; `kdr_update` → `kdrport_update/kdr` — старые версии порта клали туда
/// только правки КДР, а файлы прямо в корне `kdrport_update/` больше не читаются; `logs` →
/// `kdrport_logs`, только если это журналы порта) и удаляет кэш `.kdr_vfs_cache` (он
/// пересоздаётся сам). Чужое не трогается: имена и содержимое проверяются, ничего не
/// перезаписывается. Зовут ТОЛЬКО настоящие запуски игры и окна настроек (тесты каталога игры не
/// переименовывают); повторный вызов ничего не делает. Возвращает перенесённые имена (старые) —
/// для журнала.
pub fn migrate_legacy_layout(root: &Path) -> Vec<&'static str> {
    let mut moved = Vec::new();
    if looks_like_port_config(&root.join(LEGACY_CONFIG_SUBDIR))
        && migrate_dir(root, LEGACY_CONFIG_SUBDIR, CONFIG_SUBDIR)
    {
        moved.push(LEGACY_CONFIG_SUBDIR);
    }
    let update_kdr = format!("{UPDATE_SUBDIR}/kdr");
    if root.join(LEGACY_UPDATE_SUBDIR).is_dir()
        && !root.join(&update_kdr).exists()
        && std::fs::create_dir_all(root.join(UPDATE_SUBDIR)).is_ok()
        && migrate_dir(root, LEGACY_UPDATE_SUBDIR, &update_kdr)
    {
        moved.push(LEGACY_UPDATE_SUBDIR);
    }
    remove_tree_tolerant(&root.join(LEGACY_CACHE_SUBDIR));
    if looks_like_port_logs(&root.join(LEGACY_LOGS_SUBDIR))
        && migrate_dir(root, LEGACY_LOGS_SUBDIR, LOGS_SUBDIR)
    {
        moved.push(LEGACY_LOGS_SUBDIR);
    }
    moved
}

/// Рекурсивное удаление, которое не обрывается на уже исчезнувшем файле: на exFAT macOS сама убирает двойник `._имя` вместе с файлом, и `std::fs::remove_dir_all` падает на нём с `NotFound`, оставляя дерево недоудалённым.
pub fn remove_tree_tolerant(path: &Path) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return;
    };
    if meta.is_dir() {
        // Список читается целиком до удаления и перечитывается: на exFAT обход, идущий одновременно с удалением, пропускает записи.
        for _ in 0..4 {
            let Ok(entries) = std::fs::read_dir(path) else {
                break;
            };
            let children: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
            if children.is_empty() {
                break;
            }
            for child in &children {
                remove_tree_tolerant(child);
            }
        }
        let _ = std::fs::remove_dir(path);
    } else {
        let _ = std::fs::remove_file(path);
    }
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
    fn legacy_config_dir_is_renamed_with_its_files() {
        let root = scratch("mig-config");
        std::fs::create_dir_all(root.join("kdr_config")).unwrap();
        std::fs::write(root.join("kdr_config").join("system.cfg"), b"a 1\n").unwrap();
        assert_eq!(migrate_legacy_layout(&root), vec![LEGACY_CONFIG_SUBDIR]);
        assert_eq!(resolve_config_dir(Some(&root)), root.join(CONFIG_SUBDIR));
        assert!(!root.join("kdr_config").exists());
        assert_eq!(
            std::fs::read(root.join(CONFIG_SUBDIR).join("system.cfg")).unwrap(),
            b"a 1\n"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn migration_never_overwrites_an_existing_new_dir() {
        let root = scratch("mig-both");
        std::fs::create_dir_all(root.join("kdr_update")).unwrap();
        std::fs::write(root.join("kdr_update").join("old.txt"), b"old").unwrap();
        std::fs::create_dir_all(root.join("kdrport_update").join("kdr")).unwrap();
        std::fs::write(root.join("kdrport_update/kdr/new.txt"), b"new").unwrap();
        std::fs::create_dir_all(root.join("kdr_config")).unwrap();
        std::fs::write(root.join("kdr_config").join("system.cfg"), b"old").unwrap();
        std::fs::create_dir_all(root.join("kdrport_config")).unwrap();
        std::fs::write(root.join("kdrport_config").join("system.cfg"), b"new").unwrap();
        assert!(migrate_legacy_layout(&root).is_empty());
        assert!(root.join("kdr_update").join("old.txt").is_file());
        assert!(root.join("kdrport_update/kdr/new.txt").is_file());
        assert!(!root.join("kdrport_update/kdr/old.txt").exists());
        assert_eq!(
            std::fs::read(root.join("kdrport_config/system.cfg")).unwrap(),
            b"new"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn migration_moves_update_and_port_logs_but_not_foreign_logs() {
        let root = scratch("mig-all");
        std::fs::create_dir_all(root.join("kdr_update").join("Scripts")).unwrap();
        std::fs::write(root.join("kdr_update/Scripts/a.act"), b"x").unwrap();
        std::fs::create_dir_all(root.join("logs")).unwrap();
        std::fs::write(root.join("logs/kdr_2026-10-11_10-00-00.log"), b"l").unwrap();
        std::fs::write(root.join("logs/kdr_snapshot_001.png"), b"p").unwrap();
        std::fs::create_dir_all(root.join(".kdr_vfs_cache/pak-x")).unwrap();
        std::fs::write(root.join(".kdr_vfs_cache/pak-x/a.bin"), b"c").unwrap();
        let moved = migrate_legacy_layout(&root);
        assert_eq!(moved, vec![LEGACY_UPDATE_SUBDIR, LEGACY_LOGS_SUBDIR]);
        assert!(!root.join(".kdr_vfs_cache").exists(), "старый кэш удалён");
        assert!(
            root.join("kdrport_update/kdr/Scripts/a.act").is_file(),
            "старые правки — правки КДР"
        );
        assert!(root
            .join("kdrport_logs/kdr_2026-10-11_10-00-00.log")
            .is_file());
        assert!(!root.join("logs").exists());
        // Повторно — ничего.
        assert!(migrate_legacy_layout(&root).is_empty());

        // Чужие `logs` (есть посторонний файл) и пустые не трогаются.
        let other = scratch("mig-foreign");
        std::fs::create_dir_all(other.join("logs")).unwrap();
        assert!(migrate_legacy_layout(&other).is_empty());
        std::fs::write(other.join("logs/kdr_a.log"), b"l").unwrap();
        std::fs::write(other.join("logs/crash.txt"), b"c").unwrap();
        assert!(migrate_legacy_layout(&other).is_empty());
        assert!(other.join("logs").is_dir());
        assert!(!other.join("kdrport_logs").exists());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&other);
    }

    /// Каталог `kdr_config`, в котором есть что-то кроме настроек порта, — не наш: не переносится.
    #[test]
    fn a_foreign_kdr_config_is_left_alone() {
        let root = scratch("mig-foreign-config");
        std::fs::create_dir_all(root.join("kdr_config")).unwrap();
        std::fs::write(root.join("kdr_config/system.cfg"), b"a 1\n").unwrap();
        std::fs::write(root.join("kdr_config/notes.doc"), b"x").unwrap();
        assert!(migrate_legacy_layout(&root).is_empty());
        assert!(root.join("kdr_config/notes.doc").is_file());
        assert!(!root.join(CONFIG_SUBDIR).exists());
        // Настройки порта и двойники macOS — наши.
        let ours = scratch("mig-own-config");
        std::fs::create_dir_all(ours.join("kdr_config")).unwrap();
        std::fs::write(ours.join("kdr_config/system.cfg"), b"a 1\n").unwrap();
        std::fs::write(ours.join("kdr_config/._system.cfg"), b"").unwrap();
        std::fs::write(ours.join("kdr_config/keys.cfg"), b"").unwrap();
        assert_eq!(migrate_legacy_layout(&ours), vec![LEGACY_CONFIG_SUBDIR]);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&ours);
    }

    #[test]
    fn an_unusable_root_falls_back_to_the_profile() {
        let blocker = scratch("blocker").join("file");
        std::fs::write(&blocker, b"not a dir").unwrap();
        assert_eq!(resolve_config_dir(Some(&blocker)), profile_config_dir());
        assert_eq!(resolve_config_dir(None), profile_config_dir());
    }
}
