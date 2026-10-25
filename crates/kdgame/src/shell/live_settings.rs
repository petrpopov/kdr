//! Настройки, которые действуют на ходу и в меню, и на уровне: раз в кадр оболочка (1) подхватывает
//! внешнюю правку `system.cfg` ([`crate::core::config_sync`]) и (2) смотрит, не сменились ли в
//! реестре гамма и громкости, и применяет их тем же путём, что внутриигровое окно настроек
//! ([`crate::core::config::set_engine_gamma`], [`crate::logic::sound::apply_registry_volumes`]).
//!
//! Реестр меняют не только файл: консольная `set` и внешнее окно тоже кончаются записью в реестр, и
//! единственное место, видящее все эти правки, — сверка реестра с последним применённым значением.
//! Ползунки внутриигрового окна двигают движок мимо реестра, поэтому сверка их не трогает: она
//! реагирует только на СМЕНУ значения в реестре. «Музыкальные темы» применяет уровень
//! (`GameScene::refresh_live_settings`): у меню своей музыки по этому ключу нет.
use crate::core::config::{self, SystemConfig};

/// Ключи громкостей (музыка, голоса, эффекты, окружение).
const VOLUME_KEYS: [&str; 4] = [
    "game.sound.musicvol",
    "game.sound.voicesvol",
    "game.sound.effectsvol",
    "game.sound.ambientvol",
];

/// Ключ гаммы реестра.
const GAMMA_KEY: &str = "system.video.gamma";

/// Что из применяемого на ходу сменилось.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Changed {
    /// Сменилась гамма.
    pub gamma: bool,
    /// Сменилась хотя бы одна громкость.
    pub volumes: bool,
}

/// Последние применённые значения реестра.
#[derive(Debug, Clone, PartialEq)]
pub struct Watch {
    gamma: f32,
    volumes: [i64; 4],
}

impl Watch {
    /// Снимок текущих значений (ничего не применяет: старт уже применил их сам).
    #[must_use]
    pub fn of(config: &SystemConfig) -> Self {
        Self {
            gamma: config.float(GAMMA_KEY),
            volumes: VOLUME_KEYS.map(|key| config.int(key)),
        }
    }

    /// Сравнивает с `config`, запоминает новое и говорит, что сменилось.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn update(&mut self, config: &SystemConfig) -> Changed {
        self.advance(Self::of(config))
    }

    /// То же по уже снятому снимку.
    fn advance(&mut self, now: Self) -> Changed {
        let changed = Changed {
            gamma: now.gamma.to_bits() != self.gamma.to_bits(),
            volumes: now.volumes != self.volumes,
        };
        *self = now;
        changed
    }
}

static WATCH: std::sync::Mutex<Option<Watch>> = std::sync::Mutex::new(None);

/// Хук кадра оболочки ([`skin_ui::window::install_frame_hook`]).
pub fn on_frame() {
    static FIRST: std::sync::Once = std::sync::Once::new();
    FIRST.call_once(|| crate::core::boot_clock::mark("first frame hook"));
    let changed_keys = crate::core::config_sync::poll_registry();
    if !changed_keys.is_empty() {
        eprintln!(
            "kdrport: system.cfg изменён снаружи, подхвачено: {}",
            changed_keys.join(", ")
        );
    }
    // Раз в кадр читаются только пять значений; весь реестр копируется лишь при смене.
    let now = config::with_registry(Watch::of);
    let mut guard = WATCH.lock().unwrap_or_else(|e| e.into_inner());
    let watch = guard.get_or_insert_with(|| now.clone());
    let changed = watch.advance(now);
    drop(guard);
    if changed.gamma || changed.volumes {
        let config = config::registry_snapshot();
        if changed.gamma {
            config::set_engine_gamma(config.video().gamma);
        }
        if changed.volumes {
            crate::logic::sound::apply_registry_volumes(&config);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_change_of_the_registry_value_is_reported() {
        let mut config = SystemConfig::default();
        let mut watch = Watch::of(&config);
        assert_eq!(watch.update(&config), Changed::default());
        config.set_int("game.sound.musicvol", 0);
        assert_eq!(
            watch.update(&config),
            Changed {
                gamma: false,
                volumes: true
            }
        );
        assert_eq!(watch.update(&config), Changed::default(), "второй раз тихо");
        config.set_float(GAMMA_KEY, 2.0);
        assert_eq!(
            watch.update(&config),
            Changed {
                gamma: true,
                volumes: false
            }
        );
    }

    #[test]
    fn every_volume_key_is_watched() {
        for key in VOLUME_KEYS {
            let mut config = SystemConfig::default();
            let mut watch = Watch::of(&config);
            config.set_int(key, 3);
            assert!(watch.update(&config).volumes, "{key}");
        }
    }
}
