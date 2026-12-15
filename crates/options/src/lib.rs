//! `options` — ядро настроек порта, не зависящее от платформы: каталог всех ключей [`catalog`],
//! модель файла `system.cfg` как его пишет игра [`settings`], путь файла [`paths`] (в каталоге игры),
//! скан `<base>/Mods/*/info.txt` (CP1251) [`mod_scan`], сортировка и дедупликация видеорежимов
//! [`video_modes`]; [`config`] — 34 ключа старого `Options.exe` ([`Config`]): его писатель, сохранён
//! как эталон оракула (голдены, снятые с оригинала, см. `oracle/`). Окно — крейт `options_ui`
//! (`kdrport-options`); C++-реконструкция `Options/faithful` удалена.
//!
//! # Это НЕ реестр настроек `crates/kdgame`
//!
//! `crates/kdgame/src/core/config.rs` — реестр другой программы: 56 ключей `sub_4908A0`
//! (`kdgame.exe`), при записи один лексикографический поток. 34 ключа `Options.exe` — подмножество
//! по именам, но у восьми общих РАЗНЫЕ дефолты (`system.video.bpp` 16/32, `freq` 85/0, `gamma`
//! 1.0/0.8, `usecompressing`/`tl_optimization` 0/1, `system.net.refreshtime` 10.0/3.0,
//! `game.anispeed` 3.0/1.5, `game.camera_speed` 1.0/1.5), а писатель группирует по типу. Не сливать
//! модули и не делиться таблицей дефолтов: испортится `system.cfg` одной из программ.
#![forbid(unsafe_code)]

pub mod catalog;
pub mod config;
pub mod game_dir;
pub mod game_kind;
pub mod game_version;
pub mod hd_map;
pub mod help_data;
pub mod installs;
pub mod keymap;
pub mod links;
pub mod mod_scan;
pub mod paths;
pub mod port_config;
pub mod settings;
pub mod video_modes;
pub mod wiki;

pub use config::Config;
pub use game_kind::{detect_game, GameKind};
pub use paths::{
    config_path, discover_game_root, migrate_legacy_layout, resolve_config_dir, CONFIG_SUBDIR,
};

pub use keymap::Keymap;
pub use mod_scan::{scan_mods, ModInfo};
pub use settings::Settings;
pub use video_modes::{dedupe_sort_modes, window_size_choices, VideoMode, WINDOW_PRESETS};
