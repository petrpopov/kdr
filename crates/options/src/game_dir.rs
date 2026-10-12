//! Где лежит установленная игра: поиск каталога, проверка выбранной папки и файл пользователя
//! `game_dir.txt` с запомненным путём — ОДИН код для игры (`kdrport`) и окна настроек (`kdrport-options`).
//!
//! Каталог годен, если в нём узнаётся одна из четырёх игр порта — «Код Доступа: Рай» ремастер,
//! ремастер 2.1, «Власть Закона: Полицейские истории», «Код Доступа: Рай» 1.8 — ПО ДАННЫМ:
//! паки `Data/` (у 1.8 `data/`) или распакованные каталоги ([`crate::game_kind`],
//! [`validate_game_dir`]). Исполняемые файлы игры порту не нужны (решение владельца
//! 2026-10-12: распаковщик установщика кладёт только данные). Порядок поиска
//! ([`find_game_root_in`]) — решение владельца:
//! 1. переменная окружения `KDR_GAME_DIR`: её задают руками, значит хотят именно эту папку
//!    (решение владельца 2026-10-12; раньше запомненный путь её перебивал);
//! 2. сохранённый путь из файла пользователя (удачный выбор в окне запоминается);
//! 3. папка программы (на macOS ещё папка, где лежит `.app`, и папки выше `Contents/MacOS`) и
//!    текущая папка. В отладочной сборке в конце — зашитый путь машины разработчика.
//!
//! Файл пользователя — одна строка с путём:
//! * macOS `~/Library/Application Support/KDRPort/game_dir.txt`;
//! * Windows `%APPDATA%\KDRPort\game_dir.txt`;
//! * Linux `$XDG_CONFIG_HOME/kdrport/game_dir.txt` (по умолчанию `~/.config/kdrport/`).
//!
//! Чистая логика не читает окружение сама: платформа и переменные приходят параметрами
//! ([`UserDirEnv`], [`SearchInputs`]), поэтому порядок поиска и путь файла проверяются тестами на
//! любой ОС и без настоящей домашней папки.
use crate::game_kind::GameKind;
use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};

/// Имя файла с запомненным путём к игре.
pub const GAME_DIR_FILE: &str = "game_dir.txt";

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

/// [`user_dir_for`] для этой ОС и настоящего окружения.
#[must_use]
pub fn user_dir() -> Option<PathBuf> {
    user_dir_for(Os::current(), &UserDirEnv::from_process())
}

/// Читает запомненный путь из `<user_dir>/game_dir.txt`: первая непустая строка. Нет файла или
/// пусто — `None`. Годность папки здесь НЕ проверяется ([`validate_game_dir`]).
#[must_use]
pub fn read_saved(user_dir: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(user_dir.join(GAME_DIR_FILE)).ok()?;
    text.lines()
        .map(|line| line.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}'))
        .find(|line| !line.is_empty())
        .map(PathBuf::from)
}

/// Запоминает путь: создаёт `user_dir`, пишет одну строку.
///
/// # Errors
/// Ошибка создания папки или записи файла.
pub fn write_saved(user_dir: &Path, game_dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(user_dir)?;
    std::fs::write(
        user_dir.join(GAME_DIR_FILE),
        format!("{}\n", game_dir.display()),
    )
}

/// Всё, от чего зависит поиск (подменяется в тестах).
#[derive(Debug, Clone, Default)]
pub struct SearchInputs {
    /// Запомненный путь (`game_dir.txt`).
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

/// Первый годный кандидат. Сохранённый путь и `KDR_GAME_DIR` тоже проверяются: негодный пропускается
/// (папку могли удалить или отмонтировать), поиск идёт дальше.
#[must_use]
pub fn find_game_root_in(inputs: &SearchInputs) -> Option<PathBuf> {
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
    /// Игра не найдена, но в `game_dir.txt` путь есть и он сейчас не годится (внешний диск не
    /// подключён, папку переименовали). Файл НЕ трогается: окно предлагает «Повторить» (проверить
    /// тот же путь заново), «Выбрать другую…» и «Выход».
    SavedUnavailable(PathBuf),
    /// Ничего не найдено и запомненного пути нет: окно выбора папки.
    NotFound,
}

/// [`find_game_root_in`] с различием «путь был запомнен, но недоступен» и «искать нечего».
#[must_use]
pub fn lookup_in(inputs: &SearchInputs) -> Lookup {
    match (find_game_root_in(inputs), &inputs.saved) {
        (Some(root), _) => Lookup::Found(root),
        (None, Some(saved)) => Lookup::SavedUnavailable(saved.clone()),
        (None, None) => Lookup::NotFound,
    }
}

/// [`lookup_in`] по настоящему окружению.
#[must_use]
pub fn lookup() -> Lookup {
    lookup_in(&SearchInputs::from_process())
}

/// Запоминает выбор в файле пользователя настоящего окружения.
///
/// # Errors
/// Нет папки пользователя или не записался файл.
pub fn remember(game_dir: &Path) -> std::io::Result<()> {
    let dir = user_dir().ok_or_else(|| std::io::Error::other("не найдена папка пользователя"))?;
    write_saved(&dir, game_dir)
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
    fn saved_file_round_trip_with_substituted_home() {
        let home = scratch("home");
        let env = UserDirEnv {
            home: Some(home.clone().into_os_string()),
            ..UserDirEnv::default()
        };
        let dir = user_dir_for(Os::Linux, &env).unwrap();
        assert_eq!(read_saved(&dir), None);
        write_saved(&dir, Path::new("/games/Paradise Cracked")).unwrap();
        assert_eq!(
            read_saved(&dir),
            Some(PathBuf::from("/games/Paradise Cracked"))
        );
        assert!(dir.starts_with(&home));
        // Перезапись заменяет путь; пустые строки и пробелы вокруг не мешают.
        std::fs::write(dir.join(GAME_DIR_FILE), "\n  /a/b  \r\n/c\n").unwrap();
        assert_eq!(read_saved(&dir), Some(PathBuf::from("/a/b")));
        std::fs::write(dir.join(GAME_DIR_FILE), "  \n").unwrap();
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
        write_saved(&user, &disk).unwrap();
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
