//! Замок звукового синглтона `muffle::Sound` — один на процесс тестов (либ-тесты и каждый бинарь
//! `tests/<слой>`).
//!
//! `muffle::Sound` процессный, `cargo test` гоняет тесты параллельно: второй тест, поднявший
//! `Sound` рядом, уронил бы чужой `Sound::init` («already initialized») и чужое
//! `!is_initialized()`. Замок нужен и тесту, который лишь ПИШЕТ в синглтон (громкость группы,
//! тема), и тесту, читающему журнал реплик (`SoundBridge::voice_log` не пишет реплику, которая не
//! заиграла при поднятом звуке). Порядок замков во всём крейте один: сперва звук, потом реестр
//! настроек. Повторный вызов из того же потока не блокируется.

use std::cell::{Cell, RefCell};
use std::sync::{Mutex, MutexGuard};

static AUDIO: Mutex<()> = Mutex::new(());

thread_local! {
    static HOLDS_AUDIO: Cell<bool> = const { Cell::new(false) };
    static HELD_FOR_TEST: RefCell<Option<MutexGuard<'static, ()>>> = const { RefCell::new(None) };
}

fn lock() -> MutexGuard<'static, ()> {
    AUDIO
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Держит ли ЭТОТ поток замок звука (любой из трёх видов ниже).
pub fn holds_audio() -> bool {
    HOLDS_AUDIO.with(Cell::get)
}

/// Замок на время значения: владелец гасит движок (`Sound::shutdown`) при ЛЮБОМ выходе из теста,
/// паникой включительно. Вложенный вызов того же потока даёт пустой замок.
pub fn audio_singleton() -> AudioGuard {
    if holds_audio() {
        return AudioGuard {
            lock: None,
            shutdown: false,
        };
    }
    let guard = lock();
    HOLDS_AUDIO.with(|held| held.set(true));
    AudioGuard {
        lock: Some(guard),
        shutdown: true,
    }
}

/// Замок на время одного блока, БЕЗ гашения движка при выходе (тест сам решает, что делать со
/// звуком). Вложенный вызов того же потока даёт пустой замок.
pub fn audio_lock() -> AudioGuard {
    if holds_audio() {
        return AudioGuard {
            lock: None,
            shutdown: false,
        };
    }
    let guard = lock();
    HOLDS_AUDIO.with(|held| held.set(true));
    AudioGuard {
        lock: Some(guard),
        shutdown: false,
    }
}

/// Берёт замок до конца теста (поток теста живёт ровно столько); повторный вызов в том же потоке
/// не блокируется.
pub fn hold_audio_for_test() {
    if holds_audio() {
        return;
    }
    let guard = lock();
    HOLDS_AUDIO.with(|held| held.set(true));
    HELD_FOR_TEST.with(|held| *held.borrow_mut() = Some(guard));
}

/// Замок [`audio_singleton`] / [`audio_lock`]; пустой — у вложенного вызова.
pub struct AudioGuard {
    lock: Option<MutexGuard<'static, ()>>,
    shutdown: bool,
}

impl Drop for AudioGuard {
    fn drop(&mut self) {
        if self.lock.is_some() {
            if self.shutdown {
                // Замок синглтона мог отравиться паникой внутри `Sound::with`; паника из `drop`
                // во время раскрутки оборвала бы весь процесс тестов.
                let _ = std::panic::catch_unwind(muffle::Sound::shutdown);
            }
            HOLDS_AUDIO.with(|held| held.set(false));
        }
    }
}
