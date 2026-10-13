//! Общие настройки ПОРТА — одни на все игры, в папке пользователя KDRPort.
//!
//! {ДИЗ ПОРТА} (решение владельца 2026-10-13): у каждой игры свой `<игра>/kdrport_config/system.cfg`,
//! и настройки порта (окно, масштаб интерфейса, YOLO, консоль, журнал) расходились между играми:
//! на ремастере кадр 2560×1440, на свежей 1.8 — умолчание 1600×1200 с полосами. Теперь:
//!
//! * ключи `port.*` ([`is_port_key`]) живут в [`FILE_NAME`] в папке пользователя
//!   ([`crate::game_dir::user_dir`], рядом с `installs.txt`);
//! * раскладка клавиш (`keys.cfg`) и флаги запуска окна настроек (`launcher.cfg`) — там же
//!   ([`SHARED_FILES`]);
//! * ключи игры (`system.*`, `game.*` и прочие ключи оригинала) остаются в
//!   `<игра>/kdrport_config/system.cfg`.
//!
//! Приоритет для `port.*`: общий файл > файл игры. Пока общего файла нет (или папки пользователя
//! нет вовсе), `port.*` читаются из файла игры и пишутся туда же, как раньше. Когда общий файл
//! есть, `port.*` в файле игры не читаются и при следующей записи файла игры из него уходят.
//!
//! Перенос ([`migrate_in`]): при первом запуске (игры или окна настроек), если общего файла ещё
//! нет, `port.*` берутся из `system.cfg` последней выбранной установки (`installs.txt`), а если её
//! файла нет — из файла запускаемой игры; `keys.cfg`/`launcher.cfg` копируются оттуда же. Пара
//! `1600×1200` в переносимом файле — бывшее умолчание порта, которое игра писала при каждом выходе,
//! а не выбор игрока: она переносится как «по экрану» ([`OLD_DEFAULT_SIZE`]).
use crate::settings::Settings;
use std::path::{Path, PathBuf};

/// Имя общего файла настроек порта в папке пользователя.
pub const FILE_NAME: &str = "port.cfg";

/// Прочие общие файлы порта: раскладка клавиш и флаги запуска окна настроек.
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

/// Бывшее умолчание размера (`1600×1200`, 2× холст меню): при переносе в общий файл становится
/// «по экрану» (см. модуль).
pub const OLD_DEFAULT_SIZE: (i64, i64) = (1600, 1200);

/// Ключ порта (общий для всех игр), а не игры.
#[must_use]
pub fn is_port_key(key: &str) -> bool {
    key.starts_with(PORT_PREFIX)
}

/// Какие ключи пишет файл.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// Все (общего файла нет: прежний единый `system.cfg`).
    All,
    /// Только ключи игры (`system.cfg` игры при наличии общего файла).
    Game,
    /// Только `port.*` (общий файл).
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

/// Путь общего файла в папке пользователя.
#[must_use]
pub fn path_in(user_dir: &Path) -> PathBuf {
    user_dir.join(FILE_NAME)
}

/// Папка общих файлов: папка пользователя этой ОС ([`crate::game_dir::user_dir`]).
#[must_use]
pub fn dir() -> Option<PathBuf> {
    crate::game_dir::user_dir()
}

/// Папка общих файлов, если общий файл в ней уже есть (перенос сделан): тогда `port.*`, клавиши и
/// флаги запуска читаются оттуда. `None` — всё по-старому в `kdrport_config/` игры.
#[must_use]
pub fn active_dir_in(user_dir: Option<&Path>) -> Option<PathBuf> {
    let dir = user_dir?;
    path_in(dir).is_file().then(|| dir.to_path_buf())
}

/// Размер в файле — «по экрану» (хоть одна из сторон [`BY_SCREEN`]).
#[must_use]
pub fn size_is_by_screen(width: i64, height: i64) -> bool {
    width == BY_SCREEN || height == BY_SCREEN
}

/// Что сделал перенос.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Migration {
    /// Общий файл уже был.
    AlreadyDone,
    /// Создан из `system.cfg` установки (путь файла-источника).
    FromGame(PathBuf),
    /// Источника не нашлось: создан с умолчаниями.
    Defaults,
}

impl Migration {
    /// Строка для журнала; `None` — ничего не делалось.
    #[must_use]
    pub fn describe(&self, target: &Path) -> Option<String> {
        match self {
            Migration::AlreadyDone => None,
            Migration::FromGame(source) => Some(format!(
                "общие настройки порта перенесены из {} в {}",
                source.display(),
                target.display()
            )),
            Migration::Defaults => Some(format!(
                "общие настройки порта созданы с умолчаниями: {}",
                target.display()
            )),
        }
    }
}

/// `system.cfg` порта в каталоге установки (без создания папок).
fn game_config_file(root: &Path) -> PathBuf {
    root.join(crate::paths::CONFIG_SUBDIR).join("system.cfg")
}

/// Перенос при первом запуске (см. модуль). `current_root` — каталог запускаемой игры (запасной
/// источник, если у последней выбранной установки файла нет).
///
/// # Errors
/// Не создалась папка пользователя или не записался общий файл.
pub fn migrate_in(user_dir: &Path, current_root: Option<&Path>) -> std::io::Result<Migration> {
    let target = path_in(user_dir);
    if target.exists() {
        return Ok(Migration::AlreadyDone);
    }
    let last = crate::installs::Installs::load(user_dir)
        .last()
        .map(|item| item.path.clone());
    let source_root = last
        .iter()
        .map(PathBuf::as_path)
        .chain(current_root)
        .find(|root| game_config_file(root).is_file())
        .map(Path::to_path_buf);
    std::fs::create_dir_all(user_dir)?;
    let Some(root) = source_root else {
        std::fs::write(&target, Settings::defaults().serialize_in(Scope::Port))?;
        return Ok(Migration::Defaults);
    };
    let source = game_config_file(&root);
    let settings = port_settings_from(&Settings::load(&source));
    std::fs::write(&target, settings.serialize_in(Scope::Port))?;
    // Клавиши и флаги запуска — из той же установки, если у пользователя их ещё нет.
    let source_dir = root.join(crate::paths::CONFIG_SUBDIR);
    for name in SHARED_FILES {
        let (from, to) = (source_dir.join(name), user_dir.join(name));
        if from.is_file() && !to.exists() {
            let _ = std::fs::copy(&from, &to);
        }
    }
    Ok(Migration::FromGame(source))
}

/// [`migrate_in`] для папки пользователя этой ОС; нет папки — `None`.
pub fn migrate(current_root: Option<&Path>) -> Option<std::io::Result<Migration>> {
    dir().map(|dir| migrate_in(&dir, current_root))
}

/// Настройки, которые уходят в общий файл при переносе: как в файле игры, только бывшее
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
    fn the_last_selected_install_feeds_the_shared_file_once() {
        let base = scratch("last");
        let (user, remaster, pc18) = (base.join("user"), base.join("kdr"), base.join("pc18"));
        game_with(
            &remaster,
            "port.window.width \"2560\"\r\nport.window.height \"1440\"\r\nport.yolo.enabled \"1\"\r\ngame.type \"0\"\r\n",
        );
        game_with(
            &pc18,
            "port.window.width \"1600\"\r\nport.window.height \"1200\"\r\n",
        );
        std::fs::write(
            remaster.join(crate::paths::CONFIG_SUBDIR).join("keys.cfg"),
            "port.key.end_turn \"KeyE\"\r\n",
        )
        .unwrap();
        let mut list = crate::installs::Installs::default();
        list.add(&pc18, GameKind::PreRemaster18);
        list.select(&remaster, GameKind::KdrRemaster);
        list.save(&user).unwrap();

        // Запускается 1.8, но источник — последняя выбранная (ремастер).
        let done = migrate_in(&user, Some(&pc18)).unwrap();
        assert_eq!(
            done,
            Migration::FromGame(remaster.join("kdrport_config/system.cfg"))
        );
        let shared = Settings::load(&path_in(&user));
        assert_eq!(shared.int(WINDOW_WIDTH_KEY), 2560);
        assert_eq!(shared.int(WINDOW_HEIGHT_KEY), 1440);
        assert!(shared.flag("port.yolo.enabled"));
        let text = std::fs::read_to_string(path_in(&user)).unwrap();
        assert!(
            !text.contains("game.type"),
            "ключи игры в общий файл не идут"
        );
        assert!(user.join("keys.cfg").is_file(), "раскладка перенесена");
        // Повторно — ничего.
        assert_eq!(
            migrate_in(&user, Some(&pc18)).unwrap(),
            Migration::AlreadyDone
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn the_old_written_default_size_becomes_by_screen() {
        let base = scratch("olddefault");
        let (user, pc18) = (base.join("user"), base.join("pc18"));
        game_with(
            &pc18,
            "port.window.width \"1600\"\r\nport.window.height \"1200\"\r\nport.window.mode \"1\"\r\n",
        );
        // Списка нет: источник — запускаемая игра.
        assert!(matches!(
            migrate_in(&user, Some(&pc18)).unwrap(),
            Migration::FromGame(_)
        ));
        let shared = Settings::load(&path_in(&user));
        assert_eq!(shared.int(WINDOW_WIDTH_KEY), BY_SCREEN);
        assert_eq!(shared.int(WINDOW_HEIGHT_KEY), BY_SCREEN);
        assert_eq!(shared.int("port.window.mode"), 1, "режим переносится");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn without_any_source_the_shared_file_holds_defaults() {
        let base = scratch("nosource");
        let user = base.join("user");
        assert_eq!(migrate_in(&user, None).unwrap(), Migration::Defaults);
        let shared = Settings::load(&path_in(&user));
        assert!(size_is_by_screen(
            shared.int(WINDOW_WIDTH_KEY),
            shared.int(WINDOW_HEIGHT_KEY)
        ));
        assert_eq!(active_dir_in(Some(&user)), Some(user.clone()));
        assert_eq!(active_dir_in(Some(&base.join("nobody"))), None);
        let _ = std::fs::remove_dir_all(&base);
    }
}
