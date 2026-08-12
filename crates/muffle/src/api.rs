//! The public contract (≙ the 12 exports of Muffle::ISound + the unexported
//! virtuals kdgame calls through the vtable: master volume, listener update).
//! Process singleton like the original (`dword_10060874` + atexit) — ours is a
//! `Mutex<Option<Sound>>` with explicit shutdown, accessed via `Sound::with`.

use crate::backend::{Backend, BackendError};
use crate::emitter::Emitter;
use crate::kernel::{FileSource, Kernel};
use crate::math::Listener;
use crate::mixer::{Command, Mixer};
use crate::script::ParseError;
use crate::theme::ThemeManager;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};

static INSTANCE: Mutex<Option<Sound>> = Mutex::new(None);

pub struct Sound {
    kernel: Kernel,
    themes: ThemeManager,
    backend: Box<dyn Backend>,
}

impl Sound {
    /// ≙ ISound::initInstance(SndServices*). Errors if already initialized
    /// or the backend can't start.
    pub fn init(
        mut backend: Box<dyn Backend>,
        files: Arc<dyn FileSource>,
    ) -> Result<(), BackendError> {
        let mut g = INSTANCE.lock().unwrap();
        if g.is_some() {
            return Err(BackendError("muffle already initialized".into()));
        }
        let device = backend.format();
        let (tx, rx) = channel::<Command>();
        let mut mixer = Mixer::new(rx);
        backend.start(Box::new(move |out| mixer.render(out)))?;
        let kernel = Kernel::new(tx, files, device);
        *g = Some(Sound {
            kernel,
            themes: ThemeManager::new(),
            backend,
        });
        Ok(())
    }

    /// ≙ ISound::isInitialized().
    pub fn is_initialized() -> bool {
        INSTANCE.lock().unwrap().is_some()
    }

    /// ≙ ISound::shutInstance().
    pub fn shutdown() {
        if let Some(mut s) = INSTANCE.lock().unwrap().take() {
            s.themes.stop();
            s.backend.stop();
        }
    }

    /// ≙ ISound::instance() — run `f` against the singleton if initialized.
    /// (A `&'static` accessor can't be borrowed out of a Mutex — idiomatic
    /// replacement, noted in portmap.json.)
    pub fn with<R>(f: impl FnOnce(&mut Sound) -> R) -> Option<R> {
        INSTANCE.lock().unwrap().as_mut().map(f)
    }

    // ---- instance methods (the ISound methods + unexported virtuals) ----

    /// Load a `.seng` source into the script DB (the original lazy-loads on
    /// first miss; we load explicitly at init — see KNOWN_DIVERGENCES).
    pub fn load_script(&mut self, src: &str) -> Result<usize, ParseError> {
        self.kernel.load_script(src)
    }

    /// ≙ emitSound(name, vol).
    pub fn emit_sound(&mut self, name: &str, vol: f32) {
        self.kernel.emit_sound(name, "", vol);
    }

    /// ≙ emitSound(name, variant, vol); empty variant falls back to the default.
    pub fn emit_sound_variant(&mut self, name: &str, variant: &str, vol: f32) {
        self.kernel.emit_sound(name, variant, vol);
    }

    /// ≙ createEmitter(name).
    pub fn create_emitter(&mut self, name: &str) -> Option<Emitter> {
        self.kernel.create_emitter(name, "")
    }

    /// ≙ createEmitter(name, variant).
    pub fn create_emitter_variant(&mut self, name: &str, variant: &str) -> Option<Emitter> {
        self.kernel.create_emitter(name, variant)
    }

    /// Theme (music) entry — ThemeManager semantics (one active, crossfade).
    pub fn play_theme(&mut self, name: &str) -> bool {
        self.themes.play(&self.kernel, name)
    }

    pub fn stop_theme(&mut self) {
        self.themes.stop();
    }

    pub fn theme_playing(&self) -> bool {
        self.themes
            .current()
            .map(|s| s.is_playing())
            .unwrap_or(false)
    }

    /// Unexported ISound virtuals kdgame uses (master volume get/set, update).
    pub fn set_master_volume(&mut self, g: f32) {
        let _ = self.kernel.tx().send(Command::SetMaster(g));
    }

    pub fn set_listener(&mut self, l: Listener) {
        let _ = self.kernel.tx().send(Command::SetListener(l));
    }

    /// ≙ `ISound` slot 13 (`muffle.dll:0x10016F10`): silence or restore one group.
    ///
    /// The original's slot 13 takes `(id, muted)` where `muted = (on == 0)`.
    /// The three ids the curtain uses are `3, 5, 2` (see `CURTAIN_SOUND_GROUPS`).
    pub fn set_group_muted(&mut self, group: usize, muted: bool) {
        let _ = self
            .kernel
            .tx()
            .send(Command::SetGroupMuted { group, muted });
    }
}
