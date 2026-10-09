//! A playing voice: source + the proven gain law
//! `ds_volume_curve(script.volume * api_vol * chain * fade) * distance_atten`
//! (the curve converts the whole control product once, as the original's
//! BufferCtrl did), pan, loop, lifecycle.
//! Sources are ALWAYS device-rate stereo by construction (see pcm::normalize).

use crate::math::{distance_atten, ds_volume_curve, pan_gains, pan_of, Listener, Vec3};
use crate::pcm::PcmSource;
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;

/// Short declick ramp applied on start/stop (behavioral; the original used
/// `Fader` ramps — exact window unknown, unobservable in data).
pub const DECLICK_SECONDS: f32 = 0.005;

/// Linear volume ramp toward a target.
pub struct Fader {
    gain: f32,
    target: f32,
    step: f32,
}

impl Fader {
    pub fn new_at(gain: f32) -> Self {
        Fader {
            gain,
            target: gain,
            step: 0.0,
        }
    }

    pub fn fade_to(&mut self, target: f32, seconds: f32, rate: u32) {
        self.target = target;
        let frames = (seconds * rate as f32).max(1.0);
        self.step = (target - self.gain) / frames;
        if self.step == 0.0 {
            self.gain = target;
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f32 {
        if self.step != 0.0 {
            self.gain += self.step;
            if (self.step > 0.0 && self.gain >= self.target)
                || (self.step < 0.0 && self.gain <= self.target)
            {
                self.gain = self.target;
                self.step = 0.0;
            }
        }
        self.gain
    }

    pub fn settled_at(&self, v: f32) -> bool {
        self.step == 0.0 && self.gain == v
    }

    /// True while a ramp is in flight (per-frame curve evaluation needed).
    pub fn is_ramping(&self) -> bool {
        self.step != 0.0
    }
}

/// 3D state of a spatial voice.
#[derive(Debug, Clone, Copy)]
pub struct Spatial {
    pub position: Vec3,
    pub velocity: Vec3,
    pub orientation: Vec3,
    /// distance min/max; (f32::MAX, f32::MAX) when the def has no `distance`
    /// (=> attenuation is always 1.0).
    pub min: f32,
    pub max: f32,
}

impl Spatial {
    pub fn at_origin(distance: Option<(f32, f32)>) -> Self {
        let (min, max) = distance.unwrap_or((f32::MAX, f32::MAX));
        Spatial {
            position: Vec3::ZERO,
            velocity: Vec3::ZERO,
            orientation: Vec3::ZERO,
            min,
            max,
        }
    }
}

pub struct Voice {
    pub id: u64,
    /// Owning emitter id, if any (targets of SetEmitter* commands).
    pub emitter: Option<u64>,
    source: Box<dyn PcmSource>,
    /// script.volume * the API volume arg (fixed at spawn).
    pub base_gain: f32,
    /// Runtime volume (Emitter::set_volume / ThemeSession::set_volume).
    pub volume: f32,
    looped: bool,
    pub spatial: Option<Spatial>,
    fader: Fader,
    stopping: bool,
    finished: bool,
    /// Emitter live-count: incremented at spawn, decremented by the mixer on removal.
    pub live: Option<Arc<AtomicUsize>>,
    scratch: Vec<f32>,
    rate: u32,
    /// Group slot index for muting (see [`crate::mixer::group_index`]).
    pub group: usize,
}

impl Voice {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: u64,
        emitter: Option<u64>,
        source: Box<dyn PcmSource>,
        base_gain: f32,
        looped: bool,
        spatial: Option<Spatial>,
        live: Option<Arc<AtomicUsize>>,
        rate: u32,
        group: usize,
    ) -> Self {
        let mut fader = Fader::new_at(0.0);
        fader.fade_to(1.0, DECLICK_SECONDS, rate);
        Voice {
            id,
            emitter,
            source,
            base_gain,
            volume: 1.0,
            looped,
            spatial,
            fader,
            stopping: false,
            finished: false,
            live,
            scratch: vec![0.0; 2 * 0x3000],
            rate,
            group,
        }
    }

    pub fn stop(&mut self, fade_seconds: f32) {
        self.stopping = true;
        self.fader
            .fade_to(0.0, fade_seconds.max(DECLICK_SECONDS), self.rate);
    }

    pub fn fade_to(&mut self, target: f32, seconds: f32) {
        self.fader
            .fade_to(target, seconds.max(DECLICK_SECONDS), self.rate);
    }

    pub fn finished(&self) -> bool {
        self.finished
    }

    /// Mix this voice into `out` (interleaved stereo, ADDITIVE).
    ///
    /// `chain` is the rest of the control product (group volume × master) in the 0..1 float domain.
    pub fn render_add(&mut self, out: &mut [f32], listener: &Listener, chain: f32) {
        if self.finished {
            return;
        }
        let frames = out.len() / 2;
        if self.scratch.len() < out.len() {
            self.scratch.resize(out.len(), 0.0); // grows once, then steady-state
        }
        let (atten, pan) = match &self.spatial {
            Some(s) => {
                let d = (s.position - listener.position).length();
                (
                    distance_atten(d, s.min, s.max),
                    pan_of(listener, s.position),
                )
            }
            None => (1.0, 0.0),
        };
        let (gl, gr) = pan_gains(pan);
        let ctrl = self.base_gain * self.volume * chain;
        // Steady state (no ramp in flight): one curve evaluation per block. While
        // a fade runs, the control value changes per frame and so must the curve.
        let steady = if self.fader.is_ramping() {
            None
        } else {
            Some(ds_volume_curve(ctrl * self.fader.next()) * atten)
        };
        let mut done = 0usize;
        while done < frames {
            let want = (frames - done) * 2;
            let n = self.source.read(&mut self.scratch[..want]);
            if n == 0 {
                if self.source.ended() {
                    if self.looped && self.source.rewind() {
                        continue;
                    }
                    self.finished = true;
                }
                break; // underrun or end: rest of the block stays silent
            }
            let got = n / 2;
            for f in 0..got {
                let amp = match steady {
                    Some(a) => a,
                    None => ds_volume_curve(ctrl * self.fader.next()) * atten,
                };
                let o = (done + f) * 2;
                out[o] += self.scratch[f * 2] * amp * gl;
                out[o + 1] += self.scratch[f * 2 + 1] * amp * gr;
            }
            done += got;
        }
        if self.stopping && self.fader.settled_at(0.0) {
            self.finished = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pcm::{AudioFormat, DecodedPcm, MemorySource};

    const RATE: u32 = 1000; // tiny rate => declick = 5 frames

    fn const_source(frames: usize, value: f32) -> Box<MemorySource> {
        Box::new(MemorySource::new(Arc::new(DecodedPcm {
            format: AudioFormat {
                rate: RATE,
                channels: 2,
            },
            samples: vec![value; frames * 2],
        })))
    }

    fn render(v: &mut Voice, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; frames * 2];
        v.render_add(&mut out, &Listener::default(), 1.0);
        out
    }

    #[test]
    fn gain_law_base_times_volume() {
        // base_gain = script.volume * api_vol = 0.5; runtime volume 0.8; chain 1.0
        // => control product 0.4 => the ORIGINAL's law (recon/RECON-VOLUME-UNITS):
        // amplitude = 10^(trunc(1000*ln(0.4))/2000) = 10^(-916/2000).
        let mut v = Voice::new(
            1,
            None,
            const_source(64, 1.0),
            0.5,
            false,
            None,
            None,
            RATE,
            0,
        );
        v.volume = 0.8;
        let out = render(&mut v, 32);
        let expected = 10f64.powf(-916.0 / 2000.0) as f32;
        // after the 5-frame declick ramp the level must be exactly the curve
        for f in 8..32 {
            assert!(
                (out[f * 2] - expected).abs() < 1e-6,
                "frame {f}: {}",
                out[f * 2]
            );
            assert!((out[f * 2 + 1] - expected).abs() < 1e-6);
        }
        assert!(out[0].abs() < expected); // ramp started below target
    }

    /// The curve applies to the PRODUCT once (original's BufferCtrl semantics):
    /// base 2.0 (the speech ×2 emitter multiplier, audit §A8) with chain 0.6
    /// gives control 1.2 ≥ 1.0 => FULL scale — not curve(2.0)·curve(0.6).
    #[test]
    fn gain_curve_applies_to_the_product_not_per_factor() {
        let mut v = Voice::new(
            1,
            None,
            const_source(64, 1.0),
            2.0,
            false,
            None,
            None,
            RATE,
            0,
        );
        let mut out = vec![0.0f32; 64];
        v.render_add(&mut out, &Listener::default(), 0.6);
        for f in 8..32 {
            assert!((out[f * 2] - 1.0).abs() < 1e-6, "frame {f}: {}", out[f * 2]);
        }
    }

    #[test]
    fn distance_attenuation_applies() {
        let mk = |pos_x: f32| {
            let mut v = Voice::new(
                1,
                None,
                const_source(64, 1.0),
                1.0,
                false,
                Some(Spatial {
                    position: Vec3::new(0.0, -pos_x, 0.0),
                    ..Spatial::at_origin(Some((10.0, 20.0)))
                }),
                None,
                RATE,
                0,
            );
            let out = render(&mut v, 32);
            // position is off-axis (full right pan) => sum both channels' abs,
            // not just the left-channel index (see distance_attenuation_applies).
            out[31 * 2].abs() + out[31 * 2 + 1].abs()
        };
        assert!(mk(5.0) > 0.9); // inside min: full (right-panned but summed abs>0)
                                // beyond max (20): FROZEN at the max-distance level — 10/(10+5*10)=1/6,
                                // not silence (recon/RECON-VOLUME-UNITS.md)
        assert!((mk(50.0) - 10.0f32 / 60.0).abs() < 1e-6);
        let mid = mk(15.0); // between: 10/(10+5*5)=2/7 attenuated
        assert!((mid - 10.0f32 / 35.0).abs() < 1e-6);
    }

    /// Громкость реплики группы `character` (`distance 20.0 100.0`, `character.seng`) на расстоянии
    /// от глаза камеры, при голосах по умолчанию (`game.sound.voicesvol` 50 → группа 0,5). Закон
    /// оригинала: буфер = `curve(0,5)` = 10^(−693/2000) ≈ 0,4505 (`sub_10019330`), сверху DS3D
    /// `20/(20 + 5·(min(d,100) − 20))` (rolloff 5 — `{ДИЗ 0x100154CD}`, без
    /// `DSBCAPS_MUTE3DATMAXDISTANCE` — замирает на 100 м). Источник прямо по взгляду — центр.
    #[test]
    fn character_voice_level_by_distance_matches_the_original_law() {
        let buffer = 10f32.powf(-693.0 / 2000.0);
        for (d, ds3d) in [
            (5.0f32, 1.0f32),
            (20.0, 1.0),
            (40.0, 20.0 / 120.0),
            (60.0, 20.0 / 220.0),
            (100.0, 20.0 / 420.0),
            (150.0, 20.0 / 420.0),
        ] {
            let mut v = Voice::new(
                1,
                None,
                const_source(64, 1.0),
                1.0,
                false,
                Some(Spatial {
                    position: Vec3::new(d, 0.0, 0.0),
                    ..Spatial::at_origin(Some((20.0, 100.0)))
                }),
                None,
                RATE,
                0,
            );
            let mut out = vec![0.0f32; 64];
            v.render_add(&mut out, &Listener::default(), 0.5);
            let expected = buffer * ds3d;
            assert!(
                (out[31 * 2] - expected).abs() < 1e-6 && (out[31 * 2 + 1] - expected).abs() < 1e-6,
                "{d} м: {} / {}, ждали {expected}",
                out[31 * 2],
                out[31 * 2 + 1]
            );
        }
    }

    #[test]
    fn spatial_without_distance_is_full_gain() {
        let mut v = Voice::new(
            1,
            None,
            const_source(64, 1.0),
            1.0,
            false,
            Some(Spatial {
                position: Vec3::new(0.0, 0.0, 999.0),
                ..Spatial::at_origin(None)
            }),
            None,
            RATE,
            0,
        );
        let out = render(&mut v, 32);
        assert!((out[31 * 2] - 1.0).abs() < 1e-6); // centered ahead, no atten
    }

    #[test]
    fn one_shot_finishes_and_loop_wraps() {
        let mut v = Voice::new(
            1,
            None,
            const_source(8, 1.0),
            1.0,
            false,
            None,
            None,
            RATE,
            0,
        );
        render(&mut v, 32);
        assert!(v.finished(), "one-shot must finish after its 8 frames");

        let mut l = Voice::new(
            2,
            None,
            const_source(8, 1.0),
            1.0,
            true,
            None,
            None,
            RATE,
            0,
        );
        let out = render(&mut l, 32);
        assert!(!l.finished(), "looped voice must keep playing");
        assert!(out[30 * 2] > 0.9, "loop wrapped and kept producing samples");
    }

    #[test]
    fn stop_fades_to_finish() {
        let mut v = Voice::new(
            1,
            None,
            const_source(4000, 1.0),
            1.0,
            false,
            None,
            None,
            RATE,
            0,
        );
        render(&mut v, 16); // past declick
        v.stop(0.005); // 5-frame fade-out
        let out = render(&mut v, 32);
        assert!(v.finished(), "stopped voice must finish after the fade");
        assert!(out[0].abs() > out[8 * 2].abs() || out[8 * 2] == 0.0); // ramped down
    }
}
