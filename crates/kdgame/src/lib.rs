//! kdgame — the KDR/ВЗ:ПИ 1.64 engine host, ported cross-platform.
//! Milestone 1: boot → intro films → main menu. See
//! docs/superpowers/specs/2026-07-24-kdgame-boot-menu-milestone-design.md.
#![forbid(unsafe_code)]

#[cfg(feature = "internals")]
pub mod core;
#[cfg(not(feature = "internals"))]
mod core;
#[cfg(feature = "internals")]
pub mod data;
#[cfg(not(feature = "internals"))]
mod data;
#[cfg(feature = "internals")]
pub mod level;
#[cfg(not(feature = "internals"))]
mod level;
#[cfg(feature = "internals")]
pub mod logic;
#[cfg(not(feature = "internals"))]
mod logic;
#[cfg(feature = "internals")]
pub mod model;
#[cfg(not(feature = "internals"))]
mod model;
#[cfg(feature = "internals")]
pub mod shell;
#[cfg(not(feature = "internals"))]
mod shell;

/// Process entry: parse argv, load config, guard single-instance, run the boot→menu flow.
/// Returns a process exit code.
pub fn run() -> i32 {
    shell::app::run()
}

/// Один и тот же файл путей у либ-тестов и интеграционных (`tests/common/paths.rs`): подключён
/// по `#[path]`, чтобы существовать в одном экземпляре.
#[cfg(test)]
#[path = "../tests/common/paths.rs"]
pub(crate) mod test_paths;

/// Тестовая инфраструктура крейта (видна только `cfg(test)`-коду внутри).
#[cfg(test)]
pub(crate) mod test_support {
    use std::sync::{Mutex, MutexGuard};

    /// Пути к данным игры и мелкие помощники (`game_dir`, `maps_dir`, `gold`, …) — тот же файл,
    /// что у интеграционных тестов (`tests/common/paths.rs`, подключён через `test_paths`).
    pub(crate) use crate::test_paths as paths;

    /// Замок аудио-синглтона: `muffle::Sound` процессный, `cargo test` гоняет тесты
    /// параллельно, и второй тест, инициализировавший `Sound` рядом, уронил бы чужой
    /// `Sound::init` («already initialized») и чужое `!is_initialized()`. Каждая точка,
    /// поднимающая звук в либ-тестах (options, scenes, sound), берёт замок на весь тест
    /// и гасит движок (`Sound::shutdown`) перед возвратом.
    pub fn audio_singleton() -> MutexGuard<'static, ()> {
        static AUDIO: Mutex<()> = Mutex::new(());
        AUDIO
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}
