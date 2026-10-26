//! YOLO mode: затеи порта «по фану», которых нет в оригинале ({ОТСТ решение владельца}).
//!
//! Общий выключатель — ключ `port.yolo.enabled` в `system.cfg` (по умолчанию `0`; окно Options, вкладка «YOLO»). Каждая YOLO-функция спрашивает [`enabled`] (или [`flag`] для своей галки) в месте применения: выключено — поведение в точности как у оригинала. Свои параметры функции лежат в том же файле ключами `port.yolo.*`. Выключателю подчинены только опции вкладки «YOLO» (меняют механику); ключи `port.yolo.*`, переехавшие на обычные вкладки (вид, звук, удобство), его не спрашивают — имена ключей сохранены ради старых `port.cfg`.
use std::cell::{Cell, RefCell};

thread_local! {
    /// Подмена для тестов одного потока: `Some(true/false)` перекрывает ключ. В бою `None`.
    static OVERRIDE: Cell<Option<bool>> = const { Cell::new(None) };
    /// Подмена галок отдельных функций для тестов одного потока: ключ -> включена ли; перекрывает и выключатель, и реестр. В бою пуста.
    static FLAG_OVERRIDES: RefCell<Vec<(String, bool)>> = const { RefCell::new(Vec::new()) };
}

/// Включён ли YOLO mode прямо сейчас.
#[must_use]
pub fn enabled() -> bool {
    if let Some(forced) = OVERRIDE.with(Cell::get) {
        return forced;
    }
    crate::core::config::registry_flag(crate::core::config::YOLO_ENABLED_KEY)
}

/// Галка опции порта: включена сама и, если опция с вкладки YOLO (меняет механику, [`options::catalog::needs_yolo_switch`]), включён YOLO mode. Опции порта с обычных вкладок (вид, звук, удобство) выключателя не спрашивают.
#[must_use]
pub fn flag(key: &str) -> bool {
    if let Some(forced) = FLAG_OVERRIDES.with(|list| {
        list.borrow()
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, on)| *on)
    }) {
        return forced;
    }
    (!options::catalog::needs_yolo_switch(key) || enabled())
        && crate::core::config::registry_flag(key)
}

/// Шов тестов: закрепить ответ [`enabled`] для ТЕКУЩЕГО потока (`None` — снять).
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn set_thread_override(forced: Option<bool>) {
    OVERRIDE.with(|cell| cell.set(forced));
}

/// Шов тестов: закрепить галку функции `key` для ТЕКУЩЕГО потока (`None` — снять). Реестр процесса общий для потоков, поэтому тесты сцен включают функцию так, а не через него.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn set_thread_flag(key: &str, forced: Option<bool>) {
    FLAG_OVERRIDES.with(|list| {
        let mut list = list.borrow_mut();
        list.retain(|(name, _)| name != key);
        if let Some(on) = forced {
            list.push((key.to_owned(), on));
        }
    });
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

    /// Ключ вне вкладки YOLO (`system.video.lightmaps` = 1 по умолчанию и тестами не трогается) выключателя не спрашивает; ключ вкладки YOLO без выключателя галкой не считается.
    #[test]
    fn only_yolo_tab_flags_need_the_master_switch() {
        const ON_IN_REGISTRY: &str = "system.video.lightmaps";
        assert!(crate::core::config::registry_flag(ON_IN_REGISTRY));
        set_thread_override(Some(false));
        assert!(flag(ON_IN_REGISTRY));
        assert!(options::catalog::needs_yolo_switch("port.yolo.undo_move"));
        assert!(!flag("port.yolo.undo_move"));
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
