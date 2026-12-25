//! Zip, прочитанный ПОТОКОМ по локальным заголовкам — без центрального каталога в конце.
//!
//! Так `data.zip` ремастера (2,4 ГБ, внутри PyInstaller сжат zlib целиком) распаковывается за
//! один проход, без временной копии на диске. Записи `data.zip` 2.05/2.1: методы 0 и 8, без
//! шифрования, без дескрипторов данных (замер 2026-10-13); дескриптор поддержан для deflate.
use crate::sink::{from_dos, Sink};
use crate::{read_up_to, Result, UnpackError};
use flate2::bufread::DeflateDecoder;
use flate2::Crc;
use std::io::{BufRead, BufReader, Read};

const LOCAL: u32 = 0x0403_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const END: u32 = 0x0605_4b50;
const END64: u32 = 0x0606_4b50;
const DESCRIPTOR: u32 = 0x0807_4b50;

/// Распаковывает поток zip в `sink`.
pub(crate) fn extract(reader: impl Read, sink: &mut Sink<'_>) -> Result<usize> {
    let mut entries = 0;
    let mut reader = BufReader::with_capacity(1 << 20, reader);
    loop {
        let mut sig = [0u8; 4];
        if read_up_to(&mut reader, &mut sig)? < 4 {
            return Err(UnpackError::Corrupt(
                "zip: архив оборван до каталога".into(),
            ));
        }
        match u32::from_le_bytes(sig) {
            LOCAL => {
                entry(&mut reader, sink)?;
                entries += 1;
            }
            CENTRAL | END | END64 => return Ok(entries),
            other => {
                return Err(UnpackError::Corrupt(format!(
                    "zip: неожиданная сигнатура {other:#010x}"
                )))
            }
        }
    }
}

fn entry(reader: &mut impl BufRead, sink: &mut Sink<'_>) -> Result<()> {
    let mut head = [0u8; 26];
    reader.read_exact(&mut head)?;
    let u16_at = |p: usize| u16::from_le_bytes([head[p], head[p + 1]]);
    let u32_at = |p: usize| u32::from_le_bytes([head[p], head[p + 1], head[p + 2], head[p + 3]]);
    let flags = u16_at(2);
    let method = u16_at(4);
    let (time, date) = (u16_at(6), u16_at(8));
    let crc = u32_at(10);
    let mut comp_size = u64::from(u32_at(14));
    let mut size = u64::from(u32_at(18));
    let mut name = vec![0u8; usize::from(u16_at(22))];
    let mut extra = vec![0u8; usize::from(u16_at(24))];
    reader.read_exact(&mut name)?;
    reader.read_exact(&mut extra)?;
    let name = decode_name(&name, flags & 0x800 != 0);
    if comp_size == 0xFFFF_FFFF || size == 0xFFFF_FFFF {
        (size, comp_size) = zip64_sizes(&extra, size, comp_size);
    }
    if flags & 1 != 0 {
        return Err(UnpackError::Encrypted);
    }
    let descriptor = flags & 8 != 0;
    if descriptor && method != 8 {
        return Err(UnpackError::Unsupported(format!(
            "zip: запись {name} без размера и без сжатия"
        )));
    }
    let is_dir = name.ends_with('/') || name.ends_with('\\');
    let wanted = !is_dir && sink.wants(&name);
    let mut out = if wanted {
        Some(sink.begin(&name)?)
    } else {
        None
    };
    let mut crc_now = Crc::new();
    let mut written = 0u64;
    let mut buf = vec![0u8; 1 << 18];
    {
        let mut body: Box<dyn Read + '_> = match (method, descriptor) {
            (0, _) => Box::new(reader.by_ref().take(comp_size)),
            (8, false) => Box::new(DeflateDecoder::new(reader.by_ref().take(comp_size))),
            (8, true) => Box::new(DeflateDecoder::new(reader.by_ref())),
            (other, _) => {
                if wanted {
                    return Err(UnpackError::Unsupported(format!(
                        "zip: метод сжатия {other} у {name}"
                    )));
                }
                // Ненужное неизвестного сжатия просто пропускаем по размеру.
                Box::new(reader.by_ref().take(comp_size))
            }
        };
        loop {
            let n = body.read(&mut buf)?;
            if n == 0 {
                break;
            }
            if let Some(out) = out.as_mut() {
                crc_now.update(&buf[..n]);
                written += n as u64;
                sink.write(out, &buf[..n])?;
            }
        }
    }
    let (crc, size) = if descriptor {
        read_descriptor(reader)?
    } else {
        (crc, size)
    };
    if let Some(out) = out.take() {
        if written != size || crc_now.sum() != crc {
            return Err(UnpackError::Corrupt(format!(
                "zip: {name} — размер {written} вместо {size} или не та контрольная сумма"
            )));
        }
        sink.finish_file(out, from_dos(date, time))?;
    }
    Ok(())
}

/// Дескриптор после данных: (CRC, размер). Сигнатура необязательна.
fn read_descriptor(reader: &mut impl BufRead) -> Result<(u32, u64)> {
    let mut word = [0u8; 4];
    reader.read_exact(&mut word)?;
    if u32::from_le_bytes(word) == DESCRIPTOR {
        reader.read_exact(&mut word)?;
    }
    let crc = u32::from_le_bytes(word);
    let mut sizes = [0u8; 8];
    reader.read_exact(&mut sizes)?;
    let size = u32::from_le_bytes([sizes[4], sizes[5], sizes[6], sizes[7]]);
    Ok((crc, u64::from(size)))
}

/// Размеры из дополнительного поля zip64 (id 1): сначала полный размер, затем сжатый — только те,
/// что в заголовке равны 0xFFFFFFFF.
fn zip64_sizes(extra: &[u8], size: u64, comp_size: u64) -> (u64, u64) {
    let mut p = 0;
    while p + 4 <= extra.len() {
        let id = u16::from_le_bytes([extra[p], extra[p + 1]]);
        let len = usize::from(u16::from_le_bytes([extra[p + 2], extra[p + 3]]));
        let body = &extra[(p + 4).min(extra.len())..(p + 4 + len).min(extra.len())];
        if id == 1 {
            let mut q = 0;
            let mut next = |current: u64| {
                if current == 0xFFFF_FFFF && q + 8 <= body.len() {
                    let value = u64::from_le_bytes(body[q..q + 8].try_into().expect("8 байт"));
                    q += 8;
                    value
                } else {
                    current
                }
            };
            let size = next(size);
            let comp_size = next(comp_size);
            return (size, comp_size);
        }
        p += 4 + len;
    }
    (size, comp_size)
}

/// Имя записи: флаг 11 — UTF-8; без флага — UTF-8, если оно корректно, иначе CP866 (русские
/// архиваторы DOS/Windows).
fn decode_name(raw: &[u8], utf8: bool) -> String {
    if utf8 {
        return String::from_utf8_lossy(raw).into_owned();
    }
    match std::str::from_utf8(raw) {
        Ok(text) => text.to_owned(),
        Err(_) => raw.iter().map(|&b| cp866(b)).collect(),
    }
}

fn cp866(b: u8) -> char {
    match b {
        0x00..=0x7F => char::from(b),
        0x80..=0xAF => char::from_u32(0x0410 + u32::from(b - 0x80)).unwrap_or('_'),
        0xE0..=0xEF => char::from_u32(0x0440 + u32::from(b - 0xE0)).unwrap_or('_'),
        0xF0 => 'Ё',
        0xF1 => 'ё',
        _ => '_',
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cp866_names_decode() {
        // «Аrmored» с кириллической А (0x80) — как в паке ремастера 2.1.
        assert_eq!(
            decode_name(b"\x80rmored_bus.SKIN", false),
            "Аrmored_bus.SKIN"
        );
        assert_eq!(decode_name("Ёж".as_bytes(), true), "Ёж");
        assert_eq!(decode_name(b"\xa0\xef", false), "ая");
    }

    #[test]
    fn zip64_extra_supplies_large_sizes() {
        let mut extra = vec![1, 0, 16, 0];
        extra.extend_from_slice(&5_000_000_000u64.to_le_bytes());
        extra.extend_from_slice(&4_500_000_000u64.to_le_bytes());
        assert_eq!(
            zip64_sizes(&extra, 0xFFFF_FFFF, 0xFFFF_FFFF),
            (5_000_000_000, 4_500_000_000)
        );
    }
}
