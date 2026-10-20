//! kdgame — the KDR/ВЗ:ПИ 1.64 engine host, ported cross-platform.
//! Milestone 1: boot → intro films → main menu. See
//! docs/superpowers/specs/2026-07-24-kdgame-boot-menu-milestone-design.md.
#![forbid(unsafe_code)]
// Таблицы данных отвечают на `len()` как на «сколько строк в файле»; пустая таблица — обычное
// состояние, и пара `is_empty()` к каждой из них ничего не добавляет.
#![allow(clippy::len_without_is_empty)]

/// Перекрывает `std::eprintln!` во всём крейте: каждая строка лога начинается с метки секунд
/// от запуска (`core::log::stamp`). Объявлен ДО модулей: текстовая область `macro_rules!`
/// затеняет макрос прелюдии только для кода ниже по файлу.
macro_rules! eprintln {
    () => {
        ::std::eprintln!("{}", $crate::core::log::stamp())
    };
    ($($arg:tt)*) => {
        ::std::eprintln!("{} {}", $crate::core::log::stamp(), ::std::format_args!($($arg)*))
    };
}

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
    // Отсчёт меток лога идёт от этого места.
    let _ = core::log::seconds_since_start();
    // Лог запуска в `<каталог игры>/kdrport_logs/kdrport_<дата>_<время>.log`: родитель запускает этого же `kdrport` ребёнком и копирует его вывод в файл (`core::logging`); `-nolog` и `port.log.enabled "0"` идут без файла.
    if let Some(code) = core::logging::run_logged_parent() {
        return code;
    }
    shell::app::run()
}

/// Доступ игрового кода к звуковому синглтону `muffle` — вместо прямого `Sound::with`. Обычная сборка: то же самое. В либ-тестах (`cfg(test)`) синглтон процессный, а тесты идут параллельно: поднимает его тест под замком [`test_support::audio_singleton`], и запись из соседнего теста без замка (занавес глушит группы, окно реплики режет громкость, сцена двигает слушателя) ломала бы ему замеры. Поэтому без замка в потоке теста звука «нет» (`None`), как в процессе без вывода — в этом состоянии такие тесты и писались.
pub(crate) fn sound_with<R>(f: impl FnOnce(&mut muffle::Sound) -> R) -> Option<R> {
    #[cfg(test)]
    if !test_support::holds_audio() {
        return None;
    }
    muffle::Sound::with(f)
}

/// Поднят ли звук — для игрового кода; в либ-тестах без замка всегда `false` (см. [`sound_with`]).
pub(crate) fn sound_is_up() -> bool {
    #[cfg(test)]
    if !test_support::holds_audio() {
        return false;
    }
    muffle::Sound::is_initialized()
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
    ///
    /// Замок нужен и тесту, который лишь ПИШЕТ в синглтон, не поднимая его: громкость группы
    /// (`poke_engine` в options, `apply_registry_volumes` в старте музыки уровня) или тему.
    /// Такая запись из соседнего потока затирала бы громкость, которую проверяет чужой тест,
    /// поднявший звук (`boot_audio_applies_the_registry_volumes_before_any_menu`). Порядок
    /// замков во всём крейте один: сперва звук, потом реестр настроек. Повторный вызов из того же
    /// потока не блокируется (замок не реентерабелен, а старт музыки берёт его и внутри теста,
    /// который уже держит).
    /// Держит ли ЭТОТ поток замок [`audio_singleton`].
    pub(crate) fn holds_audio() -> bool {
        HOLDS_AUDIO.with(std::cell::Cell::get)
    }

    pub fn audio_singleton() -> AudioGuard {
        static AUDIO: Mutex<()> = Mutex::new(());
        if HOLDS_AUDIO.with(std::cell::Cell::get) {
            return AudioGuard { lock: None };
        }
        let guard = AUDIO
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        HOLDS_AUDIO.with(|held| held.set(true));
        AudioGuard { lock: Some(guard) }
    }

    thread_local! {
        static HOLDS_AUDIO: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// Замок [`audio_singleton`]; вложенный вызов того же потока даёт пустой (`lock: None`).
    pub struct AudioGuard {
        lock: Option<MutexGuard<'static, ()>>,
    }

    impl Drop for AudioGuard {
        /// Владелец замка гасит движок при ЛЮБОМ выходе из теста, паникой включительно: тест,
        /// упавший на ожидании звука до своего `Sound::shutdown`, оставлял бы синглтон поднятым, и
        /// каждый следующий тест звука падал бы на «already initialized» либо читал чужие
        /// громкости (один такой сбой ронял сразу четыре теста `shell::app`/`options`).
        fn drop(&mut self) {
            if self.lock.is_some() {
                // Замок синглтона мог отравиться паникой внутри `Sound::with`; паника из `drop`
                // во время раскрутки оборвала бы весь процесс тестов.
                let _ = std::panic::catch_unwind(muffle::Sound::shutdown);
                HOLDS_AUDIO.with(|held| held.set(false));
            }
        }
    }
}
