//! Где лежит установленная игра: поиск каталога, проверка выбранной папки и список установок
//! пользователя ([`crate::installs`], `installs.txt`) — ОДИН код для игры (`kdrport`) и окна
//! настроек (`kdrport-options`).
//!
//! Каталог годен, если в нём узнаётся одна из четырёх игр порта — «Код Доступа: Рай» ремастер,
//! ремастер 2.1, «Власть Закона: Полицейские истории», «Код Доступа: Рай» 1.8 — ПО ДАННЫМ:
//! паки `Data/` (у 1.8 `data/`) или распакованные каталоги ([`crate::game_kind`],
//! [`validate_game_dir`]). Исполняемые файлы игры порту не нужны (решение владельца
//! 2026-10-12: распаковщик установщика кладёт только данные). Порядок поиска
//! ([`find_game_root_in`]) — решение владельца:
//! 1. переменная окружения `KDR_GAME_DIR`: её задают руками, значит хотят именно эту папку
//!    (решение владельца 2026-10-12; раньше запомненный путь её перебивал);
//! 2. последняя выбранная установка из списка пользователя (удачный выбор в окне запоминается);
//!    остальные установки списка сами не выбираются: молча запустить другую игру нельзя;
//! 3. папка программы (на macOS ещё папка, где лежит `.app`, и папки выше `Contents/MacOS`) и
//!    текущая папка. В отладочной сборке в конце — зашитый путь машины разработчика.
//!
//! Список лежит в папке пользователя ([`user_dir_for`]), формат — [`crate::installs`]:
//! * macOS `~/Library/Application Support/KDRPort/installs.txt`;
//! * Windows `%APPDATA%\KDRPort\installs.txt`;
//! * Linux `$XDG_CONFIG_HOME/kdrport/installs.txt` (по умолчанию `~/.config/kdrport/`).
//!
//! Прежний `game_dir.txt` (одна строка с путём) читается и переносится в список.
//!
//! Чистая логика не читает окружение сама: платформа и переменные приходят параметрами
//! ([`UserDirEnv`], [`SearchInputs`]), поэтому порядок поиска и путь файла проверяются тестами на
//! любой ОС и без настоящей домашней папки.
use crate::game_kind::GameKind;
use crate::installs::Installs;
use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};

/// Зашитый путь машины разработчика (только отладочные сборки; в поставке его нет).
#[cfg(debug_assertions)]
const DEV_MOUNTED_DIR: Option<&str> = if cfg!(target_os = "macos") {
    Some("/Volumes/T7/Games/ParadiseCrackedRemaster")
} else {
    None
};
#[cfg(not(debug_assertions))]
const DEV_MOUNTED_DIR: Option<&str> = None;

/// Почему выбранная папка не подходит. [`fmt::Display`] — понятная причина для окна.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameDirError {
    /// Путь не папка или её нет.
    NotADirectory,
    /// Нет ни каталога `Data` с паками, ни распакованных данных игры.
    NoGameData,
    /// Данные есть (каталог `Data`), но игра по ним не узнаётся.
    UnknownGame,
}

impl fmt::Display for GameDirError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotADirectory => "Это не папка (или её нет).",
            Self::NoGameData => "В этой папке нет данных игры (папки Data с паками).",
            Self::UnknownGame => {
                "Данные в папке Data не похожи ни на одну из игр, которые знает KDRPort."
            }
        })
    }
}

impl std::error::Error for GameDirError {}

/// Проверяет, что `path` — корень установленной игры: по данным узнаётся одна из игр порта
/// ([`crate::game_kind::detect_game`]). `Data_unpacked` — выгрузка разработчика, не источник.
///
/// # Errors
/// Не папка; нет данных игры; данные есть, но игра не узнана.
pub fn validate_game_dir(path: &Path) -> Result<GameKind, GameDirError> {
    if !path.is_dir() {
        return Err(GameDirError::NotADirectory);
    }
    match crate::game_kind::detect_game(path) {
        GameKind::Unknown if crate::game_kind::data_dir(path).is_none() => {
            Err(GameDirError::NoGameData)
        }
        GameKind::Unknown => Err(GameDirError::UnknownGame),
        kind => Ok(kind),
    }
}

/// Это корень игры (см. [`validate_game_dir`]).
#[must_use]
pub fn is_game_root(path: &Path) -> bool {
    validate_game_dir(path).is_ok()
}

/// Операционная система для выбора папки пользователя.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    Linux,
}

impl Os {
    /// ОС, под которую собрана программа.
    #[must_use]
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

/// Переменные окружения, от которых зависит папка пользователя (подменяются в тестах).
#[derive(Debug, Clone, Default)]
pub struct UserDirEnv {
    pub home: Option<OsString>,
    pub appdata: Option<OsString>,
    pub xdg_config_home: Option<OsString>,
}

impl UserDirEnv {
    /// Настоящее окружение процесса.
    #[must_use]
    pub fn from_process() -> Self {
        Self {
            home: std::env::var_os("HOME"),
            appdata: std::env::var_os("APPDATA"),
            xdg_config_home: std::env::var_os("XDG_CONFIG_HOME"),
        }
    }
}

/// Папка пользовательских файлов порта: macOS `~/Library/Application Support/KDRPort`, Windows
/// `%APPDATA%\KDRPort`, Linux `$XDG_CONFIG_HOME/kdrport` (иначе `~/.config/kdrport`). `None` —
/// не из чего собрать путь (нет домашней папки).
#[must_use]
pub fn user_dir_for(os: Os, env: &UserDirEnv) -> Option<PathBuf> {
    let non_empty = |value: &Option<OsString>| value.clone().filter(|v| !v.is_empty());
    match os {
        Os::Mac => non_empty(&env.home).map(|home| {
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("KDRPort")
        }),
        Os::Windows => non_empty(&env.appdata).map(|dir| PathBuf::from(dir).join("KDRPort")),
        Os::Linux => non_empty(&env.xdg_config_home)
            .map(|dir| PathBuf::from(dir).join("kdrport"))
            .or_else(|| {
                non_empty(&env.home).map(|home| PathBuf::from(home).join(".config").join("kdrport"))
            }),
    }
}

/// Переменная окружения, подменяющая папку пользователя целиком (список установок, общие настройки
/// порта `port.cfg`, `keys.cfg`, `launcher.cfg`): для ручных проверок и стендов, чтобы не трогать
/// настоящие файлы владельца.
pub const USER_DIR_ENV: &str = "KDR_USER_DIR";

/// [`user_dir_for`] для этой ОС и настоящего окружения; непустой [`USER_DIR_ENV`] главнее.
#[must_use]
pub fn user_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(USER_DIR_ENV).filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    user_dir_for(Os::current(), &UserDirEnv::from_process())
}

/// Последняя выбранная установка из списка в `user_dir` (`installs.txt`, иначе прежний
/// `game_dir.txt`). Нет списка или отметки — `None`. Годность папки здесь НЕ проверяется
/// ([`validate_game_dir`]).
#[must_use]
pub fn read_saved(user_dir: &Path) -> Option<PathBuf> {
    Installs::load(user_dir)
        .last()
        .map(|item| item.path.clone())
}

/// Запоминает выбор в списке `user_dir`: добавляет установку (игра определяется по данным) и
/// отмечает её последней выбранной.
///
/// # Errors
/// Ошибка создания папки или записи файла.
pub fn remember_in(user_dir: &Path, game_dir: &Path) -> std::io::Result<()> {
    let mut list = Installs::load(user_dir);
    list.select(game_dir, crate::game_kind::detect_game(game_dir));
    list.save(user_dir)
}

/// Убирает установку из списка `user_dir` (только запись в списке, файлы игры не трогаются).
///
/// # Errors
/// Ошибка записи файла.
pub fn forget_in(user_dir: &Path, game_dir: &Path) -> std::io::Result<()> {
    let mut list = Installs::load(user_dir);
    if list.remove(game_dir) {
        list.save(user_dir)?;
    }
    Ok(())
}

/// Всё, от чего зависит поиск (подменяется в тестах).
#[derive(Debug, Clone, Default)]
pub struct SearchInputs {
    /// Последняя выбранная установка из списка пользователя.
    pub saved: Option<PathBuf>,
    /// Значение `KDR_GAME_DIR`.
    pub env_dir: Option<PathBuf>,
    /// Путь исполняемого файла программы.
    pub exe: Option<PathBuf>,
    /// Текущая папка.
    pub cwd: Option<PathBuf>,
    /// Зашитое место разработчика (отладочные сборки).
    pub dev_mounted: Option<PathBuf>,
}

impl SearchInputs {
    /// Настоящее окружение процесса и файл пользователя.
    #[must_use]
    pub fn from_process() -> Self {
        Self {
            saved: user_dir().and_then(|dir| read_saved(&dir)),
            env_dir: std::env::var_os("KDR_GAME_DIR")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from),
            exe: std::env::current_exe().ok(),
            cwd: std::env::current_dir().ok(),
            dev_mounted: DEV_MOUNTED_DIR.map(PathBuf::from),
        }
    }
}

/// Папки вокруг программы, где может лежать игра. Обычно это папка с программой и её родитель
/// (поставка распаковывается в `KDRPort/` внутри папки игры). Для `X.app/Contents/MacOS/prog` —
/// ещё папка, где лежит `X.app`, и её родитель.
#[must_use]
pub fn exe_candidates(exe: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let Some(dir) = exe.parent() else {
        return out;
    };
    // Внутри .app: ближайший предок с расширением `app` — оттуда выходим наружу.
    let bundle = dir
        .ancestors()
        .find(|path| path.extension().is_some_and(|ext| ext == "app"));
    if let Some(outside) = bundle.and_then(Path::parent) {
        out.push(outside.to_path_buf());
        if let Some(above) = outside.parent() {
            out.push(above.to_path_buf());
        }
    }
    out.push(dir.to_path_buf());
    if let Some(parent) = dir.parent() {
        out.push(parent.to_path_buf());
    }
    out
}

/// Кандидаты в порядке поиска (без повторов), без проверки годности.
#[must_use]
pub fn candidates(inputs: &SearchInputs) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut push = |path: PathBuf| {
        if !out.contains(&path) {
            out.push(path);
        }
    };
    if let Some(path) = &inputs.env_dir {
        push(path.clone());
    }
    if let Some(path) = &inputs.saved {
        push(path.clone());
    }
    if let Some(exe) = &inputs.exe {
        for path in exe_candidates(exe) {
            push(path);
        }
    }
    if let Some(path) = &inputs.cwd {
        push(path.clone());
    }
    if let Some(path) = &inputs.dev_mounted {
        push(path.clone());
    }
    out
}

/// Первый годный кандидат. Заданный `KDR_GAME_DIR` — единственный кандидат (негодный — `None`).
/// Сохранённый путь тоже проверяется: негодный пропускается (папку могли удалить или
/// отмонтировать), поиск идёт дальше.
#[must_use]
pub fn find_game_root_in(inputs: &SearchInputs) -> Option<PathBuf> {
    // `KDR_GAME_DIR` — явный выбор (его ставит и окно настроек при «Запуск игры»): негодный не
    // подменяется молча другой игрой, решает пользователь в окне выбора. Иначе запуск «Власти
    // Закона» из окна настроек старой сборкой игры, не узнавшей каталог, открывал ремастер из
    // папки разработчика.
    if let Some(chosen) = &inputs.env_dir {
        return is_game_root(chosen).then(|| chosen.clone());
    }
    candidates(inputs)
        .into_iter()
        .find(|path| is_game_root(path))
}

/// [`find_game_root_in`] по настоящему окружению.
#[must_use]
pub fn find_game_root() -> Option<PathBuf> {
    find_game_root_in(&SearchInputs::from_process())
}

/// Итог поиска при старте: что показать пользователю.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lookup {
    /// Игра найдена.
    Found(PathBuf),
    /// Игра не найдена, но последняя выбранная установка есть и сейчас не годится (внешний диск не
    /// подключён, папку переименовали). Список НЕ трогается: окно предлагает «Повторить» (проверить
    /// тот же путь заново), «Выбрать другую…» и «Выход».
    SavedUnavailable(PathBuf),
    /// Ничего не найдено и запомненного пути нет: окно выбора папки.
    NotFound,
}

/// [`find_game_root_in`] с различием «путь был запомнен, но недоступен» и «искать нечего».
#[must_use]
pub fn lookup_in(inputs: &SearchInputs) -> Lookup {
    match (
        find_game_root_in(inputs),
        inputs.env_dir.as_ref().or(inputs.saved.as_ref()),
    ) {
        (Some(root), _) => Lookup::Found(root),
        (None, Some(chosen)) => Lookup::SavedUnavailable(chosen.clone()),
        (None, None) => Lookup::NotFound,
    }
}

/// [`lookup_in`] по настоящему окружению.
#[must_use]
pub fn lookup() -> Lookup {
    lookup_in(&SearchInputs::from_process())
}

/// Запоминает выбор в списке пользователя настоящего окружения ([`remember_in`]).
///
/// # Errors
/// Нет папки пользователя или не записался файл.
pub fn remember(game_dir: &Path) -> std::io::Result<()> {
    remember_in(&user_dir_or_error()?, game_dir)
}

/// Убирает установку из списка пользователя настоящего окружения ([`forget_in`]).
///
/// # Errors
/// Нет папки пользователя или не записался файл.
pub fn forget(game_dir: &Path) -> std::io::Result<()> {
    forget_in(&user_dir_or_error()?, game_dir)
}

/// Список установок пользователя настоящего окружения (нет папки пользователя — пустой).
#[must_use]
pub fn installs() -> Installs {
    user_dir()
        .map(|dir| Installs::load(&dir))
        .unwrap_or_default()
}

fn user_dir_or_error() -> std::io::Result<PathBuf> {
    user_dir().ok_or_else(|| std::io::Error::other("не найдена папка пользователя"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("kdrport-gamedir-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Распакованный ремастер: паков нет, игра узнаётся по `Maps/h_house.mllev`.
    fn make_game(dir: &Path) -> PathBuf {
        std::fs::create_dir_all(dir.join("Data")).unwrap();
        std::fs::create_dir_all(dir.join("Maps")).unwrap();
        std::fs::write(dir.join("Maps").join("h_house.mllev"), b"").unwrap();
        dir.to_path_buf()
    }

    fn os(s: &str) -> Option<OsString> {
        Some(OsString::from(s))
    }

    #[test]
    fn user_dir_per_platform() {
        let env = UserDirEnv {
            home: os("/home/u"),
            appdata: os(r"C:\Users\u\AppData\Roaming"),
            xdg_config_home: None,
        };
        assert_eq!(
            user_dir_for(Os::Mac, &env),
            Some(PathBuf::from("/home/u/Library/Application Support/KDRPort"))
        );
        assert_eq!(
            user_dir_for(Os::Windows, &env),
            Some(PathBuf::from(r"C:\Users\u\AppData\Roaming").join("KDRPort"))
        );
        assert_eq!(
            user_dir_for(Os::Linux, &env),
            Some(PathBuf::from("/home/u/.config/kdrport"))
        );
        let xdg = UserDirEnv {
            xdg_config_home: os("/x/cfg"),
            ..env
        };
        assert_eq!(
            user_dir_for(Os::Linux, &xdg),
            Some(PathBuf::from("/x/cfg/kdrport"))
        );
        assert_eq!(user_dir_for(Os::Mac, &UserDirEnv::default()), None);
        // Пустая переменная не считается заданной.
        let empty = UserDirEnv {
            xdg_config_home: os(""),
            home: os("/h"),
            appdata: None,
        };
        assert_eq!(
            user_dir_for(Os::Linux, &empty),
            Some(PathBuf::from("/h/.config/kdrport"))
        );
    }

    #[test]
    fn validation_names_the_reason() {
        let root = scratch("validate");
        assert_eq!(
            validate_game_dir(&root.join("nope")),
            Err(GameDirError::NotADirectory)
        );
        assert_eq!(validate_game_dir(&root), Err(GameDirError::NoGameData));
        // Исполняемый файл игры ничего не решает.
        std::fs::write(root.join("kdgame.exe"), b"").unwrap();
        assert_eq!(validate_game_dir(&root), Err(GameDirError::NoGameData));
        // `Data_unpacked` не заменяет `Data`.
        std::fs::create_dir(root.join("Data_unpacked")).unwrap();
        assert_eq!(validate_game_dir(&root), Err(GameDirError::NoGameData));
        // Пустая `Data`: данные есть, игра не узнана.
        std::fs::create_dir(root.join("Data")).unwrap();
        assert_eq!(validate_game_dir(&root), Err(GameDirError::UnknownGame));
        make_game(&root);
        assert_eq!(validate_game_dir(&root), Ok(GameKind::KdrRemaster));
        assert!(GameDirError::NoGameData.to_string().contains("Data"));
        assert!(!GameDirError::UnknownGame.to_string().contains(".exe"));
    }

    /// Доремастер 1.8.0 без `game.exe`: распакованные `models/*.bsp` и таблицы заданий.
    #[test]
    fn an_unpacked_preremaster_without_exe_is_a_game_root() {
        let root = scratch("pc18");
        std::fs::create_dir_all(root.join("models")).unwrap();
        std::fs::write(root.join("models").join("h_house.bsp"), b"").unwrap();
        std::fs::create_dir_all(root.join("scripts").join("quests")).unwrap();
        std::fs::write(root.join("scripts/quests/quests_1.txt"), b"").unwrap();
        assert_eq!(validate_game_dir(&root), Ok(GameKind::PreRemaster18));
    }

    #[test]
    fn saved_list_round_trip_with_substituted_home() {
        let home = scratch("home");
        let env = UserDirEnv {
            home: Some(home.clone().into_os_string()),
            ..UserDirEnv::default()
        };
        let dir = user_dir_for(Os::Linux, &env).unwrap();
        assert_eq!(read_saved(&dir), None);
        let first = make_game(&scratch("home-first"));
        let second = scratch("home-second").join("Paradise Cracked");
        remember_in(&dir, &first).unwrap();
        remember_in(&dir, &second).unwrap();
        assert_eq!(read_saved(&dir), Some(second));
        assert!(dir.starts_with(&home));
        let list = Installs::load(&dir);
        assert_eq!(list.items().len(), 2);
        assert_eq!(list.items()[0].game, GameKind::KdrRemaster);
        // Каталог второй раз не добавляется, но становится последним.
        remember_in(&dir, &first).unwrap();
        assert_eq!(Installs::load(&dir).items().len(), 2);
        assert_eq!(read_saved(&dir), Some(first.clone()));
        // Убрать из списка: файлы игры не трогаются.
        forget_in(&dir, &first).unwrap();
        assert_eq!(read_saved(&dir), None);
        assert_eq!(Installs::load(&dir).items().len(), 1);
        assert!(first.join("Maps").join("h_house.mllev").is_file());
    }

    /// Из нескольких установок выбирается последняя выбранная; недоступная последняя не
    /// подменяется молча другой установкой списка и из списка не пропадает.
    #[test]
    fn the_last_chosen_install_wins_and_an_unavailable_one_stays_listed() {
        let user = scratch("multi-user");
        let kdr = make_game(&scratch("multi-kdr"));
        let other = make_game(&scratch("multi-other"));
        let disk = scratch("multi-disk").join("T7");
        remember_in(&user, &kdr).unwrap();
        remember_in(&user, &other).unwrap();
        let inputs = |user: &Path| SearchInputs {
            saved: read_saved(user),
            cwd: Some(scratch("multi-cwd")),
            ..SearchInputs::default()
        };
        assert_eq!(lookup_in(&inputs(&user)), Lookup::Found(other));
        // KDR_GAME_DIR главнее списка.
        let with_env = SearchInputs {
            env_dir: Some(kdr.clone()),
            ..inputs(&user)
        };
        assert_eq!(lookup_in(&with_env), Lookup::Found(kdr.clone()));
        // Последняя выбрана на отключённом диске: окно «недоступна», а не другая игра из списка.
        remember_in(&user, &disk).unwrap();
        assert_eq!(
            lookup_in(&inputs(&user)),
            Lookup::SavedUnavailable(disk.clone())
        );
        let list = Installs::load(&user);
        assert_eq!(list.items().len(), 3);
        assert_eq!(list.get(&disk).unwrap().game, GameKind::Unknown);
        // Игра рядом с программой находится и при недоступной последней.
        let beside = SearchInputs {
            exe: Some(kdr.join("KDRPort").join("kdrport")),
            ..inputs(&user)
        };
        assert_eq!(lookup_in(&beside), Lookup::Found(kdr));
        assert_eq!(Installs::load(&user).items().len(), 3);
    }

    #[test]
    fn the_old_one_line_file_still_gives_the_saved_path() {
        let dir = scratch("legacy-line");
        std::fs::write(dir.join(crate::installs::LEGACY_FILE), "\n  /a/b  \r\n/c\n").unwrap();
        assert_eq!(read_saved(&dir), Some(PathBuf::from("/a/b")));
        std::fs::write(dir.join(crate::installs::LEGACY_FILE), "  \n").unwrap();
        assert_eq!(read_saved(&dir), None);
    }

    #[test]
    fn search_order_env_then_saved_then_program_then_cwd() {
        let saved = make_game(&scratch("o-saved"));
        let env_dir = make_game(&scratch("o-env"));
        let exe_dir = make_game(&scratch("o-exe"));
        let cwd = make_game(&scratch("o-cwd"));
        let mut inputs = SearchInputs {
            saved: Some(saved.clone()),
            env_dir: Some(env_dir.clone()),
            exe: Some(exe_dir.join("kdrport")),
            cwd: Some(cwd.clone()),
            dev_mounted: None,
        };
        assert_eq!(find_game_root_in(&inputs), Some(env_dir));
        inputs.env_dir = None;
        assert_eq!(find_game_root_in(&inputs), Some(saved));
        inputs.saved = None;
        assert_eq!(find_game_root_in(&inputs), Some(exe_dir));
        inputs.exe = None;
        assert_eq!(find_game_root_in(&inputs), Some(cwd));
        inputs.cwd = None;
        assert_eq!(find_game_root_in(&inputs), None);
    }

    #[test]
    fn a_stale_saved_path_is_skipped() {
        let gone = scratch("stale").join("deleted");
        let cwd = make_game(&scratch("stale-cwd"));
        let inputs = SearchInputs {
            saved: Some(gone),
            cwd: Some(cwd.clone()),
            ..SearchInputs::default()
        };
        assert_eq!(find_game_root_in(&inputs), Some(cwd));
    }

    #[test]
    fn an_unavailable_saved_path_is_reported_and_the_file_is_kept() {
        // Игра на внешнем диске, диск не подключён: файл остаётся, окно просит повторить.
        let home = scratch("unavail-home");
        let env = UserDirEnv {
            home: Some(home.into_os_string()),
            ..UserDirEnv::default()
        };
        let user = user_dir_for(Os::Linux, &env).unwrap();
        let disk = scratch("unavail-disk").join("T7").join("Games");
        remember_in(&user, &disk).unwrap();
        let inputs = SearchInputs {
            saved: read_saved(&user),
            cwd: Some(scratch("unavail-cwd")),
            ..SearchInputs::default()
        };
        assert_eq!(lookup_in(&inputs), Lookup::SavedUnavailable(disk.clone()));
        assert_eq!(read_saved(&user), Some(disk.clone()));
        // «Повторить» после подключения диска: тот же путь теперь годен.
        make_game(&disk);
        assert_eq!(lookup_in(&inputs), Lookup::Found(disk));
        // Запомненного пути нет и искать нечего — обычное окно выбора.
        let nothing = SearchInputs {
            cwd: Some(scratch("unavail-none")),
            ..SearchInputs::default()
        };
        assert_eq!(lookup_in(&nothing), Lookup::NotFound);
    }

    #[test]
    fn another_candidate_beats_an_unavailable_saved_path() {
        let cwd = make_game(&scratch("beats-cwd"));
        let inputs = SearchInputs {
            saved: Some(PathBuf::from("/definitely/not/there")),
            cwd: Some(cwd.clone()),
            ..SearchInputs::default()
        };
        assert_eq!(lookup_in(&inputs), Lookup::Found(cwd));
    }

    #[test]
    fn nothing_found_returns_none() {
        let inputs = SearchInputs {
            exe: Some(scratch("none").join("kdrport")),
            cwd: Some(scratch("none-cwd")),
            ..SearchInputs::default()
        };
        assert_eq!(find_game_root_in(&inputs), None);
    }

    #[test]
    fn mac_app_bundle_looks_beside_the_app_and_above() {
        let outer = scratch("bundle");
        let game = make_game(&outer.join("Game"));
        let exe = game
            .join("KDRPort.app")
            .join("Contents")
            .join("MacOS")
            .join("kdrport");
        let found = candidates(&SearchInputs {
            exe: Some(exe.clone()),
            ..SearchInputs::default()
        });
        // Папка рядом с .app — первой.
        assert_eq!(found.first(), Some(&game));
        assert_eq!(
            find_game_root_in(&SearchInputs {
                exe: Some(exe),
                ..SearchInputs::default()
            }),
            Some(game.clone())
        );
        // .app лежит в подпапке игры: игра на уровень выше.
        let nested = game
            .join("Tools")
            .join("KDRPort.app")
            .join("Contents")
            .join("MacOS")
            .join("kdrport");
        assert_eq!(
            find_game_root_in(&SearchInputs {
                exe: Some(nested),
                ..SearchInputs::default()
            }),
            Some(game)
        );
    }

    #[test]
    fn unpacked_kdrport_folder_inside_the_game_dir_finds_the_game() {
        let game = make_game(&scratch("subfolder"));
        let exe = game.join("KDRPort").join("kdrport");
        assert_eq!(
            find_game_root_in(&SearchInputs {
                exe: Some(exe),
                ..SearchInputs::default()
            }),
            Some(game)
        );
    }

    #[test]
    fn an_unusable_kdr_game_dir_is_not_swapped_for_another_game() {
        let good = make_game(&scratch("env-strict-good"));
        assert!(is_game_root(&good));
        let inputs = SearchInputs {
            env_dir: Some(PathBuf::from("/nonexistent/kdrport-env-strict")),
            cwd: Some(good.clone()),
            dev_mounted: Some(good.clone()),
            ..SearchInputs::default()
        };
        assert_eq!(find_game_root_in(&inputs), None);
        assert_eq!(
            lookup_in(&inputs),
            Lookup::SavedUnavailable(PathBuf::from("/nonexistent/kdrport-env-strict"))
        );
        let _ = std::fs::remove_dir_all(&good);
    }

    #[test]
    fn candidates_have_no_duplicates() {
        let dir = PathBuf::from("/g");
        let found = candidates(&SearchInputs {
            saved: Some(dir.clone()),
            env_dir: Some(dir.clone()),
            cwd: Some(dir.clone()),
            ..SearchInputs::default()
        });
        assert_eq!(found, vec![dir]);
    }
}
