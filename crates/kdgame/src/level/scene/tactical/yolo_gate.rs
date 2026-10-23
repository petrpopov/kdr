//! Тактика: проверка галок YOLO-функций тактического слоя (отмена хода, «подвинуть»).
//!
//! Тонкая обёртка над [`crate::core::yolo::flag`] со швом для тестов: реестр настроек один на процесс, а тесты идут потоками, поэтому «галка включена» подменяется ПО ПОТОКУ, не записью в общий реестр.
//! ⛔ Замок реестра нереентрантный: [`yolo_on`] нельзя звать из кода, который уже держит его.

/// Включена ли YOLO-функция с галкой `key` (общий выключатель и своя галка).
#[must_use]
pub(in crate::level::scene) fn yolo_on(key: &str) -> bool {
    #[cfg(test)]
    if let Some(forced) = test_flags::forced(key) {
        return forced;
    }
    crate::core::yolo::flag(key)
}

/// Шов тестов: закрепить ответ [`yolo_on`] для ключа в ТЕКУЩЕМ потоке (`None` — снять).
#[cfg(test)]
pub(in crate::level::scene) fn set_test_flag(key: &'static str, forced: Option<bool>) {
    test_flags::set(key, forced);
}

#[cfg(test)]
mod test_flags {
    use std::cell::RefCell;

    thread_local! {
        static FORCED: RefCell<Vec<(&'static str, bool)>> = const { RefCell::new(Vec::new()) };
    }

    pub(super) fn forced(key: &str) -> Option<bool> {
        FORCED.with(|list| {
            list.borrow()
                .iter()
                .find_map(|(name, on)| (*name == key).then_some(*on))
        })
    }

    pub(super) fn set(key: &'static str, forced: Option<bool>) {
        FORCED.with(|list| {
            let mut list = list.borrow_mut();
            list.retain(|(name, _)| *name != key);
            if let Some(on) = forced {
                list.push((key, on));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::core::config::{registered_default, Setting};
    use options::catalog::{Kind, OPTIONS};

    /// Каждый YOLO-флажок окна настроек по умолчанию выключен в реестре игры: без галки игра ведёт себя как оригинал.
    #[test]
    fn every_yolo_switch_is_off_by_default() {
        let switches: Vec<&str> = OPTIONS
            .iter()
            .filter(|def| def.key.starts_with("port.yolo.") && def.kind == Kind::Bool)
            .map(|def| def.key)
            .collect();
        assert!(!switches.is_empty(), "в каталоге нет ни одного YOLO-флажка");
        for key in switches {
            assert_eq!(registered_default(key), Some(Setting::Int(0)), "{key}");
        }
    }
}
