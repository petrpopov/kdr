//! Тактика: повышение уровня героя.

use crate::level::scene::*;
use crate::logic::placement::PopulationPlacement;

impl GameScene {
    // StandartLeveluper — распределение очков листа персонажа; чистая половина (потолки, порядок) — [`crate::logic::levelup`].

    /// Видимость кнопок «+»/«−» листа по индексам характеристик ≙ `sub_58B1B0`: «−» видна при ненулевой временной прибавке, «+» — при остатке очков > 0 и разрешении пределов `sub_5899B0` — тем же предикатом, что гейтит клик ([`Self::leveluper_plus`]). {ДИЗ 0x58B232..0x58B26A}
    /// `None` без выделенного тела с опытом: кнопки остаются как есть.
    pub(in crate::level::scene) fn leveluper_button_visibility(
        &self,
    ) -> Option<([bool; 8], [bool; 8])> {
        use crate::logic::levelup;
        let placement = self.try_body(self.world.selected?)?;
        if crate::core::dev_mode::free_edit_on() {
            return Some(self.free_edit_button_visibility(placement));
        }
        let free = placement.experience?.free_points;
        let remaining = levelup::free_points(free, &self.inventory.leveluper_temps);
        let b_plus_temps = self.leveluper_b_plus_temps(placement);
        let ceilings = self.leveluper_ceilings();
        let mut plus = [false; 8];
        let mut minus = [false; 8];
        for index in 0..levelup::TRAIT_COUNT {
            plus[index] = remaining > 0 && levelup::can_raise(&b_plus_temps, index, &ceilings);
            minus[index] = self.inventory.leveluper_temps[index] != 0;
        }
        Some((plus, minus))
    }

    /// Потолки прокачки: из `unit_inv.txt` уровня (`sub_531020` → `0x703E90..A0`), без файла — значения образа.
    pub(in crate::level::scene) fn leveluper_ceilings(&self) -> crate::logic::levelup::Ceilings {
        self.level.unit_inv.as_ref().map_or(
            crate::logic::levelup::Ceilings::IMAGE,
            crate::logic::levelup::Ceilings::from_inv,
        )
    }

    /// ≙ слот 4, `sub_589BE0`: блок B тела **плюс временная прибавка** индекса.
    pub(in crate::level::scene) fn leveluper_channel_b(
        &self,
        placement: &PopulationPlacement,
        index: usize,
    ) -> Option<i32> {
        hero_max_trait_values(placement)[index]
            .map(|value| value + self.inventory.leveluper_temps[index])
    }

    /// Восемь значений «B + временные» — вход предиката пределов [`crate::logic::levelup::can_raise`] (`5899B0` читает слот 4, не каналы A).
    pub(in crate::level::scene) fn leveluper_b_plus_temps(
        &self,
        placement: &PopulationPlacement,
    ) -> [i32; 8] {
        let mut out = [0; crate::logic::levelup::TRAIT_COUNT];
        for (index, value) in out.iter_mut().enumerate() {
            *value = self.leveluper_channel_b(placement, index).unwrap_or(0);
        }
        out
    }

    /// ≙ `sub_58A310` под проверкой `sub_58B1B0`: «плюс» — только при остатке > 0 и разрешении пределов; сам mutator оригинала проверок не несёт, они в обработчике событий, поэтому и здесь стоят в обработчике клика. Событие `9` порт не рассылает (подписчиков нет, `crate::logic::experience`) — след оставляет трассе.
    pub(in crate::level::scene) fn leveluper_plus(&mut self, index: usize) {
        use crate::logic::levelup;
        let Some(number) = self.world.selected else {
            return;
        };
        if crate::core::dev_mode::free_edit_on() {
            self.free_edit_step(number, index, 1);
            return;
        }
        let Some(placement) = self.try_body(number) else {
            return;
        };
        let free = placement
            .experience
            .map_or(0, |experience| experience.free_points);
        let b_plus_temps = self.leveluper_b_plus_temps(placement);
        if levelup::free_points(free, &self.inventory.leveluper_temps) <= 0 {
            return;
        }
        if !levelup::can_raise(&b_plus_temps, index, &self.leveluper_ceilings()) {
            return;
        }
        self.inventory.leveluper_temps[index] += 1;
        self.note_trace(
            "levelup_plus",
            Some(number),
            Some(number),
            format!("trait={index} temps={:?}", self.inventory.leveluper_temps),
        );
    }

    /// ≙ `sub_589AF0` под проверкой `sub_58B1B0`: «минус» — только при ненулевой временной.
    /// При свободной правке ([`crate::core::dev_mode::free_edit_on`]) «минус» сперва снимает временную прибавку, как у оригинала, а без неё снижает настоящее значение ([`Self::free_edit_step`]).
    pub(in crate::level::scene) fn leveluper_minus(&mut self, index: usize) {
        if self.inventory.leveluper_temps[index] == 0 && crate::core::dev_mode::free_edit_on() {
            if let Some(number) = self.world.selected {
                self.free_edit_step(number, index, -1);
            }
            return;
        }
        if self.inventory.leveluper_temps[index] > 0 {
            self.inventory.leveluper_temps[index] -= 1;
            self.note_trace(
                "levelup_minus",
                self.world.selected,
                self.world.selected,
                format!("trait={index} temps={:?}", self.inventory.leveluper_temps),
            );
        }
    }

    /// ≙ `sub_589840` (зовётся только через привязку героя `sub_58AA00`, как у оригинала): прибавить временные к каналам A и блоку B, списать их сумму из `free_points` (`sub_514310`), обнулить временные. Покупка HP поднимает ТЕКУЩЕЕ HP (`sub_5142C0` — тот же писатель, что лечение) ТОЛЬКО если HP было полным до применения: проверка идёт ДО роста максимума (`v8` в декомпиляте).
    /// Вызов — из [`Self::open_screen`] при уходе с листа (Esc `58A060`, кнопка `back` `58A030`) и из обработчика `prev_hero`/`next_hero` (`58A140`); деструктор (`sub_5897B0`) коммита не зовёт — пустые временные здесь честный no-op.
    pub(in crate::level::scene) fn leveluper_commit(&mut self) {
        use crate::logic::levelup;
        let temps = std::mem::replace(
            &mut self.inventory.leveluper_temps,
            [0; levelup::TRAIT_COUNT],
        );
        let spent: i32 = temps.iter().sum();
        if spent == 0 {
            return;
        }
        let Some(number) = self.world.selected else {
            return;
        };
        let Some(placement) = self.try_body_mut(number) else {
            return;
        };
        apply_trait_gains(placement, &temps);
        if let Some(experience) = placement.experience.as_mut() {
            // `sub_514310(A, -Σ)` — списание суммы из свободных очков.
            experience.free_points -= spent;
        }
        self.note_trace(
            "levelup_commit",
            Some(number),
            Some(number),
            format!("temps={temps:?} spent={spent}"),
        );
    }

    /// Свободная правка {ОТСТ добавка порта, консоль `free_edit`}: кнопки листа видны по пределам [`free_edit_allows`], без остатка очков и потолков `unit_inv.txt`.
    fn free_edit_button_visibility(
        &self,
        placement: &PopulationPlacement,
    ) -> ([bool; 8], [bool; 8]) {
        let mut plus = [false; 8];
        let mut minus = [false; 8];
        for index in 0..crate::logic::levelup::TRAIT_COUNT {
            let shown = self.leveluper_channel_b(placement, index);
            plus[index] = shown.is_some_and(|value| free_edit_allows(index, value + 1));
            minus[index] = self.inventory.leveluper_temps[index] != 0
                || shown.is_some_and(|value| free_edit_allows(index, value - 1));
        }
        (plus, minus)
    }

    /// Шаг свободной правки: настоящее значение характеристики `index` меняется на `delta` СРАЗУ, тем же писателем, что применение листа ([`apply_trait_gains`]), без списания свободных очков и без потолков прокачки; пределы — [`free_edit_allows`]. Записанное — поля тела, поэтому едет в сейв как обычная прокачка.
    pub(in crate::level::scene) fn free_edit_step(
        &mut self,
        number: usize,
        index: usize,
        delta: i32,
    ) {
        let Some(placement) = self.try_body(number) else {
            return;
        };
        let Some(shown) = self.leveluper_channel_b(placement, index) else {
            return;
        };
        if !free_edit_allows(index, shown + delta) {
            return;
        }
        let mut gains = [0; crate::logic::levelup::TRAIT_COUNT];
        gains[index] = delta;
        let Some(placement) = self.try_body_mut(number) else {
            return;
        };
        apply_trait_gains(placement, &gains);
        self.refresh_movement_of(number);
        self.overlay.invalidate();
        self.note_trace(
            "free_edit",
            Some(number),
            Some(number),
            format!("trait={index} delta={delta}"),
        );
    }
}

/// Верхний предел ручной правки характеристики (свободная правка листа и консольная `set_stat`): выше записи ячейки листа не ждут {ВЫВ}.
pub(in crate::level::scene) const TRAIT_EDIT_MAX: i32 = 999;

/// Можно ли свободной правкой поставить характеристике `index` значение `value` (правая колонка листа, блок B): от 0 до [`TRAIT_EDIT_MAX`]; максимум здоровья — не ниже 1, иначе боец умер бы от правки {ВЫВ}.
#[must_use]
fn free_edit_allows(index: usize, value: i32) -> bool {
    let floor = if index == crate::logic::levelup::HEALTH {
        1
    } else {
        0
    };
    (floor..=TRAIT_EDIT_MAX).contains(&value)
}

/// Запись прибавок восьми характеристик в тело: блок B (`levelup`, `health.max`) и каналы A (парные бонусы) — одним местом для коммита листа персонажа ([`GameScene::leveluper_commit`]) и консольной `set_stat`. Отрицательные прибавки допустимы (консоль снижает). Списание свободных очков и пересчёт движения — на вызывающем.
pub(in crate::level::scene) fn apply_trait_gains(
    placement: &mut PopulationPlacement,
    temps: &[i32; crate::logic::levelup::TRAIT_COUNT],
) {
    use crate::logic::levelup;
    // Блок B (правая колонка, `sub_51FC30`/`sub_51FB90`/…): у оригинала каждый B-сеттер получает «B + временная». У порта B = база + [`PopulationPlacement::levelup`], поэтому сумма кладётся одним массивом; HP — исключение: B(HP) — `health.max`, он растёт напрямую.
    for (level, temp) in placement
        .levelup
        .iter_mut()
        .zip(temps)
        .take(levelup::TRAIT_COUNT)
    {
        *level += *temp;
    }
    if let Some(health) = placement.health.as_mut() {
        // `v8 = sub_516500(B) == sub_516340(A)` — «HP было полным» — до любого сеттера.
        let was_full = health.current == health.max;
        health.max += temps[levelup::HEALTH];
        if was_full && temps[levelup::HEALTH] > 0 {
            // `sub_5142C0(A, temps[7])` — кламп `0..=max` у писателя.
            health.apply_delta(temps[levelup::HEALTH]);
        }
        // Консольное снижение максимума не оставляет текущее выше него.
        health.current = health.current.min(health.max);
    }
    // Каналы A (`sub_5146F0`/`sub_514140`/…): парные бонусы — туда же, куда пишут импланты (`sub_516CD0`), чтобы выстрел/взлом/лист видели прибавку тем же чтением.
    placement.strength_bonus += temps[levelup::STRENGTH];
    placement.reaction_bonus += temps[levelup::REACTION];
    placement.accuracy_bonus += temps[levelup::ACCURACY];
    placement.wisdom_bonus += temps[levelup::WISDOM];
    placement.sight_bonus += temps[levelup::SIGHT] as f32;
    // У ловкости и механики парных бонусов нет (`sub_581860` = `A[13]`, `sub_5165A0` = `A[14]`) — их живой канал в порту и есть `base + levelup`.
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::levelup::{HEALTH, SIGHT, STRENGTH};

    #[test]
    fn free_edit_keeps_values_between_zero_and_the_edit_ceiling_and_health_above_zero() {
        assert!(free_edit_allows(SIGHT, 121), "выше потолка зрения 120");
        assert!(free_edit_allows(STRENGTH, 0));
        assert!(!free_edit_allows(STRENGTH, -1));
        assert!(free_edit_allows(STRENGTH, TRAIT_EDIT_MAX));
        assert!(!free_edit_allows(STRENGTH, TRAIT_EDIT_MAX + 1));
        assert!(free_edit_allows(HEALTH, 1));
        assert!(!free_edit_allows(HEALTH, 0), "максимум здоровья не ниже 1");
    }
}
