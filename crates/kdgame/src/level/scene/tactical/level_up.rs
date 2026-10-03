//! Тактика: повышение уровня героя.

use crate::level::scene::*;

impl GameScene {
    // StandartLeveluper — распределение очков
    // листа персонажа.;
    // чистая половина (потолки, порядок) — [`crate::logic::levelup`].

    /// ≙ слот 4, `sub_589BE0`: блок B тела **плюс временная прибавка** индекса.
    pub(in crate::level::scene) fn leveluper_channel_b(
        &self,
        placement: &PopulationPlacement,
        index: usize,
    ) -> Option<i32> {
        hero_max_trait_values(placement)[index].map(|value| value + self.leveluper_temps[index])
    }

    /// Восемь значений «B + временные» — вход предиката пределов
    /// [`crate::logic::levelup::can_raise`] (`5899B0` читает слот 4, не каналы A).
    pub(in crate::level::scene) fn leveluper_b_plus_temps(
        &self,
        placement: &PopulationPlacement,
    ) -> [i32; 8] {
        let mut out = [0; crate::logic::levelup::TRAIT_COUNT];
        for index in 0..crate::logic::levelup::TRAIT_COUNT {
            out[index] = self.leveluper_channel_b(placement, index).unwrap_or(0);
        }
        out
    }

    /// ≙ `sub_58A310` под гейтом `sub_58B1B0`: «плюс» — только при остатке > 0 и разрешении
    /// пределов; сам mutator оригинала гейтов не несёт, они в обработчике событий, поэтому и
    /// здесь гейт стоит в обработчике клика. Событие `9` порт не рассылает: подписчиков нет
    /// (`crate::logic::experience`'s own doc, §7) — след оставляет трассе.
    pub(in crate::level::scene) fn leveluper_plus(&mut self, index: usize) {
        use crate::logic::levelup;
        let Some(number) = self.selected else {
            return;
        };
        let Some(placement) = self.try_body(number) else {
            return;
        };
        let free = placement
            .experience
            .map_or(0, |experience| experience.free_points);
        let b_plus_temps = self.leveluper_b_plus_temps(placement);
        if levelup::free_points(free, &self.leveluper_temps) <= 0 {
            return;
        }
        if !levelup::can_raise(&b_plus_temps, index) {
            return;
        }
        self.leveluper_temps[index] += 1;
        self.note_trace(
            "levelup_plus",
            Some(number),
            Some(number),
            format!("trait={index} temps={:?}", self.leveluper_temps),
        );
    }

    /// ≙ `sub_589AF0` под гейтом `sub_58B1B0`: «минус» — только при ненулевой временной.
    pub(in crate::level::scene) fn leveluper_minus(&mut self, index: usize) {
        if self.leveluper_temps[index] > 0 {
            self.leveluper_temps[index] -= 1;
            self.note_trace(
                "levelup_minus",
                self.selected,
                self.selected,
                format!("trait={index} temps={:?}", self.leveluper_temps),
            );
        }
    }

    /// ≙ `sub_589840` (вызывается только через привязку героя `sub_58AA00`, как у оригинала):
    /// прибавить временные к каналам A и блоку B, списать их сумму из `free_points`
    /// (`sub_514310`), обнулить временные. Покупка HP поднимает ТЕКУЩЕЕ HP
    /// (`sub_5142C0` — тот же писатель, что лечение) ТОЛЬКО если HP было полным на момент
    /// применения — проверка делается ДО роста максимума (`v8` в декомпиляте).
    ///
    /// Вызов — из [`Self::open_screen`] при уходе с листа персонажа (Esc `58A060`, кнопка
    /// `back` `58A030`) и из обработчика `prev_hero`/`next_hero` (`58A140`); деструктор
    /// (`sub_5897B0`) коммита не зовёт — пустые временные здесь честный no-op.
    pub(in crate::level::scene) fn leveluper_commit(&mut self) {
        use crate::logic::levelup;
        let temps = std::mem::replace(&mut self.leveluper_temps, [0; levelup::TRAIT_COUNT]);
        let spent: i32 = temps.iter().sum();
        if spent == 0 {
            return;
        }
        let Some(number) = self.selected else {
            return;
        };
        let Some(placement) = self.try_body_mut(number) else {
            return;
        };
        // Блок B (правая колонка, `sub_51FC30`/`sub_51FB90`/…): у оригинала каждый B-сеттер
        // получает «B + временная». В порту B = база + [`PopulationPlacement::levelup`],
        // поэтому применённая сумма кладётся одним массивом; HP — исключение: B(HP) —
        // `health.max`, и он растёт напрямую.
        for index in 0..levelup::TRAIT_COUNT {
            placement.levelup[index] += temps[index];
        }
        if let Some(health) = placement.health.as_mut() {
            // `v8 = sub_516500(B) == sub_516340(A)` — «HP было полным» — до любого сеттера.
            let was_full = health.current == health.max;
            health.max += temps[levelup::HEALTH];
            if was_full && temps[levelup::HEALTH] > 0 {
                // `sub_5142C0(A, temps[7])` — кламп `0..=max` у писателя.
                health.apply_delta(temps[levelup::HEALTH]);
            }
        }
        // Каналы A (`sub_5146F0`/`sub_514140`/…): парные бонусы — туда же, куда пишут
        // импланты (`sub_516CD0`), чтобы выстрел/взлом/лист увидели прибавку тем же чтением.
        placement.strength_bonus += temps[levelup::STRENGTH];
        placement.reaction_bonus += temps[levelup::REACTION];
        placement.accuracy_bonus += temps[levelup::ACCURACY];
        placement.wisdom_bonus += temps[levelup::WISDOM];
        placement.sight_bonus += temps[levelup::SIGHT] as f32;
        // Ловкость и механика пар-бонусов не имеют (`sub_581860` = `A[13]`,
        // `sub_5165A0` = `A[14]`) — их живой канал в порту и есть `base + levelup`.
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
}
