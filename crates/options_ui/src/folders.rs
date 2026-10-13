//! «Открыть папку»: папка пользователя KDRPort или каталог игры в Finder / Проводнике / файловом
//! менеджере Linux. Команда собирается отдельно от запуска, чтобы её можно было проверить для
//! каждой ОС, не открывая окон.
use options::game_dir::Os;
use std::path::Path;
use std::process::Command;

/// Команда, открывающая папку `dir` в файловом менеджере ОС `os`: macOS `open`, Windows `explorer`,
/// Linux `xdg-open`.
#[must_use]
pub fn open_folder_command(os: Os, dir: &Path) -> Command {
    let program = match os {
        Os::Mac => "open",
        Os::Windows => "explorer",
        Os::Linux => "xdg-open",
    };
    let mut command = Command::new(program);
    command.arg(dir);
    command
}

/// Открыть папку `dir`; `create` — создать её, если её ещё нет (папка пользователя появляется только
/// при первой записи). Ошибка — текст для строки сообщений окна.
pub fn open_folder(dir: &Path, create: bool) -> Result<(), String> {
    if create {
        std::fs::create_dir_all(dir)
            .map_err(|error| format!("Не удалось создать папку {}: {error}", dir.display()))?;
    } else if !dir.is_dir() {
        return Err(format!(
            "Папки нет или диск не подключён: {}",
            dir.display()
        ));
    }
    let mut command = open_folder_command(Os::current(), dir);
    let mut child = command.spawn().map_err(|error| {
        format!(
            "Не удалось открыть папку {} ({}): {error}",
            dir.display(),
            command.get_program().to_string_lossy()
        )
    })?;
    // Ждём в стороне, чтобы завершившаяся команда не оставалась висеть в списке процессов.
    // Код выхода не проверяем: `explorer` возвращает 1 и при успехе.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;
    use std::path::PathBuf;

    fn parts(command: &Command) -> (String, Vec<String>) {
        (
            command.get_program().to_string_lossy().into_owned(),
            command
                .get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect(),
        )
    }

    #[test]
    fn each_os_opens_the_folder_with_its_own_file_manager() {
        let dir = PathBuf::from("some dir").join("KDRPort");
        let shown = dir.to_string_lossy().into_owned();
        for (os, program) in [
            (Os::Mac, "open"),
            (Os::Windows, "explorer"),
            (Os::Linux, "xdg-open"),
        ] {
            let command = open_folder_command(os, &dir);
            assert_eq!(parts(&command), (program.to_owned(), vec![shown.clone()]));
            assert!(command.get_envs().next().is_none());
            assert_eq!(command.get_current_dir(), None::<&Path>);
        }
        // Путь с пробелами уходит одним аргументом, без кавычек и разбиения.
        let command = open_folder_command(Os::Linux, Path::new("/a b/c"));
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            [OsStr::new("/a b/c")]
        );
    }

    #[test]
    fn a_missing_game_folder_is_reported_not_opened() {
        let dir = std::env::temp_dir().join("kdrport-options-folders-missing");
        let _ = std::fs::remove_dir_all(&dir);
        let error = open_folder(&dir, false).unwrap_err();
        assert!(error.contains("Папки нет"), "{error}");
        assert!(!dir.exists());
    }
}
