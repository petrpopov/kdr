//! symphonia wrapper. WAV (PCM) + OGG/Vorbis -> interleaved f32, mirroring the
//! original's pull decoders (RECON: WaveDecoder/OggDecoder, 0x3000-frame blocks).
//!
//! Плюс дорожка роликов `.bik` (Bink Audio, крейт `bink`): у оригинала её играет сам Bink мимо
//! `ISound`, порт заводит её тем же односеансным потоком, что и `.ogg` перекодировки.

use crate::pcm::{AudioFormat, DecodedPcm};
use std::io::Cursor;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

#[derive(Debug)]
pub enum DecodeError {
    Unsupported(String),
    Symphonia(SymError),
    Empty,
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodeError::Unsupported(s) => write!(f, "unsupported audio: {s}"),
            DecodeError::Symphonia(e) => write!(f, "decode error: {e}"),
            DecodeError::Empty => write!(f, "no audio frames decoded"),
        }
    }
}
impl std::error::Error for DecodeError {}
impl From<SymError> for DecodeError {
    fn from(e: SymError) -> Self {
        DecodeError::Symphonia(e)
    }
}

/// Incremental packet-by-packet decoder over an in-memory file.
pub struct PacketDecoder {
    inner: Inner,
}

enum Inner {
    Symphonia(SymphoniaDecoder),
    Bink(Box<bink::Audio>),
}

impl PacketDecoder {
    /// `ext` выбирает разборщик: `bik` — дорожка ролика Bink, остальное — symphonia.
    pub fn new(bytes: Vec<u8>, ext: Option<&str>) -> Result<Self, DecodeError> {
        if ext.is_some_and(|e| e.eq_ignore_ascii_case("bik")) {
            let reader = bink::Reader::from_bytes(bytes)
                .map_err(|e| DecodeError::Unsupported(e.to_string()))?;
            let audio = bink::Audio::new(reader)
                .map_err(|e| DecodeError::Unsupported(e.to_string()))?
                .ok_or(DecodeError::Empty)?;
            return Ok(Self {
                inner: Inner::Bink(Box::new(audio)),
            });
        }
        Ok(Self {
            inner: Inner::Symphonia(SymphoniaDecoder::new(bytes, ext)?),
        })
    }

    /// Source format (known after the first successful `next_chunk`, or from
    /// the codec params when present).
    pub fn format(&self) -> Option<AudioFormat> {
        match &self.inner {
            Inner::Symphonia(d) => d.format,
            Inner::Bink(a) => Some(AudioFormat {
                rate: a.sample_rate(),
                channels: a.channels(),
            }),
        }
    }

    /// Decode the next packet -> interleaved f32 chunk. `Ok(None)` = EOF.
    pub fn next_chunk(&mut self) -> Result<Option<Vec<f32>>, DecodeError> {
        match &mut self.inner {
            Inner::Symphonia(d) => d.next_chunk(),
            Inner::Bink(a) => a
                .next_chunk()
                .map_err(|e| DecodeError::Unsupported(e.to_string())),
        }
    }
}

/// [`PacketDecoder`] как источник отсчётов потока ([`crate::pcm::SampleStream`]).
pub struct PacketSource(pub PacketDecoder);

impl crate::pcm::SampleStream for PacketSource {
    fn format(&self) -> Option<AudioFormat> {
        self.0.format()
    }
    fn next_chunk(&mut self) -> Result<Option<Vec<f32>>, String> {
        self.0.next_chunk().map_err(|e| e.to_string())
    }
}

struct SymphoniaDecoder {
    reader: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    sbuf: Option<SampleBuffer<f32>>,
    format: Option<AudioFormat>,
}

impl SymphoniaDecoder {
    fn new(bytes: Vec<u8>, ext: Option<&str>) -> Result<Self, DecodeError> {
        let mss = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
        let mut hint = Hint::new();
        if let Some(e) = ext {
            hint.with_extension(e);
        }
        let probed = symphonia::default::get_probe().format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )?;
        let reader = probed.format;
        let track = reader
            .default_track()
            .ok_or_else(|| DecodeError::Unsupported("no default track".into()))?;
        let track_id = track.id;
        let decoder = symphonia::default::get_codecs()
            .make(&track.codec_params, &DecoderOptions::default())?;
        Ok(SymphoniaDecoder {
            reader,
            decoder,
            track_id,
            sbuf: None,
            format: None,
        })
    }

    fn next_chunk(&mut self) -> Result<Option<Vec<f32>>, DecodeError> {
        loop {
            let packet = match self.reader.next_packet() {
                Ok(p) => p,
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    return Ok(None)
                }
                Err(SymError::ResetRequired) => return Ok(None),
                Err(e) => return Err(e.into()),
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            let decoded = match self.decoder.decode(&packet) {
                Ok(d) => d,
                Err(SymError::DecodeError(_)) => continue, // skip corrupt packet
                Err(e) => return Err(e.into()),
            };
            let spec = *decoded.spec();
            self.format.get_or_insert(AudioFormat {
                rate: spec.rate,
                channels: spec.channels.count() as u16,
            });
            let sbuf = self
                .sbuf
                .get_or_insert_with(|| SampleBuffer::new(decoded.capacity() as u64, spec));
            sbuf.copy_interleaved_ref(decoded);
            return Ok(Some(sbuf.samples().to_vec()));
        }
    }
}

/// Decode a whole in-memory file (SFX path; themes stream via `PacketDecoder`).
pub fn decode_bytes(bytes: Vec<u8>, ext: Option<&str>) -> Result<DecodedPcm, DecodeError> {
    let mut pd = PacketDecoder::new(bytes, ext)?;
    let mut samples = Vec::new();
    while let Some(chunk) = pd.next_chunk()? {
        samples.extend_from_slice(&chunk);
    }
    let format = pd.format().ok_or(DecodeError::Empty)?;
    Ok(DecodedPcm { format, samples })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::wav_i16;

    #[test]
    fn decodes_synth_wav_i16_mono() {
        let wav = wav_i16(22050, 1, &[0, 16384, -16384, 32767, -32768]);
        let d = decode_bytes(wav, Some("wav")).unwrap();
        assert_eq!(
            d.format,
            AudioFormat {
                rate: 22050,
                channels: 1
            }
        );
        assert_eq!(d.samples.len(), 5);
        let expect = [0.0, 0.5, -0.5, 32767.0 / 32768.0, -1.0];
        for (got, want) in d.samples.iter().zip(expect) {
            assert!((got - want).abs() < 1e-6, "{got} vs {want}");
        }
    }

    #[test]
    fn decodes_synth_wav_stereo_interleaved() {
        let wav = wav_i16(44100, 2, &[100, -100, 200, -200]);
        let d = decode_bytes(wav, Some("wav")).unwrap();
        assert_eq!(
            d.format,
            AudioFormat {
                rate: 44100,
                channels: 2
            }
        );
        assert_eq!(d.samples.len(), 4);
        assert!(d.samples[0] > 0.0 && d.samples[1] < 0.0);
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(decode_bytes(vec![0u8; 64], Some("wav")).is_err());
    }

    /// Дорожка ролика `.bik` декодируется тем же входом, что `.ogg`: формат из заголовка
    /// дорожки, длина — как у ролика. Данные: моно-DCT ролик ВЗ `PoLmis/Binks/tr.bik`
    /// (22050 Гц, 441 600 сэмплов — столько же даёт эталонный декодер).
    #[test]
    fn decodes_bink_film_track() {
        let Some(base) = kdr_test_paths::stock_dir() else {
            return;
        };
        let path = base.join("PoLmis/Binks/tr.bik");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("skip: нет {}", path.display());
            return;
        };
        let d = decode_bytes(bytes, Some("bik")).unwrap();
        assert_eq!(
            d.format,
            AudioFormat {
                rate: 22050,
                channels: 1
            }
        );
        assert_eq!(d.samples.len(), 441_600);
    }

    /// Ролик без звука (петли меню) — ошибка «пусто», а не паника.
    #[test]
    fn silent_bink_is_empty() {
        let Some(base) = kdr_test_paths::game_dir() else {
            return;
        };
        let path = base.join("binks-kdr/sign.bik");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("skip: нет {}", path.display());
            return;
        };
        assert!(matches!(
            PacketDecoder::new(bytes, Some("bik")),
            Err(DecodeError::Empty)
        ));
    }
}
