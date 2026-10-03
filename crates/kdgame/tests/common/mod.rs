//! Общий набор помощников для интеграционных тестов `kdgame` (один на все слои).
//!
//! Подключается как `mod common;` в корне слоя (`tests/<слой>/main.rs`).

#![allow(dead_code)]

pub mod gpu;
pub mod paths;
pub mod shipped_corpus;

#[allow(unused_imports)]
pub use paths::*;
