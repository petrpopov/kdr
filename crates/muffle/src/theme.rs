//! Music layer (≙ Muffle2::ThemeManager / IThemeSession, 6-slot vtable:
//! play/stop/setVolume/fade/isPlaying). One active theme; starting a new one
//! crossfades the old out. Themes always play NON-spatial and streamed.

use crate::kernel::{Kernel, StreamCtl};
use crate::mixer::Command;
use crate::voice::Voice;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

/// Crossfade window when switching themes (behavioral; see KNOWN_DIVERGENCES).
pub const THEME_FADE_SECONDS: f32 = 0.5;

pub struct ThemeSession {
    voice_id: u64,
    tx: Sender<Command>,
    ctl: StreamCtl,
    live: Arc<AtomicUsize>,
}

impl ThemeSession {
    pub fn stop(&self, fade: f32) {
        self.ctl.stop();
        let _ = self.tx.send(Command::Stop {
            voice: self.voice_id,
            fade,
        });
    }

    pub fn set_volume(&self, g: f32) {
        let _ = self.tx.send(Command::SetVoiceVolume {
            voice: self.voice_id,
            volume: g,
        });
    }

    pub fn fade(&self, target: f32, seconds: f32) {
        let _ = self.tx.send(Command::FadeVoice {
            voice: self.voice_id,
            target,
            seconds,
        });
    }

    pub fn is_playing(&self) -> bool {
        self.live.load(Ordering::Acquire) > 0
    }
}

impl Drop for ThemeSession {
    fn drop(&mut self) {
        self.stop(THEME_FADE_SECONDS);
    }
}

#[derive(Default)]
pub struct ThemeManager {
    current: Option<ThemeSession>,
    /// Имя блока играющей темы — диагностический шов (класс KDR-93: мерь решение,
    /// а не ухо). Логическое имя из `play`/`play_variant`, стирается в `stop`.
    current_name: Option<String>,
}

impl ThemeManager {
    pub fn new() -> Self {
        ThemeManager {
            current: None,
            current_name: None,
        }
    }

    /// Resolve + start a theme; the previous one fades out. False if the name
    /// can't resolve or the file can't stream.
    pub fn play(&mut self, kernel: &Kernel, name: &str) -> bool {
        self.play_variant(kernel, name, "")
    }

    /// ≙ the call shape of `ISound` slot +32 in `sub_558C60` [ПСК 0x558D80]: the GROUP
    /// (`"THEME"`, whose `music.seng` block contributes `repeat; no3D` and the category)
    /// plus a VARIANT that names the concrete file — the engine never plays a theme by
    /// block name alone, `Themes.txt` supplies `sounds/themes/*.ogg` as the variant.
    /// An empty variant falls back to the block's own `file`.
    pub fn play_variant(&mut self, kernel: &Kernel, name: &str, variant: &str) -> bool {
        let Some(r) = kernel.resolve(name, variant) else {
            eprintln!("muffle: playTheme: cannot resolve `{name}` (variant `{variant}`)");
            return false;
        };
        let Some((source, ctl)) = kernel.spawn_stream(&r.file, r.def.loops()) else {
            return false;
        };
        let live = Arc::new(AtomicUsize::new(1));
        let voice = {
            let group = crate::mixer::group_index(r.def.category);
            let mut v = Voice::new(
                kernel.next_id(),
                None,
                Box::new(source),
                r.def.volume,
                false, // looping happens in the streaming thread
                None,  // themes are forced non-spatial
                Some(live.clone()),
                kernel.device().rate,
                group,
            );
            v.fade_to(1.0, THEME_FADE_SECONDS); // fade the new theme in
            v
        };
        let voice_id = voice.id;
        if kernel.tx().send(Command::Add(voice)).is_err() {
            return false;
        }
        let session = ThemeSession {
            voice_id,
            tx: kernel.tx(),
            ctl,
            live,
        };
        if let Some(old) = self.current.replace(session) {
            old.stop(THEME_FADE_SECONDS);
        }
        self.current_name = Some(name.to_owned());
        true
    }

    pub fn stop(&mut self) {
        if let Some(s) = self.current.take() {
            s.stop(THEME_FADE_SECONDS);
        }
        self.current_name = None;
    }

    /// Диагностический шов: имя блока СЕЙЧАС играющей темы (`None` — тишина).
    #[must_use]
    pub fn current_name(&self) -> Option<&str> {
        self.current_name.as_deref()
    }

    pub fn current(&self) -> Option<&ThemeSession> {
        self.current.as_ref()
    }
}
