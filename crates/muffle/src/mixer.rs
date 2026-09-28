//! The mixer: drains the control-command queue, sums active voices into the
//! output buffer (each voice applies the original's ds_volume_curve to its full
//! control product — group × master × base × runtime × fade), retires finished
//! voices. Runs inside the backend's render callback — no allocation
//! (steady-state) and no locks (mpsc try_iter only).

use crate::math::{Listener, Vec3};
use crate::script::Category;
use crate::voice::Voice;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;

/// Number of group slots: one root group (index 0) plus six categories.
pub const GROUP_SLOTS: usize = 7;

/// The group slot a category's voices belong to.
///
/// ⭐ **Verified against the CONSUMER (KDR-126, closes the old "assumption" note).**
/// `kdgame.exe` calls `ISound` slot +40 with these ids (`recon/annotations/kdgame-kdr126.jsonl`):
/// musicvol→1 (`sub_40CF50`), voicesvol→2 (`sub_40CF20`), effectsvol→3 (`sub_40CD60`),
/// ambientvol→5 (`sub_40CD30`); the panic curtain mutes 3, 5, 2 (`sub_522520`). The first
/// version of this mapping ("2 Effect, 3 Speech") had effects and speech swapped and the
/// curtain muted the wrong voices. `Menu=4`/`Debug=6` are by elimination: the shipped
/// scripts use no `menu` blocks and a single dead `debug` one.
#[must_use]
pub fn group_index(category: Category) -> usize {
    match category {
        Category::Theme => 1,
        Category::Speech => 2,
        Category::Effect => 3,
        Category::Menu => 4,
        Category::Ambient => 5,
        Category::Debug => 6,
    }
}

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
    SetGroupMuted {
        group: usize,
        muted: bool,
    },
    SetGroupVolume {
        group: usize,
        gain: f32,
    },
}

pub struct Mixer {
    rx: Receiver<Command>,
    voices: Vec<Voice>,
    master: f32,
    listener: Listener,
    pending: Vec<Command>,
    muted: [bool; GROUP_SLOTS],
    /// Per-group volume the option sliders park in the engine (kdgame's `ISound` slot +40
    /// keeps one float per group; `musicvol*0.01` lands in the music group's slot). 1.0
    /// is the default; the value is part of each voice's control product (curved inside
    /// [`Voice::render_add`], see recon/RECON-VOLUME-UNITS.md).
    volume: [f32; GROUP_SLOTS],
    scratch_out: Vec<f32>,
}

impl Mixer {
    pub fn new(rx: Receiver<Command>) -> Self {
        Mixer {
            rx,
            voices: Vec::with_capacity(64),
            master: 1.0,
            listener: Listener::default(),
            pending: Vec::with_capacity(64),
            muted: [false; GROUP_SLOTS],
            volume: [1.0; GROUP_SLOTS],
            scratch_out: Vec::new(),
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
            Command::SetGroupMuted { group, muted } => {
                if let Some(slot) = self.muted.get_mut(group) {
                    *slot = muted;
                }
            }
            Command::SetGroupVolume { group, gain } => {
                if let Some(slot) = self.volume.get_mut(group) {
                    *slot = gain;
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
        let muted = self.muted;
        let volume = self.volume;
        // Ensure scratch buffer is large enough for this block.
        if self.scratch_out.len() < out.len() {
            self.scratch_out.resize(out.len(), 0.0);
        }
        for v in self.voices.iter_mut() {
            let group_muted = v.group < GROUP_SLOTS && muted[v.group];
            // Rest of the control product for this voice: its group volume ×
            // master, still in the 0..1 float domain. The ORIGINAL multiplied
            // master × group × mute × local as floats and converted the TOTAL
            // once per DS buffer (⭐ recon/RECON-VOLUME-UNITS.md) — so the chain
            // goes INTO the voice and through ds_volume_curve with the voice's
            // own gains, not as a separate post-multiply.
            //
            // ⭐ Группа ВНЕ дерева (`>= GROUP_SLOTS`, сегодня это только дорожка
            // ролика из [`crate::api::Sound::play_stream_once`]) цепочки НЕ получает:
            // ни мастера, ни групповой громкости, ни мьюта. Как Bink у оригинала —
            // своим буфером МИМО ISound, где мастера и категории живут; модель
            // «корневая группа 0» это не выражала, потому что мастер порта умножал и
            // её. Полный обход — осознанное расширение контракта группы (аудит
            // kdgame §A10, п. R3: «Bink-аудио шёл мимо ISound, ползунки на него не
            // действовали»).
            let chain = if v.group < GROUP_SLOTS {
                volume[v.group] * self.master
            } else {
                1.0
            };
            if group_muted {
                // Render into scratch so the voice keeps advancing (time passes,
                // one-shots retire), but don't mix the result into the output.
                self.scratch_out[..out.len()].fill(0.0);
                v.render_add(&mut self.scratch_out[..out.len()], &listener, chain);
            } else {
                v.render_add(out, &listener, chain);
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
        Voice::new(id, emitter, src, 1.0, false, None, live, RATE, 0)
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
        // Master is part of the voice's control product (0.25), so the output
        // follows the ORIGINAL's law: 10^(trunc(1000*ln(0.25))/2000)=10^(-1386/2000)
        // (recon/RECON-VOLUME-UNITS.md) — NOT the linear 0.25.
        let expected = 10f64.powf(-1386.0 / 2000.0) as f32;
        assert!((out[20 * 2] - expected).abs() < 1e-6);
    }

    /// Group volume goes through the same curve (it's the same control product
    /// in the original's BufferCtrl chain).
    #[test]
    fn group_volume_goes_through_the_curve() {
        let (tx, rx) = channel();
        let mut m = Mixer::new(rx);
        tx.send(Command::Add(voice(1, None, 64, None))).unwrap();
        tx.send(Command::SetGroupVolume {
            group: 0,
            gain: 0.5,
        })
        .unwrap();
        let mut out = vec![0.0f32; 64];
        m.render(&mut out);
        let expected = 10f64.powf(-693.0 / 2000.0) as f32;
        assert!((out[20 * 2] - expected).abs() < 1e-6);
    }

    /// Master × group multiply as floats BEFORE the curve (original semantics:
    /// one conversion of the total). 0.5 × 0.5 = 0.25 → 10^(-1386/2000).
    #[test]
    fn master_and_group_multiply_before_the_curve() {
        let (tx, rx) = channel();
        let mut m = Mixer::new(rx);
        tx.send(Command::Add(voice(1, None, 64, None))).unwrap();
        tx.send(Command::SetMaster(0.5)).unwrap();
        tx.send(Command::SetGroupVolume {
            group: 0,
            gain: 0.5,
        })
        .unwrap();
        let mut out = vec![0.0f32; 64];
        m.render(&mut out);
        let expected = 10f64.powf(-1386.0 / 2000.0) as f32;
        assert!((out[20 * 2] - expected).abs() < 1e-6);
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
        // Beyond max the original FREEZES at the max-distance level instead of
        // going silent (recon/RECON-VOLUME-UNITS.md): both voices at
        // 10/(10+5*10)=1/6, hard right => left 0, right sums to ~1/3 past the
        // declick ramp.
        assert_eq!(out[31 * 2], 0.0, "hard right => left channel silent");
        assert!(
            (out[31 * 2 + 1] - 2.0 * (10.0f32 / 60.0)).abs() < 1e-6,
            "frozen at max-distance level: {}",
            out[31 * 2 + 1]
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

    /// ⭐ KDR-126: раскладка групп ПРОВЕРЕНА ПОТРЕБИТЕЛЕМ — kdgame.exe зовёт ISound слот +40
    /// с этими номерами: musicvol→1 (`sub_40CF50`), voicesvol→2 (`sub_40CF20`),
    /// effectsvol→3 (`sub_40CD60`), ambientvol→5 (`sub_40CD30`) — `[ПСК, idalib]`,
    /// `recon/annotations/kdgame-kdr126.jsonl`. Прежняя версия («2 Effect, 3 Speech») была
    /// перепутана и глушила занавесом `[3,5,2]` не те голоса. Menu=4/Debug=6 — по исключению.
    #[test]
    fn group_index_maps_the_six_categories_to_slots_one_through_six() {
        assert_eq!(group_index(Category::Theme), 1);
        assert_eq!(group_index(Category::Speech), 2);
        assert_eq!(group_index(Category::Effect), 3);
        assert_eq!(group_index(Category::Menu), 4);
        assert_eq!(group_index(Category::Ambient), 5);
        assert_eq!(group_index(Category::Debug), 6);
        assert_eq!(GROUP_SLOTS, 7);
        // Index 0 is the root group; categories never map there.
        assert_ne!(group_index(Category::Theme), 0);
    }

    #[test]
    fn a_muted_group_is_silent_while_an_unmuted_one_is_not() {
        let (tx, rx) = channel();
        let mut m = Mixer::new(rx);
        // Two voices in different groups: group 1 (Theme) and group 2 (Effect).
        let mut v1 = voice(1, None, 64, None);
        v1.group = 1;
        let mut v2 = voice(2, None, 64, None);
        v2.group = 2;
        tx.send(Command::Add(v1)).unwrap();
        tx.send(Command::Add(v2)).unwrap();
        let mut out = vec![0.0f32; 64];
        m.render(&mut out);
        let sum_unmuted: f32 = out.iter().sum();
        assert!(sum_unmuted > 0.0, "both groups audible initially");

        // Mute group 1 — only group 2 contributes.
        tx.send(Command::SetGroupMuted {
            group: 1,
            muted: true,
        })
        .unwrap();
        out.fill(0.0);
        m.render(&mut out);
        let sum_one_muted: f32 = out.iter().sum();
        assert!(
            sum_one_muted < sum_unmuted,
            "muting one group must reduce amplitude"
        );
        assert!(sum_one_muted > 0.0, "group 2 still audible");

        // Mute both — output must be exactly zero.
        tx.send(Command::SetGroupMuted {
            group: 2,
            muted: true,
        })
        .unwrap();
        out.fill(0.0);
        m.render(&mut out);
        assert_eq!(out.iter().sum::<f32>(), 0.0, "both muted => silence");
    }

    #[test]
    fn an_out_of_range_group_index_is_ignored_rather_than_panicking() {
        let (tx, rx) = channel();
        let mut m = Mixer::new(rx);
        let mut v = voice(1, None, 64, None);
        v.group = 2;
        tx.send(Command::Add(v)).unwrap();
        tx.send(Command::SetGroupMuted {
            group: 99,
            muted: true,
        })
        .unwrap();
        let mut out = vec![0.0f32; 64];
        m.render(&mut out);
        assert!(
            out.iter().any(|s| s.abs() > 0.0),
            "out-of-range group ignored, voice still audible"
        );
    }

    #[test]
    fn a_muted_voice_still_advances_and_retires() {
        let (tx, rx) = channel();
        let mut m = Mixer::new(rx);
        // Short one-shot voice (8 frames) in group 3 (Speech).
        let mut v = voice(1, None, 8, None);
        v.group = 3;
        tx.send(Command::Add(v)).unwrap();
        tx.send(Command::SetGroupMuted {
            group: 3,
            muted: true,
        })
        .unwrap();
        let mut out = vec![0.0f32; 64];
        // First render: applies commands (Add + SetGroupMuted), reads all 8 frames,
        // voice finishes and gets retired.
        m.render(&mut out);
        assert_eq!(out.iter().sum::<f32>(), 0.0, "muted => silence");
        assert_eq!(
            m.voice_count(),
            0,
            "muted voice still retired after its source ended"
        );
    }
}
