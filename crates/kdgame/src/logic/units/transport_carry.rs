//! {РЕШ YOLO} Какую технику отряд берёт с собой на следующую карту.
//!
//! # Оригинал
//!
//! У 1.64 заход на карту сносит всю технику (`{ДИЗ 0x5107C0}`, снос №3 `(0xFFFFFEFF, 0xFF,
//! 0x3B0000)`), экипаж перед этим высаживается (итератор `(0x100, 4, 0x3B0000)`, слот 5); роботов
//! сносит отдельный проход `sub_50BA00`. Доремастерный `game.exe` (`{ДИЗ 0x55A360}`) сносил только
//! чужих `(0x700, 0xFFFFFFFB)`: машина с бойцом внутри имела сторону отряда и переезжала вместе с
//! ним, экипаж оставался внутри. `{ВЫВ}` факт владельца: у доремастера ездили только машины и только
//! те, что целиком стояли на участке перехода; роботы не ездили.
//!
//! # Правила порта
//!
//! * **машина** (`tech.txt type = tech`) едет, когда перенос машин включён (у доремастера всегда, у
//!   1.64 — YOLO `port.yolo.carry_transport`), внутри сидит хотя бы один боец отряда и ВЕСЬ её след
//!   лежит на участке, через который уходит отряд. Пустая машина не едет, даже стоя на участке;
//! * **робот** (`type = robot`) едет при YOLO `port.yolo.carry_robots`, если он взломан (сторона
//!   отряда) и стоит на участке ухода (центральная клетка: роботов приводят по одному гексу, как
//!   бойцов);
//! * уход по сценарию либо в другой эпизод не везёт технику: сцена не передаёт участок переноса,
//!   а снос захода работает как у оригинала.

/// Тело-кандидат: живая техника карты, с которой уходит отряд.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// `tech.txt type = robot` ([`crate::logic::placement::PopulationPlacement::is_robot`]).
    pub is_robot: bool,
    /// Сторона отряда (`4`): у робота это значит «взломан».
    pub ours: bool,
    /// Сколько бойцов отряда внутри ([`crate::logic::placement::PopulationPlacement`] носителя,
    /// поле `player_aboard` тела).
    pub player_aboard: u32,
    /// Клетка тела.
    pub hex: usize,
    /// Все клетки следа (для одноклеточного — одна, сама `hex`).
    pub footprint: Vec<usize>,
}

/// Что включено в этой игре.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rules {
    /// Машины с экипажем: доремастер всегда, 1.64 — YOLO.
    pub vehicles: bool,
    /// Взломанные роботы: только YOLO.
    pub robots: bool,
}

/// Решение по одному телу; всё, кроме [`Verdict::Carried`], — «остаётся, заход его снесёт».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Carried,
    /// Перенос этого вида выключен.
    OptionOff,
    /// Робот не наш (не взломан).
    NotOurs,
    /// В машине нет ни одного бойца отряда.
    NoCrew,
    /// Нет разрешённого участка переноса (сценарный переход или смена эпизода).
    NoExitZone,
    /// След машины выходит за участок.
    NotWhollyOnExit,
    /// Робот не на участке.
    OffExit,
}

impl Verdict {
    /// Короткая причина для журнала.
    #[must_use]
    pub fn reason(self) -> &'static str {
        match self {
            Verdict::Carried => "едет",
            Verdict::OptionOff => "перенос выключен",
            Verdict::NotOurs => "не наш",
            Verdict::NoCrew => "внутри нет бойцов",
            Verdict::NoExitZone => "нет разрешённого участка переноса",
            Verdict::NotWhollyOnExit => "не целиком на участке перехода",
            Verdict::OffExit => "не на участке перехода",
        }
    }
}

/// Решение для `candidate`; `zone` — клетки разрешённого участка переноса (`None` — техника не едет).
#[must_use]
pub fn verdict(candidate: &Candidate, zone: Option<&[usize]>, rules: Rules) -> Verdict {
    if candidate.is_robot {
        if !rules.robots {
            return Verdict::OptionOff;
        }
        if !candidate.ours {
            return Verdict::NotOurs;
        }
        let Some(zone) = zone else {
            return Verdict::NoExitZone;
        };
        return if zone.contains(&candidate.hex) {
            Verdict::Carried
        } else {
            Verdict::OffExit
        };
    }
    if !rules.vehicles {
        return Verdict::OptionOff;
    }
    if candidate.player_aboard == 0 {
        return Verdict::NoCrew;
    }
    let Some(zone) = zone else {
        return Verdict::NoExitZone;
    };
    let wholly = !candidate.footprint.is_empty()
        && candidate.footprint.iter().all(|cell| zone.contains(cell));
    if wholly {
        Verdict::Carried
    } else {
        Verdict::NotWhollyOnExit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: Rules = Rules {
        vehicles: true,
        robots: true,
    };

    fn car(player_aboard: u32, footprint: &[usize]) -> Candidate {
        Candidate {
            is_robot: false,
            ours: player_aboard > 0,
            player_aboard,
            hex: footprint[0],
            footprint: footprint.to_vec(),
        }
    }

    fn robot(ours: bool, hex: usize) -> Candidate {
        Candidate {
            is_robot: true,
            ours,
            player_aboard: 0,
            hex,
            footprint: vec![hex],
        }
    }

    #[test]
    fn a_crewed_car_wholly_on_the_exit_rides_along() {
        let zone = [1, 2, 3, 4, 5, 6, 7, 8];
        assert_eq!(
            verdict(&car(1, &[4, 1, 2, 3, 5, 6, 7]), Some(&zone), BOTH),
            Verdict::Carried
        );
    }

    #[test]
    fn a_car_sticking_out_of_the_exit_stays() {
        let zone = [1, 2, 3, 4];
        assert_eq!(
            verdict(&car(2, &[2, 1, 3, 9]), Some(&zone), BOTH),
            Verdict::NotWhollyOnExit
        );
    }

    #[test]
    fn an_empty_car_on_the_exit_stays() {
        let zone = [1, 2, 3];
        assert_eq!(verdict(&car(0, &[2]), Some(&zone), BOTH), Verdict::NoCrew);
    }

    #[test]
    fn robots_need_their_own_option_and_must_stand_on_the_exit() {
        let zone = [1, 2, 3];
        let only_cars = Rules {
            vehicles: true,
            robots: false,
        };
        assert_eq!(
            verdict(&robot(true, 2), Some(&zone), only_cars),
            Verdict::OptionOff
        );
        assert_eq!(
            verdict(&robot(true, 2), Some(&zone), BOTH),
            Verdict::Carried
        );
        assert_eq!(
            verdict(&robot(true, 40), Some(&zone), BOTH),
            Verdict::OffExit
        );
        assert_eq!(
            verdict(&robot(false, 2), Some(&zone), BOTH),
            Verdict::NotOurs
        );
    }

    #[test]
    fn cars_need_their_option_even_with_a_crew() {
        let zone = [1];
        let only_robots = Rules {
            vehicles: false,
            robots: true,
        };
        assert_eq!(
            verdict(&car(1, &[1]), Some(&zone), only_robots),
            Verdict::OptionOff
        );
    }

    #[test]
    fn a_scripted_departure_carries_nothing() {
        assert_eq!(verdict(&car(1, &[1]), None, BOTH), Verdict::NoExitZone);
        assert_eq!(verdict(&robot(true, 1), None, BOTH), Verdict::NoExitZone);
    }
}
