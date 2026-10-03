//! Загрузка уровня: выбор героя при входе, рассылка «уровень загружен», журнал состава.

use crate::level::scene::*;

impl GameScene {
    /// ≙ `sub_56EA70`, reached from `UsualSpawner`'s slot 11 (`sub_54DD60`) by message `5` once the
    /// level's bodies are placed: **a level is never entered with nothing selected.**
    ///
    /// `PLAN.md` F1. The original tries three things in order: the first body of force `4` carrying
    /// its own "was selected" flag, then the same for a crewed vehicle, then `sub_56B8F0(0)` — the
    /// first portrait, i.e. the first squad member outright. This port has no carried flag (nothing
    /// survives a level transition yet), so steps 1 and 2 collapse honestly into step 3.
    ///
    /// ⛔ The doc on [`Self::selected`] used to claim "the original starts with nothing selected
    /// too". That was false, and it is the reason a level opened with the camera parked at map
    /// height and no soldier under it — see `docs/audit/recon-selection-persistence.md`.
    ///
    /// Everything ELSE about selection is already faithful and deliberately left alone: the turn
    /// ring never touches the selection (the game form is not a subscriber of the turn bus), and
    /// the death of the selected body clears it without choosing a successor.
    pub(in crate::level::scene) fn select_on_level_entry(&mut self) {
        let Some(index) = self.squad_member_index(1) else {
            return;
        };
        self.select(index);
        if let Some(position) = self.try_body(index).map(|placement| placement.position) {
            // L7: наведение СРАЗУ, а не перелётом за `0.2 с`. Сторона и точка от этого не
            // зависят — их выбирает поиск `sub_4939E0` один раз, в этой же строке; отличается
            // только первая пятая секунды уровня. У оригинала камера в этот момент стоит там, где
            // её оставила предыдущая карта (а на первом уровне запуска — в начале координат,
            // `Camera::ENGINE_START_POSE`), и он честно пролетает это расстояние. Порт прилетает
            // мгновенно: пролёт через всю карту из её угла на каждом заходе — это не «как в
            // оригинале», это следствие того, что позу между картами порт не переносит
            // Заодно у кадра №1 сразу правильная камера — от неё
            // считается и попадание курсора.
            self.center_camera_on_body_over(position, 0.0);
        }
    }

    /// One line per placed body -- index, name, side, hex, world position, weapon, MP.
    ///
    /// The index is the SAME one every later line uses (`MOVE body #7`, `still holding: #7:...`),
    /// so this table is what turns those lines back into a map.
    pub(in crate::level::scene) fn log_population_roster(&self) {
        eprintln!(
            "\n================ ROSTER: {} bodies on {} ================",
            self.bodies().count(),
            self.level_name,
        );
        for (index, placement) in self.bodies_on_map() {
            let armed = if Self::body_weapon(placement, &self.item_tables).is_some() {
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

    /// **`R7`: `sub_50F780(3, 0)` и событие `0xF` менеджеру — третий и четвёртый шаги загрузки.**
    ///
    /// `[ДИЗ 0x50F78B..0x50F7D4]` — рассылка КАЖДОЙ записи по её собственной шине:
    ///
    /// ```text
    /// 0x50f78b  push 0x3b0000 / push 0xff / push 0x700
    /// 0x50f7d0  mov ecx, dword ptr [ecx]   ; ⚠️ получатель -- САМА ЗАПИСЬ
    /// 0x50f7d2  push esi / push edi        ; код и полезная нагрузка
    /// 0x50f7d4  call 0x518ba0
    /// ```
    ///
    /// ⚠️ **Псевдокод здесь теряет получателя** (`sub_518BA0(a1, a2)` без `this`), а он и есть вся
    /// суть узла: шина берётся у той записи, до которой дошёл обход.
    ///
    /// `[ДИЗ 0x50C886..0x50C89F]` вызывающий подаёт код `3` («взведены биты состояния», словарь
    /// `docs/audit/2026-08-24-registry-06-observer-bus.md`) с нулевой нагрузкой, а сразу за ним
    /// шлёт `0xF` на шину МЕНЕДЖЕРА (`call 0x52B9D0` → `call 0x50F660`, отправитель `0`).
    ///
    /// ⚠️ Смысл кода `0xF` разведкой НЕ установлен, поэтому имени ему здесь не заведено —
    /// непрозрачный номер, как и договаривались в `N1`.
    pub(in crate::level::scene) fn broadcast_level_loaded(&mut self) {
        let bodies: Vec<usize> = self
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
