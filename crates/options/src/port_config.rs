//! Отдельный профиль порта для каждой папки игры: profiles/<ключ установки>/.
//! Внутри — port.cfg, keys.cfg и launcher.cfg. Список установок остаётся общим.
//!
//! Версия 0.2.1 хранила одну раскладку и один набор опций на все игры. Перед первой
//! записью списка или открытием профиля сохраняем снимок старого списка и настроек.
//! Только уже известные установки получают эту копию, даже если внешний диск
//! подключили позднее. Новая установка импортирует лишь собственный kdrport_config.
use crate::settings::Settings;
use std::path::{Path, PathBuf};

/// Имя файла настроек порта в профиле установки.
pub const FILE_NAME: &str = "port.cfg";

/// Прочие файлы профиля: раскладка клавиш и флаги запуска окна настроек.
pub const SHARED_FILES: [&str; 2] = [crate::keymap::FILE_NAME, LAUNCHER_FILE];

/// Флаги запуска окна настроек.
pub const LAUNCHER_FILE: &str = "launcher.cfg";

/// Префикс ключей порта.
pub const PORT_PREFIX: &str = "port.";

/// Ключи ширины и высоты кадра/окна; `0` — «по экрану» ([`BY_SCREEN`]).
pub const WINDOW_WIDTH_KEY: &str = "port.window.width";
pub const WINDOW_HEIGHT_KEY: &str = "port.window.height";

/// Значение размера «по экрану»: полный экран — родное разрешение монитора, окно — по пропорциям
/// монитора. Умолчание порта; явное число в файле не трогается.
pub const BY_SCREEN: i64 = 0;

/// Бывшее умолчание размера (`1600×1200`, 2× холст меню): при переносе в файл профиля становится
/// «по экрану» (см. модуль).
pub const OLD_DEFAULT_SIZE: (i64, i64) = (1600, 1200);

/// Ключ порта, а не игры.
#[must_use]
pub fn is_port_key(key: &str) -> bool {
    key.starts_with(PORT_PREFIX)
}

/// Какие ключи пишет файл.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Все (отдельного файла нет: прежний единый `system.cfg`).
    All,
    /// Только ключи игры (`system.cfg` игры при наличии отдельного файла).
    Game,
    /// Только `port.*` (файл профиля).
    Port,
}

impl Scope {
    #[must_use]
    pub fn contains(self, key: &str) -> bool {
        match self {
            Scope::All => true,
            Scope::Game => !is_port_key(key),
            Scope::Port => is_port_key(key),
        }
    }
}

/// Путь к файлу настроек внутри профиля.
#[must_use]
pub fn path_in(user_dir: &Path) -> PathBuf {
    user_dir.join(FILE_NAME)
}

/// Общая папка пользователя этой ОС ([`crate::game_dir::user_dir`]).
#[must_use]
pub fn dir() -> Option<PathBuf> {
    crate::game_dir::user_dir()
}

/// Для двух одноимённых каталогов на разных дисках профили различны.
#[must_use]
pub fn profile_in(user: &Path, root: &Path) -> PathBuf {
    user.join("profiles").join(crate::paths::hd_game_key(root))
}

/// Размер в файле — «по экрану» (хоть одна из сторон [`BY_SCREEN`]).
#[must_use]
pub fn size_is_by_screen(width: i64, height: i64) -> bool {
    width == BY_SCREEN || height == BY_SCREEN
}

const LEGACY: &str = "profiles/.shared-0.2.1";

fn copy_optional(from: &Path, to: &Path) -> std::io::Result<()> {
    for name in SHARED_FILES {
        let path = from.join(name);
        if path.try_exists()? {
            create_once(&to.join(name), &std::fs::read(path)?)?;
        }
    }
    Ok(())
}

fn create_once(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if path.try_exists()? {
        return Ok(());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.write_all(bytes)?;
    match tmp.persist_noclobber(path) {
        Ok(_) => Ok(()),
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e.error),
    }
}

/// Снимок делается ДО записи новой установки в installs.txt. Каталог публикуется
/// целиком: второй процесс не может увидеть наполовину перенесённую раскладку.
pub(crate) fn snapshot_legacy(user: &Path) -> std::io::Result<()> {
    let frozen = user.join(LEGACY);
    if frozen.is_dir() || !path_in(user).try_exists()? {
        return Ok(());
    }
    let profiles = user.join("profiles");
    std::fs::create_dir_all(&profiles)?;
    let tmp = tempfile::tempdir_in(&profiles)?;
    let list = crate::installs::Installs::load(user);
    std::fs::write(
        tmp.path().join(crate::installs::INSTALLS_FILE),
        list.render(),
    )?;
    std::fs::copy(path_in(user), path_in(tmp.path()))?;
    copy_optional(user, tmp.path())?;
    match std::fs::rename(tmp.path(), &frozen) {
        Ok(()) => {
            let _ = tmp.keep();
            Ok(())
        }
        Err(_) if frozen.is_dir() => Ok(()),
        Err(e) => Err(e),
    }
}

/// Открывает профиль установки. Никогда не выбирает источник по последней игре.
/// Старые файлы не удаляются, пользовательские изменения не перезаписываются.
///
/// # Errors
/// Не удалось создать профиль или прочитать прежние настройки.
pub fn prepare_in(user: &Path, root: &Path) -> std::io::Result<PathBuf> {
    let profile = profile_in(user, root);
    let target = path_in(&profile);
    if target.is_file() {
        return Ok(profile);
    }
    snapshot_legacy(user)?;
    std::fs::create_dir_all(&profile)?;
    let frozen = user.join(LEGACY);
    let known = frozen.is_dir()
        && crate::installs::Installs::load(&frozen)
            .position(root)
            .is_some();
    let local = root.join(crate::paths::CONFIG_SUBDIR);
    let bytes = if known {
        copy_optional(&frozen, &profile)?;
        // На диске только для чтения 0.2.1 писала system.cfg в профиль KDRemaster.
        // Переносим этот запасной файл только известной установке с тем же ограничением.
        if root.is_dir() && !crate::paths::dir_is_writable(&local) {
            let previous = crate::paths::profile_config_dir().join("system.cfg");
            if previous.try_exists()? {
                create_once(&profile.join("system.cfg"), &std::fs::read(previous)?)?;
            }
        }
        std::fs::read(path_in(&frozen))?
    } else {
        copy_optional(&local, &profile)?;
        let game = Settings::load(&local.join("system.cfg"));
        port_settings_from(&game)
            .serialize_in(Scope::Port)
            .into_bytes()
    };
    // port.cfg — признак, что перенос всех файлов завершён.
    create_once(&target, &bytes)?;
    Ok(profile)
}

/// Настройки, которые уходят в файл профиля при переносе: как в файле игры, только бывшее
/// умолчание размера ([`OLD_DEFAULT_SIZE`]) становится «по экрану».
#[must_use]
pub fn port_settings_from(game: &Settings) -> Settings {
    let mut out = game.clone();
    if (out.int(WINDOW_WIDTH_KEY), out.int(WINDOW_HEIGHT_KEY)) == OLD_DEFAULT_SIZE {
        out.set(WINDOW_WIDTH_KEY, crate::catalog::Value::Int(BY_SCREEN));
        out.set(WINDOW_HEIGHT_KEY, crate::catalog::Value::Int(BY_SCREEN));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_kind::GameKind;

    fn scratch(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("kdrport-portcfg-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn game_with(root: &Path, text: &str) {
        let dir = root.join(crate::paths::CONFIG_SUBDIR);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("system.cfg"), text).unwrap();
    }

    #[test]
    fn port_keys_are_exactly_the_port_prefix() {
        assert!(is_port_key("port.window.width"));
        assert!(is_port_key("port.yolo.enabled"));
        assert!(!is_port_key("game.type"));
        assert!(!is_port_key("system.video.gamma"));
        assert!(Scope::Game.contains("game.mod") && !Scope::Game.contains("port.ui.scale"));
        assert!(Scope::Port.contains("port.ui.scale") && !Scope::Port.contains("game.mod"));
        // Каталог: всё, что не `port.*`, — ключи оригинала (`o(...)`), всё `port.*` — порта.
        for def in crate::catalog::OPTIONS {
            assert_eq!(
                is_port_key(def.key),
                def.origin == crate::catalog::Origin::Port,
                "{}",
                def.key
            );
        }
    }

    #[test]
    fn known_installs_keep_settings_but_new_installs_never_inherit() {
        let base = scratch("profiles");
        let user = base.join("user");
        let old1 = base.join("original/game");
        let old2 = base.join("remaster/game");
        let new = base.join("new/game");
        let mut list = crate::installs::Installs::default();
        list.add(&old1, GameKind::PreRemaster18);
        list.select(&old2, GameKind::KdrRemaster);
        list.save(&user).unwrap();
        std::fs::write(path_in(&user), "port.yolo.enabled \"1\"\n").unwrap();
        std::fs::write(user.join("keys.cfg"), "port.key.run \"KeyU\"\n").unwrap();
        std::fs::write(user.join("launcher.cfg"), "nointro \"1\"\n").unwrap();
        // Реальный первый запуск: сначала запоминается новая папка, потом строится окно.
        list.select(&new, GameKind::KdrRemaster);
        list.save(&user).unwrap();
        let fresh = prepare_in(&user, &new).unwrap();
        assert!(!Settings::load(&path_in(&fresh)).flag("port.yolo.enabled"));
        assert!(!fresh.join("keys.cfg").exists());
        assert!(!fresh.join("launcher.cfg").exists());
        let a = prepare_in(&user, &old1).unwrap();
        let b = prepare_in(&user, &old2).unwrap();
        assert_ne!(a, b);
        for profile in [&a, &b] {
            for name in [FILE_NAME, "keys.cfg", "launcher.cfg"] {
                assert_eq!(
                    std::fs::read(profile.join(name)).unwrap(),
                    std::fs::read(user.join(name)).unwrap()
                );
            }
        }
        std::fs::write(path_in(&a), "port.yolo.enabled \"0\"\n").unwrap();
        assert!(
            !Settings::load(&path_in(&prepare_in(&user, &old1).unwrap())).flag("port.yolo.enabled")
        );
        assert!(Settings::load(&path_in(&b)).flag("port.yolo.enabled"));
        assert!(Settings::load(&path_in(&user)).flag("port.yolo.enabled"));
    }

    #[test]
    fn fresh_install_imports_only_its_own_previous_files() {
        let base = scratch("local-import");
        let user = base.join("user");
        let first = base.join("pc18");
        let second = base.join("remaster");
        game_with(&first, "port.window.width \"1600\"\nport.window.height \"1200\"\nport.window.mode \"1\"\nport.yolo.enabled \"1\"\n");
        let src = first.join(crate::paths::CONFIG_SUBDIR);
        std::fs::write(src.join("keys.cfg"), "port.key.run \"KeyU\"").unwrap();
        let a = prepare_in(&user, &first).unwrap();
        let b = prepare_in(&user, &second).unwrap();
        let cfg = Settings::load(&path_in(&a));
        assert_eq!(cfg.int(WINDOW_WIDTH_KEY), BY_SCREEN);
        assert_eq!(cfg.int("port.window.mode"), 1);
        assert!(cfg.flag("port.yolo.enabled"));
        assert!(a.join("keys.cfg").is_file());
        assert!(!b.join("keys.cfg").is_file());
        assert!(!Settings::load(&path_in(&b)).flag("port.yolo.enabled"));
        assert!(!path_in(&user).exists());
    }
}
