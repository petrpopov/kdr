//! M7.3: which body part a hit lands on -- `sub_584AF0`, and the armour column it selects.
//!
//! This is the ONLY randomness a landed shot spends. Damage itself has no spread at all (recon note
//! `0x5BA9C0`: neither PRNG is called anywhere in the damage path), so the variation an armoured
//! target shows comes entirely from which of the four armour columns this roll picks.
//!
//! # The thresholds are engine defaults, not shipped data
//!
//! `sub_531020` (the `Scripts/pol/unit_inv.txt` reader) can override them through the keys
//! `head_hit_prb`, `hands_hit_prb`, `legs_hit_prb` and `body_hit_prb` -- but the shipped file has no
//! `*_hit_prb` row at all (measured: zero matches across its 39 rows), so the values the game
//! actually runs are the ones sitting in `.data`, read here byte for byte:
//!
//! | global | VA | bytes | value | key |
//! |---|---|---|---|---|
//! | `dword_703EFC` | `0x703EFC` | `CD CC CC 3D` | `0.1` | `head_hit_prb` |
//! | `dword_703F00` | `0x703F00` | `CD CC 4C 3E` | `0.2` | `hands_hit_prb` |
//! | `dword_703F04` | `0x703F04` | `9A 99 99 3E` | `0.3` | `legs_hit_prb` |
//!
//! `body_hit_prb` exists as a key and fills its own global, but `sub_584AF0` never reads it: the
//! body is whatever is left over.
//!
//! # The roll, and the order that is easy to get wrong
//!
//! Disassembler-grade (`0x584AF0..0x584B53`). One float draw, then three `comiss`/`jb` tests
//! against running sums, every boundary NON-strict in favour of the smaller code:
//!
//! ```text
//! roll <= 0.1              -> 1   head
//! 0.1 < roll <= 0.3        -> 3   hands
//! 0.3 < roll <= 0.6        -> 4   legs
//! roll >  0.6              -> 2   body
//! ```
//!
//! ⚠️ The codes run `1, 3, 4, 2` as the roll rises, NOT `1, 2, 3, 4`. Reading the decompiler's
//! output naively gives the wrong order; the disassembly is what settles it.
//!
//! # Code to armour column
//!
//! `sub_537790`'s switch, cross-checked a second, independent way: `armors.txt`'s loader
//! (`sub_53E580`) reads the record's fields strictly in file order `+108 -> +112 -> +120 -> +116`,
//! and the shipped header runs `... weight body legs hands head rear_amplify ...`. Both chains
//! agree.
//!
//! | code | zone | armour field |
//! |---|---|---|
//! | 1 | head | `+116` |
//! | 2 | body | `+108` |
//! | 3 | hands | `+120` |
//! | 4 | legs | `+112` |

use super::damage::HitZone;
use super::rng::Lehmer;

/// `head_hit_prb` -- the engine default, since no shipped row overrides it.
pub const HEAD_PROBABILITY: f32 = 0.1;
/// `hands_hit_prb`.
pub const HANDS_PROBABILITY: f32 = 0.2;
/// `legs_hit_prb`.
pub const LEGS_PROBABILITY: f32 = 0.3;

/// The original's own zone code for this zone: head `1`, body `2`, hands `3`, legs `4`.
#[must_use]
pub fn zone_code(zone: HitZone) -> i32 {
    match zone {
        HitZone::Head => 1,
        HitZone::Body => 2,
        HitZone::Hands => 3,
        HitZone::Legs => 4,
    }
}

/// The inverse of [`zone_code`]. `None` for a code the original's own switch does not name.
#[must_use]
pub fn zone_of_code(code: i32) -> Option<HitZone> {
    match code {
        1 => Some(HitZone::Head),
        2 => Some(HitZone::Body),
        3 => Some(HitZone::Hands),
        4 => Some(HitZone::Legs),
        _ => None,
    }
}

/// Which zone a given roll selects. Split out of [`roll_zone`] so every boundary can be tested at
/// an exact value.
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

/// Draw once and pick the zone.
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
            // A copy shows what the next draw WILL be without spending it on the real generator.
            let mut lookahead = rng;
            let roll = lookahead.next_f32();
            assert_eq!(roll_zone(&mut rng), zone_of_roll(roll));
        }
    }
}
