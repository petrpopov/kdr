//! Bink 1 (`.bik`, ревизия `BIKi`) на чистом Rust: контейнер, видео, звук.
//!
//! Ролики всех четырёх игр (КДР 1.8, ремастер КДР, ВЗ «Полицейские истории», ремастер 2.1)
//! — Bink 1 ревизии `i`, звук Bink Audio в двух вариантах (DCT и вещественное ДПФ). Крейт
//! поддерживает ровно это; прочие ревизии и альфа-канал отклоняются ошибкой
//! [`Error::Unsupported`]. Подробности и замеры — `docs/bink-video.md`.
//!
//! Источники (код ffmpeg/libavcodec НЕ использовался):
//! - wiki multimedia.cx: «Bink Container», «Bink Video», «Bink Audio»
//!   (<https://wiki.multimedia.cx/index.php/Bink_Container>, `.../Bink_Video`, `.../Bink_Audio>);
//! - заметки К. Шишкова о разборе коэффициентов Bink
//!   (<https://codecs.multimedia.cx/?p=189>);
//! - постоянные таблицы (порядки обхода, узоры, деревья Хаффмана, деквантование, полосы и
//!   серии звука) сняты из `binkw32.dll`, которую игра везёт с собой (`tools/bink_tables.py`);
//! - недостающие в описаниях места {ВЫВ} восстановлены и проверены сверкой с эталонным
//!   декодированием (`tests/reference.rs`, эталон снимается ffmpeg во /tmp только для
//!   сравнения, в поставку не входит).

pub mod audio;
mod bits;
pub mod color;
pub mod container;
#[allow(clippy::unreadable_literal)]
mod tables;
pub mod video;

pub use audio::AudioDecoder;
pub use container::{AudioTrack, Error, FramePacket, Header, Reader, Result};
pub use video::VideoDecoder;

use std::io::{Read, Seek};

/// Ролик: читатель контейнера + декодер видео; кадры по порядку, с перемоткой в начало.
pub struct Video<R> {
    reader: Reader<R>,
    decoder: VideoDecoder,
    next: usize,
}

impl Video<std::io::BufReader<std::fs::File>> {
    pub fn open(path: &std::path::Path) -> Result<Self> {
        Self::new(Reader::open(path)?)
    }
}

impl<R: Read + Seek> Video<R> {
    pub fn new(reader: Reader<R>) -> Result<Self> {
        let h = reader.header();
        let decoder = VideoDecoder::new(h.width, h.height);
        Ok(Self {
            reader,
            decoder,
            next: 0,
        })
    }

    pub fn header(&self) -> &Header {
        self.reader.header()
    }

    /// Номер следующего кадра.
    pub fn position(&self) -> usize {
        self.next
    }

    /// Декодировать следующий кадр; `Ok(false)` — ролик кончился.
    pub fn next_frame(&mut self) -> Result<bool> {
        if self.next >= self.reader.entries().len() {
            return Ok(false);
        }
        let packet = self.reader.frame(self.next)?;
        self.next += 1;
        self.decoder.decode(&packet.video)?;
        Ok(true)
    }

    /// В начало (первый кадр ролика всегда ключевой).
    pub fn rewind(&mut self) {
        self.next = 0;
    }

    pub fn decoder(&self) -> &VideoDecoder {
        &self.decoder
    }

    /// Текущий кадр в RGBA.
    pub fn write_rgba(&self, out: &mut Vec<u8>) {
        self.decoder.write_rgba(out);
    }
}

/// Звук первой дорожки ролика. Пакеты звука вынимаются из файла сразу при создании, сам
/// файл не держится: у роликов звук — малая доля объёма (ролик ВЗ в 120 МБ несёт ~10 МБ звука).
pub struct Audio {
    packets: std::vec::IntoIter<Vec<u8>>,
    decoder: AudioDecoder,
}

impl Audio {
    /// `None` — у ролика нет звука.
    pub fn new<R: Read + Seek>(mut reader: Reader<R>) -> Result<Option<Self>> {
        let Some(track) = reader.header().audio.first().copied() else {
            return Ok(None);
        };
        let mut packets = Vec::new();
        for i in 0..reader.entries().len() {
            let frame = reader.frame(i)?;
            if let Some(a) = frame.audio.into_iter().next().filter(|a| !a.is_empty()) {
                packets.push(a);
            }
        }
        Ok(Some(Self {
            decoder: AudioDecoder::new(&track)?,
            packets: packets.into_iter(),
        }))
    }

    pub fn sample_rate(&self) -> u32 {
        self.decoder.sample_rate()
    }

    pub fn channels(&self) -> u16 {
        self.decoder.channels()
    }

    /// Следующая порция чередующихся сэмплов; `Ok(None)` — конец.
    pub fn next_chunk(&mut self) -> Result<Option<Vec<f32>>> {
        let mut out = Vec::new();
        while out.is_empty() {
            let Some(packet) = self.packets.next() else {
                return Ok(None);
            };
            self.decoder.decode_packet(&packet, &mut out)?;
        }
        Ok(Some(out))
    }
}
