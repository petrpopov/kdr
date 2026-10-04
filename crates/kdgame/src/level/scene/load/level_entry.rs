//! Загрузка уровня: выбор героя при входе, рассылка «уровень загружен», журнал состава.

use crate::level::scene::*;

impl GameScene {
    /// ≙ `sub_56EA70`, вызывается из слота 11 `UsualSpawner` (`sub_54DD60`) сообщением `5`, когда тела уровня расставлены: **уровень никогда не входится с пустым выделением.** Оригинал пробует по порядку: первое тело стороны `4` с собственным флагом «было выделено», то же для экипированной техники, затем `sub_56B8F0(0)` — первый портрет, то есть первый боец отряда. У порта флага нет (между уровнями ничего не переживает), и шаги 1–2 честно сворачиваются в шаг 3.
    /// ⛔ Старая формулировка доки [`World::selected`] «оригинал тоже стартует без выделения» была ложной: из-за неё уровень открывался с камерой на высоте карты и без бойца под ней.
    /// Всё остальное в выделении верно и не тронуто: кольцо ходов выделение не трогает (форма игры не подписчик шины ходов), смерть выделенного тела снимает выделение без выбора преемника.
    pub(in crate::level::scene) fn select_on_level_entry(&mut self) {
        let Some(index) = self.squad_member_index(1) else {
            return;
        };
        self.select(index);
        if let Some(position) = self.try_body(index).map(|placement| placement.position) {
            // Наведение СРАЗУ, а не перелётом за `0.2 с`. Сторона и точка от этого не зависят — их один раз выбирает поиск `sub_4939E0`; отличается лишь первая пятая секунды. У оригинала камера в этот момент там, где её оставила предыдущая карта (на первом уровне запуска — в начале координат, `Camera::ENGINE_START_POSE`), и он честно пролетает это расстояние; порт позу между картами не переносит, и честный пролёт через карту на каждом заходе не был бы «как в оригинале». Заодно у кадра №1 сразу верная камера — от неё считается попадание курсора.
            self.center_camera_on_body_over(position, 0.0);
        }
    }

    /// Одна строка на расставленное тело: номер, имя, сторона, гекс, мировая позиция, оружие, МП. Номер тот же, что во всех последующих строках (`MOVE body #7`, `still holding: #7:...`), так что таблица возвращает их на карту.
    pub(in crate::level::scene) fn log_population_roster(&self) {
        eprintln!(
            "\n================ ROSTER: {} bodies on {} ================",
            self.bodies().count(),
            self.level.name,
        );
        for (index, placement) in self.bodies_on_map() {
            let armed = if Self::body_weapon(placement, &self.level.item_tables).is_some() {
                "armed"
            } else {
                "unarmed"
            };
            let hp = placement
                .health
                .map_or_else(|| "-".to_owned(), |health| health.current.to_string());
            eprintln!(
                "  #{index:<3} {:<18} {:<10} {:<9} hex {:<6} ({:>7.1},{:>7.1},{:>6.1}) \
                 facing {:>6.1} deg  hp {hp:<4} mp {:<4} {armed}",
                placement.sys_name,
                placement.team,
                format!("{:?}", placement.section),
                placement.hex,
                placement.position[0],
                placement.position[1],
                placement.position[2],
                placement.facing_degrees,
                placement
                    .current_mp
                    .map_or_else(|| "-".to_owned(), |mp| mp.to_string()),
            );
        }
        eprintln!();
    }

    /// `sub_50F780(3, 0)` и событие `0xF` менеджеру — третий и четвёртый шаги загрузки; `[ДИЗ
    /// 0x50F78B..0x50F7D4]` — рассылка КАЖДОЙ записи по её собственной шине:
    ///
    /// ```text
    /// 0x50f78b  push 0x3b0000 / push 0xff / push 0x700
    /// 0x50f7d0  mov ecx, dword ptr [ecx]   ; ⚠️ получатель -- САМА ЗАПИСЬ
    /// 0x50f7d2  push esi / push edi        ; код и полезная нагрузка
    /// 0x50f7d4  call 0x518ba0
    /// ```
    ///
    /// ⚠️ Псевдокод теряет получателя (`sub_518BA0(a1, a2)` без `this`), а он суть узла: шина
    /// берётся у записи, до которой дошёл обход. `{ДИЗ 0x50C886..0x50C89F}` вызывающий подаёт код
    /// `3` («взведены биты состояния») с нулевой нагрузкой, затем `0xF` на шину МЕНЕДЖЕРА (`call
    /// 0x52B9D0` → `call 0x50F660`, отправитель `0`); смысл `0xF` не установлен — непрозрачный
    /// номер.
    pub(in crate::level::scene) fn broadcast_level_loaded(&mut self) {
        let bodies: Vec<usize> = self
            .world
            .entities
            .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
            .map(|(number, _)| number)
            .collect();
        for number in bodies {
            self.dispatch_entity_event(number, EntityEvent::from_raw(3), EventArg::None);
        }
        self.dispatch_manager_event(ManagerEvent::from_raw(0x0F), EventArg::None);
    }
}
