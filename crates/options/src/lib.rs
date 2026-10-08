//! `options` — Rust-ядро `Options.exe`, не зависящее от платформы (настройки
//! видео/управления/игры/модов, `system.cfg`, запуск игры); перенос ядра с C++
//! `Options/faithful/src/core/` (`config`, `mod_scan`, `video_modes`), C++ остаётся эталоном до
//! переноса диалога. [`config`] — 34 ключа ([`Config`]): дефолты, загрузка/сохранение `system.cfg`;
//! [`mod_scan`] — `<base>/Mods/*/info.txt` (CP1251) в [`mod_scan::ModInfo`]; [`video_modes`] —
//! сортировка и дедупликация [`video_modes::VideoMode`] (перечисление режимов ОС не здесь).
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
pub mod mod_scan;
pub mod paths;
pub mod settings;
pub mod video_modes;

pub use config::Config;
pub use paths::{config_path, discover_game_root, resolve_config_dir, CONFIG_SUBDIR};

pub use mod_scan::{scan_mods, ModInfo};
pub use settings::Settings;
pub use video_modes::{dedupe_sort_modes, VideoMode};
