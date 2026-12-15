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
        $crate::core::log::emit($crate::core::log::stamp(), None)
    };
    ($($arg:tt)*) => {
        $crate::core::log::emit($crate::core::log::stamp(), Some(::std::format_args!($($arg)*)))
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

/// Служебные команды сейвов для окна настроек (`kdrport --save-tool …`): окно не собирает движок.
pub mod save_tool;

/// Process entry: parse argv, load config, guard single-instance, run the boot→menu flow.
/// Returns a process exit code.
pub fn run() -> i32 {
    // Отсчёт меток лога идёт от этого места.
    let _ = core::log::seconds_since_start();
    // Пояс — пока поток один: позже `time` его не отдаёт (подписи автосейвов, `core::logging::local_now`).
    let _ = core::logging::local_offset();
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

/// Общий набор помощников тестов (см. [`testkit`]): для либ-тестов и, при `internals`, для
/// `tests/*` и harness.
#[cfg(any(test, feature = "internals"))]
pub mod testkit;

/// Тестовая инфраструктура крейта (видна только `cfg(test)`-коду внутри) — короткие имена
/// для [`testkit`].
#[cfg(test)]
pub(crate) mod test_support {
    /// Замок звука: см. [`crate::testkit::audio`].
    pub(crate) use crate::testkit::audio::{audio_singleton, holds_audio};
    /// Пути к данным игры (`game_dir`, `maps_dir`, `gold`, …).
    pub(crate) use crate::testkit::paths;
}
