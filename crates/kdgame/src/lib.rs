//! kdgame — the KDR/ВЗ:ПИ 1.64 engine host, ported cross-platform.
//! Milestone 1: boot → intro films → main menu. See
//! docs/superpowers/specs/2026-07-24-kdgame-boot-menu-milestone-design.md.
#![forbid(unsafe_code)]

pub mod core;
pub mod level;
pub mod logic;
pub mod model;
pub mod shell;

/// Тестовая инфраструктура крейта (видна только `cfg(test)`-коду внутри).
#[cfg(test)]
pub(crate) mod test_support {
    use std::sync::{Mutex, MutexGuard};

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

/// Process entry: parse argv, load config, guard single-instance, run the boot→menu flow.
/// Returns a process exit code.
pub fn run() -> i32 {
    shell::app::run()
}
