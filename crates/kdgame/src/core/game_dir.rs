//! Корень игры: где лежат `kdgame.exe` и `Data/`. Живёт в `core`, потому что нужен и родителю лога, и оболочке.
use std::ffi::OsString;
use std::path::{Path, PathBuf};

fn resolve_base_dir(
    configured: Option<OsString>,
    current: PathBuf,
    executable_parent: Option<PathBuf>,
    mounted_game: PathBuf,
) -> PathBuf {
    if let Some(configured) = configured {
        return configured.into();
    }

    if is_game_root(&current) {
        return current;
    }
    if let Some(executable_parent) = executable_parent.filter(|path| is_game_root(path)) {
        return executable_parent;
    }
    if is_game_root(&mounted_game) {
        return mounted_game;
    }

    current
}

fn is_game_root(path: &Path) -> bool {
    // VFS монтирует паки из `Data/`; без неё игровых данных нет вовсе (`Data_unpacked` — dev-выгрузка ремастера, движок её не читает).
    path.join("kdgame.exe").is_file() && path.join("Data").is_dir()
}

fn known_macos_game_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster")
    }
    #[cfg(not(target_os = "macos"))]
    {
        PathBuf::new()
    }
}

pub fn base_dir() -> PathBuf {
    resolve_base_dir(
        std::env::var_os("KDR_GAME_DIR"),
        std::env::current_dir().unwrap_or_default(),
        std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(Path::to_path_buf)),
        known_macos_game_dir(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_game_dir_wins_over_current_directory() {
        let root = test_dir("explicit");
        assert_eq!(
            resolve_base_dir(
                Some(root.clone().into_os_string()),
                test_dir("cwd"),
                Some(test_dir("executable")),
                test_dir("mounted"),
            ),
            root
        );
    }

    #[test]
    fn discovers_current_game_root_before_other_candidates() {
        let current = game_root("current");
        let executable = game_root("executable");
        let mounted = game_root("mounted");

        assert_eq!(
            resolve_base_dir(None, current.clone(), Some(executable), mounted),
            current
        );
    }

    #[test]
    fn discovers_executable_parent_when_current_directory_is_not_game_root() {
        let current = test_dir("cwd");
        let executable = game_root("executable");
        let mounted = game_root("mounted");

        assert_eq!(
            resolve_base_dir(None, current, Some(executable.clone()), mounted),
            executable
        );
    }

    #[test]
    fn discovers_mounted_game_root_after_current_and_executable() {
        let current = test_dir("cwd");
        let executable = test_dir("executable");
        let mounted = game_root("mounted");

        assert_eq!(
            resolve_base_dir(None, current, Some(executable), mounted.clone()),
            mounted
        );
    }

    #[test]
    fn falls_back_to_current_directory_when_no_candidate_is_game_root() {
        let current = test_dir("cwd");
        assert_eq!(
            resolve_base_dir(
                None,
                current.clone(),
                Some(test_dir("executable")),
                test_dir("mounted"),
            ),
            current
        );
    }

    #[test]
    fn a_root_without_the_pak_dir_is_not_a_game_root() {
        // `Data_unpacked` источником не считается: без `Data/` паков нет, VFS поднялся бы пустым, такой каталог принимать нельзя.
        let root = test_dir("unpacked");
        std::fs::write(root.join("kdgame.exe"), []).unwrap();
        std::fs::create_dir(root.join("Data_unpacked")).unwrap();

        assert!(!is_game_root(&root));
    }

    fn game_root(label: &str) -> PathBuf {
        let root = test_dir(label);
        std::fs::write(root.join("kdgame.exe"), []).unwrap();
        std::fs::create_dir(root.join("Data")).unwrap();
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
