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
    /// Диагностическая тень громкостей групп: последнее, что порт СКАЗАЛ mixer'у
    /// (`SetGroupVolume`; класс швов KDR-93 — мерь решение). Смесью это не является:
    /// фактический звук проверяется блоком захвата в тестах. Умолчание слотов mixer'а — 1.0.
    group_gains: [f32; crate::mixer::GROUP_SLOTS],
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
            group_gains: [1.0; crate::mixer::GROUP_SLOTS],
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

    /// ≙ `sub_558C60`'s call to `ISound` slot +32 (`0x558D80` area): the theme GROUP names
    /// the `music.seng` block (`"THEME"` — its `repeat; no3D` shape), the VARIANT names the
    /// concrete file (`sounds/themes/*.ogg` out of `Themes.txt`). Same crossfade semantics
    /// as [`Self::play_theme`].
    pub fn play_theme_variant(&mut self, name: &str, variant: &str) -> bool {
        self.themes.play_variant(&self.kernel, name, variant)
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

    /// Диагностический шов (класс KDR-93): имя блока СЕЙЧАС играющей темы —
    /// `"MAINMENU"`, `"CREDITS"`, `"THEME"`; `None` — тишина. Решение, а не звук.
    #[must_use]
    pub fn debug_theme_name(&self) -> Option<String> {
        self.themes.current_name().map(str::to_owned)
    }

    /// Unexported ISound virtuals kdgame uses (master volume get/set, update).
    pub fn set_master_volume(&mut self, g: f32) {
        let _ = self.kernel.tx().send(Command::SetMaster(g));
    }

    /// ≙ `ISound` slot +40 (`sub_40CF50`): the stored volume of one group. The original's
    /// option sliders land here per key — `musicvol` → group 1 (music), scaled `vol*0.01`
    /// ([ДИЗ 0x480C74] multiply by the `0.01` float at `0x6822EC`) — BEFORE this call.
    /// Gain 1.0 is the default; the group's voices compose it with their own volumes.
    pub fn set_group_volume(&mut self, group: usize, gain: f32) {
        if let Some(slot) = self.group_gains.get_mut(group) {
            *slot = gain;
        }
        let _ = self
            .kernel
            .tx()
            .send(Command::SetGroupVolume { group, gain });
    }

    /// Диагностический шов (класс KDR-93): громкость группы, последняя отданная mixer'у
    /// через [`Self::set_group_volume`]. Не состояние смесителя, а решение вызывающего —
    /// фактический звук мерится блоком захвата (`backends::CaptureBackend`).
    #[must_use]
    pub fn group_volume(&self, group: usize) -> f32 {
        self.group_gains.get(group).copied().unwrap_or(1.0)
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
