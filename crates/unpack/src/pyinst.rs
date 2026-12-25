//! Установщик на PyInstaller (ремастер 2.05 и 2.1): архив CArchive в хвосте exe, в нём
//! `data.zip` со всей игрой.
//!
//! Устройство (замер по `ParadiseCrackedRemaster_Setup_2.05.exe` и `_2.1.exe`, PyInstaller для
//! Python 3.11): в конце файла «печенье» — `MEI\x0C\x0B\x0A\x0B\x0E`, затем big-endian
//! `u32` длина архива, `u32` смещение оглавления, `u32` длина оглавления, `u32` версия Python
//! и 64 байта имени библиотеки (всего 88 байт). Начало архива = конец файла − длина архива −
//! хвост после печенья. Запись оглавления: `u32` длина записи, `u32` смещение данных, `u32`
//! сжатый размер, `u32` полный размер, `u8` флаг zlib, `u8` тип, имя (до длины записи, нули в
//! конце). `data.zip` там сжат zlib (флаг 1): 2,47 ГБ → 2,47 ГБ. Остальные записи —
//! сам установщик на Python, порту не нужны.
use crate::sink::Sink;
use crate::{read_up_to, zipstream, Result, UnpackError};
use flate2::bufread::ZlibDecoder;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};

const COOKIE_MAGIC: &[u8; 8] = b"MEI\x0C\x0B\x0A\x0B\x0E";
const COOKIE_SIZE: u64 = 88;
/// Где искать печенье: в последнем мегабайте (за ним бывает подпись файла).
const COOKIE_SEARCH: u64 = 1 << 20;

/// Запись оглавления.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TocEntry {
    pub name: String,
    pub pos: u64,
    pub comp_size: u64,
    pub size: u64,
    pub zlib: bool,
}

/// Это установщик PyInstaller?
pub(crate) fn probe(file: &mut File) -> Result<bool> {
    Ok(find_cookie(file)?.is_some())
}

/// Начало архива и оглавление.
pub(crate) fn read_toc(file: &mut File) -> Result<(u64, Vec<TocEntry>)> {
    let cookie = find_cookie(file)?.ok_or(UnpackError::UnknownFormat)?;
    let len = file.metadata()?.len();
    file.seek(SeekFrom::Start(cookie))?;
    let mut raw = [0u8; COOKIE_SIZE as usize];
    file.read_exact(&mut raw)?;
    let be = |p: usize| {
        u64::from(u32::from_be_bytes([
            raw[p],
            raw[p + 1],
            raw[p + 2],
            raw[p + 3],
        ]))
    };
    let (package_len, toc_off, toc_len) = (be(8), be(12), be(16));
    let tail = len - cookie - COOKIE_SIZE;
    let start = len
        .checked_sub(package_len + tail)
        .ok_or_else(|| UnpackError::Corrupt("PyInstaller: длина архива больше файла".into()))?;
    if toc_len > 64 << 20 || start + toc_off + toc_len > len {
        return Err(UnpackError::Corrupt(
            "PyInstaller: оглавление за концом файла".into(),
        ));
    }
    file.seek(SeekFrom::Start(start + toc_off))?;
    let mut toc = vec![0u8; toc_len as usize];
    file.read_exact(&mut toc)?;
    Ok((start, parse_toc(&toc)?))
}

fn parse_toc(toc: &[u8]) -> Result<Vec<TocEntry>> {
    let mut out = Vec::new();
    let mut p = 0usize;
    while p + 18 <= toc.len() {
        let be = |q: usize| u32::from_be_bytes([toc[q], toc[q + 1], toc[q + 2], toc[q + 3]]);
        let entry_len = be(p) as usize;
        if entry_len < 18 || p + entry_len > toc.len() {
            return Err(UnpackError::Corrupt("PyInstaller: битое оглавление".into()));
        }
        let name = &toc[p + 18..p + entry_len];
        let name = name.split(|&b| b == 0).next().unwrap_or_default();
        out.push(TocEntry {
            name: String::from_utf8_lossy(name).into_owned(),
            pos: u64::from(be(p + 4)),
            comp_size: u64::from(be(p + 8)),
            size: u64::from(be(p + 12)),
            zlib: toc[p + 16] != 0,
        });
        p += entry_len;
    }
    Ok(out)
}

/// Распаковывает `data.zip` из установщика.
pub(crate) fn extract(file: &mut File, sink: &mut Sink<'_>) -> Result<()> {
    let (start, toc) = read_toc(file)?;
    // Остальные записи — сам установщик на Python; в список пропущенных их не пишем (сотни имён).
    let data = toc
        .iter()
        .find(|e| e.name.eq_ignore_ascii_case("data.zip"))
        .ok_or(UnpackError::NoDataZip)?;
    file.seek(SeekFrom::Start(start + data.pos))?;
    sink.set_total(data.comp_size);
    let raw = sink.counting(file.take(data.comp_size));
    let raw = BufReader::with_capacity(1 << 20, raw);
    if data.zlib {
        zipstream::extract(ZlibDecoder::new(raw), sink)?;
    } else {
        zipstream::extract(raw, sink)?;
    }
    Ok(())
}

fn find_cookie(file: &mut File) -> Result<Option<u64>> {
    let len = file.metadata()?.len();
    let window = len.min(COOKIE_SEARCH);
    if window < COOKIE_SIZE {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(len - window))?;
    let mut tail = vec![0u8; window as usize];
    let n = read_up_to(file, &mut tail)?;
    tail.truncate(n);
    let found = tail
        .windows(COOKIE_MAGIC.len())
        .rposition(|w| w == COOKIE_MAGIC)
        .map(|p| len - window + p as u64)
        .filter(|&pos| pos + COOKIE_SIZE <= len);
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toc_entries_parse() {
        let mut toc = Vec::new();
        for (name, pos, zlib) in [("data.zip", 10u32, 1u8), ("PYZ.pyz", 99, 0)] {
            let mut rec = Vec::new();
            rec.extend_from_slice(&0u32.to_be_bytes());
            rec.extend_from_slice(&pos.to_be_bytes());
            rec.extend_from_slice(&5u32.to_be_bytes());
            rec.extend_from_slice(&7u32.to_be_bytes());
            rec.push(zlib);
            rec.push(b'b');
            rec.extend_from_slice(name.as_bytes());
            rec.extend_from_slice(&[0, 0, 0]);
            let len = rec.len() as u32;
            rec[..4].copy_from_slice(&len.to_be_bytes());
            toc.extend(rec);
        }
        let entries = parse_toc(&toc).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "data.zip");
        assert!(entries[0].zlib);
        assert_eq!(
            (entries[0].pos, entries[0].comp_size, entries[0].size),
            (10, 5, 7)
        );
        assert_eq!(entries[1].name, "PYZ.pyz");
        assert!(!entries[1].zlib);
    }
}
