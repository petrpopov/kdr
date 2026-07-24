//! Decode an Annex-B H.264 elementary stream to RGBA frames, exposed as `skin_ui::scene::FrameSource`.
//! Incremental: NAL units (split with `openh264::nal_units`) are fed one at a time; each pull
//! decodes until the next complete picture and converts YUV→RGBA. Playback advances by a fixed
//! frame period read from the transcode's `<clip>.fps` sidecar (raw Annex-B has no container
//! timing; the game's clips range 10..30 fps — default 15 when the sidecar is absent).
use openh264::formats::YUVSource;
use skin_ui::scene::FrameSource;
use std::path::Path;
use std::time::Duration;

const DEFAULT_FPS: u32 = 15;

pub struct Openh264Source {
    decoder: openh264::decoder::Decoder,
    data: Vec<u8>,
    units: Vec<(usize, usize)>, // NAL unit byte ranges within `data` (incl. start codes)
    next_unit: usize,
    rgba: Vec<u8>,
    dims: (u32, u32),
    acc: Duration,               // time accumulator
    pub(crate) period: Duration, // 1/fps
    done: bool,
    have_frame: bool,
    loop_playback: bool,
}

impl Openh264Source {
    pub fn open(path: &Path) -> Option<Self> {
        let data = std::fs::read(path).ok()?;
        let units: Vec<(usize, usize)> = {
            let base = data.as_ptr() as usize;
            openh264::nal_units(&data)
                .map(|nal| {
                    let start = nal.as_ptr() as usize - base;
                    (start, start + nal.len())
                })
                .collect()
        };
        if units.is_empty() {
            return None;
        }
        let fps: u32 = std::fs::read_to_string(path.with_extension("fps"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(DEFAULT_FPS)
            .max(1);
        let decoder = openh264::decoder::Decoder::new().ok()?;
        Some(Self {
            decoder,
            data,
            units,
            next_unit: 0,
            rgba: Vec::new(),
            dims: (0, 0),
            acc: Duration::ZERO,
            period: Duration::from_micros(1_000_000 / fps as u64),
            done: false,
            have_frame: false,
            loop_playback: false,
        })
    }

    /// Builder: restart from the first NAL when the stream drains (menu decorations).
    pub fn looping(mut self, on: bool) -> Self {
        self.loop_playback = on;
        self
    }

    /// Decode NAL units until one produces a frame; fill `self.rgba`/`self.dims`.
    fn decode_next(&mut self) -> bool {
        // At most one wrap-around per call, so an undecodable stream can't spin forever.
        for _ in 0..2 {
            while self.next_unit < self.units.len() {
                let (s, e) = self.units[self.next_unit];
                self.next_unit += 1;
                if let Ok(Some(yuv)) = self.decoder.decode(&self.data[s..e]) {
                    let (w, h) = yuv.dimensions();
                    self.dims = (w as u32, h as u32);
                    self.rgba.resize(w * h * 4, 0);
                    yuv.write_rgba8(&mut self.rgba);
                    self.have_frame = true;
                    return true;
                }
            }
            if self.loop_playback {
                // Clips start with SPS/PPS + IDR, so the decoder re-syncs from the top.
                self.next_unit = 0;
            } else {
                break;
            }
        }
        self.done = true;
        false
    }
}

impl FrameSource for Openh264Source {
    fn next_rgba(&mut self, dt: Duration) -> Option<(&[u8], u32, u32)> {
        if self.done {
            return None;
        }
        self.acc += dt;
        // Decode the very first frame immediately; afterwards, one frame per `period`.
        if !self.have_frame || self.acc >= self.period {
            if self.acc >= self.period {
                self.acc -= self.period;
            }
            if !self.decode_next() {
                return None;
            }
            return Some((&self.rgba, self.dims.0, self.dims.1));
        }
        None
    }
    fn finished(&self) -> bool {
        self.done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skin_ui::scene::FrameSource;
    use std::time::Duration;
    const CLIP: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster/Video/intro.h264";
    #[test]
    fn decodes_frames_with_stable_dimensions() {
        if !std::path::Path::new(CLIP).exists() {
            return; // env-gated: skip without the transcoded asset
        }
        let mut s = Openh264Source::open(std::path::Path::new(CLIP)).expect("open");
        let mut got = 0;
        let (mut w0, mut h0) = (0, 0);
        // pull ~20 frames at 15fps
        for _ in 0..40 {
            if let Some((buf, w, h)) = s.next_rgba(Duration::from_millis(66)) {
                assert_eq!(buf.len(), (w * h * 4) as usize);
                if got == 0 {
                    (w0, h0) = (w, h);
                } else {
                    assert_eq!((w, h), (w0, h0));
                }
                got += 1;
            }
            if s.finished() {
                break;
            }
        }
        assert!(got > 0, "decoded no frames");
    }
    #[test]
    fn reads_fps_sidecar() {
        if !std::path::Path::new(CLIP).exists() {
            return;
        }
        // intro is 30fps → period ~33ms, not the 15fps default.
        let s = Openh264Source::open(std::path::Path::new(CLIP)).expect("open");
        assert_eq!(s.period, Duration::from_micros(1_000_000 / 30));
    }
    #[test]
    fn looping_source_never_finishes() {
        if !std::path::Path::new(CLIP).exists() {
            return;
        }
        let mut s = Openh264Source::open(std::path::Path::new(CLIP))
            .expect("open")
            .looping(true);
        // Drain more pulls than the clip has frames; a looping source must keep yielding.
        let mut got = 0;
        for _ in 0..500 {
            if s.next_rgba(Duration::from_millis(40)).is_some() {
                got += 1;
            }
            assert!(!s.finished());
        }
        assert!(got > 300, "looping source stalled (got {got})");
    }
}
