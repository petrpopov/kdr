//! Общий набор помощников для интеграционных тестов `kdgame` (один на все слои).
//!
//! Подключается как `mod common;` в корне слоя (`tests/<слой>/main.rs`).

#![allow(dead_code)]

pub mod gpu;

/// Замок звукового синглтона `muffle::Sound` на весь бинарь слоя: тест, поднимающий звук, и тест, читающий журнал реплик (`SoundBridge::voice_log` не пишет реплику, которая не заиграла при поднятом звуке), не должны идти рядом.
static AUDIO: std::sync::Mutex<()> = std::sync::Mutex::new(());

thread_local! {
    static AUDIO_HELD: std::cell::RefCell<Option<std::sync::MutexGuard<'static, ()>>> =
        const { std::cell::RefCell::new(None) };
}

/// Берёт замок звука до конца теста (поток теста живёт ровно столько); повторный вызов в том же потоке не блокируется.
pub fn hold_audio_for_test() {
    AUDIO_HELD.with(|held| {
        let mut held = held.borrow_mut();
        if held.is_none() {
            *held = Some(
                AUDIO
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()),
            );
        }
    });
}

/// Замок звука на время одного блока (тест, поднимающий `Sound::init`).
pub fn audio_lock() -> std::sync::MutexGuard<'static, ()> {
    AUDIO
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
pub mod paths;
pub mod shipped_corpus;

#[allow(unused_imports)]
pub use paths::*;
