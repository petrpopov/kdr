//! Связь со служебными командами сейвов игры (`kdrport --save-tool …`, `kdgame::save_tool`).
//!
//! Окно настроек не собирает движок: всё, что требует загрузчиков и данных игры (проверка сейва,
//! запись со сверкой, конвертация `.sav`, каталог предметов), делает дочерний процесс `kdrport`.
//! Вход — stdin, итог — stdout, отказ — текст из stderr. В тестах окна команды зовутся в этом же
//! процессе (`kdgame` там подключён для тестов), протокол байтов тот же.
use std::path::Path;

/// Выполнить команду `args` с входом `input`; `game_root` — каталог открытой игры (там тоже ищется
/// `kdrport`, если рядом с окном его нет).
///
/// # Errors
/// Текст по-русски: игра не найдена, не запустилась или команда отказала.
pub fn call(game_root: &Path, args: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
    #[cfg(test)]
    {
        let _ = game_root;
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        kdgame::save_tool::run(&args, input)
    }
    #[cfg(not(test))]
    {
        subprocess(game_root, args, input)
    }
}

#[cfg(not(test))]
fn subprocess(game_root: &Path, args: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
    use std::io::Write as _;
    use std::process::{Command, Stdio};
    let binary = crate::launcher::find_game_binary(game_root).ok_or_else(|| {
        format!(
            "не найден {} (проверка и конвертация сейвов идут через него): положите его рядом с kdrport-options или задайте KDR_GAME_BIN; при разработке — cargo build -p kdr-game с тем же профилем",
            crate::launcher::game_binary_name()
        )
    })?;
    let mut command = Command::new(&binary);
    command
        .arg(FLAG)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // CREATE_NO_WINDOW: без мелькающей консоли.
        command.creation_flags(0x0800_0000);
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("{} не запустился: {error}", binary.display()))?;
    // Вход пишется из отдельной нити: большой сейв не помещается в буфер канала, а ребёнок
    // может начать отвечать раньше, чем дочитает.
    let mut stdin = child.stdin.take();
    let input = input.to_vec();
    let writer = std::thread::spawn(move || {
        if let Some(stdin) = stdin.as_mut() {
            let _ = stdin.write_all(&input);
        }
    });
    let output = child
        .wait_with_output()
        .map_err(|error| format!("{} не ответил: {error}", binary.display()))?;
    let _ = writer.join();
    if output.status.success() {
        Ok(output.stdout)
    } else {
        let reason = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(if reason.is_empty() {
            format!(
                "{} завершился с ошибкой ({})",
                binary.display(),
                output.status
            )
        } else {
            reason
        })
    }
}

/// Флаг служебных команд игры (зеркало `kdgame::save_tool::FLAG`; тест сверяет).
pub const FLAG: &str = "--save-tool";

#[cfg(test)]
mod tests {
    #[test]
    fn the_flag_mirrors_the_game() {
        assert_eq!(super::FLAG, kdgame::save_tool::FLAG);
    }
}
