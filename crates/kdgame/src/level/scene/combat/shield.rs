//! Бой: силовой экран — постановка, жизнь по ходам игрока, перехват пули.

use crate::level::scene::*;

/// Что бросок несёт к цели: заряд щита, прочитанный у предмета в кадре броска (слот к приземлению уже пуст).
#[derive(Debug, Clone, PartialEq)]
pub(in crate::level::scene) struct ShieldCharge {
    /// Ходы жизни — колонка `charge` строки `equipment.txt` (`ThingInfo+100`, {ДИЗ 0x53EE60}: `charge` → `+0x64`).
    pub(in crate::level::scene) turns: i32,
    /// Радиус цилиндра — колонка `range` (`ThingInfo+112`, `sub_537F90`).
    pub(in crate::level::scene) radius: f32,
    /// Колонка `effects_visuals`: система эффекта щита (`spc_shield`, `spc_advanced_shield`).
    pub(in crate::level::scene) effect: String,
}

impl ShieldCharge {
    /// Заряд из строки `equipment.txt`; `None`, если у строки нет `charge` или `range` (прочерк в таблице).
    pub(in crate::level::scene) fn of(info: &crate::logic::items::EquipmentInfo) -> Option<Self> {
        Some(Self {
            turns: info.charge?,
            radius: info.range? as f32,
            effect: info.effects_visuals.clone(),
        })
    }
}

/// Куда пуля упёрлась в щит: точка и имя эффекта (исход `5`).
#[derive(Debug, Clone, PartialEq)]
pub(in crate::level::scene) struct ShieldCatch {
    pub(in crate::level::scene) point: [f32; 3],
}

impl GameScene {
    /// `sub_5BEEE0` → `sub_52C8B0`: щит упал — запись в пул и живой эффект на точке (`sub_546DA0` = `sub_49EA10`, ключ — в записи).
    pub(in crate::level::scene) fn place_shield(&mut self, at: [f32; 3], charge: &ShieldCharge) {
        let clock = self.world.clock_seconds;
        let visual =
            self.audio
                .effects
                .play_at(&self.audio.effect_table, &charge.effect, at, clock);
        self.inflight
            .shields
            .place(crate::logic::shield::PlacedShield {
                position: at,
                turns_left: charge.turns,
                radius: charge.radius,
                effect: charge.effect.clone(),
                visual,
            });
        eprintln!(
            "kdr level {}: SHIELD placed at {at:?}: r {:.1}, {} turn(s), effect {:?}",
            self.level.name, charge.radius, charge.turns, charge.effect
        );
    }

    /// Начало хода игрока — `HumanPlayer` слот 1 (`sub_557510`, событие `{своя сторона, 0}`) зовёт `sub_52C4C0`: счётчик каждого щита `-1`, нулевой уходит вместе с эффектом (`sub_546470`).
    pub(in crate::level::scene) fn tick_shields(&mut self) {
        for visual in self.inflight.shields.tick_turn() {
            self.audio.effects.stop(visual);
        }
    }

    /// Хвост `sub_5208F0`: упирается ли пуля `дуло → точка` в какой-либо щит. Луч не ограничен по длине и перекрывает всё остальное, что трасса нашла (побеждает последний щит пула).
    /// `None` и когда щитов нет, и когда дуло совпало с точкой.
    #[must_use]
    pub(in crate::level::scene) fn shield_catching(
        &self,
        muzzle: [f32; 3],
        aim: [f32; 3],
    ) -> Option<ShieldCatch> {
        if self.inflight.shields.is_empty() {
            return None;
        }
        let direction = [aim[0] - muzzle[0], aim[1] - muzzle[1], aim[2] - muzzle[2]];
        if direction.iter().all(|c| c.abs() <= f32::EPSILON) {
            return None;
        }
        self.inflight
            .shields
            .ray_hit(muzzle, direction)
            .map(|(hit, _)| ShieldCatch { point: hit.point })
    }

    /// Пуля перехвачена щитом: трассер идёт до точки входа, патрон потрачен, урона нет; эффект `hit_shield` играется при ПРИЛЁТЕ ([`Self::shield_hit_arrived`]).
    /// Возврат — момент прилёта (как у любого трассера).
    pub(in crate::level::scene) fn shield_stops_bullet(
        &mut self,
        trace_effect: &str,
        muzzle: [f32; 3],
        catch: &ShieldCatch,
    ) -> f32 {
        let arrive_at = self.play_tracer_effect(trace_effect, muzzle, catch.point);
        self.inflight.shield_arrivals.push(catch.point);
        arrive_at
    }

    /// Прилёт без цели: если это точка перехвата щитом — `sub_5B9D60` исход `5` → `hit_shield` в точке. `true`, когда прилёт был щитовым и дальше ничего не делается.
    pub(in crate::level::scene) fn shield_hit_arrived(&mut self, point: [f32; 3]) -> bool {
        let Some(index) = self
            .inflight
            .shield_arrivals
            .iter()
            .position(|caught| *caught == point)
        else {
            return false;
        };
        self.inflight.shield_arrivals.swap_remove(index);
        let system = effects::ShotEffects::name_for(effects::OUTCOME_HIT_SHIELD, "").to_owned();
        let system = system.as_str();
        if !system.is_empty() {
            self.play_effect_sound(system, point);
            // `sub_5BA080` зовёт слот 4 игрока эффектов (`sub_5BA5E0`) → `sub_546EA0`: «посадка на землю» (Ground), единственный маршрут, что порождает `ShieldEffect` (40) и `FlashEffect` (29/32) строки `hit_shield`.
            self.play_explosion_effect(system, point);
        }
        true
    }

    /// Номера и точки поставленных щитов — шов тестов и диагностики.
    #[must_use]
    #[cfg(test)]
    pub fn debug_shields(&self) -> Vec<([f32; 3], i32, f32)> {
        self.inflight
            .shields
            .iter()
            .map(|shield| (shield.position, shield.turns_left, shield.radius))
            .collect()
    }
}
