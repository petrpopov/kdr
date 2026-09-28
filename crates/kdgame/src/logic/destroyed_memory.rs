//! «Что уже разрушено» — память разрушений между заходами на карту, §A6(п.19) аудита
//! 2026-09-28.
//!
//! # Оригинал
//!
//! Флаг `+400` («разрушен/форсированно открыт») живёт на записи сущности карты и умирает
//! вместе с ней при уходе; переживает уход ТОЛЬКО дисковая половина — `levels.dat`
//! (секция НА ИМЯ КАРТЫ, кусок `level_objects_data`), чтение при входе — класс
//! `sub_436BF0`. Поэтому квест Мору «открывает» внутреннюю дверь `depot01a` скриптовым
//! `destruct(depot01a)` — и у оригинала при возврате на карту дверь ОСТАЁТСЯ
//! разрушенной.
//!
//! # Порт
//!
//! Две половины, как у [`crate::logic::door_memory`]:
//!
//! * **память процесса** — thread-local на весь запуск, ПО КАРТАМ (ключ — имя карты):
//!   имена размещений повторяются между картами (`CartonBox_02` есть и на `h_house`, и
//!   на `china_town`), глобальное множество ломало бы чужие карты;
//! * **диск** — кусок `destroyed` файла [`crate::logic::levels_dat`] (формат v3): пишется
//!   при уходе с карты, читается при входе «свежим процессом» — как куски
//!   kills/дверей.
//!
//! Чистит только новая игра (вместе с [`crate::logic::kills`] и
//! [`crate::logic::door_memory`]); смена эпизода и обычные входы память не трогают.
//!
//! Пишут разрушения оба тракта сцены — взрыв/пуля
//! ([`crate::level::scene::GameScene::destroy_object`]) и скриптовый `destruct(X)`
//! ([`crate::level::scene::GameScene::destruct`]); применяет вход на карту
//! ([`crate::level::scene::GameScene::restore_destroyed_objects`]): флаг `+400`, скрытый
//! меш, открытые рёбра, мемо «уже употреблено».

use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// Память процесса: карта → множество разрушенных на ней имён (нижний регистр).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Memory {
    /// Ключ — имя карты в нижнем регистре (как секции `levels.dat` оригинала).
    pub destroyed: BTreeMap<String, BTreeSet<String>>,
}

impl Memory {
    /// Пустая память новой партии.
    #[must_use]
    pub fn new() -> Memory {
        Memory::default()
    }

    /// Ни одного разрушения.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.destroyed.is_empty()
    }
}

thread_local! {
    static DESTROYED_MEMORY: RefCell<Option<Memory>> = const { RefCell::new(None) };
}

/// Работа с синглтоном памяти, при первом касании — пустой.
///
/// # Panics
/// При реентерабельном вызове (замыкание зовёт `with` снова). Таких нет.
pub fn with<R>(body: impl FnOnce(&mut Memory) -> R) -> R {
    DESTROYED_MEMORY.with(|cell| {
        let mut slot = cell.borrow_mut();
        body(slot.get_or_insert_with(Memory::default))
    })
}

/// Запущен ли синглтон в этом процессе/потоке — шов дисковой памяти
/// [`crate::logic::levels_dat`]: файл применяется, только пока состояние не тронуто.
#[doc(hidden)]
#[must_use]
pub fn is_started() -> bool {
    DESTROYED_MEMORY.with(|cell| cell.borrow().is_some())
}

/// Записать разрушение: `destruct`/взрыв сломали объект `name` на карте `level`.
pub fn record_destroyed(level: &str, name: &str) {
    with(|memory| {
        memory
            .destroyed
            .entry(level.to_ascii_lowercase())
            .or_default()
            .insert(name.to_ascii_lowercase());
    });
}

/// Разрушен ли объект `name` на карте `level` в этой партии.
#[must_use]
pub fn was_destroyed(level: &str, name: &str) -> bool {
    with(|memory| {
        memory
            .destroyed
            .get(&level.to_ascii_lowercase())
            .is_some_and(|names| names.contains(&name.to_ascii_lowercase()))
    })
}

/// Имена, разрушенные на карте `level`, — то, что читает вход на карту
/// (восстановление флагов/мешей/рёбер свежей сборки).
#[must_use]
pub fn names_for(level: &str) -> BTreeSet<String> {
    with(|memory| {
        memory
            .destroyed
            .get(&level.to_ascii_lowercase())
            .cloned()
            .unwrap_or_default()
    })
}

/// Вход в уровень память НЕ трогает: чистит только новая игра. Сигнатура хранит аргумент
/// места — та же шина, что у [`crate::logic::door_memory::begin_level`].
pub fn begin_level(_episode_changed: bool) {
    // Намеренно пусто.
}

/// Новая игра: память пуста (≙ `sub_579D50`-класс, рядом с
/// [`crate::logic::kills::Kills::reset_for_new_game`]).
pub fn reset_for_new_game() {
    DESTROYED_MEMORY.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

/// Полный сброс — шов тестов.
pub fn reset_for_tests() {
    DESTROYED_MEMORY.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destroyed_names_are_per_map() {
        reset_for_tests();
        record_destroyed("h_house", "cartonbox_02");
        assert!(was_destroyed("h_house", "CartonBox_02"));
        // То же имя на другой карте НЕ разрушено: памяти карт раздельны, как секции
        // levels.dat оригинала.
        assert!(!was_destroyed("china_town", "CartonBox_02"));
        reset_for_tests();
    }

    #[test]
    fn new_game_clears_the_memory() {
        reset_for_tests();
        record_destroyed("freezone", "depot01a");
        reset_for_new_game();
        assert!(names_for("freezone").is_empty());
        reset_for_tests();
    }
}
