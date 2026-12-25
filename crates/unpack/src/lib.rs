//! Распаковщик установщиков: из файла установки игры достаёт только ДАННЫЕ (паки, видео, звуки,
//! шрифты, `Data/`, `PoLmis/`, `Mods/` …) в каталог, который потом узнаёт
//! `options::game_kind::detect_game`. Программы Windows (`*.exe`, `*.dll`) и служебные файлы
//! установщика не извлекаются — порту они не нужны.
//!
//! Зачем: у пользователя Mac/Linux нет Windows, чтобы запустить установщик, а внешних программ
//! (`innoextract`, `pyinstxtractor`) от него требовать не хотим. Всё на чистом Rust.
//!
//! Поддержаны ровно те форматы, что есть у наших установщиков (замер 2026-10-13,
//! установщики владельца):
//! * **Inno Setup, данные версии 5.5.0 (unicode)** — КДР 1.8.0 (`ParadiseCrackedSetup_rus_1.8.0.exe`)
//!   и ВЗ 1.64 (`PowerOfLawMissionsSetup_rus_1.64.0.exe`), один файл без `setup-*.bin`; модуль
//!   [`inno`];
//! * **PyInstaller** с архивом `data.zip` внутри — ремастер 2.05 и 2.1
//!   (`ParadiseCrackedRemaster_Setup_2.0x.exe`); модуль [`pyinst`];
//! * просто **zip** (например, уже вынутый `data.zip`) — тот же разбор, что внутри PyInstaller.
//!
//! Остальное (другие версии Inno, многотомные установки, пароль, образы дисков, 7z) — понятная
//! ошибка [`UnpackError`].
//!
//! {ВЫВ ПОРТА}: у оригинальных игр такого механизма нет, его роль играл установщик Windows.
#![forbid(unsafe_code)]

mod inno;
mod pyinst;
mod sink;
mod zipstream;

use std::fmt;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

pub use sink::{Progress, Summary};

/// Формат входного файла.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Format {
    /// Inno Setup; строка — версия данных установщика, как она записана в файле.
    InnoSetup(String),
    /// Установщик на PyInstaller с `data.zip` внутри (ремастер 2.x).
    PyInstaller,
    /// Обычный zip-архив.
    Zip,
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InnoSetup(version) => {
                let short = version
                    .strip_prefix("Inno Setup Setup Data ")
                    .unwrap_or(version);
                write!(f, "установщик Inno Setup {short}")
            }
            Self::PyInstaller => f.write_str("установщик PyInstaller (архив data.zip)"),
            Self::Zip => f.write_str("zip-архив"),
        }
    }
}

/// Почему распаковка не удалась. [`fmt::Display`] — понятная причина для окна и консоли.
#[derive(Debug, thiserror::Error)]
pub enum UnpackError {
    #[error("ошибка чтения или записи: {0}")]
    Io(#[from] std::io::Error),
    #[error("файл не похож на установщик игры (не Inno Setup, не PyInstaller, не zip)")]
    UnknownFormat,
    #[error("версия Inno Setup не поддерживается: {0} (поддержана 5.5.0 unicode)")]
    UnsupportedInno(String),
    #[error("установщик не поддерживается: {0}")]
    Unsupported(String),
    #[error("установщик защищён паролем — такие не поддерживаются")]
    Encrypted,
    #[error("файл установщика повреждён: {0}")]
    Corrupt(String),
    #[error("в установщике PyInstaller нет архива data.zip")]
    NoDataZip,
    #[error("опасный путь внутри установщика: {0}")]
    UnsafePath(String),
    #[error("путь «{0}» уже занят. Выберите новую или пустую папку для установки")]
    Occupied(PathBuf),
    #[error("распаковка отменена")]
    Cancelled,
}

/// Результат распаковки.
pub type Result<T> = std::result::Result<T, UnpackError>;

/// Определяет формат файла, ничего не распаковывая.
///
/// # Errors
/// Файл не читается или формат не узнан.
pub fn identify(path: &Path) -> Result<Format> {
    let mut file = File::open(path)?;
    if let Some(version) = inno::probe(&mut file)? {
        return Ok(Format::InnoSetup(version));
    }
    if pyinst::probe(&mut file)? {
        return Ok(Format::PyInstaller);
    }
    if is_zip(&mut file)? {
        return Ok(Format::Zip);
    }
    Err(UnpackError::UnknownFormat)
}

/// Распаковывает данные игры из `installer` в новую или пустую папку `dest`.
/// Работа идёт в соседнем временном каталоге. При ошибке или отмене (ответ `false`
/// от `progress`) прежнее содержимое не затрагивается, временные файлы удаляются.
/// # Errors
/// Формат не узнан или не поддержан, файл повреждён (контрольные суммы проверяются), ошибка
/// записи, отмена.
pub fn unpack(
    installer: &Path,
    dest: &Path,
    progress: &mut dyn FnMut(&Progress) -> bool,
) -> Result<Summary> {
    let format = identify(installer)?;
    check_destination(dest)?;
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)?;
    let staging = tempfile::Builder::new()
        .prefix(".kdr-unpack-")
        .tempdir_in(parent)?;
    let mut sink = sink::Sink::new(staging.path().to_owned(), format.clone(), progress);
    let mut file = File::open(installer)?;
    match format {
        Format::InnoSetup(_) => inno::extract(&mut file, &mut sink)?,
        Format::PyInstaller => pyinst::extract(&mut file, &mut sink)?,
        Format::Zip => {
            let total = file.metadata()?.len();
            // Отдельный ZIP можно перематывать: проверяем конец и каталог до извлечения.
            // У вложенного data.zip в PyInstaller доступен только поток.
            let expected = zip::ZipArchive::new(&mut file)
                .map_err(|e| UnpackError::Corrupt(format!("zip: {e}")))?
                .len();
            file.seek(SeekFrom::Start(0))?;
            sink.set_total(total);
            let reader = sink.counting(std::io::BufReader::with_capacity(1 << 20, file));
            let entries = zipstream::extract(reader, &mut sink)?;
            if entries != expected {
                return Err(UnpackError::Corrupt(
                    "zip: число записей не совпадает с каталогом".into(),
                ));
            }
        }
    }
    let summary = sink.finish()?;
    // Во время долгой распаковки в папке могли появиться чужие файлы.
    check_destination(dest)?;
    // Windows не разрешает rename поверх даже пустого каталога. remove_dir
    // (НЕ рекурсивный) откажет, если с момента проверки появились файлы.
    #[cfg(windows)]
    let was_empty = if dest.try_exists()? {
        std::fs::remove_dir(dest)?;
        true
    } else {
        false
    };
    if let Err(error) = std::fs::rename(staging.path(), dest) {
        #[cfg(windows)]
        if was_empty {
            let _ = std::fs::create_dir(dest);
        }
        return Err(error.into());
    }
    let _ = staging.keep();
    Ok(summary)
}

fn check_destination(dest: &Path) -> Result<()> {
    match dest.symlink_metadata() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
        Ok(meta) if meta.is_dir() && std::fs::read_dir(dest)?.next().transpose()?.is_none() => {
            Ok(())
        }
        Ok(_) => Err(UnpackError::Occupied(dest.to_path_buf())),
    }
}

/// Нужен ли файл порту: всё, кроме программ Windows (`.exe`, `.dll`) и настройки обёртки
/// DirectX `dgVoodoo.conf` (ремастер 2.1). `rel` — путь внутри каталога игры, разделитель `/`
/// или `\`.
#[must_use]
pub fn is_game_file(rel: &str) -> bool {
    let name = rel.rsplit(['/', '\\']).next().unwrap_or(rel);
    let lower = name.to_ascii_lowercase();
    let ext = lower.rsplit_once('.').map_or("", |(_, ext)| ext);
    !matches!(ext, "exe" | "dll") && lower != "dgvoodoo.conf"
}

/// Безопасный относительный путь из имени внутри архива: без `..`, без диска и корня.
///
/// # Errors
/// В имени есть `..`, буква диска или оно пустое.
pub fn safe_relative(rel: &str) -> Result<PathBuf> {
    let mut out = PathBuf::new();
    for part in rel.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => return Err(unsafe_path(rel)),
            part if part.contains(':') => return Err(unsafe_path(rel)),
            part => out.push(part),
        }
    }
    if out.as_os_str().is_empty() {
        return Err(unsafe_path(rel));
    }
    Ok(out)
}

fn unsafe_path(rel: &str) -> UnpackError {
    UnpackError::UnsafePath(rel.to_owned())
}

fn is_zip(file: &mut File) -> Result<bool> {
    let mut magic = [0u8; 4];
    file.seek(SeekFrom::Start(0))?;
    let n = read_up_to(file, &mut magic)?;
    Ok(n == 4 && magic == *b"PK\x03\x04")
}

/// Читает сколько есть, до заполнения буфера или конца файла.
fn read_up_to(reader: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(filled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_dropped_data_is_kept() {
        assert!(!is_game_file("kdgame.exe"));
        assert!(!is_game_file("Launcher/x/Foo.DLL"));
        assert!(!is_game_file("dgVoodoo.conf"));
        assert!(is_game_file("Data/Res.pak"));
        assert!(is_game_file("binks/logo.bik"));
        assert!(is_game_file("readme.txt"));
        assert!(is_game_file("Launcher\\profile.lsf"));
    }

    #[test]
    fn unsafe_paths_are_refused() {
        assert!(safe_relative("../etc/passwd").is_err());
        assert!(safe_relative("Data/../../x").is_err());
        assert!(safe_relative("C:\\Windows\\x").is_err());
        assert!(safe_relative("").is_err());
        assert_eq!(
            safe_relative("/Data\\Res.pak").unwrap(),
            Path::new("Data").join("Res.pak")
        );
    }
}
