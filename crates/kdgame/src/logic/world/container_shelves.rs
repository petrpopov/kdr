//! Содержимое контейнеров: по полке на каждый контейнер каждой карты.
//!
//! # Оригинал
//!
//! Окно-хранилище `StoreBoxGround2` (`dword_710C3C`) одно на процесс, но ЕГО вектор — разделяемая
//! ссылка на запись менеджера `dword_7112F0` (`sub_5C5270`): `std::map` от строки `<карта>:<имя>`
//! (`sub_5C5280`: имя, не начинающееся с `$`, получает префикс текущей карты и `:`) к полке.
//! `sub_5C4A50` ищет ключ; нашла — отдаёт ту же полку (остаток после взятого), не нашла — строит из
//! `storage items(<набор>)` и вставляет (`sub_5C4920`). Хвост окна `sub_5729A0` сперва спрашивает
//! `sub_5C5130` («ключ уже есть?») и только при «нет» даёт опыт `storage experience(N)`: опыт и
//! набор — один раз на контейнер карты, повторное вскрытие показывает остаток. {ДИЗ 0x5729A0,
//! 0x5C4A50, 0x5C5130, 0x5C5280}
//!
//! # Порт
//!
//! Thread-local на запуск, как [`crate::logic::door_memory`]; чистит только новая игра. В сейв едет
//! целиком (`SaveDepot::shelves`).

use crate::logic::carried::Carried;
use std::cell::RefCell;
use std::collections::BTreeMap;

thread_local! {
    static SHELVES: RefCell<BTreeMap<String, Vec<Carried>>> = const { RefCell::new(BTreeMap::new()) };
}

/// Ключ менеджера `sub_5C5280`: `<карта>:<имя>` в нижнем регистре.
#[must_use]
pub fn key(level: &str, name: &str) -> String {
    format!(
        "{}:{}",
        level.to_ascii_lowercase(),
        name.to_ascii_lowercase()
    )
}

/// Есть ли уже полка этого контейнера (`sub_5C5130`).
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn exists(key: &str) -> bool {
    SHELVES.with(|shelves| shelves.borrow().contains_key(key))
}

/// Остаток полки (копия) или `None`, если контейнер ещё не вскрывали.
#[must_use]
pub fn get(key: &str) -> Option<Vec<Carried>> {
    SHELVES.with(|shelves| shelves.borrow().get(key).cloned())
}

/// Записать полку (вставка или перезапись остатка).
pub fn put(key: &str, items: Vec<Carried>) {
    SHELVES.with(|shelves| {
        shelves.borrow_mut().insert(key.to_owned(), items);
    });
}

/// Все полки: то, что уходит в сейв.
#[must_use]
pub fn all() -> BTreeMap<String, Vec<Carried>> {
    SHELVES.with(|shelves| shelves.borrow().clone())
}

/// Заменить все полки (загрузка сейва).
pub fn replace_all(all: BTreeMap<String, Vec<Carried>>) {
    SHELVES.with(|shelves| *shelves.borrow_mut() = all);
}

/// Новая игра: полок нет.
pub fn reset_for_new_game() {
    SHELVES.with(|shelves| shelves.borrow_mut().clear());
}

/// Полный сброс: шов тестов.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn reset_for_tests() {
    reset_for_new_game();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ключ несёт карту: одноимённые контейнеры разных карт не делят полку.
    #[test]
    fn the_key_carries_the_level() {
        reset_for_tests();
        put(&key("h_house", "Safe_01"), vec![Carried::Money(Some(5))]);
        assert!(exists(&key("H_HOUSE", "safe_01")));
        assert!(!exists(&key("china_town", "safe_01")));
        reset_for_new_game();
        assert!(!exists(&key("h_house", "safe_01")));
    }
}
