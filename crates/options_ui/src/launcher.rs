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
        "kdr.exe"
    } else {
        "kdr"
    }
}

/// Где искать игру: `KDR_GAME_BIN`, затем рядом с `kdr-options`, затем в `target/release` и
/// `target/debug` рядом с каталогом игры (рабочее дерево разработчика). `None` — не нашли.
#[must_use]
pub fn find_game_binary(game_root: &Path) -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("KDR_GAME_BIN") {
        let path = PathBuf::from(explicit);
        return path.is_file().then_some(path);
    }
    let name = game_binary_name();
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        candidates.push(dir.join(name));
    }
    candidates.push(game_root.join(name));
    candidates.into_iter().find(|path| path.is_file())
}

/// Запускает игру: рабочий каталог — каталог игры, `KDR_GAME_DIR` задан явно.
///
/// # Errors
/// Исполняемый файл игры не найден или не запустился.
pub fn launch(game_root: &Path, prefs: &LaunchPrefs) -> Result<(), String> {
    let binary = find_game_binary(game_root).ok_or_else(|| {
        format!(
            "Не найден исполняемый файл игры ({}). Положите его рядом с kdr-options или задайте KDR_GAME_BIN.",
            game_binary_name()
        )
    })?;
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

#[cfg(test)]
mod tests {
    use super::*;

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
