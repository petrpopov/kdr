//! «Что уже употребляли в этой партии» — глобальное дерево имён `level_objects_data`, KDR-115.
//!
//! # Оригинал — дерево 1 `dword_710EE8` (`sub_57A760`)
//!
//! Процессный синглтон с RB-деревом ИМЁН — **одно на весь процесс, без деления по картам**.
//! Наполняет только клик-путь (`sub_57A960`, чей единственный вызывающий — `sub_56FE80`,
//! завершение употребления объекта кликом). Скриптовые `open()` (`PoL::DoorAct`) и
//! взрыв-`ForceOpen` дерево НЕ наполняют (KDR-132): катсценные двери переигрываются
//! триггерами `_doors.act`, взрывом открытые снова запираются.
//!
//! **Открытость между заходами НЕ переносится.** Файловая часть `levels.dat` пишется при
//! уходе с карты и читается при входе ТОЛЬКО при совпадении имени со скользящей секцией —
//! на нормальных перезаходах чтение мимо, восстановление фаз (`sub_524280` → `Entity::SetOpen`)
//! не исполняется, и обычная клик-открытая дверь запирается каждый заход — **[ВЕЩ]**, живой
//! тест владельца 2026-09-24 + наблюдение #4 (дверь к Сам-Ли),
//! `docs/audit/2026-09-24-map-state-doors-and-phase-reseed.md` §3. «Навсегда открытой» дверь
//! делают только счётчики `_doors.act` (`nturns = 1 & C > 0 : open`). Поэтому порт хранит
//! и восстанавливает при входе ровно одну половину — мемо «уже употреблено», на котором
//! коротит гейт употребления (`sub_566F50`/`sub_57A7F0`: вскрытая с ключом дверь открывается
//! снова без ключа, ящик отвечает «пусто» без повторного лута).
//!
//! `+400` (форсированное открытие) файлом не переносится — пишут его только
//! конструктор `sub_436100` (0) и `sub_4368E0` (1).
//!
//! # Порт
//!
//! Множество — thread-local на время запуска, по образцу [`crate::logic::kills`]
//! (`KILLS`): ключ — имя объекта в нижнем регистре. Чистит только новая игра
//! (`sub_579D50`); смена эпизода и обычные входы память не трогают (файловая
//! `levels.dat`-половина при смене эпизода стирается отдельно —
//! [`crate::logic::levels_dat::erase`]).

use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeSet;

/// Вся память процесса — одно глобальное множество употреблённых имён ≙ дерево 1
/// `dword_710EE8` (`sub_57A760`). ⭐ KDR-147 P9 волна 2: serde — синглтон целиком ЕСТЬ кусок
/// сейва `logic_objects_mgr` (проект `2026-09-20-saves-design.md` §1.1/§2.2, отступление
/// R-2: вместо пары `<слот>`+`levels.dat` память едет в самом сейве).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Memory {
    /// Имена употреблённых объектов (нижний регистр) — то, на что отвечает «already used»
    /// гейт употребления ([`crate::logic::doors::use_permission`] по
    /// [`crate::logic::doors::Doors::was_used`]).
    pub used: BTreeSet<String>,
}

impl Memory {
    /// Пустая память новой партии.
    #[must_use]
    pub fn new() -> Memory {
        Memory::default()
    }

    /// Ни одного употреблённого объекта.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.used.is_empty()
    }
}

thread_local! {
    static DOOR_MEMORY: RefCell<Option<Memory>> = const { RefCell::new(None) };
}

/// Do something with the door-memory singleton, starting an empty one first if nobody has.
///
/// # Panics
/// If called re-entrantly (a closure that calls `with` again). Nothing does.
pub fn with<R>(body: impl FnOnce(&mut Memory) -> R) -> R {
    DOOR_MEMORY.with(|cell| {
        let mut slot = cell.borrow_mut();
        body(slot.get_or_insert_with(Memory::default))
    })
}

/// Запущен ли синглтон в этом процессе/потоке — шов дисковой памяти
/// [`crate::logic::levels_dat`]: файл применяется, только пока состояние не тронуто.
#[doc(hidden)]
#[must_use]
pub fn is_started() -> bool {
    DOOR_MEMORY.with(|cell| cell.borrow().is_some())
}

/// Отметить объект употреблённым ≙ `sub_57A960` (insert-if-absent) в дереве 1 — ЕДИНСТВЕННЫЙ
/// писатель клик-употребление ([`crate::logic::doors::Doors::toggle`] из
/// `GameScene::apply_object_use`). Скриптовые `open()` (`GameScene::door`) и взрыв
/// (`force_open`) память НЕ пишут (KDR-132). Имя — глобальное, без карты: «used door_02»
/// с china_town действует на любом уровне с тем же именем объекта, как дерево оригинала.
pub fn record_used(name: &str) {
    with(|memory| {
        memory.used.insert(name.to_ascii_lowercase());
    });
}

/// Употреблён ли объект с этим именем в этой партии ≙ `sub_57A7F0(sub_57A760(), name)`.
#[must_use]
pub fn was_used(name: &str) -> bool {
    with(|memory| memory.used.contains(&name.to_ascii_lowercase()))
}

/// Снимок множества употреблённых имён — то, что читает вход на карту (восстановление
/// «already used» у реестра дверьей сцены, `sub_50FD80(0)`).
#[must_use]
pub fn used_names() -> BTreeSet<String> {
    with(|memory| memory.used.clone())
}

/// Вход в уровень (в том числе со сменой эпизода) память НЕ трогает: дерево 1 чистит только
/// новая игра (`sub_579D50`). Смена эпизода у оригинала пересоздаёт пустым лишь ФАЙЛ
/// `levels.dat` (`sub_5106E0`) — этим занимается [`crate::logic::levels_dat::erase`].
/// Сигнатура хранит аргумент места — документирует шину, код в нём не нуждается.
pub fn begin_level(_episode_changed: bool) {
    // Намеренно пусто: множество употреблений живёт всю партию.
}

/// ≙ `sub_579D50` на новой игре / `Kills::reset_for_new_game`: память пуста.
pub fn reset_for_new_game() {
    DOOR_MEMORY.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

/// Полный сброс — шов тестов (как [`crate::logic::kills::reset_for_tests`]).
pub fn reset_for_tests() {
    DOOR_MEMORY.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Множество имён глобально: ключ — само имя, в нижнем регистре; повтор — не копит.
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

    /// ⭐ «used door_02» с china_town действует на любом уровне с тем же именем объекта —
    /// у дерева 1 нет деления по картам (`sub_57A760`), единственный ключ — имя.
    #[test]
    fn used_memo_is_global_by_name() {
        reset_for_tests();
        // Употребление «на china_town»...
        record_used("door_02");
        // ...видно «на sewer» и «на h_house» — имя то же, партия та же.
        assert!(was_used("door_02"));
        assert_eq!(
            used_names(),
            ["door_02"].into_iter().map(str::to_owned).collect(),
            "снимок несёт ровно глобальное множество"
        );
    }

    /// Смена эпизода и обычный вход память НЕ стирают — только новая игра
    /// (`sub_579D50`); файловая половина (`levels.dat`) при смене эпизода стирается
    /// отдельно и к этому множеству отношения не имеет.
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
