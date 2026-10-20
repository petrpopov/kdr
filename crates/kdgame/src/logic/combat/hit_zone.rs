//! В какую часть тела попадает удар: `sub_584AF0` и колонка брони, которую она выбирает.
//!
//! ЕДИНСТВЕННАЯ случайность, которую тратит попавший выстрел (в пути урона ГСЧ нет, `0x5BA9C0`):
//! вариация урона по бронированной цели — от выбора из четырёх колонок брони.
//!
//! # Пороги — строки `unit_inv.txt`
//!
//! `sub_531020` (читатель `Scripts/pol/unit_inv.txt`) пишет их ключами `head_hit_prb`,
//! `hands_hit_prb`, `legs_hit_prb`, `body_hit_prb` ([`UnitInvExtra`]); в поставках строк нет, и игра
//! идёт на `.data`, прочитанном побайтно:
//!
//! | global | VA | bytes | value | key |
//! |---|---|---|---|---|
//! | `dword_703EFC` | `0x703EFC` | `CD CC CC 3D` | `0.1` | `head_hit_prb` |
//! | `dword_703F00` | `0x703F00` | `CD CC 4C 3E` | `0.2` | `hands_hit_prb` |
//! | `dword_703F04` | `0x703F04` | `9A 99 99 3E` | `0.3` | `legs_hit_prb` |
//!
//! `body_hit_prb` заполняет свой global, но `sub_584AF0` его не читает: тело — то, что осталось.
//!
//! # Порядок броска
//!
//! `0x584AF0..0x584B53`: один float-розыгрыш, три теста `comiss`/`jb` против накопленных сумм
//! (границы НЕстрогие в пользу меньшего кода):
//!
//! ```text
//! roll <= 0.1              -> 1   head
//! 0.1 < roll <= 0.3        -> 3   hands
//! 0.3 < roll <= 0.6        -> 4   legs
//! roll >  0.6              -> 2   body
//! ```
//!
//! ⚠️ Коды идут `1, 3, 4, 2`, а НЕ `1, 2, 3, 4`: порядок декомпилятора неверен, решает
//! дизассемблер.
//!
//! # Код → колонка брони
//!
//! Переключатель `sub_537790`; вторым путём: `armors.txt` (`sub_53E580`) читает поля `+108 -> +112
//! -> +120 -> +116`, заголовок `... weight body legs hands head rear_amplify ...`.
//!
//! | code | zone | armour field |
//! |---|---|---|
//! | 1 | head | `+116` |
//! | 2 | body | `+108` |
//! | 3 | hands | `+120` |
//! | 4 | legs | `+112` |

use crate::logic::damage::HitZone;
use crate::logic::rng::Lehmer;
use crate::logic::unit_inv::UnitInvExtra;

/// Собственный код зоны оригинала: head `1`, body `2`, hands `3`, legs `4`.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn zone_code(zone: HitZone) -> i32 {
    match zone {
        HitZone::Head => 1,
        HitZone::Body => 2,
        HitZone::Hands => 3,
        HitZone::Legs => 4,
    }
}

/// Обратное к [`zone_code`]. `None` для кода, которого собственный переключатель оригинала не называет.
#[must_use]
#[cfg(test)]
pub fn zone_of_code(code: i32) -> Option<HitZone> {
    match code {
        1 => Some(HitZone::Head),
        2 => Some(HitZone::Body),
        3 => Some(HitZone::Hands),
        4 => Some(HitZone::Legs),
        _ => None,
    }
}

/// Какую зону выбирает данный бросок. Вынесено из [`roll_zone`], чтобы каждую границу можно было проверить на точном значении.
/// Пороги — глобалы `unit_inv.txt`: `{ДИЗ 0x584AFC movss xmm0, [0x703EFC]}`,
/// `{ДИЗ 0x584B0C movss xmm1, [0x703F00]}`, `{ДИЗ 0x584B35 movss xmm0, [0x703F04]}`.
#[must_use]
pub fn zone_of_roll(roll: f32, extra: &UnitInvExtra) -> HitZone {
    let t1 = extra.head_hit_prb;
    let t2 = extra.hands_hit_prb;
    let t3 = extra.legs_hit_prb;
    if roll <= t1 {
        HitZone::Head
    } else if roll <= t1 + t2 {
        HitZone::Hands
    } else if roll <= (t1 + t2) + t3 {
        HitZone::Legs
    } else {
        HitZone::Body
    }
}

/// Один розыгрыш и выбор зоны.
pub fn roll_zone(rng: &mut Lehmer, extra: &UnitInvExtra) -> HitZone {
    zone_of_roll(rng.next_f32(), extra)
}

#[cfg(test)]
mod tests {
    use super::*;

    const IMAGE: UnitInvExtra = UnitInvExtra::IMAGE;

    /// ⛔ Краснеет на зашитых 0.1/0.2/0.3: пороги — строки `unit_inv.txt`.
    #[test]
    fn the_thresholds_come_from_unit_inv() {
        let modded = UnitInvExtra {
            head_hit_prb: 0.5,
            hands_hit_prb: 0.1,
            legs_hit_prb: 0.1,
            ..IMAGE
        };
        assert_eq!(zone_of_roll(0.45, &IMAGE), HitZone::Legs);
        assert_eq!(zone_of_roll(0.45, &modded), HitZone::Head);
        assert_eq!(zone_of_roll(0.55, &modded), HitZone::Hands);
        assert_eq!(zone_of_roll(0.65, &modded), HitZone::Legs);
        assert_eq!(zone_of_roll(0.75, &modded), HitZone::Body);
    }

    #[test]
    fn boundary_values_match_the_table() {
        assert_eq!(zone_of_roll(0.0, &IMAGE), HitZone::Head);
        assert_eq!(zone_of_roll(0.1, &IMAGE), HitZone::Head);
        assert_eq!(zone_of_roll(0.100_000_1, &IMAGE), HitZone::Hands);
        assert_eq!(zone_of_roll(0.3, &IMAGE), HitZone::Hands);
        assert_eq!(zone_of_roll(0.300_000_1, &IMAGE), HitZone::Legs);
        assert_eq!(zone_of_roll(0.6, &IMAGE), HitZone::Legs);
        assert_eq!(zone_of_roll(0.600_000_1, &IMAGE), HitZone::Body);
        assert_eq!(zone_of_roll(1.0, &IMAGE), HitZone::Body);
    }

    #[test]
    fn the_threshold_is_non_strict() {
        assert_ne!(zone_of_roll(0.1, &IMAGE), zone_of_roll(0.100_000_1, &IMAGE));
    }

    #[test]
    fn zone_codes_match_the_originals_order() {
        assert_eq!(zone_code(zone_of_roll(0.05, &IMAGE)), 1);
        assert_eq!(zone_code(zone_of_roll(0.2, &IMAGE)), 3);
        assert_eq!(zone_code(zone_of_roll(0.5, &IMAGE)), 4);
        assert_eq!(zone_code(zone_of_roll(0.9, &IMAGE)), 2);
        assert_ne!(zone_code(zone_of_roll(0.2, &IMAGE)), 2);
    }

    #[test]
    fn zone_of_code_round_trips_all_four_zones() {
        for zone in [HitZone::Head, HitZone::Body, HitZone::Hands, HitZone::Legs] {
            assert_eq!(zone_of_code(zone_code(zone)), Some(zone));
        }
        assert_eq!(zone_of_code(0), None);
        assert_eq!(zone_of_code(5), None);
        assert_eq!(zone_of_code(-1), None);
    }

    #[test]
    fn roll_zone_spends_exactly_one_draw() {
        let mut rolled = Lehmer::new(42);
        let mut reference = Lehmer::new(42);
        let _zone = roll_zone(&mut rolled, &IMAGE);
        let _consumed = reference.next_f32();
        assert_eq!(
            rolled.next_f32().to_bits(),
            reference.next_f32().to_bits(),
            "roll_zone must advance the generator by exactly one draw"
        );
    }

    #[test]
    fn roll_zone_agrees_with_zone_of_roll() {
        let mut rng = Lehmer::new(99);
        for _ in 0..20 {
            // Копия показывает, каким БУДЕТ следующий розыгрыш, не тратя его на настоящий генератор.
            let mut lookahead = rng;
            let roll = lookahead.next_f32();
            assert_eq!(roll_zone(&mut rng, &IMAGE), zone_of_roll(roll, &IMAGE));
        }
    }
}
