//! В какую часть тела попадает удар: `sub_584AF0` и колонка брони, которую она выбирает.
//!
//! ЕДИНСТВЕННАЯ случайность, которую тратит попавший выстрел (в пути урона ГСЧ нет, `0x5BA9C0`):
//! вариация урона по бронированной цели — от выбора из четырёх колонок брони.
//!
//! # Пороги — дефолты движка, не данные
//!
//! `sub_531020` (читатель `Scripts/pol/unit_inv.txt`) может переопределить их ключами
//! `head_hit_prb`, `hands_hit_prb`, `legs_hit_prb`, `body_hit_prb`, но в поставляемом файле
//! `*_hit_prb` нет (ноль совпадений по 39 строкам): игра идёт на `.data`, прочитанном побайтно:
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

/// `head_hit_prb`: дефолт движка, так как ни одна поставляемая строка не переопределяет.
pub const HEAD_PROBABILITY: f32 = 0.1;
/// `hands_hit_prb`.
pub const HANDS_PROBABILITY: f32 = 0.2;
/// `legs_hit_prb`.
pub const LEGS_PROBABILITY: f32 = 0.3;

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
#[must_use]
pub fn zone_of_roll(roll: f32) -> HitZone {
    let t1 = HEAD_PROBABILITY;
    let t2 = HANDS_PROBABILITY;
    let t3 = LEGS_PROBABILITY;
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
pub fn roll_zone(rng: &mut Lehmer) -> HitZone {
    zone_of_roll(rng.next_f32())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boundary_values_match_the_table() {
        assert_eq!(zone_of_roll(0.0), HitZone::Head);
        assert_eq!(zone_of_roll(0.1), HitZone::Head);
        assert_eq!(zone_of_roll(0.100_000_1), HitZone::Hands);
        assert_eq!(zone_of_roll(0.3), HitZone::Hands);
        assert_eq!(zone_of_roll(0.300_000_1), HitZone::Legs);
        assert_eq!(zone_of_roll(0.6), HitZone::Legs);
        assert_eq!(zone_of_roll(0.600_000_1), HitZone::Body);
        assert_eq!(zone_of_roll(1.0), HitZone::Body);
    }

    #[test]
    fn the_threshold_is_non_strict() {
        assert_ne!(zone_of_roll(0.1), zone_of_roll(0.100_000_1));
    }

    #[test]
    fn zone_codes_match_the_originals_order() {
        assert_eq!(zone_code(zone_of_roll(0.05)), 1);
        assert_eq!(zone_code(zone_of_roll(0.2)), 3);
        assert_eq!(zone_code(zone_of_roll(0.5)), 4);
        assert_eq!(zone_code(zone_of_roll(0.9)), 2);
        assert_ne!(zone_code(zone_of_roll(0.2)), 2);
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
        let _zone = roll_zone(&mut rolled);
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
            assert_eq!(roll_zone(&mut rng), zone_of_roll(roll));
        }
    }
}
