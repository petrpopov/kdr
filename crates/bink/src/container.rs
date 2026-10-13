//! Контейнер `.bik` (wiki multimedia.cx «Bink Container»).
//!
//! Заголовок 44 байта, затем по дорожке звука: 4 байта (2 неизвестных + 2 «каналы», не
//! авторитетны), затем по дорожке `u16` частота + `u16` флаги, затем по дорожке `u32` номер.
//! Следом таблица смещений кадров из `кадров + 1` записей `u32`; бит 0 — ключевой кадр,
//! последняя запись = размер файла. В кадре: по каждой дорожке `u32` размер (0 — звука нет),
//! за ним столько байт пакета (первые 4 — число сэмплов), потом пакет видео до конца кадра.
//!
//! {ДАН}: все ролики четырёх игр (КДР 1.8, ремастер 2.04/2.05/2.1, ВЗ) — ревизия `BIKi`,
//! без альфы и масштабирования (флаги видео 0), звук — 0 или 1 дорожка.

use std::io::{Read, Seek, SeekFrom};

/// Ошибка разбора или декодирования.
#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    /// Не Bink 1 или неподдержанная ревизия/возможность.
    Unsupported(String),
    /// Битые данные.
    Corrupt(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "bink: ввод-вывод: {e}"),
            Error::Unsupported(s) => write!(f, "bink: не поддержано: {s}"),
            Error::Corrupt(s) => write!(f, "bink: битые данные: {s}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Флаг дорожки: стерео.
pub const AUDIO_FLAG_STEREO: u16 = 0x2000;
/// Флаг дорожки: преобразование DCT (иначе — вещественное ДПФ).
pub const AUDIO_FLAG_DCT: u16 = 0x1000;

/// Описание дорожки звука из заголовка.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioTrack {
    pub sample_rate: u32,
    pub flags: u16,
    pub id: u32,
}

impl AudioTrack {
    pub fn channels(&self) -> u16 {
        if self.flags & AUDIO_FLAG_STEREO != 0 {
            2
        } else {
            1
        }
    }
    pub fn uses_dct(&self) -> bool {
        self.flags & AUDIO_FLAG_DCT != 0
    }
}

/// Заголовок файла.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    /// Буква ревизии (`b'i'` у всех роликов игр).
    pub revision: u8,
    pub frames: u32,
    pub largest_frame: u32,
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub video_flags: u32,
    pub audio: Vec<AudioTrack>,
}

impl Header {
    /// Длительность кадра в секундах.
    pub fn frame_seconds(&self) -> f64 {
        self.fps_den as f64 / self.fps_num as f64
    }
}

/// Запись таблицы кадров.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameEntry {
    pub offset: u32,
    pub size: u32,
    pub keyframe: bool,
}

/// Содержимое одного кадра контейнера.
#[derive(Debug, Clone, Default)]
pub struct FramePacket {
    /// Пакеты звука по дорожкам (пусто — в этом кадре звука нет). Первые 4 байта — число
    /// сэмплов, как в файле.
    pub audio: Vec<Vec<u8>>,
    pub video: Vec<u8>,
    pub keyframe: bool,
}

fn le32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

/// Разобрать заголовок и таблицу кадров из начала файла. `head` должен вмещать таблицу.
fn parse_head(head: &[u8], file_len: u64) -> Result<(Header, Vec<FrameEntry>)> {
    if head.len() < 44 || &head[0..3] != b"BIK" {
        return Err(Error::Unsupported("нет сигнатуры BIK".into()));
    }
    let revision = head[3];
    // Декодер написан под ревизию `i` — единственную, что встречается в играх ({ДАН}, см. док
    // модуля). Ранние ревизии отличаются разбором цветов/плоскостей, их не берём.
    if revision != b'i' {
        return Err(Error::Unsupported(format!(
            "ревизия BIK{} (поддержана только BIKi)",
            revision as char
        )));
    }
    let frames = le32(head, 8);
    let largest_frame = le32(head, 12);
    let width = le32(head, 20);
    let height = le32(head, 24);
    let fps_num = le32(head, 28);
    let fps_den = le32(head, 32);
    let video_flags = le32(head, 36);
    let tracks = le32(head, 40) as usize;
    if width == 0 || height == 0 || width > 32767 || height > 32767 {
        return Err(Error::Corrupt(format!("размер кадра {width}×{height}")));
    }
    if fps_num == 0 || fps_den == 0 {
        return Err(Error::Corrupt("нулевая частота кадров".into()));
    }
    if tracks > 256 {
        return Err(Error::Corrupt(format!("{tracks} дорожек звука")));
    }
    if video_flags & 0xF010_0000 != 0 {
        return Err(Error::Unsupported(format!(
            "флаги видео {video_flags:#x} (альфа/масштаб)"
        )));
    }
    let index_at = 44 + tracks * 12;
    let index_len = (frames as usize + 1) * 4;
    if head.len() < index_at + index_len {
        return Err(Error::Corrupt("таблица кадров обрезана".into()));
    }
    let mut audio = Vec::with_capacity(tracks);
    for t in 0..tracks {
        let rf = 44 + tracks * 4 + t * 4;
        audio.push(AudioTrack {
            sample_rate: u16::from_le_bytes([head[rf], head[rf + 1]]) as u32,
            flags: u16::from_le_bytes([head[rf + 2], head[rf + 3]]),
            id: le32(head, 44 + tracks * 8 + t * 4),
        });
    }
    let mut entries = Vec::with_capacity(frames as usize);
    for i in 0..frames as usize {
        let raw = le32(head, index_at + i * 4);
        let next_raw = le32(head, index_at + (i + 1) * 4);
        // Последняя запись — размер файла, флага ключевого кадра у неё нет.
        let next = if i + 1 == frames as usize {
            next_raw
        } else {
            next_raw & !1
        };
        let offset = raw & !1;
        if next < offset || next as u64 > file_len {
            return Err(Error::Corrupt(format!(
                "кадр {i}: смещения {offset}..{next}"
            )));
        }
        entries.push(FrameEntry {
            offset,
            size: next - offset,
            keyframe: raw & 1 != 0,
        });
    }
    Ok((
        Header {
            revision,
            frames,
            largest_frame,
            width,
            height,
            fps_num,
            fps_den,
            video_flags,
            audio,
        },
        entries,
    ))
}

/// Разрезать байты кадра на звук по дорожкам и видео.
fn split_frame(data: &[u8], tracks: usize, keyframe: bool) -> Result<FramePacket> {
    let mut pos = 0usize;
    let mut audio = Vec::with_capacity(tracks);
    for t in 0..tracks {
        if pos + 4 > data.len() {
            return Err(Error::Corrupt(format!("дорожка {t}: нет размера пакета")));
        }
        let size = le32(data, pos) as usize;
        pos += 4;
        if pos + size > data.len() {
            return Err(Error::Corrupt(format!(
                "дорожка {t}: пакет {size} байт за кадром"
            )));
        }
        audio.push(data[pos..pos + size].to_vec());
        pos += size;
    }
    Ok(FramePacket {
        audio,
        video: data[pos..].to_vec(),
        keyframe,
    })
}

/// Читатель `.bik` поверх любого `Read + Seek` (файл на диске читается по кадру за раз,
/// ролик в 120 МБ не грузится в память целиком).
pub struct Reader<R> {
    inner: R,
    header: Header,
    entries: Vec<FrameEntry>,
}

impl<R: Read + Seek> Reader<R> {
    pub fn new(mut inner: R) -> Result<Self> {
        let file_len = inner.seek(SeekFrom::End(0))?;
        inner.seek(SeekFrom::Start(0))?;
        let mut fixed = [0u8; 44];
        inner.read_exact(&mut fixed)?;
        let tracks = (le32(&fixed, 40) as usize).min(257);
        let frames = le32(&fixed, 8) as u64;
        let head_len = 44 + tracks as u64 * 12 + (frames + 1) * 4;
        if head_len > file_len {
            return Err(Error::Corrupt("заголовок длиннее файла".into()));
        }
        let mut head = vec![0u8; head_len as usize];
        inner.seek(SeekFrom::Start(0))?;
        inner.read_exact(&mut head)?;
        let (header, entries) = parse_head(&head, file_len)?;
        Ok(Self {
            inner,
            header,
            entries,
        })
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    pub fn entries(&self) -> &[FrameEntry] {
        &self.entries
    }

    /// Прочитать кадр `i`.
    pub fn frame(&mut self, i: usize) -> Result<FramePacket> {
        let e = *self
            .entries
            .get(i)
            .ok_or_else(|| Error::Corrupt(format!("нет кадра {i}")))?;
        let mut buf = vec![0u8; e.size as usize];
        self.inner.seek(SeekFrom::Start(e.offset as u64))?;
        self.inner.read_exact(&mut buf)?;
        split_frame(&buf, self.header.audio.len(), e.keyframe)
    }
}

impl Reader<std::io::Cursor<Vec<u8>>> {
    /// Файл целиком в памяти (звук из VFS приходит байтами).
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self> {
        Self::new(std::io::Cursor::new(bytes))
    }
}

impl Reader<std::io::BufReader<std::fs::File>> {
    pub fn open(path: &std::path::Path) -> Result<Self> {
        Self::new(std::io::BufReader::new(std::fs::File::open(path)?))
    }
}

/// Разобрать только заголовок из байтов начала файла (не меньше 44 байт и таблицы кадров).
pub fn parse_header(bytes: &[u8]) -> Result<Header> {
    parse_head(bytes, bytes.len() as u64).map(|(h, _)| h)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Синтетический файл: 2 кадра, 1 дорожка звука, флаги как у роликов ВЗ (`0x7000`).
    fn synthetic() -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(b"BIKi");
        let push = |b: &mut Vec<u8>, v: u32| b.extend_from_slice(&v.to_le_bytes());
        push(&mut b, 0); // размер, поправим
        push(&mut b, 2);
        push(&mut b, 32);
        push(&mut b, 2);
        push(&mut b, 16);
        push(&mut b, 8);
        push(&mut b, 25);
        push(&mut b, 1);
        push(&mut b, 0);
        push(&mut b, 1);
        push(&mut b, 0x0002_0000); // неизвестное + каналы
        b.extend_from_slice(&44100u16.to_le_bytes());
        b.extend_from_slice(&0x7000u16.to_le_bytes());
        push(&mut b, 7);
        let start = b.len() as u32 + 12;
        // кадр 0: звук 6 байт + видео 2 байта; кадр 1: звука нет + видео 3 байта
        let f0 = 4 + 6 + 2;
        let f1 = 4 + 3;
        push(&mut b, start | 1);
        push(&mut b, start + f0);
        push(&mut b, start + f0 + f1);
        push(&mut b, 6);
        b.extend_from_slice(&[1, 0, 0, 0, 9, 9]);
        b.extend_from_slice(&[0xAA, 0xBB]);
        push(&mut b, 0);
        b.extend_from_slice(&[1, 2, 3]);
        let len = b.len() as u32 - 8;
        b[4..8].copy_from_slice(&len.to_le_bytes());
        b
    }

    #[test]
    fn parses_header_tracks_and_frames() {
        let mut r = Reader::from_bytes(synthetic()).expect("разбор");
        let h = r.header().clone();
        assert_eq!((h.width, h.height, h.frames), (16, 8, 2));
        assert_eq!(h.audio.len(), 1);
        assert_eq!(h.audio[0].sample_rate, 44100);
        assert_eq!(h.audio[0].channels(), 2);
        assert!(h.audio[0].uses_dct());
        assert_eq!(h.audio[0].id, 7);
        let f0 = r.frame(0).unwrap();
        assert!(f0.keyframe);
        assert_eq!(f0.audio[0], vec![1, 0, 0, 0, 9, 9]);
        assert_eq!(f0.video, vec![0xAA, 0xBB]);
        let f1 = r.frame(1).unwrap();
        assert!(!f1.keyframe);
        assert!(f1.audio[0].is_empty());
        assert_eq!(f1.video, vec![1, 2, 3]);
    }

    #[test]
    fn rejects_other_revisions_and_garbage() {
        let mut b = synthetic();
        b[3] = b'h';
        assert!(matches!(Reader::from_bytes(b), Err(Error::Unsupported(_))));
        assert!(
            Reader::from_bytes(b"not a bink at all, nothing here, just text....".to_vec()).is_err()
        );
    }
}
