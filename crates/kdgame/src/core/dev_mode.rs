//! Режим разработчика порта: кто и когда может нажимать отладочные клавиши.
//!
//! Отладочные клавиши уровня (читы `Q`/`A`/`O`/`D`, вселение в любого `P`, снимок сцены `F11`/`\`, инспектор гекса `X`) — добавка порта, у оригинала их нет. Чтобы случайное нажатие обычного игрока не включало чит, они работают только в режиме разработчика {ОТСТ решение владельца}:
//!
//! 1. ключ `port.debug.enabled` в `system.cfg` (`1`; окно Options, вкладка «Отладка»), либо
//! 2. отладочный флаг командной строки (`-sandbox`, `-possess-any`, `-pose`, `-debugport` …): сам запуск с таким флагом означает «это сеанс разработчика» ([`mark_session`]).
//!
//! Консоль на тильде открывается ещё и отдельным ключом `port.console.enabled` или флагом запуска `-console` ([`console_allowed`]), без остальных отладочных клавиш.
//!
//! Сами флаги командной строки работают независимо от ключа.
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

/// Сеанс помечен отладочным флагом командной строки ([`mark_session`]).
static SESSION: AtomicBool = AtomicBool::new(false);
thread_local! {
    /// Инспектор гекса включён ([`toggle_inspector`]); показывается, только пока [`enabled`]. Поток сцены один (окно и кадр в одном потоке), поэтому состояние потоковое: тесты параллельны и друг друга не видят.
    static INSPECTOR: Cell<bool> = const { Cell::new(false) };

    /// Свободная правка характеристик на листе персонажа (консоль `free_edit`, [`set_free_edit`]): на время запуска, в сейв не пишется. Действует, только пока разрешена консоль ([`console_allowed`]). Поток сцены один, поэтому состояние потоковое, как у инспектора.
    static FREE_EDIT: Cell<bool> = const { Cell::new(false) };

    /// Подмена для тестов одного потока: `Some(true/false)` перекрывает ключ и сеанс. В бою `None`.
    static OVERRIDE: Cell<Option<bool>> = const { Cell::new(None) };

    /// Подмена ключа `port.console.enabled` для тестов одного потока. В бою `None`.
    static CONSOLE_OVERRIDE: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Запуск с `-console`: консоль на тильде открывается весь сеанс, без режима разработчика ([`mark_console_session`]).
static CONSOLE_SESSION: AtomicBool = AtomicBool::new(false);

/// Разрешить консоль на тильде на этот сеанс (флаг `-console`). Читерские команды консоли режимом разработчика по-прежнему закрыты.
pub fn mark_console_session() {
    CONSOLE_SESSION.store(true, Ordering::Relaxed);
}

/// Пометить сеанс сеансом разработчика (запуск с отладочным флагом).
pub fn mark_session() {
    SESSION.store(true, Ordering::Relaxed);
}

/// Разрешены ли отладочные клавиши прямо сейчас.
#[must_use]
pub fn enabled() -> bool {
    if let Some(forced) = OVERRIDE.with(Cell::get) {
        return forced;
    }
    SESSION.load(Ordering::Relaxed)
        || crate::core::config::registry_flag(crate::core::config::DEBUG_ENABLED_KEY)
}

/// Можно ли открыть консоль: режим разработчика ИЛИ ключ `port.console.enabled`. Остальные отладочные клавиши от ключа консоли не оживают.
#[must_use]
pub fn console_allowed() -> bool {
    if enabled() {
        return true;
    }
    if let Some(forced) = CONSOLE_OVERRIDE.with(Cell::get) {
        return forced;
    }
    CONSOLE_SESSION.load(Ordering::Relaxed)
        || crate::core::config::registry_flag(crate::core::config::CONSOLE_ENABLED_KEY)
}

/// Шов тестов: закрепить значение ключа `port.console.enabled` для ТЕКУЩЕГО потока (`None` — снять).
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn set_console_thread_override(forced: Option<bool>) {
    CONSOLE_OVERRIDE.with(|cell| cell.set(forced));
}

/// Шов тестов: закрепить ответ [`enabled`] для ТЕКУЩЕГО потока (`None` — снять).
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn set_thread_override(forced: Option<bool>) {
    OVERRIDE.with(|cell| cell.set(forced));
}

/// Переключить инспектор гекса; возвращает новое состояние (включить можно только в режиме разработчика).
pub fn toggle_inspector() -> bool {
    if !enabled() {
        INSPECTOR.with(|cell| cell.set(false));
        return false;
    }
    let now = !INSPECTOR.with(Cell::get);
    INSPECTOR.with(|cell| cell.set(now));
    now
}

/// Нарисован ли сейчас инспектор гекса: включён И режим разработчика не выключили после этого.
#[must_use]
pub fn inspector_on() -> bool {
    INSPECTOR.with(Cell::get) && enabled()
}

/// Включить или выключить свободную правку характеристик {ОТСТ добавка порта}; включить можно, когда разрешена консоль ([`console_allowed`], решение владельца 2026-10-18: «должно просто работать, если включена консоль»). Возвращает новое состояние.
pub fn set_free_edit(on: bool) -> bool {
    let now = on && console_allowed();
    FREE_EDIT.with(|cell| cell.set(now));
    now
}

/// Действует ли свободная правка: включена И консоль не запретили после этого.
#[must_use]
pub fn free_edit_on() -> bool {
    FREE_EDIT.with(Cell::get) && console_allowed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thread_override_beats_the_key_and_the_session() {
        set_thread_override(Some(true));
        assert!(enabled());
        set_thread_override(Some(false));
        assert!(!enabled());
        assert!(!toggle_inspector());
        set_thread_override(None);
    }

    #[test]
    fn the_inspector_needs_developer_mode_to_be_on() {
        set_thread_override(Some(true));
        assert!(toggle_inspector());
        assert!(inspector_on());
        set_thread_override(Some(false));
        assert!(!inspector_on());
        set_thread_override(Some(true));
        assert!(!toggle_inspector());
        set_thread_override(None);
    }

    #[test]
    fn free_edit_needs_only_the_console_and_switches_both_ways() {
        set_thread_override(Some(false));
        set_console_thread_override(Some(false));
        assert!(!set_free_edit(true), "консоль запрещена — не включается");
        assert!(!free_edit_on());
        set_console_thread_override(Some(true));
        assert!(
            set_free_edit(true),
            "режим разработчика не нужен, хватает консоли"
        );
        assert!(free_edit_on());
        set_console_thread_override(Some(false));
        assert!(!free_edit_on(), "консоль запретили — правка не действует");
        set_console_thread_override(Some(true));
        assert!(!set_free_edit(false));
        assert!(!free_edit_on());
        set_console_thread_override(None);
        set_thread_override(None);
    }
}
