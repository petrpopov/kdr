//! «Что уже употребляли в этой партии»: глобальное дерево имён `level_objects_data`.
//!
//! # Оригинал: дерево 1 `dword_710EE8` (`sub_57A760`)
//!
//! Процессный синглтон с RB-деревом ИМЁН: **одно на процесс, без деления по картам**. Наполняет
//! только клик-путь (`sub_57A960`, единственный вызывающий `sub_56FE80`: завершение употребления
//! объекта кликом). Скриптовые `open()` (`PoL::DoorAct`) и взрыв-`ForceOpen` дерево НЕ наполняют:
//! катсценные двери переигрываются триггерами `_doors.act`, взорванные запираются снова.
//!
//! **Открытость между заходами НЕ переносится**: файловая часть `levels.dat` читается при входе
//! ТОЛЬКО при совпадении имени со скользящей секцией; на обычных перезаходах чтение мимо,
//! восстановление фаз (`sub_524280` → `Entity::SetOpen`) не исполняется, и клик-открытая дверь
//! запирается каждый заход: **{ВЕЩ}**, живой тест владельца 2026-09-24 + наблюдение #4 (дверь к
//! Сам-Ли), `docs/audit/2026-09-24-map-state-doors-and-phase-reseed.md` §3. «Навсегда открытой»
//! делают только счётчики `_doors.act` (`nturns = 1 & C > 0 : open`). Порт хранит ровно мемо «уже
//! употреблено», на котором коротит проверка (`sub_566F50`/`sub_57A7F0`: открытая с ключом дверь
//! открывается без ключа, ящик отвечает «пусто» без повторного лута). `+400` файлом не переносится:
//! пишут его только `sub_436100` (0) и `sub_4368E0` (1).
//!
//! **Доремастер 1.8 (`game.exe`) — иначе**: каталог секций у него верный, открытость переносится
//! ([`Memory::kept_open`], `crate::level::scene` модуль `kept_doors`).
//!
//! # Порт
//!
//! Thread-local на запуск, как [`crate::logic::kills`] (`KILLS`): ключ — имя объекта в нижнем
//! регистре. Чистит только новая игра (`sub_579D50`); файловая половина при смене эпизода стирается
//! отдельно ([`crate::logic::levels_dat::erase`]).

use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// Вся память процесса — одно глобальное множество употреблённых имён ≙ дерево 1 `dword_710EE8` (`sub_57A760`). serde: синглтон целиком ЕСТЬ кусок сейва `logic_objects_mgr` (проект `2026-09-20-saves-design.md` §1.1/§2.2, отступление R-2: вместо пары `<слот>`+`levels.dat` память едет в самом сейве).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Memory {
    /// Имена употреблённых объектов (нижний регистр): то, на что отвечает проверка «already used» ([`crate::logic::doors::use_permission`] по [`crate::logic::doors::Doors::was_used`]).
    pub used: BTreeSet<String>,
    /// Только `game.exe` доремастера 1.8: двери, открытые актом сцены (`ScriptSceneAPI`
    /// `sub_5B1690` тоже вставляет имя в множество `dword_6CDD88`, как клик `ObjectUseManager`
    /// слот 6 `sub_546550`); ключ `<карта>:<имя>`. У kdgame скриптовое `open()` памяти не пишет.
    #[serde(default)]
    pub scripted: BTreeSet<String>,
    /// Только `game.exe` 1.8: какие из запомненных объектов карты были ОТКРЫТЫ на уходе с неё —
    /// кусок `level_objects_data` секции карты в `levels.dat` (запись `sub_55B390(1)` →
    /// `sub_501400`: имя + байт «фаза > 0.5» `sub_516880`; чтение на входе — `sub_516B80(имя,
    /// байт)` ставит фазу). Карта → имена в нижнем регистре.
    #[serde(default)]
    pub kept_open: BTreeMap<String, BTreeSet<String>>,
}

impl Memory {
    /// Пустая память новой партии.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn new() -> Memory {
        Memory::default()
    }

    /// Ни одного употреблённого объекта.
    #[must_use]
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.used.is_empty()
    }
}

thread_local! {
    static DOOR_MEMORY: RefCell<Option<Memory>> = const { RefCell::new(None) };
    /// Карта, на которой сейчас играют: имена в [`Memory::used`] хранятся как `<карта>:<имя>`, чтобы одноимённые двери разных карт (`door_1`, `door05`) не считались одной и ключ с одной карты не открывал чужую дверь.
    static CURRENT_LEVEL: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Запоминает карту, чьи имена сейчас пишутся и читаются ([`record_used`], [`was_used`], [`used_names`]); зовёт загрузка уровня.
pub fn enter_level_map(level: &str) {
    CURRENT_LEVEL.with(|cell| *cell.borrow_mut() = level.to_ascii_lowercase());
}

/// Ключ записи: имя с префиксом текущей карты (пустая карта — имя как есть).
fn key_for(name: &str) -> String {
    CURRENT_LEVEL.with(|cell| {
        let level = cell.borrow();
        if level.is_empty() {
            name.to_ascii_lowercase()
        } else {
            format!("{level}:{}", name.to_ascii_lowercase())
        }
    })
}

/// Сделать что-то с синглтоном памяти дверей, сперва заведя пустой, если никто не завёл.
///
/// # Panics
/// При повторном входе (замыкание, снова зовущее `with`). Никто так не делает.
pub fn with<R>(body: impl FnOnce(&mut Memory) -> R) -> R {
    DOOR_MEMORY.with(|cell| {
        let mut slot = cell.borrow_mut();
        body(slot.get_or_insert_with(Memory::default))
    })
}

/// Запущен ли синглтон в этом процессе/потоке: шов дисковой памяти [`crate::logic::levels_dat`]: файл применяется, только пока состояние не тронуто.
#[doc(hidden)]
#[must_use]
pub fn is_started() -> bool {
    DOOR_MEMORY.with(|cell| cell.borrow().is_some())
}

/// Отметить объект употреблённым ≙ `sub_57A960` (insert-if-absent) в дереве 1: ЕДИНСТВЕННЫЙ писатель, клик-употребление ([`crate::logic::doors::Doors::toggle`] из `GameScene::apply_object_use`). Скриптовые `open()` (`GameScene::door`) и взрыв (`force_open`) память НЕ пишут.
/// Имя ключуется картой ([`enter_level_map`]): «used door_02» с china_town не действует на другой карте с тем же именем объекта.
pub fn record_used(name: &str) {
    let key = key_for(name);
    with(|memory| {
        memory.used.insert(key);
    });
}

/// Употреблён ли объект с этим именем в этой партии ≙ `sub_57A7F0(sub_57A760(), name)`.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub fn was_used(name: &str) -> bool {
    let key = key_for(name);
    with(|memory| memory.used.contains(&key))
}

/// Снимок множества употреблённых имён: то, что читает вход на карту (восстановление «already used» у реестра дверей сцены, `sub_50FD80(0)`).
#[must_use]
pub fn used_names() -> BTreeSet<String> {
    let prefix = key_for("");
    with(|memory| {
        memory
            .used
            .iter()
            .filter_map(|key| {
                if prefix.is_empty() {
                    (!key.contains(':')).then_some(key.as_str())
                } else {
                    key.strip_prefix(&prefix)
                }
            })
            .map(str::to_owned)
            .collect()
    })
}

/// Отметить дверь, открытую актом сцены 1.8 (`sub_5B1690`): она, как кликнутая, войдёт в
/// [`keep_open_on_leave`]. Ключ — текущая карта ([`enter_level_map`]).
pub fn record_scripted_open(name: &str) {
    let key = key_for(name);
    with(|memory| {
        memory.scripted.insert(key);
    });
}

/// Имена объектов текущей карты, чью открытость `game.exe` 1.8 запоминает на уходе: множество
/// `dword_6CDD88` = употреблённые кликом, открытые сценой и прочитанные из файла на входе.
#[must_use]
pub fn remembered_names() -> BTreeSet<String> {
    let prefix = key_for("");
    let level = current_level();
    let mut names = used_names();
    with(|memory| {
        names.extend(
            memory
                .scripted
                .iter()
                .filter_map(|key| key.strip_prefix(&prefix))
                .map(str::to_owned),
        );
        if let Some(kept) = memory.kept_open.get(&level) {
            names.extend(kept.iter().cloned());
        }
    });
    names
}

/// Уход с карты (`game.exe` 1.8): запомнить, какие из [`remembered_names`] сейчас открыты.
/// Прежний список карты заменяется целиком — как секция карты в файле.
pub fn keep_open_on_leave(open: BTreeSet<String>) {
    let level = current_level();
    with(|memory| {
        memory.kept_open.insert(level, open);
    });
}

/// Вход на карту (`game.exe` 1.8): что открыть на свежей сборке ([`keep_open_on_leave`]).
#[must_use]
pub fn kept_open_names() -> BTreeSet<String> {
    let level = current_level();
    with(|memory| memory.kept_open.get(&level).cloned().unwrap_or_default())
}

fn current_level() -> String {
    CURRENT_LEVEL.with(|cell| cell.borrow().clone())
}

/// Вход в уровень (в том числе со сменой эпизода) память НЕ трогает: дерево 1 чистит только новая игра (`sub_579D50`). Смена эпизода у оригинала пересоздаёт пустым лишь ФАЙЛ `levels.dat` (`sub_5106E0`): этим занимается [`crate::logic::levels_dat::erase`]. Сигнатура хранит аргумент места: документирует шину, код в нём не нуждается.
pub fn begin_level(episode_changed: bool) {
    // Множество употреблений живёт всю партию. Открытость карт 1.8 — содержимое ФАЙЛА
    // `levels.dat`, который смена эпизода пересоздаёт пустым (`sub_55B2A0`, событие 1).
    if episode_changed {
        with(|memory| {
            memory.kept_open.clear();
            memory.scripted.clear();
        });
    }
}

/// ≙ `sub_579D50` на новой игре / `Kills::reset_for_new_game`: память пуста.
pub fn reset_for_new_game() {
    DOOR_MEMORY.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

/// Полный сброс: шов тестов (как [`crate::logic::kills::reset_for_tests`]).
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn reset_for_tests() {
    DOOR_MEMORY.with(|cell| {
        *cell.borrow_mut() = None;
    });
    CURRENT_LEVEL.with(|cell| cell.borrow_mut().clear());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Множество имён глобально: ключ — само имя в нижнем регистре; повтор не копит.
    #[test]
    fn used_names_accumulate_as_one_global_set() {
        reset_for_tests();
        assert!(
            with(|memory| memory.is_empty()),
            "свежий синглтон пуст -- дерево 1 новой игры"
        );
        record_used("door_02");
        record_used("Door_02");
        record_used("bmachine");
        with(|memory| {
            assert_eq!(
                memory.used.len(),
                2,
                "одно имя в двух регистрах -- одна запись"
            );
            assert!(memory.used.contains("door_02") && memory.used.contains("bmachine"));
        });
        assert!(was_used("DOOR_02"), "проверка тоже в нижнем регистре");
        assert!(!was_used("poster_05"), "чужого имени нет");
    }

    /// «used door_02» с china_town НЕ действует на другой карте с тем же именем объекта: ключ записи несёт карту, иначе ключ с одной карты открывал чужую дверь.
    #[test]
    fn used_memo_is_keyed_by_map() {
        reset_for_tests();
        enter_level_map("china_town");
        record_used("door_02");
        assert!(was_used("door_02"));
        enter_level_map("sewer");
        assert!(
            !was_used("door_02"),
            "на другой карте та же дверь не использована"
        );
        assert!(used_names().is_empty());
        enter_level_map("china_town");
        assert_eq!(
            used_names(),
            ["door_02"].into_iter().map(str::to_owned).collect(),
            "вернулись -- память на месте"
        );
    }

    /// 1.8: открытые на уходе двери карты возвращаются на входе в неё же; чужая карта их не видит;
    /// смена эпизода (пустой `levels.dat`) их забывает.
    #[test]
    fn doors_kept_open_return_to_their_own_map_until_the_episode_changes() {
        reset_for_tests();
        enter_level_map("china_town");
        record_used("door_02");
        record_scripted_open("Door_05");
        assert_eq!(
            remembered_names(),
            ["door_02", "door_05"]
                .into_iter()
                .map(str::to_owned)
                .collect()
        );
        keep_open_on_leave(["door_02".to_owned()].into_iter().collect());
        enter_level_map("freezone");
        assert!(kept_open_names().is_empty());
        enter_level_map("china_town");
        assert_eq!(
            kept_open_names(),
            ["door_02"].into_iter().map(str::to_owned).collect()
        );
        begin_level(false);
        assert!(!kept_open_names().is_empty(), "обычный вход не стирает");
        begin_level(true);
        assert!(kept_open_names().is_empty(), "смена эпизода стирает");
    }

    /// Смена эпизода и обычный вход память НЕ стирают, только новая игра (`sub_579D50`); файловая половина (`levels.dat`) при смене эпизода стирается отдельно и к этому множеству отношения не имеет.
    #[test]
    fn episode_change_and_a_normal_entry_do_not_wipe_but_a_new_game_does() {
        reset_for_tests();
        record_used("door_02");

        begin_level(false);
        begin_level(true);
        assert!(
            was_used("door_02"),
            "входы и смена эпизода множество держат"
        );

        reset_for_new_game();
        assert!(with(|memory| memory.is_empty()), "новая игра чистит всё");
    }
}
