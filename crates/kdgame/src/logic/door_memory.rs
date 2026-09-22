//! «Какие двери этой карты уже открыты» — сессионная память кампании, KDR-115.
//!
//! # Оригинал — `saves\levels.dat`, кусок `level_objects_data`
//!
//! Состояние карты между заходами оригинал держит в файле
//! `<профиль>\saves\levels.dat`, секция на имя карты, четыре именованных куска
//! (`sub_50FD80`, [ДИЗ] — `docs/audit/recon-revisit-phase-and-one-shot-triggers.md` §2.1–2.3):
//! пишется при уходе с карты (событие 0 спавнера), читается при входе (событие 1),
//! пересоздаётся пустым на новой игре и при смене эпизода (`sub_5106E0`).
//!
//! Двери живут в куске `level_objects_data` — процессном синглтоне `dword_710EE8`
//! (`sub_57A760`) с двумя RB-деревьями. Сериализация — `sub_57A810` [ДИЗ, idalib 2026-09-07]:
//!
//! * **запись**: по каждому имени дерева 1 — один байт `sub_522C10(имя)` =
//!   «фаза `DynObject+2200` найденной по имени сущности > 0.5», то есть «открыта»;
//! * **чтение**: по каждому имени дерева 1 — байт из потока → `sub_524280(имя, байт)`:
//!   найти сущность по имени и позвать `sub_4367F0` (`Entity::SetOpen`, слот 4) —
//!   булево `+8`, анимация и РЁБРА СЕТКИ восстанавливаются одним вызовом;
//!   сущности нет — байт выбрасывается (у порта: имени нет в реестре дверей —
//!   [`crate::logic::doors::Doors::set_open`] отвечает `None` и пропускается);
//! * **наполнение дерева 1** — `sub_57A960`, и у него ЕДИНСТВЕННЫЙ вызывающий во всём
//!   `.text`, `sub_56FE80` — завершение употребления объекта кликом. Скриптовые
//!   `open()` (`PoL::DoorAct`) и взрыв-`ForceOpen` дерево НЕ наполняют: клик-открытые
//!   двери между заходами помнит файл, скриптовые переоткрываются повтором триггеров
//!   (`Scripts/acts/_doors.act`: `nturns = N : open(X)`, ключевые — по счётчикам
//!   `on_use : inc`), взрывом открытые снова запираются.
//!
//! `+400` (форсированное открытие) файлом не переносится — пишут его только
//! конструктор `sub_436100` (0) и `sub_4368E0` (1).
//!
//! # Порт
//!
//! Сейв-системы нет (KDR-61), поэтому память — thread-local на время запуска, по образцу
//! [`crate::logic::kills`] (`KILLS`): ключ `(имя карты, имя двери)`, значение — «открыта»,
//! плюс имена употреблённых объектов (≈ дерево 1 и семантика `sub_566F50` «already used»).
//!
//! ⭐ **KDR-132 (аудит 2026-09-10-behavior-parity §9):** наполнение сужено до оригинального
//! набора событий — память пишут ТОЛЬКО клик-мутации (состояние `record_open` из
//! `apply_object_use` и `record_used`); скриптовые `open()` (`GameScene::door`) раньше
//! писались тоже — названное расхождение убрано: катсценная дверь на повторном входе стоит
//! запертой до положенного триггера (дверь бара). Взрыв (`force_open`) память не наполняет
//! — как у оригинала.

use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// Память одной карты: какие двери открыты и какие объекты уже употреблялись.
///
/// **`doors` не «список дверей карты», а список ТРОНУТЫХ**: имя попадает сюда в момент
/// первой мутации и переживает закрытие (`open = false` тоже запись) — так `levels.dat`
/// отличает «закрыта, потому что никто не трогал» от «закрыта, потому что закрыли».
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelMemory {
    /// Имя двери (нижний регистр, как ключ [`crate::logic::doors::Doors`]) → открыта?
    pub doors: BTreeMap<String, bool>,
    /// Имена употреблённых объектов ≙ дерево 1 `dword_710EE8` — то, на что отвечает
    /// «already used» гейта употребления ([`crate::logic::doors::use_permission`]).
    pub used: BTreeSet<String>,
}

impl LevelMemory {
    /// Пустая память новой карты.
    #[must_use]
    pub fn new() -> LevelMemory {
        LevelMemory::default()
    }

    /// Ни одной тронутой двери и ни одного употреблённого объекта.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.doors.is_empty() && self.used.is_empty()
    }
}

/// Вся память процесса — синглтон `dword_710EE8` целиком: карта → её [`LevelMemory`].
/// ⭐ KDR-147 P9 волна 2: serde — синглтон целиком ЕСТЬ кусок сейва `logic_objects_mgr`
/// (проект `2026-09-20-saves-design.md` §1.1/§2.2, отступление R-2: вместо пары
/// `<слот>`+`levels.dat` память карт едет в самом сейве).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Memory {
    pub levels: BTreeMap<String, LevelMemory>,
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

/// Записать состояние двери карты — upsert по `(карта, имя)`. Ровно один писатель на
/// каждую мутацию двери сцены — КЛИК-употребление ([`crate::logic::doors::Doors::toggle`]
/// из `GameScene::apply_object_use`): дерево 1 `levels.dat` наполняет только `sub_57A960`,
/// чей единственный вызывающий — `sub_56FE80`. Скриптовые `open()` (`GameScene::door`)
/// и взрыв (`force_open`) память НЕ пишут (KDR-132): катсценные двери переигрываются
/// триггерами, взрывом открытая снова запирается. Восстановление при входе через память
/// НЕ пишет (вызывает [`crate::logic::doors::Doors::set_open`] напрямую, мимо сцены).
pub fn record_open(level: &str, door: &str, open: bool) {
    with(|memory| {
        memory
            .levels
            .entry(level.to_owned())
            .or_default()
            .doors
            .insert(door.to_ascii_lowercase(), open);
    });
}

/// Отметить объект употреблённым ≙ `sub_57A960` (insert-if-absent) в дереве 1.
pub fn record_used(level: &str, door: &str) {
    with(|memory| {
        memory
            .levels
            .entry(level.to_owned())
            .or_default()
            .used
            .insert(door.to_ascii_lowercase());
    });
}

/// Снимок памяти одной карты — то, что читает вход на карту (`sub_50FD80(0)`).
#[must_use]
pub fn level_snapshot(level: &str) -> LevelMemory {
    with(|memory| {
        memory
            .levels
            .get(level)
            .cloned()
            .unwrap_or_else(LevelMemory::new)
    })
}

/// ≙ `Kills::begin_level`: смена эпизода пересоздаёт `levels.dat` пустым
/// (`sub_5106E0`, событие 1) — вся память дверей стирается.
pub fn begin_level(episode_changed: bool) {
    if episode_changed {
        DOOR_MEMORY.with(|cell| {
            *cell.borrow_mut() = None;
        });
    }
}

/// ≙ `sub_579D50` на новой игре / `Kills::reset_for_new_game`: вся память пуста.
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

    /// Запись и чтение по `(карта, дверь)`; чужая карта и чужая дверь не протекают.
    #[test]
    fn memory_is_keyed_by_level_and_door() {
        reset_for_tests();
        assert!(
            level_snapshot("h_house").is_empty(),
            "свежий синглтон пуст -- levels.dat новой игры"
        );

        record_open("h_house", "Door05", true);
        record_open("h_house", "door2", false);
        record_open("prison", "door_entr_01", true);

        let h_house = level_snapshot("h_house");
        assert_eq!(
            h_house.doors.get("door05"),
            Some(&true),
            "ключ в нижнем регистре"
        );
        assert_eq!(
            h_house.doors.get("door2"),
            Some(&false),
            "закрытие тоже запись"
        );
        assert_eq!(h_house.doors.len(), 2);
        assert_eq!(
            level_snapshot("prison").doors.get("door_entr_01"),
            Some(&true)
        );
        assert!(
            level_snapshot("china_town").is_empty(),
            "карта без записей -- пустая память, не чужая"
        );

        // Повторная мутация той же двери перезаписывает, а не копит.
        record_open("h_house", "door05", false);
        assert_eq!(level_snapshot("h_house").doors.get("door05"), Some(&false));
    }

    /// Употреблённые объекты копятся как множество (insert-if-absent, `sub_57A960`)
    /// и не мешают состоянию дверей.
    #[test]
    fn used_names_accumulate_as_a_set() {
        reset_for_tests();
        record_used("h_house", "door2");
        record_used("h_house", "Door2");
        record_used("h_house", "door05");
        let h_house = level_snapshot("h_house");
        assert_eq!(
            h_house.used.len(),
            2,
            "одно имя в двух регистрах -- одна запись"
        );
        assert!(h_house.used.contains("door2") && h_house.used.contains("door05"));
        assert!(h_house.doors.is_empty(), "used не пишет состояние двери");
    }

    /// Смена эпизода и новая игра стирают всё (`levels.dat` пересоздаётся пустым);
    /// обычный вход на карту память не трогает.
    #[test]
    fn episode_change_and_new_game_wipe_but_a_normal_entry_does_not() {
        reset_for_tests();
        record_open("h_house", "door05", true);
        record_used("h_house", "door2");

        begin_level(false);
        assert!(
            !level_snapshot("h_house").is_empty(),
            "обычный вход ничего не стирает"
        );

        begin_level(true);
        assert!(
            level_snapshot("h_house").is_empty(),
            "смена эпизода -- levels.dat пересоздаётся пустым"
        );

        record_open("h_house", "door05", true);
        reset_for_new_game();
        assert!(
            level_snapshot("h_house").is_empty(),
            "новая игра чистит всё"
        );
    }
}
