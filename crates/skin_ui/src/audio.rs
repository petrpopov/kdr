//! One-shot WAV playback seam. `SoundPlayer` is the toolkit contract; `CpalSoundPlayer`
//! is the default impl (cpal output + symphonia WAV decode). Fire-and-forget UI sounds.
use std::path::{Path, PathBuf};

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
    let file = open_wav(path)?;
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

/// Open a WAV honouring Windows' case-insensitive filenames. The shipped profile.lsf spells
/// `sounds/autorun.wav` while the disk carries `sounds/Autorun.wav` {ДАН}; on POSIX the exact
/// open fails and the intro music would silently disappear, so a missed exact open falls back
/// to a case-insensitive match among the directory's entries.
fn open_wav(path: &Path) -> Option<std::fs::File> {
    if let Ok(f) = std::fs::File::open(path) {
        return Some(f);
    }
    let name = path.file_name()?.to_str()?;
    let dir = path.parent()?;
    case_insensitive_sibling(dir, name).and_then(|p| std::fs::File::open(p).ok())
}

/// Find `name` inside `dir` comparing lowercased — the portable stand-in for the Windows
/// filesystem's own case-insensitivity. Reads the listing, so it behaves identically on
/// case-sensitive and case-insensitive hosts.
fn case_insensitive_sibling(dir: &Path, name: &str) -> Option<PathBuf> {
    let want = name.to_lowercase();
    std::fs::read_dir(dir).ok()?.find_map(|entry| {
        let entry = entry.ok()?;
        let got = entry.file_name().into_string().ok()?;
        (got.to_lowercase() == want).then(|| entry.path())
    })
}

use std::sync::{Arc, Mutex};

/// cpal-backed one-shot player with two displacement policies:
/// - [`CpalSoundPlayer::new`] MIXES concurrent voices (overlapping UI sounds);
/// - [`CpalSoundPlayer::new_single_voice`] is the original launcher's `PlaySoundA`: exactly
///   one voice — starting any sound STOPS the current one, so the intro melody is cut by the
///   first hover/click. {ВЫВ по семантике Win32; SND_*-флаги в бинаре не сняты}
pub struct CpalSoundPlayer {
    mixer: Arc<Mutex<Mixer>>,
    _stream: cpal::Stream,
    rate: u32,
    ch: u16,
}

struct Voice {
    samples: Vec<f32>,
    pos: usize,
    hover: bool,
}

/// Lock-guarded voice set plus its displacement policy. Pure logic, unit-tested without an
/// audio device: `start` decides who gets evicted, `next_sample` mixes one output sample and
/// retires finished voices.
struct Mixer {
    voices: Vec<Voice>,
    /// PlaySoundA mode: a single voice — a new sound stops whatever is playing.
    single_voice: bool,
}

impl Mixer {
    fn new(single_voice: bool) -> Self {
        Self {
            voices: Vec::new(),
            single_voice,
        }
    }
    fn start(&mut self, samples: Vec<f32>, hover: bool) {
        if self.single_voice {
            self.voices.clear();
        } else if hover {
            self.voices.retain(|v| !v.hover);
        }
        self.voices.push(Voice {
            samples,
            pos: 0,
            hover,
        });
    }
    fn next_sample(&mut self) -> f32 {
        let mut out = 0.0;
        for v in &mut self.voices {
            if v.pos < v.samples.len() {
                out += v.samples[v.pos];
                v.pos += 1;
            }
        }
        self.voices.retain(|v| v.pos < v.samples.len());
        out
    }
}

impl CpalSoundPlayer {
    pub fn new() -> Option<Self> {
        Self::with_mixer(Mixer::new(false))
    }
    /// Single-voice player ≙ Win32 `PlaySoundA`: a new call stops the current sound.
    pub fn new_single_voice() -> Option<Self> {
        Self::with_mixer(Mixer::new(true))
    }
    fn with_mixer(mixer: Mixer) -> Option<Self> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let device = cpal::default_host().default_output_device()?;
        let cfg = device.default_output_config().ok()?;
        let rate = cfg.sample_rate().0;
        let ch = cfg.channels();
        let mixer = Arc::new(Mutex::new(mixer));
        let m2 = mixer.clone();
        let stream = device
            .build_output_stream(
                &cfg.config(),
                move |data: &mut [f32], _| {
                    let mut m = m2.lock().expect("mutex poisoned: a holder panicked");
                    for s in data.iter_mut() {
                        *s = m.next_sample();
                    }
                },
                |e| eprintln!("cpal: {e}"),
                None,
            )
            .ok()?;
        stream.play().ok()?;
        Some(Self {
            mixer,
            _stream: stream,
            rate,
            ch,
        })
    }
    fn enqueue(&self, path: &Path, hover: bool) {
        if let Some((mut s, r, c)) = decode_wav(path) {
            s = resample_to(&s, r, c, self.rate, self.ch);
            self.mixer
                .lock()
                .expect("mutex poisoned: a holder panicked")
                .start(s, hover);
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
        let Some(game) = kdr_test_paths::game_dir() else {
            return;
        };
        let p = game.join("Launcher/sounds/pressed.wav");
        if !p.exists() {
            return;
        }
        let (s, rate, ch) = decode_wav(&p).expect("decode");
        assert!(!s.is_empty() && rate > 0 && ch >= 1);
    }
    #[test]
    #[ignore]
    fn opens_device() {
        let _ = CpalSoundPlayer::new();
    }

    mod single_voice {
        use super::super::Mixer;
        /// PlaySoundA semantics: the ONE sound call the original launcher has — starting any
        /// new sound stops the current one, so the intro melody is cut by the first hover/click.
        /// {ВЫВ по семантике Win32; SND_*-флаги в бинаре не сняты}
        #[test]
        fn new_sound_stops_previous() {
            let mut m = Mixer::new(true);
            m.start(vec![1.0, 2.0, 3.0, 4.0], false); // intro melody
            assert_eq!(m.next_sample(), 1.0);
            m.start(vec![9.0, 9.0], true); // first hover/click
            assert_eq!(m.next_sample(), 9.0, "intro must be displaced, not summed");
            assert_eq!(m.next_sample(), 9.0);
            assert_eq!(m.next_sample(), 0.0);
        }
        #[test]
        fn goes_silent_when_done() {
            let mut m = Mixer::new(true);
            m.start(vec![5.0], false);
            assert_eq!(m.next_sample(), 5.0);
            assert_eq!(m.next_sample(), 0.0);
            assert_eq!(m.next_sample(), 0.0);
        }
    }

    mod mixing {
        use super::super::Mixer;
        /// The default player still MIXES overlapping oneshots (its consumers — the port's
        /// menus — overlap hover and click sounds; single-voice is launcher-only).
        #[test]
        fn sums_concurrent_oneshots() {
            let mut m = Mixer::new(false);
            m.start(vec![1.0], false);
            m.start(vec![1.0], false);
            assert_eq!(m.next_sample(), 2.0);
            assert_eq!(m.next_sample(), 0.0);
        }
        #[test]
        fn hover_replaces_only_hover() {
            let mut m = Mixer::new(false);
            m.start(vec![1.0, 1.0, 1.0], false); // oneshot keeps playing
            m.start(vec![2.0, 2.0], true); // first hover
            m.start(vec![3.0, 3.0], true); // second hover replaces it
            assert_eq!(m.next_sample(), 4.0, "oneshot 1.0 + latest hover 3.0");
            assert_eq!(m.next_sample(), 4.0);
            assert_eq!(m.next_sample(), 1.0, "oneshot outlives the hover");
            assert_eq!(m.next_sample(), 0.0);
        }
    }

    mod case_fallback {
        use super::super::*;

        /// Minimal PCM WAV (RIFF/fmt/data), so the tests run on any host without game data.
        fn tiny_wav(samples: &[i16]) -> Vec<u8> {
            let mut b = Vec::new();
            b.extend_from_slice(b"RIFF");
            b.extend_from_slice(&((36 + samples.len() * 2) as u32).to_le_bytes());
            b.extend_from_slice(b"WAVE");
            b.extend_from_slice(b"fmt ");
            b.extend_from_slice(&16u32.to_le_bytes());
            b.extend_from_slice(&1u16.to_le_bytes()); // PCM
            b.extend_from_slice(&1u16.to_le_bytes()); // mono
            b.extend_from_slice(&8000u32.to_le_bytes()); // rate
            b.extend_from_slice(&16000u32.to_le_bytes()); // byte rate
            b.extend_from_slice(&2u16.to_le_bytes()); // block align
            b.extend_from_slice(&16u16.to_le_bytes()); // bits
            b.extend_from_slice(b"data");
            b.extend_from_slice(&((samples.len() * 2) as u32).to_le_bytes());
            for s in samples {
                b.extend_from_slice(&s.to_le_bytes());
            }
            b
        }

        /// Shipped data: profile.lsf says `sounds/autorun.wav`, the disk has `sounds/Autorun.wav`
        /// {ДАН}. Windows opens it case-insensitively; on POSIX the directory match must find it.
        #[test]
        fn finds_case_mismatched_sibling_in_listing() {
            let dir = std::env::temp_dir().join(format!("kdr_wav_case_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("Autorun.wav"), tiny_wav(&[0])).unwrap();
            assert_eq!(
                case_insensitive_sibling(&dir, "autorun.wav"),
                Some(dir.join("Autorun.wav"))
            );
            assert_eq!(case_insensitive_sibling(&dir, "missing.wav"), None);
            let _ = std::fs::remove_dir_all(&dir);
        }

        /// End-to-end decode through a case-mismatched path: green everywhere, load-bearing
        /// on case-SENSITIVE filesystems (Linux) where the exact open fails without the
        /// fallback and the intro music silently disappears.
        #[test]
        fn decodes_case_mismatched_wav() {
            let dir = std::env::temp_dir().join(format!("kdr_wav_dec_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("sounds")).unwrap();
            std::fs::write(
                dir.join("sounds/Autorun.wav"),
                tiny_wav(&[0, 1000, -1000, 0]),
            )
            .unwrap();
            let (s, rate, ch) =
                decode_wav(&dir.join("sounds/autorun.wav")).expect("case-insensitive open");
            assert!(!s.is_empty() && rate == 8000 && ch == 1);
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn missing_wav_stays_none() {
            let dir = std::env::temp_dir().join(format!("kdr_wav_none_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("other.wav"), tiny_wav(&[0])).unwrap();
            assert!(decode_wav(&dir.join("autorun.wav")).is_none());
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
