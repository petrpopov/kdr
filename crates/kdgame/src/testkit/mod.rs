//! Общий набор помощников тестов `kdgame` — один на все тесты: либ-тесты (`crate::testkit`),
//! интеграционные слои `tests/*` и harness (`kdgame::testkit`).
//!
//! Собирается только для тестов крейта и при признаке `internals` (он и так открывает слои
//! тестам); сборка игры (`crates/game`, без `internals`) его не видит, и проверка мёртвого кода
//! `cargo check -p kdgame --lib --no-default-features` идёт без него.
//!
//! Новый помощник, нужный больше чем одному файлу тестов, кладётся сюда, а не копируется.

pub mod audio;
pub mod gpu;
pub mod hd_overlay;
pub mod paths;
pub mod scene;
pub mod skip;
pub mod unit_inv;

pub use audio::{audio_lock, audio_singleton, hold_audio_for_test, holds_audio};
pub use paths::{
    corpus_available, data_unpacked_dir, f32_from_hex, films_available, game_dir, gold, gold_text,
    maps_dir, models_dir, pc18_dir, require_game_dir, stock_dir, try_game_dir,
};
pub use scene::{
    assets, assets_plain, body_by_name, ctx, farthest_reachable, install_campaign,
    install_start_game_records_only, key_down, key_event, key_up, load_china_town, load_level,
    mouse_event, press_key, quiet_after_load, right_mouse_event, run_frames, run_frames_dt, send,
    text, tick, DT,
};
pub use unit_inv::shipped_unit_inv;
