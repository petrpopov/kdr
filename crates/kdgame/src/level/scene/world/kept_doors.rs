//! Открытые двери между заходами на карту — только доремастер 1.8 (`game.exe`).
//!
//! # `game.exe` 1.8 {ДИЗ}
//!
//! Множество имён `dword_6CDD88` наполняют клик-употребление (`ObjectUseManager` слот 6,
//! `sub_546550`) и открытие двери сценой (`ScriptSceneAPI`, `sub_5B1690`). Уход с карты пишет
//! секцию карты в `saves\levels.dat`: кусок `level_objects_data` = имя + байт «фаза > 0.5»
//! (`sub_55B390(1)` → `sub_501400`, байт — `sub_516880`). Вход читает секцию своей карты
//! (`sub_55B390(0)`) и ставит фазу каждому имени (`sub_516B80` → `sub_4AFFF0(объект, байт, 0)`):
//! открытая дверь остаётся открытой навсегда. Тот же кусок несёт второе множество — РАЗРУШЕННЫЕ
//! имена `dword_6CDD90` (взрыв `sub_4A80A0` → `DamagerImp::DSBridge` слот 2 `sub_518CC0` →
//! `sub_5015A0`: имя уходит из открытых в разрушенные); вход по каждому зовёт `sub_4AA0D0` —
//! открыть клетки (`sub_4A8EB0(1.0)`) и стереть объект из реестра сцены (`sub_4AA800` →
//! деструктор `DynObject` `sub_4AFC10`). Порт: [`crate::logic::destroyed_memory`] (взорванные
//! двери пишет `GameScene::blow_doors_open` только на 1.8). Каталог секций пишется верно: 4 байта значения и
//! имя с нулём (`sub_519710`: `0x51972B push 4`, `0x519744 inc eax`), читается так же
//! (`sub_5194B0`).
//!
//! # kdgame (ремастер, ВЗ) — иначе
//!
//! Писатель каталога `sub_524390` пишет 16 байт значения, читатель `sub_524090` — 4: имя карты
//! на входе не совпадает, секция не читается, и клик-открытая дверь запирается каждый заход
//! ([`crate::logic::door_memory`]). «Навсегда открытые» двери ремастера — триггеры данных
//! `_doors.act`. Поэтому механизм ниже включается только на данных 1.8
//! ([`crate::core::game_dir::GameKind::PreRemaster18`]).

use crate::level::scene::*;

impl GameScene {
    /// Данные этой сцены — доремастер 1.8 (`game.exe`): у него секции `levels.dat` читаются на
    /// входе, и открытые двери, и взорванные объекты переживают уход с карты.
    pub(in crate::level::scene) fn keeps_doors_open(&self) -> bool {
        self.level.assets.game() == crate::core::game_dir::GameKind::PreRemaster18
    }

    /// Уход с карты (1.8): какие из запомненных объектов карты сейчас открыты
    /// ([`crate::logic::door_memory::keep_open_on_leave`]). «Открыт» — флаг двери или фаза за
    /// половиной, как байт `sub_516880` (`фаза > 0.5`).
    pub(in crate::level::scene) fn remember_open_doors_on_leave(&self) {
        if !self.keeps_doors_open() {
            return;
        }
        let clock = self.world.clock_seconds;
        // Разрушенное имя `sub_5015A0` (из `sub_518CC0`) переносит из множества открытых
        // `dword_6CDD88` в множество разрушенных `dword_6CDD90`: открытым оно не пишется.
        let destroyed = crate::logic::destroyed_memory::names_for(&self.level.name);
        let open: std::collections::BTreeSet<String> =
            crate::logic::door_memory::remembered_names()
                .into_iter()
                .filter(|name| !destroyed.contains(name))
                .filter(|name| {
                    self.objects.doors.get(name).is_some_and(|door| door.open)
                        || self
                            .objects
                            .doors
                            .phase(name, clock)
                            .is_some_and(|phase| phase > 0.5)
                })
                .collect();
        if !open.is_empty() {
            eprintln!(
                "kdrport level {}: {} door(s) stay open for the next visit (levels.dat \
                 level_objects_data, sub_501400): {open:?}",
                self.level.name,
                open.len()
            );
        }
        crate::logic::door_memory::keep_open_on_leave(open);
    }

    /// Вход на карту (1.8): открыть на свежей сборке двери, открытые на прошлом уходе
    /// (`sub_516B80`). Тот же `set_open`, каким сейв ставит записанные фазы.
    pub(in crate::level::scene) fn restore_kept_open_doors(&mut self) {
        if !self.keeps_doors_open() {
            return;
        }
        let names = crate::logic::door_memory::kept_open_names();
        if names.is_empty() {
            return;
        }
        let now = self.world.clock_seconds;
        let Some(sealed) = self.world.sealed_grid.as_mut() else {
            return;
        };
        let grid = sealed.door_edges_mut();
        let mut opened = Vec::new();
        for name in &names {
            if self.objects.doors.set_open(name, grid, true, now).is_some() {
                opened.push(name.as_str());
            }
        }
        // Зона хода заливалась против запертого мира — открытие дверей её ломает.
        self.overlay.anchored = None;
        eprintln!(
            "kdrport level {}: {} door(s) open as left last visit (levels.dat level_objects_data, \
             sub_516B80): {opened:?}",
            self.level.name,
            opened.len()
        );
    }
}
