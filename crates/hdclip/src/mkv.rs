//! Matroska: дорожки видео (`V_AV1`) и звука (`A_FLAC`) HD-ролика.
//!
//! Читатели независимы: каждый открывает файл сам и пропускает чужие дорожки, поэтому кадры
//! и звук можно тянуть из разных потоков. Время блоков не используется — ролик играется по
//! порядку пакетов и частоте кадров, которую задаёт вызывающий.
use crate::Error;
use matroska_demuxer::{Frame, MatroskaFile, TrackEntry, TrackType};
use std::fs::File;
use std::io::{BufReader, Cursor};
use std::path::{Path, PathBuf};

type Mkv = MatroskaFile<BufReader<File>>;

/// Имя тега с точной частотой кадров, строка вида `600/61`.
pub const FRAME_RATE_TAG: &str = "KDR_FRAME_RATE";

/// Что записано в файле о видео и звуке.
#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub width: u32,
    pub height: u32,
    /// Точная частота кадров `(числитель, знаменатель)` из тега видеодорожки [`FRAME_RATE_TAG`]; метки времени Matroska (миллисекунды) и `DefaultDuration` (наносекунды) дробные частоты вроде 600/61 не выражают.
    pub frame_rate: Option<(u32, u32)>,
    /// Длительность кадра по `DefaultDuration` дорожки, наносекунды (с округлением).
    pub frame_ns: Option<u64>,
    /// Длительность по заголовку сегмента, секунды.
    pub duration_secs: Option<f64>,
    pub audio: Option<AudioInfo>,
}

/// Формат звуковой дорожки.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioInfo {
    pub rate: u32,
    pub channels: u16,
}

fn open_mkv(path: &Path) -> Result<Mkv, Error> {
    Ok(MatroskaFile::open(BufReader::with_capacity(
        1 << 16,
        File::open(path)?,
    ))?)
}

fn video_track(mkv: &Mkv) -> Result<&TrackEntry, Error> {
    let track = mkv
        .tracks()
        .iter()
        .find(|t| t.track_type() == TrackType::Video)
        .ok_or_else(|| Error::Unsupported("нет видеодорожки".into()))?;
    if track.codec_id() != "V_AV1" {
        return Err(Error::Unsupported(format!(
            "видео {}, нужно V_AV1",
            track.codec_id()
        )));
    }
    Ok(track)
}

fn audio_track(mkv: &Mkv) -> Option<&TrackEntry> {
    mkv.tracks()
        .iter()
        .find(|t| t.track_type() == TrackType::Audio)
}

/// Тег [`FRAME_RATE_TAG`] в любом блоке тегов файла: `600/61` → `(600, 61)`; целое без дроби — знаменатель 1.
fn frame_rate_tag(mkv: &Mkv) -> Option<(u32, u32)> {
    let value = mkv
        .tags()?
        .iter()
        .flat_map(|tag| tag.simple_tags())
        .find(|simple| simple.name().eq_ignore_ascii_case(FRAME_RATE_TAG))?
        .string()?
        .trim();
    let (num, den) = value.split_once('/').unwrap_or((value, "1"));
    let (num, den) = (
        num.trim().parse::<u32>().ok()?,
        den.trim().parse::<u32>().ok()?,
    );
    (num > 0 && den > 0).then_some((num, den))
}

/// Разобрать заголовок файла: размер кадра, частота, звук. Пакеты не читаются.
pub fn probe(path: &Path) -> Result<Info, Error> {
    let mkv = open_mkv(path)?;
    let track = video_track(&mkv)?;
    let video = track
        .video()
        .ok_or_else(|| Error::Mkv("у видеодорожки нет размеров".into()))?;
    let scale = mkv.info().timestamp_scale().get() as f64;
    Ok(Info {
        width: u32::try_from(video.pixel_width().get()).unwrap_or(0),
        height: u32::try_from(video.pixel_height().get()).unwrap_or(0),
        frame_rate: frame_rate_tag(&mkv),
        frame_ns: track.default_duration().map(std::num::NonZeroU64::get),
        duration_secs: mkv.info().duration().map(|d| d * scale / 1e9),
        audio: audio_track(&mkv).and_then(|t| {
            let a = t.audio()?;
            Some(AudioInfo {
                rate: a.sampling_frequency() as u32,
                channels: u16::try_from(a.channels().get()).ok()?,
            })
        }),
    })
}

/// Пакеты видеодорожки по порядку.
pub struct VideoReader {
    path: PathBuf,
    mkv: Mkv,
    track: u64,
    config: Vec<u8>,
    frame: Frame,
}

impl VideoReader {
    pub fn open(path: &Path) -> Result<Self, Error> {
        let mkv = open_mkv(path)?;
        let track = video_track(&mkv)?;
        let number = track.track_number().get();
        // `av1C`: 4 байта заголовка, дальше OBU последовательности.
        let config = track
            .codec_private()
            .filter(|p| p.len() > 4)
            .map_or_else(Vec::new, |p| p[4..].to_vec());
        Ok(Self {
            path: path.to_path_buf(),
            mkv,
            track: number,
            config,
            frame: Frame::default(),
        })
    }

    /// OBU последовательности из `av1C` (для первой подачи декодеру; может быть пустым).
    #[must_use]
    pub fn config_obus(&self) -> &[u8] {
        &self.config
    }

    /// Следующий пакет; `None` — конец файла.
    pub fn next_packet(&mut self) -> Result<Option<&[u8]>, Error> {
        loop {
            if !self.mkv.next_frame(&mut self.frame)? {
                return Ok(None);
            }
            if self.frame.track == self.track {
                return Ok(Some(&self.frame.data));
            }
        }
    }

    /// Начать сначала.
    pub fn rewind(&mut self) -> Result<(), Error> {
        self.mkv = open_mkv(&self.path)?;
        Ok(())
    }
}

/// Звук ролика: пакеты FLAC → отсчёты `f32`, чередуясь по каналам.
pub struct AudioReader {
    path: PathBuf,
    mkv: Mkv,
    track: u64,
    format: AudioInfo,
    bits: u32,
    frame: Frame,
    buffer: Vec<i32>,
}

impl AudioReader {
    /// `Ok(None)` — в файле нет звука.
    pub fn open(path: &Path) -> Result<Option<Self>, Error> {
        let mkv = open_mkv(path)?;
        let Some(track) = audio_track(&mkv) else {
            return Ok(None);
        };
        if track.codec_id() != "A_FLAC" {
            return Err(Error::Unsupported(format!(
                "звук {}, нужен A_FLAC",
                track.codec_id()
            )));
        }
        let private = track
            .codec_private()
            .ok_or_else(|| Error::Flac("нет заголовка дорожки".into()))?;
        let reader = claxon::FlacReader::new(Cursor::new(private))
            .map_err(|e| Error::Flac(e.to_string()))?;
        let info = reader.streaminfo();
        Ok(Some(Self {
            path: path.to_path_buf(),
            track: track.track_number().get(),
            format: AudioInfo {
                rate: info.sample_rate,
                channels: u16::try_from(info.channels).unwrap_or(2),
            },
            bits: info.bits_per_sample,
            mkv,
            frame: Frame::default(),
            buffer: Vec::new(),
        }))
    }

    #[must_use]
    pub fn format(&self) -> AudioInfo {
        self.format
    }

    /// Следующий кусок звука; `Ok(None)` — конец.
    pub fn next_chunk(&mut self) -> Result<Option<Vec<f32>>, Error> {
        loop {
            if !self.mkv.next_frame(&mut self.frame)? {
                return Ok(None);
            }
            if self.frame.track != self.track {
                continue;
            }
            let mut reader = claxon::frame::FrameReader::new(Cursor::new(&self.frame.data[..]));
            let block = reader
                .read_next_or_eof(std::mem::take(&mut self.buffer))
                .map_err(|e| Error::Flac(e.to_string()))?;
            let Some(block) = block else { continue };
            let (channels, frames) = (block.channels(), block.duration());
            let norm = 1.0 / (1u64 << (self.bits - 1)) as f32;
            let mut out = Vec::with_capacity((channels * frames) as usize);
            for i in 0..frames {
                for ch in 0..channels {
                    out.push(block.sample(ch, i) as f32 * norm);
                }
            }
            self.buffer = block.into_buffer();
            return Ok(Some(out));
        }
    }

    /// Начать сначала.
    pub fn rewind(&mut self) -> Result<(), Error> {
        self.mkv = open_mkv(&self.path)?;
        Ok(())
    }
}
