//! YOLO mode: затеи порта «по фану», которых нет в оригинале ({ОТСТ решение владельца}).
//!
//! Общий выключатель — ключ `port.yolo.enabled` в `system.cfg` (по умолчанию `0`; окно Options, вкладка «YOLO»). Каждая YOLO-функция спрашивает [`enabled`] (или [`flag`] для своей галки) в месте применения: выключено — поведение в точности как у оригинала. Свои параметры функции лежат в том же файле ключами `port.yolo.*` и показываются на вкладке «YOLO».
use std::cell::Cell;

thread_local! {
    /// Подмена для тестов одного потока: `Some(true/false)` перекрывает ключ. В бою `None`.
    static OVERRIDE: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Включён ли YOLO mode прямо сейчас.
#[must_use]
pub fn enabled() -> bool {
    if let Some(forced) = OVERRIDE.with(Cell::get) {
        return forced;
    }
    crate::core::config::registry_flag(crate::core::config::YOLO_ENABLED_KEY)
}

/// Галка конкретной YOLO-функции: включена сама И включён YOLO mode.
#[must_use]
pub fn flag(key: &str) -> bool {
    enabled() && crate::core::config::registry_flag(key)
}

/// Шов тестов: закрепить ответ [`enabled`] для ТЕКУЩЕГО потока (`None` — снять).
pub fn set_thread_override(forced: Option<bool>) {
    OVERRIDE.with(|cell| cell.set(forced));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_by_default_and_the_override_wins() {
        set_thread_override(None);
        assert!(!enabled());
        set_thread_override(Some(true));
        assert!(enabled());
        set_thread_override(Some(false));
        assert!(!enabled());
        set_thread_override(None);
    }

    #[test]
    fn a_function_flag_needs_the_master_switch() {
        set_thread_override(Some(false));
        assert!(!flag(crate::core::config::HOVER_SOUNDS_KEY));
        set_thread_override(None);
    }

    #[test]
    fn the_key_is_registered_off() {
        assert_eq!(
            crate::core::config::registered_default(crate::core::config::YOLO_ENABLED_KEY),
            Some(crate::core::config::Setting::Int(0))
        );
    }
}
