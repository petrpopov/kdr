//! Запуск игры из `Options`: выбор флагов командной строки порта и сам запуск. Платформенных вызовов
//! нет — только `std::process::Command`, так что одинаково на macOS, Linux и Windows.
use options::catalog::LAUNCH_FLAGS;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Выбранные флаги запуска (не ключи `system.cfg`). Хранятся в `<каталог настроек>/launcher.cfg`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LaunchPrefs {
    enabled: BTreeSet<String>,
}

impl LaunchPrefs {
    /// Читает `launcher.cfg` (строки `id "1"`); нет файла — все флаги выключены.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let mut enabled = BTreeSet::new();
        for line in text.lines() {
            let mut parts = line.splitn(2, ' ');
            let (Some(id), Some(value)) = (parts.next(), parts.next()) else {
                continue;
            };
            if value.trim().trim_matches('"') == "1"
                && LAUNCH_FLAGS.iter().any(|flag| flag.id == id)
            {
                enabled.insert(id.to_owned());
            }
        }
        Self { enabled }
    }

    /// Пишет `launcher.cfg`.
    ///
    /// # Errors
    /// Ошибка ввода-вывода.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut text = String::new();
        for flag in LAUNCH_FLAGS {
            text.push_str(&format!(
                "{} \"{}\"\r\n",
                flag.id,
                u8::from(self.enabled.contains(flag.id))
            ));
        }
        std::fs::write(path, text)
    }

    #[must_use]
    pub fn is_on(&self, id: &str) -> bool {
        self.enabled.contains(id)
    }

    pub fn set(&mut self, id: &str, on: bool) {
        if on {
            self.enabled.insert(id.to_owned());
        } else {
            self.enabled.remove(id);
        }
    }

    /// Аргументы командной строки игры по выбранным флагам, в порядке каталога.
    #[must_use]
    pub fn args(&self) -> Vec<&'static str> {
        LAUNCH_FLAGS
            .iter()
            .filter(|flag| self.enabled.contains(flag.id))
            .flat_map(|flag| flag.arg.split_whitespace())
            .collect()
    }
}

/// Имя исполняемого файла игры на этой платформе.
#[must_use]
pub fn game_binary_name() -> &'static str {
    if cfg!(windows) {
        "kdrport.exe"
    } else {
        "kdrport"
    }
}

/// Пакет игры на macOS и его исполняемый файл внутри.
const MAC_GAME_BUNDLE: &str = "KDRPort.app";

/// Кандидаты исполняемого файла игры по порядку: рядом с `kdrport-options`; если окно настроек само
/// внутри `.app` (`KDRPort Options.app/Contents/MacOS/…`) — `KDRPort.app` в той же папке, затем в
/// `/Applications` и `~/Applications`; затем каталог игры. Существование не проверяется.
#[must_use]
pub fn game_binary_candidates(
    exe: Option<&Path>,
    game_root: &Path,
    home: Option<&Path>,
) -> Vec<PathBuf> {
    let name = game_binary_name();
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(exe) = exe {
        if let Some(dir) = exe.parent() {
            out.push(dir.join(name));
        }
        let bundle = exe
            .ancestors()
            .skip(1)
            .find(|path| path.extension().is_some_and(|ext| ext == "app"));
        let inner = |apps: &Path| apps.join(MAC_GAME_BUNDLE).join("Contents/MacOS").join(name);
        if let Some(apps) = bundle.and_then(Path::parent) {
            out.push(inner(apps));
        }
        out.push(inner(Path::new("/Applications")));
        if let Some(home) = home {
            out.push(inner(&home.join("Applications")));
        }
    }
    out.push(game_root.join(name));
    out
}

/// Где искать игру: `KDR_GAME_BIN`, затем [`game_binary_candidates`]. `None` — не нашли.
#[must_use]
pub fn find_game_binary(game_root: &Path) -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("KDR_GAME_BIN") {
        let path = PathBuf::from(explicit);
        return path.is_file().then_some(path);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    game_binary_candidates(
        std::env::current_exe().ok().as_deref(),
        game_root,
        home.as_deref(),
    )
    .into_iter()
    .find(|path| path.is_file())
}

/// Запускает игру: рабочий каталог — каталог игры, `KDR_GAME_DIR` задан явно.
///
/// # Errors
/// Исполняемый файл игры не найден или не запустился.
pub fn launch(game_root: &Path, prefs: &LaunchPrefs) -> Result<(), String> {
    let binary = find_game_binary(game_root).ok_or_else(|| {
        format!(
            "Не найден исполняемый файл игры ({}). Положите его рядом с kdrport-options или задайте KDR_GAME_BIN.",
            game_binary_name()
        )
    })?;
    if cfg!(debug_assertions) {
        if let Some(message) = stale_dev_binary(&binary) {
            return Err(message);
        }
    }
    std::process::Command::new(&binary)
        .args(prefs.args())
        .env("KDR_GAME_DIR", game_root)
        .current_dir(game_root)
        .spawn()
        .map(|_| ())
        .map_err(|error| {
            format!(
                "Игра не запустилась ({}): {error}",
                binary.strip_prefix(game_root).unwrap_or(&binary).display()
            )
        })
}

/// Сборка разработчика: `cargo run -p options_ui` пересобирает только окно настроек, а игра рядом
/// может остаться старой и не понять новый каталог (так «Запуск игры» на «Власти Закона» открыл
/// ремастер). Игра старше окна настроек — отказ с подсказкой.
fn stale_dev_binary(binary: &Path) -> Option<String> {
    let modified = |path: &Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let options = modified(&std::env::current_exe().ok()?)?;
    let game = modified(binary)?;
    (game < options).then(|| {
        format!(
            "Игра ({}) собрана раньше окна настроек и может быть устаревшей. Пересоберите: cargo build -p kdr-game",
            binary.display()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_binary_is_looked_for_beside_the_options_and_in_the_neighbour_app() {
        let name = game_binary_name();
        let root = Path::new("/games/Paradise");
        // Обычная поставка: рядом с программой настроек, затем каталог игры.
        let plain =
            game_binary_candidates(Some(Path::new("/opt/KDRPort/kdrport-options")), root, None);
        assert_eq!(plain[0], Path::new("/opt/KDRPort").join(name));
        assert_eq!(plain.last(), Some(&root.join(name)));
        // Внутри `KDRPort Options.app`: соседний `KDRPort.app`, затем /Applications и ~/Applications.
        let exe = Path::new("/Volumes/KDRPort/KDRPort Options.app/Contents/MacOS/kdrport-options");
        let mac = game_binary_candidates(Some(exe), root, Some(Path::new("/Users/u")));
        let inner = |apps: &str| {
            Path::new(apps)
                .join("KDRPort.app")
                .join("Contents/MacOS")
                .join(name)
        };
        assert!(mac.contains(&inner("/Volumes/KDRPort")));
        assert!(mac.contains(&inner("/Applications")));
        assert!(mac.contains(&inner("/Users/u/Applications")));
        let beside = mac
            .iter()
            .position(|p| *p == inner("/Volumes/KDRPort"))
            .unwrap();
        let global = mac
            .iter()
            .position(|p| *p == inner("/Applications"))
            .unwrap();
        assert!(beside < global, "соседний пакет ближе общей папки программ");
    }

    #[test]
    fn flags_round_trip_through_the_file_and_become_arguments() {
        let dir = std::env::temp_dir().join(format!("kdr-launch-{}", std::process::id()));
        let path = dir.join("launcher.cfg");
        let mut prefs = LaunchPrefs::default();
        prefs.set("nointro", true);
        prefs.set("sandbox", true);
        prefs.save(&path).unwrap();
        let loaded = LaunchPrefs::load(&path);
        assert_eq!(loaded, prefs);
        assert_eq!(loaded.args(), vec!["-nointro", "-sandbox"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_debug_port_flag_becomes_two_command_line_tokens() {
        let mut prefs = LaunchPrefs::default();
        prefs.set("debugport", true);
        assert_eq!(prefs.args(), vec!["-debugport", "7777"]);
    }

    #[test]
    fn unknown_ids_in_the_file_are_ignored() {
        let dir = std::env::temp_dir().join(format!("kdr-launch-x-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("launcher.cfg");
        std::fs::write(&path, "nointro \"1\"\r\nbogus \"1\"\r\n").unwrap();
        assert_eq!(LaunchPrefs::load(&path).args(), vec!["-nointro"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
