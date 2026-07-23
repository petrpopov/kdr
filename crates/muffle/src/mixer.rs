//! The mixer: drains the control-command queue, sums active voices into the
//! output buffer, applies master volume, retires finished voices. Runs inside
//! the backend's render callback — no allocation (steady-state) and no locks
//! (mpsc try_iter only).

use crate::math::{Listener, Vec3};
use crate::voice::Voice;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;

pub enum Command {
    Add(Voice),
    Stop {
        voice: u64,
        fade: f32,
    },
    FadeVoice {
        voice: u64,
        target: f32,
        seconds: f32,
    },
    SetVoiceVolume {
        voice: u64,
        volume: f32,
    },
    StopEmitter {
        emitter: u64,
        fade: f32,
    },
    SetEmitterPos(u64, Vec3),
    SetEmitterVel(u64, Vec3),
    SetEmitterOri(u64, Vec3),
    SetEmitterVolume(u64, f32),
    SetMaster(f32),
    SetListener(Listener),
    StopAll {
        fade: f32,
    },
}

pub struct Mixer {
    rx: Receiver<Command>,
    voices: Vec<Voice>,
    master: f32,
    listener: Listener,
    pending: Vec<Command>,
}

impl Mixer {
    pub fn new(rx: Receiver<Command>) -> Self {
        Mixer {
            rx,
            voices: Vec::with_capacity(64),
            master: 1.0,
            listener: Listener::default(),
            pending: Vec::with_capacity(64),
        }
    }

    fn apply(&mut self, c: Command) {
        match c {
            Command::Add(v) => self.voices.push(v),
            Command::Stop { voice, fade } => {
                if let Some(v) = self.voices.iter_mut().find(|v| v.id == voice) {
                    v.stop(fade);
                }
            }
            Command::FadeVoice {
                voice,
                target,
                seconds,
            } => {
                if let Some(v) = self.voices.iter_mut().find(|v| v.id == voice) {
                    v.fade_to(target, seconds);
                }
            }
            Command::SetVoiceVolume { voice, volume } => {
                if let Some(v) = self.voices.iter_mut().find(|v| v.id == voice) {
                    v.volume = volume;
                }
            }
            Command::StopEmitter { emitter, fade } => {
                for v in self
                    .voices
                    .iter_mut()
                    .filter(|v| v.emitter == Some(emitter))
                {
                    v.stop(fade);
                }
            }
            Command::SetEmitterPos(e, p) => self.each_emitter(e, |s| s.position = p),
            Command::SetEmitterVel(e, p) => self.each_emitter(e, |s| s.velocity = p),
            Command::SetEmitterOri(e, p) => self.each_emitter(e, |s| s.orientation = p),
            Command::SetEmitterVolume(e, g) => {
                for v in self.voices.iter_mut().filter(|v| v.emitter == Some(e)) {
                    v.volume = g;
                }
            }
            Command::SetMaster(g) => self.master = g,
            Command::SetListener(l) => self.listener = l,
            Command::StopAll { fade } => {
                for v in self.voices.iter_mut() {
                    v.stop(fade);
                }
            }
        }
    }

    fn each_emitter(&mut self, emitter: u64, f: impl Fn(&mut crate::voice::Spatial)) {
        for v in self
            .voices
            .iter_mut()
            .filter(|v| v.emitter == Some(emitter))
        {
            if let Some(s) = v.spatial.as_mut() {
                f(s);
            }
        }
    }

    /// Render one block (interleaved stereo). Called by the backend callback.
    pub fn render(&mut self, out: &mut [f32]) {
        self.pending.extend(self.rx.try_iter());
        for c in std::mem::take(&mut self.pending) {
            self.apply(c);
        }
        out.fill(0.0);
        let listener = self.listener;
        for v in self.voices.iter_mut() {
            v.render_add(out, &listener);
        }
        if self.master != 1.0 {
            for s in out.iter_mut() {
                *s *= self.master;
            }
        }
        self.voices.retain_mut(|v| {
            if v.finished() {
                if let Some(live) = v.live.take() {
                    live.fetch_sub(1, Ordering::Release);
                }
                false
            } else {
                true
            }
        });
    }

    #[cfg(test)]
    pub fn voice_count(&self) -> usize {
        self.voices.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pcm::{AudioFormat, DecodedPcm, MemorySource};
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc::channel;
    use std::sync::Arc;

    const RATE: u32 = 1000;

    fn voice(
        id: u64,
        emitter: Option<u64>,
        frames: usize,
        live: Option<Arc<AtomicUsize>>,
    ) -> Voice {
        let src = Box::new(MemorySource::new(Arc::new(DecodedPcm {
            format: AudioFormat {
                rate: RATE,
                channels: 2,
            },
            samples: vec![1.0; frames * 2],
        })));
        Voice::new(id, emitter, src, 1.0, false, None, live, RATE)
    }

    #[test]
    fn mix_is_deterministic_and_additive() {
        let run = || {
            let (tx, rx) = channel();
            let mut m = Mixer::new(rx);
            tx.send(Command::Add(voice(1, None, 64, None))).unwrap();
            tx.send(Command::Add(voice(2, None, 64, None))).unwrap();
            let mut out = vec![0.0f32; 64];
            m.render(&mut out);
            out
        };
        let a = run();
        let b = run();
        assert_eq!(a, b, "same inputs must produce bit-identical output");
        assert!((a[20 * 2] - 2.0).abs() < 1e-6, "two unit voices sum to 2.0");
    }

    #[test]
    fn master_volume_scales_the_mix() {
        let (tx, rx) = channel();
        let mut m = Mixer::new(rx);
        tx.send(Command::Add(voice(1, None, 64, None))).unwrap();
        tx.send(Command::SetMaster(0.25)).unwrap();
        let mut out = vec![0.0f32; 64];
        m.render(&mut out);
        assert!((out[20 * 2] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn finished_voices_are_retired_and_live_count_drops() {
        let (tx, rx) = channel();
        let mut m = Mixer::new(rx);
        let live = Arc::new(AtomicUsize::new(1));
        tx.send(Command::Add(voice(1, Some(7), 8, Some(live.clone()))))
            .unwrap();
        let mut out = vec![0.0f32; 64];
        m.render(&mut out); // 8-frame source ends inside the block
        assert_eq!(m.voice_count(), 0);
        assert_eq!(live.load(Ordering::Acquire), 0);
    }

    #[test]
    fn emitter_commands_target_all_its_voices() {
        let (tx, rx) = channel();
        let mut m = Mixer::new(rx);
        let mk = |id| {
            let mut v = voice(id, Some(9), 512, None);
            v.spatial = Some(crate::voice::Spatial::at_origin(Some((10.0, 20.0))));
            v
        };
        tx.send(Command::Add(mk(1))).unwrap();
        tx.send(Command::Add(mk(2))).unwrap();
        tx.send(Command::SetEmitterPos(9, Vec3::new(100.0, 0.0, 0.0)))
            .unwrap();
        let mut out = vec![0.0f32; 64];
        m.render(&mut out);
        assert!(
            out.iter().all(|s| *s == 0.0),
            "both voices moved beyond max => silent"
        );
        tx.send(Command::SetEmitterPos(9, Vec3::ZERO)).unwrap();
        m.render(&mut out);
        assert!(out.iter().any(|s| s.abs() > 0.5), "moved back => audible");
    }

    #[test]
    fn stop_and_stop_all_fade_out() {
        let (tx, rx) = channel();
        let mut m = Mixer::new(rx);
        tx.send(Command::Add(voice(1, None, 4000, None))).unwrap();
        tx.send(Command::Add(voice(2, None, 4000, None))).unwrap();
        let mut out = vec![0.0f32; 64];
        m.render(&mut out);
        assert_eq!(m.voice_count(), 2);
        tx.send(Command::Stop {
            voice: 1,
            fade: 0.005,
        })
        .unwrap();
        m.render(&mut out);
        assert_eq!(m.voice_count(), 1);
        tx.send(Command::StopAll { fade: 0.005 }).unwrap();
        m.render(&mut out);
        assert_eq!(m.voice_count(), 0);
    }
}
