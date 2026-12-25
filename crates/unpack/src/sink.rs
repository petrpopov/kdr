//! Куда пишутся файлы: каталог игры, учёт прочитанного для полосы хода, отмена, итог.
use crate::{is_game_file, safe_relative, Format, Result, UnpackError};
use std::cell::Cell;
use std::fs::File;
use std::io::{BufWriter, Read, Write};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

/// Ход распаковки: сколько байт входного файла пройдено из скольких и какой файл пишется.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    pub file: String,
}

/// Итог распаковки.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub format: Format,
    /// Сколько файлов записано.
    pub files: usize,
    /// Сколько байт записано.
    pub bytes: u64,
    /// Что пропущено (программы Windows, служебное установщика) — пути как в установщике.
    pub skipped: Vec<String>,
}

/// Отчёт о ходе — не чаще, чем раз в столько байт записанного.
const REPORT_EVERY: u64 = 4 << 20;

pub(crate) struct Sink<'p> {
    root: PathBuf,
    read: Rc<Cell<u64>>,
    total: u64,
    since_report: u64,
    progress: &'p mut dyn FnMut(&Progress) -> bool,
    summary: Summary,
}

impl<'p> Sink<'p> {
    pub(crate) fn new(
        root: PathBuf,
        format: Format,
        progress: &'p mut dyn FnMut(&Progress) -> bool,
    ) -> Self {
        Self {
            root,
            read: Rc::new(Cell::new(0)),
            total: 0,
            since_report: 0,
            progress,
            summary: Summary {
                format,
                files: 0,
                bytes: 0,
                skipped: Vec::new(),
            },
        }
    }

    /// Сколько байт входа предстоит пройти (для полосы хода).
    pub(crate) fn set_total(&mut self, total: u64) {
        self.total = total;
    }

    /// Обёртка над входом, которая считает прочитанные байты для полосы хода.
    pub(crate) fn counting<R: Read>(&self, inner: R) -> Counting<R> {
        Counting {
            inner,
            read: Rc::clone(&self.read),
        }
    }

    /// Нужен ли файл (см. [`is_game_file`]); ненужный записывается в пропущенные.
    pub(crate) fn wants(&mut self, rel: &str) -> bool {
        if is_game_file(rel) {
            true
        } else {
            self.skip(rel);
            false
        }
    }

    pub(crate) fn skip(&mut self, name: &str) {
        self.summary.skipped.push(name.to_owned());
    }

    /// Отчёт о ходе; `false` от вызывающего — отмена.
    pub(crate) fn report(&mut self, file: &str) -> Result<()> {
        self.since_report = 0;
        let keep_going = (self.progress)(&Progress {
            done: self.read.get().min(self.total),
            total: self.total,
            file: file.to_owned(),
        });
        if keep_going {
            Ok(())
        } else {
            Err(UnpackError::Cancelled)
        }
    }

    /// Начинает файл `rel` (путь внутри каталога игры): пишется во временный `*.kdrpart`,
    /// на место встаёт в [`OutFile::finish`].
    pub(crate) fn begin(&mut self, rel: &str) -> Result<OutFile> {
        let path = self.root.join(safe_relative(rel)?);
        self.report(rel)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut part = path.clone().into_os_string();
        part.push(".kdrpart");
        let part = PathBuf::from(part);
        let file = BufWriter::with_capacity(1 << 20, File::create(&part)?);
        Ok(OutFile {
            rel: rel.to_owned(),
            path,
            part: Some(part),
            file: Some(file),
        })
    }

    /// Пишет кусок в файл, по пути отчитываясь о ходе.
    pub(crate) fn write(&mut self, out: &mut OutFile, data: &[u8]) -> Result<()> {
        if let Some(file) = out.file.as_mut() {
            file.write_all(data)?;
        }
        self.summary.bytes += data.len() as u64;
        self.since_report += data.len() as u64;
        if self.since_report >= REPORT_EVERY {
            let rel = out.rel.clone();
            self.report(&rel)?;
        }
        Ok(())
    }

    /// Ставит готовый файл на место и выставляет время изменения из установщика.
    pub(crate) fn finish_file(
        &mut self,
        mut out: OutFile,
        mtime: Option<SystemTime>,
    ) -> Result<()> {
        let file = out.file.take().expect("файл открыт");
        let file = file.into_inner().map_err(|e| e.into_error())?;
        if let Some(mtime) = mtime {
            // Время — удобство (порядок по дате у старых игр), не повод падать.
            let _ = file.set_modified(mtime);
        }
        drop(file);
        let part = out.part.take().expect("файл открыт");
        std::fs::rename(&part, &out.path)?;
        self.summary.files += 1;
        Ok(())
    }

    pub(crate) fn finish(self) -> Result<Summary> {
        self.read.set(self.total);
        if !(self.progress)(&Progress {
            done: self.total,
            total: self.total,
            file: String::new(),
        }) {
            return Err(UnpackError::Cancelled);
        }
        Ok(self.summary)
    }
}

/// Файл, который пишется. Брошенный без [`Sink::finish_file`] (ошибка, отмена) удаляет
/// недописанное.
pub(crate) struct OutFile {
    rel: String,
    path: PathBuf,
    part: Option<PathBuf>,
    file: Option<BufWriter<File>>,
}

impl Drop for OutFile {
    fn drop(&mut self) {
        drop(self.file.take());
        if let Some(part) = self.part.take() {
            let _ = std::fs::remove_file(part);
        }
    }
}

/// Вход, считающий прочитанные байты.
pub(crate) struct Counting<R> {
    inner: R,
    read: Rc<Cell<u64>>,
}

impl<R: Read> Read for Counting<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read.set(self.read.get() + n as u64);
        Ok(n)
    }
}

/// Отсчёт Windows FILETIME (100 нс от 1601-01-01) → время файла.
pub(crate) fn from_filetime(filetime: u64) -> Option<SystemTime> {
    const UNIX_EPOCH_AS_FILETIME: u64 = 116_444_736_000_000_000;
    let since_unix = filetime.checked_sub(UNIX_EPOCH_AS_FILETIME)?;
    SystemTime::UNIX_EPOCH.checked_add(std::time::Duration::from_nanos(
        since_unix.checked_mul(100)?,
    ))
}

/// Время DOS из zip (местное, без пояса) → время файла как UTC: для упорядочивания хватает.
pub(crate) fn from_dos(date: u16, time: u16) -> Option<SystemTime> {
    let year = i64::from(date >> 9) + 1980;
    let month = i64::from((date >> 5) & 0xF);
    let day = i64::from(date & 0x1F);
    if !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    let secs = i64::from(time >> 11) * 3600
        + i64::from((time >> 5) & 0x3F) * 60
        + i64::from(time & 0x1F) * 2;
    // Дни от 1970-01-01 (алгоритм «days from civil»).
    let (y, m) = if month <= 2 {
        (year - 1, month + 9)
    } else {
        (year, month - 3)
    };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let total = u64::try_from(days * 86_400 + secs).ok()?;
    SystemTime::UNIX_EPOCH.checked_add(std::time::Duration::from_secs(total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_convert() {
        // 2001-09-09 01:46:40 UTC = 1_000_000_000.
        let ft = 116_444_736_000_000_000 + 1_000_000_000 * 10_000_000;
        assert_eq!(
            from_filetime(ft),
            Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000))
        );
        // 2001-09-09 01:46:40 в DOS: дата (21<<9)|(9<<5)|9, время (1<<11)|(46<<5)|20.
        let date = (21 << 9) | (9 << 5) | 9;
        let time = (1 << 11) | (46 << 5) | 20;
        assert_eq!(
            from_dos(date, time),
            Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000))
        );
    }
}
