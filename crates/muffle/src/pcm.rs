//! PCM primitives: format, the pull `PcmSource` contract, in-memory and
//! streaming sources, and the offline `Resampler` (rate + channel normalize).
//! The audio callback only ever consumes DEVICE-RATE STEREO sources; all
//! resampling happens off the callback (at load for SFX, on the streaming
//! thread for themes).

use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioFormat {
    pub rate: u32,
    pub channels: u16,
}

/// Источник отсчётов `f32` (чередуются по каналам), который вызывающий декодирует сам: звук HD-ролика. Потоком управляет [`crate::api::Sound::play_pcm_once`]; источник уходит в поток-подкачку целиком.
pub trait SampleStream: Send {
    /// Формат отсчётов; известен не позже первого успешного [`Self::next_chunk`].
    fn format(&self) -> Option<AudioFormat>;
    /// Следующий кусок; `Ok(None)` — конец.
    fn next_chunk(&mut self) -> Result<Option<Vec<f32>>, String>;
}

/// Fully-decoded interleaved PCM.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedPcm {
    pub format: AudioFormat,
    pub samples: Vec<f32>,
}

/// Pull source of interleaved f32 samples.
/// `read` may return less than requested; `0` with `ended() == false` means
/// underrun (caller emits silence and retries later); `ended() == true` means
/// no more data will ever come. `rewind` restarts (false if unsupported).
pub trait PcmSource: Send {
    fn format(&self) -> AudioFormat;
    fn read(&mut self, out: &mut [f32]) -> usize;
    fn ended(&self) -> bool;
    fn rewind(&mut self) -> bool;
}

/// Shared fully-decoded buffer (SFX cache entries). Always device-rate stereo
/// by the time it reaches a voice (see `Resampler`).
pub struct MemorySource {
    data: Arc<DecodedPcm>,
    pos: usize,
}

impl MemorySource {
    pub fn new(data: Arc<DecodedPcm>) -> Self {
        MemorySource { data, pos: 0 }
    }
}

impl PcmSource for MemorySource {
    fn format(&self) -> AudioFormat {
        self.data.format
    }
    fn read(&mut self, out: &mut [f32]) -> usize {
        let left = self.data.samples.len() - self.pos;
        let n = left.min(out.len());
        out[..n].copy_from_slice(&self.data.samples[self.pos..self.pos + n]);
        self.pos += n;
        n
    }
    fn ended(&self) -> bool {
        self.pos >= self.data.samples.len()
    }
    fn rewind(&mut self) -> bool {
        self.pos = 0;
        true
    }
}

/// Receiving end of a streaming decode thread (themes). Chunks are already
/// device-rate stereo. `try_recv` in the callback is bounded and uncontended.
pub struct ChunkSource {
    format: AudioFormat,
    rx: Receiver<Vec<f32>>,
    cur: Vec<f32>,
    pos: usize,
    disconnected: bool,
}

impl ChunkSource {
    pub fn new(format: AudioFormat, rx: Receiver<Vec<f32>>) -> Self {
        ChunkSource {
            format,
            rx,
            cur: Vec::new(),
            pos: 0,
            disconnected: false,
        }
    }
}

impl PcmSource for ChunkSource {
    fn format(&self) -> AudioFormat {
        self.format
    }
    fn read(&mut self, out: &mut [f32]) -> usize {
        let mut written = 0;
        while written < out.len() {
            if self.pos < self.cur.len() {
                let n = (self.cur.len() - self.pos).min(out.len() - written);
                out[written..written + n].copy_from_slice(&self.cur[self.pos..self.pos + n]);
                self.pos += n;
                written += n;
            } else {
                match self.rx.try_recv() {
                    Ok(chunk) => {
                        self.cur = chunk;
                        self.pos = 0;
                    }
                    Err(TryRecvError::Empty) => break, // underrun
                    Err(TryRecvError::Disconnected) => {
                        self.disconnected = true;
                        break;
                    }
                }
            }
        }
        written
    }
    fn ended(&self) -> bool {
        self.disconnected && self.pos >= self.cur.len()
    }
    fn rewind(&mut self) -> bool {
        false // the streaming thread handles looping by re-decoding
    }
}

/// Offline linear resampler + channel normalizer (any rate/ch -> dst-rate stereo).
/// Feed arbitrary interleaved slices via `process`; call `finish` at EOF.
/// Identity (same rate, stereo in) is an exact passthrough.
pub struct Resampler {
    src: AudioFormat,
    dst_rate: u32,
    step: f64,
    frac: f64,
    prev: Option<[f32; 2]>,
}

impl Resampler {
    pub fn new(src: AudioFormat, dst_rate: u32) -> Self {
        Resampler {
            src,
            dst_rate,
            step: src.rate as f64 / dst_rate as f64,
            frac: 0.0,
            prev: None,
        }
    }

    fn adapt(&self, input: &[f32]) -> Vec<[f32; 2]> {
        let ch = self.src.channels.max(1) as usize;
        input
            .chunks_exact(ch)
            .map(|f| if ch == 1 { [f[0], f[0]] } else { [f[0], f[1]] })
            .collect()
    }

    /// Consume an interleaved src-format slice, produce dst-rate stereo samples.
    pub fn process(&mut self, input: &[f32]) -> Vec<f32> {
        let mut frames = self.adapt(input);
        if let Some(p) = self.prev.take() {
            frames.insert(0, p);
        }
        if frames.len() < 2 {
            self.prev = frames.pop();
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut pos = self.frac;
        while pos + 1.0 < frames.len() as f64 {
            let i = pos as usize;
            let t = (pos - i as f64) as f32;
            let a = frames[i];
            let b = frames[i + 1];
            out.push(a[0] + (b[0] - a[0]) * t);
            out.push(a[1] + (b[1] - a[1]) * t);
            pos += self.step;
        }
        let last = frames.len() - 1;
        self.prev = Some(frames[last]);
        self.frac = pos - last as f64;
        out
    }

    /// Flush the held tail frame at end of stream.
    pub fn finish(&mut self) -> Vec<f32> {
        match self.prev.take() {
            Some(p) if self.frac < 1.0 => vec![p[0], p[1]],
            _ => Vec::new(),
        }
    }

    pub fn dst_format(&self) -> AudioFormat {
        AudioFormat {
            rate: self.dst_rate,
            channels: 2,
        }
    }
}

/// Convenience: normalize a whole decoded buffer to device-rate stereo.
pub fn normalize(pcm: &DecodedPcm, dst_rate: u32) -> DecodedPcm {
    if pcm.format.rate == dst_rate && pcm.format.channels == 2 {
        return pcm.clone();
    }
    let mut r = Resampler::new(pcm.format, dst_rate);
    let mut samples = r.process(&pcm.samples);
    samples.extend(r.finish());
    DecodedPcm {
        format: r.dst_format(),
        samples,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::sync_channel;

    fn fmt(rate: u32, channels: u16) -> AudioFormat {
        AudioFormat { rate, channels }
    }

    #[test]
    fn memory_source_read_ended_rewind() {
        let d = Arc::new(DecodedPcm {
            format: fmt(48000, 2),
            samples: vec![1.0, 2.0, 3.0, 4.0],
        });
        let mut s = MemorySource::new(d);
        let mut buf = [0.0f32; 3];
        assert_eq!(s.read(&mut buf), 3);
        assert!(!s.ended());
        assert_eq!(s.read(&mut buf), 1);
        assert!(s.ended());
        assert_eq!(s.read(&mut buf), 0);
        assert!(s.rewind());
        assert!(!s.ended());
        assert_eq!(s.read(&mut buf), 3);
    }

    #[test]
    fn chunk_source_underrun_vs_eof() {
        let (tx, rx) = sync_channel::<Vec<f32>>(4);
        let mut s = ChunkSource::new(fmt(48000, 2), rx);
        let mut buf = [0.0f32; 4];
        assert_eq!(s.read(&mut buf), 0); // underrun: empty but NOT ended
        assert!(!s.ended());
        tx.send(vec![1.0, 2.0]).unwrap();
        assert_eq!(s.read(&mut buf), 2);
        drop(tx);
        assert_eq!(s.read(&mut buf), 0);
        assert!(s.ended()); // disconnected + drained = true EOF
        assert!(!s.rewind());
    }

    #[test]
    fn resampler_identity_is_exact() {
        let src: Vec<f32> = (0..64).map(|i| i as f32).collect(); // 32 stereo frames
        let mut r = Resampler::new(fmt(48000, 2), 48000);
        let mut out = r.process(&src[..30]);
        out.extend(r.process(&src[30..]));
        out.extend(r.finish());
        assert_eq!(out, src);
    }

    #[test]
    fn resampler_mono_to_stereo_dup() {
        let mut r = Resampler::new(fmt(48000, 1), 48000);
        let mut out = r.process(&[0.25, 0.5]);
        out.extend(r.finish());
        assert_eq!(out, vec![0.25, 0.25, 0.5, 0.5]);
    }

    #[test]
    fn resampler_2x_upsample_inserts_midpoints() {
        let mut r = Resampler::new(fmt(24000, 1), 48000);
        let mut out = r.process(&[0.0, 1.0]);
        out.extend(r.finish());
        // positions 0.0, 0.5 between src frames 0..1, then the flushed tail
        assert_eq!(out, vec![0.0, 0.0, 0.5, 0.5, 1.0, 1.0]);
    }

    #[test]
    fn resampler_length_ratio_downsample() {
        let src: Vec<f32> = (0..1000).map(|i| (i as f32).sin()).collect();
        let mut r = Resampler::new(fmt(44100, 1), 22050);
        let mut out = r.process(&src);
        out.extend(r.finish());
        let frames = out.len() / 2;
        assert!((frames as i64 - 500).abs() <= 2, "got {frames} frames");
    }
}
