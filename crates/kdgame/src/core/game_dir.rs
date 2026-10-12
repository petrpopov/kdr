//! Корень игры (каталог с `Data/` и данными) и какая игра в нём лежит. Живёт в `core`, потому что нужен и родителю лога, и оболочке.
//!
//! Порядок поиска и проверка — общий модуль `options::game_dir` (`KDR_GAME_DIR`, запомненный путь, папка программы и `.app` на Mac, текущая папка); окно выбора папки показывает до этого точка входа `kdrport`.
//!
//! Игра ([`GameKind`]) определяется по данным (`options::game_kind`) один раз, когда строится VFS (`crate::data::Assets`); настоящий запуск сообщает её сюда ([`set_game_kind`]) и пишет в журнал, остальной движок спрашивает [`game_kind`]. Тесты и стенды её не задают: там решает `Assets::game` конкретного набора данных.
use options::game_dir::{find_game_root_in, SearchInputs};
pub use options::game_kind::GameKind;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Игра этого запуска (задаёт только настоящий запуск, один раз).
static GAME_KIND: OnceLock<GameKind> = OnceLock::new();

/// Запоминает игру запуска. Повторный вызов ничего не меняет: игра одна на процесс.
pub fn set_game_kind(kind: GameKind) {
    let _ = GAME_KIND.set(kind);
}

/// Игра запуска; `None` — не задана (тесты, стенды, утилиты).
#[must_use]
pub fn game_kind() -> Option<GameKind> {
    GAME_KIND.get().copied()
}

/// Корень игры по найденному окружению: первый годный кандидат. Годного нет — `KDR_GAME_DIR` как задан (разработчик знает, что делает), иначе текущая папка: дальше игра сама скажет, чего не хватает.
fn resolve_base_dir(inputs: &SearchInputs) -> PathBuf {
    find_game_root_in(inputs)
        .or_else(|| inputs.env_dir.clone())
        .or_else(|| inputs.cwd.clone())
        .unwrap_or_default()
}

pub fn base_dir() -> PathBuf {
    let base = resolve_base_dir(&SearchInputs::from_process());
    // Папки прежних версий порта (`kdr_config`, `kdr_update`, `logs`) переезжают на имена KDRPort до первого чтения.
    options::paths::migrate_legacy_layout(&base);
    base
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_valid_env_dir_wins_over_current_directory() {
        let env_dir = game_root("explicit");
        let inputs = SearchInputs {
            env_dir: Some(env_dir.clone()),
            cwd: Some(game_root("cwd")),
            ..SearchInputs::default()
        };
        assert_eq!(resolve_base_dir(&inputs), env_dir);
    }

    #[test]
    fn discovers_executable_parent_when_current_directory_is_not_game_root() {
        let executable = game_root("executable");
        let inputs = SearchInputs {
            exe: Some(executable.join("kdrport")),
            cwd: Some(test_dir("cwd")),
            ..SearchInputs::default()
        };
        assert_eq!(resolve_base_dir(&inputs), executable);
    }

    #[test]
    fn discovers_the_dev_mounted_root_last() {
        let mounted = game_root("mounted");
        let inputs = SearchInputs {
            exe: Some(test_dir("executable").join("kdrport")),
            cwd: Some(test_dir("cwd")),
            dev_mounted: Some(mounted.clone()),
            ..SearchInputs::default()
        };
        assert_eq!(resolve_base_dir(&inputs), mounted);
    }

    #[test]
    fn falls_back_to_the_env_dir_then_current_directory_when_nothing_is_a_game_root() {
        let cwd = test_dir("cwd");
        let env_dir = test_dir("env");
        let mut inputs = SearchInputs {
            env_dir: Some(env_dir.clone()),
            cwd: Some(cwd.clone()),
            ..SearchInputs::default()
        };
        assert_eq!(resolve_base_dir(&inputs), env_dir);
        inputs.env_dir = None;
        assert_eq!(resolve_base_dir(&inputs), cwd);
    }

    #[test]
    fn a_root_without_the_pak_dir_is_not_a_game_root() {
        // `Data_unpacked` источником не считается: без `Data/` паков нет, VFS поднялся бы пустым, такой каталог принимать нельзя.
        let root = test_dir("unpacked");
        std::fs::create_dir(root.join("Data_unpacked")).unwrap();

        assert!(!options::game_dir::is_game_root(&root));
    }

    /// Распакованный ремастер: игра узнаётся по `Maps/h_house.mllev` (исполняемый файл не нужен).
    fn game_root(label: &str) -> PathBuf {
        let root = test_dir(label);
        std::fs::create_dir(root.join("Data")).unwrap();
        std::fs::create_dir(root.join("Maps")).unwrap();
        std::fs::write(root.join("Maps").join("h_house.mllev"), []).unwrap();
        root
    }

    fn test_dir(label: &str) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};

        static NEXT_TEST_DIR: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "kdgame-gamedir-test-{label}-{}-{}",
            std::process::id(),
            NEXT_TEST_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }
}
