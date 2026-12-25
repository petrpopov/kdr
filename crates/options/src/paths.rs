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
    dir_is_writable(&dir).then_some(dir)
}

/// Каталог `system.cfg`: папка игры, а для диска только для чтения — профиль этой установки.
#[must_use]
pub fn resolve_config_dir(game_root: Option<&Path>) -> PathBuf {
    let Some(root) = game_root else {
        return profile_config_dir();
    };
    game_config_dir(root).unwrap_or_else(|| {
        let user = crate::game_dir::user_dir().unwrap_or_else(profile_config_dir);
        crate::port_config::profile_in(&user, root)
    })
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

/// Подкаталог HD-ресурсов в папке пользователя: внутри — по каталогу на установку
/// ([`hd_user_dir`]), в нём та же раскладка, что у `<игра>/kdrport_hd/` (`<игра>/...`).
pub const HD_USER_SUBDIR: &str = "hd";
/// Метка версии установленного HD-пака: `<корень HD>/<игра>/.kdrport_hd_version`.
/// Первая строка — версия, с 0.2.1 вторая — отпечаток содержимого для безопасной замены.
pub const HD_VERSION_FILE: &str = ".kdrport_hd_version";

/// Корень HD-ресурсов в папке пользователя (сюда ставятся паки, если в каталог игры писать нельзя):
/// macOS `~/Library/Application Support/KDRPort/hd`, Windows `%APPDATA%\KDRPort\hd`, Linux
/// `$XDG_DATA_HOME/kdrport/hd` (иначе `~/.local/share/kdrport/hd`). Непустой
/// [`crate::game_dir::USER_DIR_ENV`] главнее (стенды и ручные проверки). `None` — нет домашней папки.
#[must_use]
pub fn hd_user_root() -> Option<PathBuf> {
    if let Some(dir) =
        std::env::var_os(crate::game_dir::USER_DIR_ENV).filter(|value| !value.is_empty())
    {
        return Some(PathBuf::from(dir).join(HD_USER_SUBDIR));
    }
    hd_user_root_for(
        crate::game_dir::Os::current(),
        &crate::game_dir::UserDirEnv::from_process(),
        std::env::var_os("XDG_DATA_HOME"),
    )
}

/// [`hd_user_root`] для заданной ОС и окружения (тесты). На Linux данные — не настройки:
/// `$XDG_DATA_HOME`, а не `$XDG_CONFIG_HOME`, как у [`crate::game_dir::user_dir_for`].
#[must_use]
pub fn hd_user_root_for(
    os: crate::game_dir::Os,
    env: &crate::game_dir::UserDirEnv,
    xdg_data_home: Option<OsString>,
) -> Option<PathBuf> {
    use crate::game_dir::Os;
    match os {
        Os::Linux => xdg_data_home
            .filter(|dir| !dir.is_empty())
            .map(|dir| PathBuf::from(dir).join("kdrport"))
            .or_else(|| {
                env.home
                    .clone()
                    .filter(|home| !home.is_empty())
                    .map(|home| {
                        PathBuf::from(home)
                            .join(".local")
                            .join("share")
                            .join("kdrport")
                    })
            })
            .map(|dir| dir.join(HD_USER_SUBDIR)),
        Os::Mac | Os::Windows => {
            crate::game_dir::user_dir_for(os, env).map(|dir| dir.join(HD_USER_SUBDIR))
        }
    }
}

/// Имя каталога установки внутри [`hd_user_root`]: имя папки игры (только буквы, цифры, `-`, `_`)
/// и 64-битная FNV-1a полного пути (после `canonicalize`, если он удался) — две папки с одинаковым
/// именем не делят один каталог. Хэш свой, а не `DefaultHasher`: тот между версиями Rust не
/// обязан совпадать, а имя должно жить дольше одной сборки.
#[must_use]
pub fn hd_game_key(game_root: &Path) -> String {
    let full = std::fs::canonicalize(game_root).unwrap_or_else(|_| game_root.to_path_buf());
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in full.to_string_lossy().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let name: String = full
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    if name.is_empty() {
        format!("{hash:016x}")
    } else {
        format!("{name}-{hash:016x}")
    }
}

/// Запасной корень HD-ресурсов установки `game_root` в папке пользователя (`<hd_user_root>/<ключ>`,
/// [`hd_game_key`]); существование не проверяется. Его же читает игра как средний HD-слой.
#[must_use]
pub fn hd_user_dir(game_root: &Path) -> Option<PathBuf> {
    hd_user_root().map(|root| root.join(hd_game_key(game_root)))
}

/// Можно ли писать в `dir`: каталог создаётся, если его нет, и в него пишется пробный файл (флаг
/// «только для чтения» не отвечает за права на диске: том read-only, чужой владелец).
#[must_use]
pub fn dir_is_writable(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".kdr_write_probe");
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

/// Куда ставить HD-пак установки `game_root`: `<игра>/kdrport_hd`, если туда можно писать, иначе
/// `user_fallback` (обычно [`hd_user_dir`]). `None` — писать некуда.
#[must_use]
pub fn hd_install_root_in(game_root: &Path, user_fallback: Option<PathBuf>) -> Option<PathBuf> {
    let strong = game_root.join(HD_SUBDIR);
    if dir_is_writable(&strong) {
        return Some(strong);
    }
    user_fallback.filter(|dir| dir_is_writable(dir))
}

/// [`hd_install_root_in`] с настоящей папкой пользователя.
#[must_use]
pub fn hd_install_root(game_root: &Path) -> Option<PathBuf> {
    hd_install_root_in(game_root, hd_user_dir(game_root))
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
    fn hd_goes_into_a_writable_game_dir_else_into_the_user_dir() {
        let root = scratch("hd-root");
        let user = scratch("hd-user").join("hd").join("game-key");
        assert_eq!(
            hd_install_root_in(&root, Some(user.clone())),
            Some(root.join(HD_SUBDIR))
        );
        assert!(!user.exists(), "запасной каталог не создаётся без нужды");
        // Каталог игры недоступен на запись (на месте корня — файл): пак уходит в папку пользователя.
        let blocker = scratch("hd-blocker").join("file");
        std::fs::write(&blocker, b"x").unwrap();
        assert_eq!(
            hd_install_root_in(&blocker, Some(user.clone())),
            Some(user.clone())
        );
        assert!(user.is_dir());
        assert_eq!(hd_install_root_in(&blocker, None), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn hd_user_root_follows_the_platform() {
        use crate::game_dir::{Os, UserDirEnv};
        let env = UserDirEnv {
            home: Some("/home/u".into()),
            appdata: Some("C:/Users/u/AppData/Roaming".into()),
            xdg_config_home: Some("/cfg".into()),
        };
        assert_eq!(
            hd_user_root_for(Os::Mac, &env, None),
            Some(PathBuf::from(
                "/home/u/Library/Application Support/KDRPort/hd"
            ))
        );
        assert_eq!(
            hd_user_root_for(Os::Windows, &env, None),
            Some(PathBuf::from("C:/Users/u/AppData/Roaming/KDRPort/hd"))
        );
        assert_eq!(
            hd_user_root_for(Os::Linux, &env, Some("/data".into())),
            Some(PathBuf::from("/data/kdrport/hd"))
        );
        assert_eq!(
            hd_user_root_for(Os::Linux, &env, None),
            Some(PathBuf::from("/home/u/.local/share/kdrport/hd"))
        );
    }

    #[test]
    fn hd_game_key_is_stable_and_tells_same_named_folders_apart() {
        let a = Path::new("/no/such/a/Paradise Cracked");
        let b = Path::new("/no/such/b/Paradise Cracked");
        assert_eq!(hd_game_key(a), hd_game_key(a));
        assert_ne!(hd_game_key(a), hd_game_key(b));
        assert!(hd_game_key(a).starts_with("Paradise_Cracked-"));
        // FNV-1a задана здесь, а не хэшером std: значение закреплено.
        assert_eq!(hd_game_key(Path::new("")), "cbf29ce484222325");
    }

    #[test]
    fn an_unusable_root_falls_back_to_the_profile() {
        let blocker = scratch("blocker").join("file");
        std::fs::write(&blocker, b"not a dir").unwrap();
        let fallback = resolve_config_dir(Some(&blocker));
        assert_ne!(fallback, profile_config_dir());
        assert_ne!(fallback, resolve_config_dir(Some(&blocker.join("another"))));
        assert_eq!(resolve_config_dir(None), profile_config_dir());
    }
}
