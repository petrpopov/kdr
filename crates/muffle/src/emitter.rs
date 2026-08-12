//! Persistent controllable source (≙ Muffle::IEmitter via EmitterProxy).
//! Each `play()` spawns a voice bound to this emitter (the original spawns a
//! PlayingSound per play; isPlaying scans them — ours uses a shared live-count).
//! Dropping the Emitter stops its voices (owning auto_ptr semantics).

use crate::math::Vec3;
use crate::mixer::Command;
use crate::pcm::{DecodedPcm, MemorySource};
use crate::script::SoundDef;
use crate::voice::{Spatial, Voice, DECLICK_SECONDS};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

pub struct Emitter {
    emitter_id: u64,
    tx: Sender<Command>,
    live: Arc<AtomicUsize>,
    pcm: Arc<DecodedPcm>,
    def: SoundDef,
    device_rate: u32,
    ids: Arc<AtomicU64>,
    position: Vec3,
    velocity: Vec3,
    orientation: Vec3,
    volume: f32,
}

impl Emitter {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        emitter_id: u64,
        tx: Sender<Command>,
        pcm: Arc<DecodedPcm>,
        def: SoundDef,
        device_rate: u32,
        ids: Arc<AtomicU64>,
    ) -> Self {
        Emitter {
            emitter_id,
            tx,
            live: Arc::new(AtomicUsize::new(0)),
            pcm,
            def,
            device_rate,
            ids,
            position: Vec3::ZERO,
            velocity: Vec3::ZERO,
            orientation: Vec3::ZERO,
            volume: 1.0,
        }
    }

    /// Spawn a voice bound to this emitter at its current 3D state.
    pub fn play(&mut self) {
        let spatial = self.def.spatial.then(|| Spatial {
            position: self.position,
            velocity: self.velocity,
            orientation: self.orientation,
            ..Spatial::at_origin(self.def.distance)
        });
        let group = crate::mixer::group_index(self.def.category);
        let mut voice = Voice::new(
            self.ids.fetch_add(1, Ordering::Relaxed),
            Some(self.emitter_id),
            Box::new(MemorySource::new(self.pcm.clone())),
            self.def.volume, // createEmitter has no float arg; runtime volume is separate
            self.def.loops(),
            spatial,
            Some(self.live.clone()),
            self.device_rate,
            group,
        );
        voice.volume = self.volume;
        self.live.fetch_add(1, Ordering::Release);
        let _ = self.tx.send(Command::Add(voice));
    }

    pub fn stop(&mut self) {
        let _ = self.tx.send(Command::StopEmitter {
            emitter: self.emitter_id,
            fade: DECLICK_SECONDS,
        });
    }

    pub fn set_position(&mut self, p: Vec3) {
        self.position = p;
        let _ = self.tx.send(Command::SetEmitterPos(self.emitter_id, p));
    }

    pub fn set_velocity(&mut self, v: Vec3) {
        self.velocity = v;
        let _ = self.tx.send(Command::SetEmitterVel(self.emitter_id, v));
    }

    pub fn set_orientation(&mut self, o: Vec3) {
        self.orientation = o;
        let _ = self.tx.send(Command::SetEmitterOri(self.emitter_id, o));
    }

    pub fn set_volume(&mut self, g: f32) {
        self.volume = g;
        let _ = self.tx.send(Command::SetEmitterVolume(self.emitter_id, g));
    }

    pub fn is_playing(&self) -> bool {
        self.live.load(Ordering::Acquire) > 0
    }
}

impl Drop for Emitter {
    fn drop(&mut self) {
        self.stop();
    }
}
