//! «Что уже разрушено»: память разрушений между заходами на карту.
//!
//! # Оригинал
//!
//! Флаг `+400` («разрушен/форсированно открыт») живёт на записи сущности и умирает с ней при уходе;
//! переживает ТОЛЬКО дисковая половина `levels.dat` (секция НА ИМЯ КАРТЫ, кусок
//! `level_objects_data`; чтение при входе — класс `sub_436BF0`). Поэтому квест Мору «открывает»
//! дверь `depot01a` скриптовым `destruct(depot01a)`, и при возврате она остаётся разрушенной.
//!
//! # Порт
//!
//! Две половины, как у [`crate::logic::door_memory`]:
//!
//! * **память процесса**: thread-local на запуск, ПО КАРТАМ (имена повторяются: `CartonBox_02` есть
//!   на `h_house` и `china_town`; глобальное множество ломало бы чужие карты);
//! * **диск**: кусок `destroyed` [`crate::logic::levels_dat`] (v3): пишется при уходе, читается при
//!   входе «свежим процессом», как kills/двери.
//!
//! Чистит только новая игра (с [`crate::logic::kills`] и [`crate::logic::door_memory`]). Пишут оба
//! тракта сцены: взрыв/пуля (`crate::level::scene::GameScene::destroy_object`) и `destruct(X)`
//! (`crate::level::scene::GameScene::destruct`); при входе применяет
//! `crate::level::scene::GameScene::restore_destroyed_objects` (флаг `+400`, скрытый меш,
//! открытые рёбра, мемо).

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
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn new() -> Memory {
        Memory::default()
    }
}

thread_local! {
    static DESTROYED_MEMORY: RefCell<Option<Memory>> = const { RefCell::new(None) };
}

/// Работа с синглтоном памяти, при первом касании пустым.
///
/// # Panics
/// При реентерабельном вызове (замыкание зовёт `with` снова). Таких нет.
pub fn with<R>(body: impl FnOnce(&mut Memory) -> R) -> R {
    DESTROYED_MEMORY.with(|cell| {
        let mut slot = cell.borrow_mut();
        body(slot.get_or_insert_with(Memory::default))
    })
}

/// Запущен ли синглтон в этом процессе/потоке: шов дисковой памяти [`crate::logic::levels_dat`]: файл применяется, только пока состояние не тронуто.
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
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn was_destroyed(level: &str, name: &str) -> bool {
    with(|memory| {
        memory
            .destroyed
            .get(&level.to_ascii_lowercase())
            .is_some_and(|names| names.contains(&name.to_ascii_lowercase()))
    })
}

/// Имена, разрушенные на карте `level`: то, что читает вход на карту (восстановление флагов/мешей/рёбер свежей сборки).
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

/// Вход в уровень память НЕ трогает: чистит только новая игра. Исключение — доремастер 1.8
/// (`forget_all` = смена эпизода на данных 1.8): у `game.exe` разрушенное хранит только файл
/// `levels.dat` (множество `dword_6CDD90` куска `level_objects_data`), а смена эпизода
/// пересоздаёт его пустым (`sub_55B2A0` событие 1) — как [`crate::logic::door_memory::begin_level`]
/// забывает `kept_open`.
pub fn begin_level(forget_all: bool) {
    if forget_all {
        with(|memory| memory.destroyed.clear());
    }
}

/// Новая игра: память пуста (≙ класс `sub_579D50`, рядом с [`crate::logic::kills::Kills::reset_for_new_game`]).
pub fn reset_for_new_game() {
    DESTROYED_MEMORY.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

/// Полный сброс: шов тестов.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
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
        // То же имя на другой карте НЕ разрушено: памяти карт раздельны, как секции levels.dat оригинала.
        assert!(!was_destroyed("china_town", "CartonBox_02"));
        reset_for_tests();
    }

    /// Обычный вход память держит; смена эпизода на данных 1.8 (`forget_all`) — стирает, как
    /// пустой `levels.dat` `game.exe`.
    #[test]
    fn only_a_preremaster_episode_change_forgets_the_destroyed() {
        reset_for_tests();
        record_destroyed("prison", "door_entr_01");
        begin_level(false);
        assert!(was_destroyed("prison", "door_entr_01"));
        begin_level(true);
        assert!(names_for("prison").is_empty());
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
