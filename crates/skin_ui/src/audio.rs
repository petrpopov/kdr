//! One-shot WAV playback seam. `SoundPlayer` is the toolkit contract; `CpalSoundPlayer`
//! is the default impl (cpal output + symphonia WAV decode). Fire-and-forget UI sounds.
use std::path::Path;

pub trait SoundPlayer {
    /// Play a sound once (button click / intro). Non-blocking.
    fn play_oneshot(&self, path: &Path);
    /// Play the hover sound, stopping any previous hover voice. Default: same as oneshot.
    fn play_hover(&self, path: &Path) {
        self.play_oneshot(path);
    }
}

/// A no-op player for headless tests / when audio is disabled.
pub struct SilentPlayer;
impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _p: &Path) {}
}

/// Decode a WAV file to interleaved f32 samples + sample rate. Used by CpalSoundPlayer and tests.
pub fn decode_wav(path: &Path) -> Option<(Vec<f32>, u32, u16)> {
    use symphonia::core::codecs::DecoderOptions;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;
    let file = std::fs::File::open(path).ok()?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("wav");
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .ok()?;
    let mut format = probed.format;
    let track = format.default_track()?.clone();
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .ok()?;
    let rate = track.codec_params.sample_rate?;
    let ch = track
        .codec_params
        .channels
        .map(|c| c.count() as u16)
        .unwrap_or(1);
    let mut out = Vec::new();
    while let Ok(packet) = format.next_packet() {
        if let Ok(buf) = decoder.decode(&packet) {
            let mut sb = symphonia::core::audio::SampleBuffer::<f32>::new(
                buf.capacity() as u64,
                *buf.spec(),
            );
            sb.copy_interleaved_ref(buf);
            out.extend_from_slice(sb.samples());
        }
    }
    Some((out, rate, ch))
}

use std::sync::{Arc, Mutex};

/// cpal-backed one-shot player. Mixes queued voices into the default output device.
pub struct CpalSoundPlayer {
    voices: Arc<Mutex<Vec<Voice>>>,
    _stream: cpal::Stream,
    rate: u32,
    ch: u16,
}
struct Voice {
    samples: Arc<Vec<f32>>,
    pos: usize,
    hover: bool,
}

impl CpalSoundPlayer {
    pub fn new() -> Option<Self> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let device = cpal::default_host().default_output_device()?;
        let cfg = device.default_output_config().ok()?;
        let rate = cfg.sample_rate().0;
        let ch = cfg.channels();
        let voices: Arc<Mutex<Vec<Voice>>> = Arc::new(Mutex::new(Vec::new()));
        let v2 = voices.clone();
        let stream = device
            .build_output_stream(
                &cfg.config(),
                move |data: &mut [f32], _| {
                    for s in data.iter_mut() {
                        *s = 0.0;
                    }
                    let mut vs = v2.lock().unwrap();
                    for v in vs.iter_mut() {
                        for s in data.iter_mut() {
                            if v.pos < v.samples.len() {
                                *s += v.samples[v.pos];
                                v.pos += 1;
                            }
                        }
                    }
                    vs.retain(|v| v.pos < v.samples.len());
                },
                |e| eprintln!("cpal: {e}"),
                None,
            )
            .ok()?;
        stream.play().ok()?;
        Some(Self {
            voices,
            _stream: stream,
            rate,
            ch,
        })
    }
    fn enqueue(&self, path: &Path, hover: bool) {
        if let Some((mut s, r, c)) = decode_wav(path) {
            s = resample_to(&s, r, c, self.rate, self.ch);
            let mut vs = self.voices.lock().unwrap();
            if hover {
                vs.retain(|v| !v.hover);
            }
            vs.push(Voice {
                samples: Arc::new(s),
                pos: 0,
                hover,
            });
        }
    }
}
impl SoundPlayer for CpalSoundPlayer {
    fn play_oneshot(&self, p: &Path) {
        self.enqueue(p, false);
    }
    fn play_hover(&self, p: &Path) {
        self.enqueue(p, true);
    }
}

/// Nearest-neighbour resample + channel adapt (UI beeps: quality is not critical).
fn resample_to(src: &[f32], sr: u32, sc: u16, dr: u32, dc: u16) -> Vec<f32> {
    let frames = src.len() / sc.max(1) as usize;
    let out_frames = (frames as u64 * dr as u64 / sr.max(1) as u64) as usize;
    let mut out = Vec::with_capacity(out_frames * dc as usize);
    for f in 0..out_frames {
        let sf = (f as u64 * sr as u64 / dr as u64) as usize;
        for c in 0..dc {
            let sc_idx = (c as usize).min(sc as usize - 1);
            out.push(src.get(sf * sc as usize + sc_idx).copied().unwrap_or(0.0));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn silent_is_noop() {
        SilentPlayer.play_oneshot(Path::new("/nope"));
    }
    #[test]
    fn decodes_real_wav() {
        let p = Path::new("/Volumes/T7/Games/ParadiseCrackedRemaster/Launcher/sounds/pressed.wav");
        if !p.exists() {
            return;
        }
        let (s, rate, ch) = decode_wav(p).expect("decode");
        assert!(!s.is_empty() && rate > 0 && ch >= 1);
    }
    #[test]
    #[ignore]
    fn opens_device() {
        let _ = CpalSoundPlayer::new();
    }
}
