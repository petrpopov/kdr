//! Живой пул HP тела и ЕДИНСТВЕННОЕ правило, которое к нему применяет оригинал: `sub_5142C0`,
//! ЕДИНСТВЕННЫЙ писатель dword живого HP (`0x5142C0`, `status: understood`).
//!
//! # Что делает `sub_5142C0`
//!
//! ```c
//! void sub_5142C0(pool, delta) {
//!     if (delta == 0) return;                       // no-op, not even a message
//!     if (pool->flags & 0x100000) return;            // some pool-state gate this port does not model
//!     hp = delta + pool->hp;
//!     hp = hp < 0 ? 0 : (hp > pool->max ? pool->max : hp);
//!     pool->hp = hp;
//!     post_message(8);                               // "HP changed" -- not modeled, nothing here
//!                                                     // has a message bus yet
//! }
//! ```
//!
//! [`Health::apply_delta`] — этот шаг «зажать и записать»: `delta == 0` — no-op (ранний выход до
//! касания пула), отрицательная — урон, положительная — лечение (одна функция). Бит `flags &
//! 0x100000` не моделируется (смысл и писатель не выяснены). До пула живой персонаж добирается
//! через `sub_516680(person) = *(person+19)`, до значения — `sub_516340(pool) = *(pool+7)`: дело
//! `level::scene` (`PopulationPlacement::health`); модуль — арифметика над `(current, max)`.
//!
//! # Смерть
//!
//! `sub_530710` (начало хода, `0x530710`) и вызывающие `sub_5142C0` проверяют `sub_516340(pool) ==
//! 0`, не `<= 0`; зажим снизу нулём делает их эквивалентными, [`Health::is_dead`] записан как
//! `current == 0`, как у оригинала.
//!
//! # Чего нет
//!
//! Регенерации у оригинала нет (лечение только `TreatmentManager`/`MedikitThing`). Нет источников
//! урона, статусов, `HumanDeathStrategy`, шины сообщений: КОГДА звать [`Health::apply_delta`] и что
//! делать при [`Health::is_dead`] — дело вызывающих.

/// Живой пул HP тела: `(current, max)`, оба из `pool[+7]` / `**(pool[+6]+80)` оригинала (док модуля). `max` здесь не меняется: ничто в корпусе разведки не показывает, что собственный максимум HP оригинала движется в игре, движется только `current` к нему и от него.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Health {
    pub current: i32,
    pub max: i32,
}

impl Health {
    /// Свежепоявившееся тело: полное здоровье, как стартует каждое размещённое тело порта (сохранения/загрузки, ставящей иначе, пока нет).
    #[must_use]
    pub const fn full(max: i32) -> Self {
        Self { current: max, max }
    }

    /// Собственные «зажать и записать» `sub_5142C0` (док модуля). `delta == 0` ничего не меняет (ранний выход оригинала, до чтения пула); иначе `current` сдвигается на `delta` и зажимается в `0..=max`: отрицательная `delta` — урон, положительная — лечение, оба через один путь, потому что у оригинала он один.
    pub fn apply_delta(&mut self, delta: i32) {
        if delta == 0 {
            return;
        }
        self.current = (self.current + delta).clamp(0, self.max);
    }

    /// Пул пуст: `sub_516340(pool) == 0`, буквальная проверка `sub_530710` и вызывающих `sub_5142C0` (раздел «Смерть» дока модуля: почему `== 0`, а не `<= 0`).
    #[must_use]
    pub const fn is_dead(&self) -> bool {
        self.current == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Свежее тело стартует полным, а полное — не мёртвое.
    #[test]
    fn full_starts_at_max_and_is_not_dead() {
        let health = Health::full(50);
        assert_eq!(health.current, 50);
        assert_eq!(health.max, 50);
        assert!(!health.is_dead());
    }

    /// Урон (отрицательная delta) зажимается на нуле, а не уходит в минус: ветка `hp < 0 ? 0 : ...` самой `sub_5142C0`.
    #[test]
    fn damage_clamps_at_zero_rather_than_going_negative() {
        let mut health = Health::full(10);
        health.apply_delta(-999);
        assert_eq!(health.current, 0);
    }

    /// Лечение (положительная delta) зажимается на `max`, а не перелетает: ветка `hp > max ? max : ...` самой `sub_5142C0`. Заодно покрывает «лечение выше max не поднимает max»: сам `max` не движется.
    #[test]
    fn healing_clamps_at_max_and_never_raises_it() {
        let mut health = Health {
            current: 40,
            max: 50,
        };
        health.apply_delta(999);
        assert_eq!(health.current, 50);
        assert_eq!(health.max, 50);
    }

    /// `delta == 0` — no-op: ранний выход оригинала, до чтения пула (док модуля). Закреплено против `current`, НЕ стоящего на границе зажима, чтобы мутант «зажать current против себя» всё равно был пойман.
    #[test]
    fn zero_delta_is_a_no_op() {
        let mut health = Health {
            current: 27,
            max: 50,
        };
        health.apply_delta(0);
        assert_eq!(health.current, 27);
    }

    /// Смерть — ровно `current == 0`, достигнутый уроном, ровно опустошающим пул; не «ниже нуля», чего зажим [`Health::apply_delta`] не допускает.
    #[test]
    fn death_is_current_reaching_exactly_zero() {
        let mut health = Health::full(10);
        assert!(!health.is_dead());
        health.apply_delta(-9);
        assert!(!health.is_dead());
        health.apply_delta(-1);
        assert!(health.is_dead());
    }

    /// Ещё одно очко урона сверх уже пустого пула остаётся мёртвым и зажатым: «переубийства» этот тип представить не может, как и зажим оригинала.
    #[test]
    fn damage_past_empty_stays_dead_and_clamped() {
        let mut health = Health::full(10);
        health.apply_delta(-10);
        assert!(health.is_dead());
        health.apply_delta(-5);
        assert!(health.is_dead());
        assert_eq!(health.current, 0);
    }
}
