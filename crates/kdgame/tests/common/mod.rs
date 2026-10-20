//! Общий набор помощников для интеграционных тестов `kdgame` (один на все слои).
//!
//! Подключается как `mod common;` в корне слоя (`tests/<слой>/main.rs`).

#![allow(dead_code)]

/// Общий набор помощников крейта: пути, замок звука, уровень и ввод, GPU — `kdgame::testkit`.
#[allow(unused_imports)]
pub use kdgame::testkit::{self, audio_lock, gpu, hold_audio_for_test, paths, skip};

pub mod measured;
pub mod shipped_corpus;
pub mod spawn_raw;

#[allow(unused_imports)]
pub use kdgame::testkit::paths::*;

#[allow(unused_imports)]
pub use kdgame::testkit::install_start_game_records_only;
