//! M6.5: the area blast -- who a blast reaches, and how much of it survives the distance.
//!
//! The original's blast lives in `ParadiseExpMan`, the concrete implementation of the abstract
//! `ExplosionManager` interface. It was long recorded as "not found" because its vtable never
//! made it into the RTTI scan: the static instance sits at `0x6F154C`, its vtable pointer is
//! `0x682C44`, and only the complete-object locator in front of that table
//! (`0x682C40 -> 0x69C700 -> ".?AVParadiseExpMan@@"`) names the class. The global the game
//! dispatches through is `dword_70BDF4`.
//!
//! Five entry points reach it -- `DamagerImp` slots 1..5, all thin wrappers that install a
//! `DSBridge` damage strategy and then call one `ParadiseExpMan` slot -- and all five converge on
//! `sub_430BD0`. That function is the blast: it walks the scene, decides who is inside, and hands
//! the survivors to the effect and damage machinery.
//!
//! | original                | this module                | what it answers                     |
//! |-------------------------|----------------------------|-------------------------------------|
//! | `0x430DE7..0x430E90`    | [`distance_to_box`]        | how far the blast point is from a body |
//! | `0x430E90`              | [`reaches`]                | is that body inside the blast at all   |
//! | `0x430E96..0x430EBA`    | [`falloff`]                | how much of the blast survives the gap |
//! | `0x430EBA..0x430EE3`    | [`breaks`]                 | does what is left beat the body's strength |
//! | `0x430BE8`              | [`MAX_CHAIN_DEPTH`]        | how deep blasts may set off blasts     |
//!
//! # Distance is measured to the box, not to the centre
//!
//! Every object carries an axis-aligned box in its tail (`+0x91C..+0x924` is the low corner,
//! `+0x928..+0x930` the high one). The original takes the per-axis gap to that box -- zero while
//! the blast point is between the two corners on that axis -- and then the length of the gap
//! vector. A blast standing inside a wide object is therefore at distance zero from it, however
//! far its centre may be.
//!
//! # The falloff is an inverse CUBE
//!
//! ```text
//! factor = 1.0                     if distance <= 1.0
//! factor = 1.0 / (distance ** 3)   otherwise
//! ```
//!
//! The `1.0` is one constant read twice, from `0x68210C`; both the threshold and the numerator
//! are that same word. The exponent is three, not two: `movaps xmm0, xmm1; mulss xmm0, xmm1;
//! mulss xmm0, xmm1` at `0x430EA3`, then `divss`. Damage therefore dies off very fast -- at four
//! metres only a sixty-fourth of the blast is left.
//!
//! Both are verified against the ORIGINAL rather than against this reading: the tables in
//! `oracle/gold/explosion_distance.tsv` and `explosion_falloff.tsv` come from EXECUTING those
//! byte ranges out of `kdgame.exe` (`tools/gen_gold_explosion.py`), and `tests/oracle_m6_math.rs`
//! diffs them against this module bit for bit.
//!
//! # Bodies are not objects
//!
//! Scenery and the living take the same blast through two different falloffs. `sub_430BD0` walks
//! the scene and decides which OBJECTS give way; the living are reached by `sub_401760`, the loop
//! that calls slot 1 of the `DSBridge` damage strategy per entity, and it scales the three damage
//! amounts by [`body_falloff`] -- a plateau of a third of the blast radius, then an inverse cube
//! of the distance past that plateau. See both functions for why the difference matters.
//!
//! # What is deliberately NOT here
//!
//! Past `DSBridge` slot 1 the damage joins the ordinary single-hit path (`sub_522470` ->
//! `EntityDamager` -> armour and range falloff), which `logic::damage` already models. Wiring
//! this module to live bodies waits on a runtime that has them; this module answers the geometry
//! and the arithmetic only.

/// Damage entries a blast carries. The original's parameter block holds exactly three
/// `(kind, amount)` pairs at `+0x1C`, `+0x24` and `+0x2C`.
pub const DAMAGE_ENTRIES: usize = 3;

/// How deep a blast may set off another blast.
///
/// `sub_430BD0` opens by incrementing `dword_70C2E8` and, if the counter went ABOVE three, undoes
/// the increment and returns without doing anything at all. So three blasts may be in flight at
/// once and a fourth is dropped silently -- not deferred, not queued, dropped.
pub const MAX_CHAIN_DEPTH: u32 = 3;

/// The distance at and below which the blast does not weaken, and the numerator of the falloff.
///
/// One constant, read from `0x68210C`, used for both roles.
pub const FALLOFF_UNIT: f32 = 1.0;

/// Damage kinds a blast actually delivers.
///
/// `sub_430BD0` rewrites every entry whose kind is not one of these to zero before it does
/// anything else (`0x430C9A`: `if (kind != 1 && kind != 6 && kind != 5) kind = 0`), so an entry
/// of any other kind is inert -- it neither destroys nor is passed on.
pub const DELIVERED_KINDS: [i32; 3] = [1, 5, 6];

/// Is this damage kind one the blast delivers?
pub fn delivers_kind(kind: i32) -> bool {
    DELIVERED_KINDS.contains(&kind)
}

/// Distance from a blast point to an axis-aligned box, zero when the point is inside it.
///
/// The multiply-add order matches the original exactly (`y`, then `x`, then `z`), because the
/// oracle compares bit patterns and f32 addition is not associative.
pub fn distance_to_box(point: [f32; 3], low: [f32; 3], high: [f32; 3]) -> f32 {
    let gap = |p: f32, lo: f32, hi: f32| {
        if lo > p {
            lo - p
        } else if p > hi {
            p - hi
        } else {
            0.0
        }
    };
    let x = gap(point[0], low[0], high[0]);
    let y = gap(point[1], low[1], high[1]);
    let z = gap(point[2], low[2], high[2]);
    (y * y + x * x + z * z).sqrt()
}

/// Is a body at this distance inside the blast?
///
/// `comiss xmm1, [ebx+0x18]; ja` at `0x430E90`: strictly farther than the radius is out, exactly
/// at the radius is in.
pub fn reaches(distance: f32, radius: f32) -> bool {
    distance <= radius
}

/// How much of the blast survives the gap between it and a destructible OBJECT.
///
/// Bodies use [`body_falloff`] instead, and it is a different formula.
pub fn falloff(distance: f32) -> f32 {
    if distance <= FALLOFF_UNIT {
        FALLOFF_UNIT
    } else {
        FALLOFF_UNIT / (distance * distance * distance)
    }
}

/// The share of the blast radius inside which a body takes the blast undiminished.
///
/// Read from `0x682108`, which holds `0.3333333432674408` -- the f32 nearest a third, not a
/// third. It is used as a multiplier, so the port must carry the same rounded constant.
pub const BODY_PLATEAU_SHARE: f32 = 0.333_333_34;

/// How much of the blast survives the gap between it and a BODY.
///
/// A different formula from the one objects get ([`falloff`]), disassembled at
/// `0x4018A6..0x4018E9` inside `sub_401760` -- the per-entity loop that actually delivers blast
/// damage to the living:
///
/// ```text
/// plateau = radius * 0.33333334
/// factor  = 1.0                                  while distance < plateau
/// factor  = 1.0 / ((distance - plateau + 1) ** 3) from there on
/// ```
///
/// Two things differ from the object formula, and both matter. The flat zone is a THIRD OF THE
/// BLAST RADIUS rather than a fixed metre, so a wider blast is undiminished further out. And the
/// cube is taken of the distance measured FROM the plateau edge plus one, so the decay starts
/// gently instead of dropping off a cliff -- a body one metre past the plateau keeps an eighth,
/// where an object one metre out keeps everything.
///
/// The numerator is the same `1.0` from `0x68210C` (`movaps xmm1, xmm2` at `0x4018E2`, which is
/// why it is one and not the bracket).
pub fn body_falloff(distance: f32, radius: f32) -> f32 {
    let plateau = radius * BODY_PLATEAU_SHARE;
    if plateau > distance {
        FALLOFF_UNIT
    } else {
        let reach = distance - plateau + FALLOFF_UNIT;
        FALLOFF_UNIT / (reach * reach * reach)
    }
}

/// Does what is left of the blast beat this body's strength?
///
/// `comiss xmm3, xmm7; jb` at `0x430EC2`: the body gives way only when its strength is STRICTLY
/// below the surviving damage. Equal strength holds.
///
/// The original converts the strength field (`object + 0x64`) from an int with `cvtdq2ps`, which
/// is why this takes an `i32`.
pub fn breaks(strength: i32, amount: f32, falloff: f32) -> bool {
    (strength as f32) < amount * falloff
}

/// Everything a blast needs to know about one body it might reach.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blast {
    /// Where the blast went off.
    pub point: [f32; 3],
    /// Nothing past this distance is touched.
    pub radius: f32,
    /// `(kind, amount)`, in the original's own order.
    pub damage: [(i32, f32); DAMAGE_ENTRIES],
}

impl Blast {
    /// Does this blast break a body whose box is `low..high` and whose strength is `strength`?
    ///
    /// Mirrors the whole gate in `sub_430BD0`: distance to the box, the radius test, the falloff,
    /// and then any one delivered entry beating the strength.
    ///
    /// The original runs the same strength comparison twice -- once at `0x430D95` with no falloff
    /// at all, once at `0x430EBA` with it. The first pass is a pure early-out and cannot change
    /// the answer, because the falloff never exceeds `1.0`; it is not modelled.
    pub fn breaks_body(&self, low: [f32; 3], high: [f32; 3], strength: i32) -> bool {
        let distance = distance_to_box(self.point, low, high);
        if !reaches(distance, self.radius) {
            return false;
        }
        let factor = falloff(distance);
        self.damage
            .iter()
            .any(|&(kind, amount)| delivers_kind(kind) && breaks(strength, amount, factor))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_inside_the_box_is_at_distance_zero() {
        let low = [-1.5, 2.0, 0.25];
        let high = [0.5, 6.0, 2.25];
        assert_eq!(distance_to_box([-0.5, 4.0, 1.0], low, high), 0.0);
        // And so is a point exactly on a corner.
        assert_eq!(distance_to_box(low, low, high), 0.0);
        assert_eq!(distance_to_box(high, low, high), 0.0);
    }

    #[test]
    fn distance_is_measured_to_the_nearest_face_not_to_the_centre() {
        let low = [0.0, 0.0, 0.0];
        let high = [10.0, 1.0, 1.0];
        // The centre is five along x, but the box reaches to x = 10, so a point at x = 13 is
        // three away, not eight.
        assert_eq!(distance_to_box([13.0, 0.5, 0.5], low, high), 3.0);
        // Only the axes that are outside contribute: x is 3 past the face, y is 4 past it, z is
        // inside and adds nothing.
        assert_eq!(distance_to_box([13.0, 5.0, 0.5], low, high), 5.0);
    }

    #[test]
    fn the_falloff_is_flat_up_to_one_and_an_inverse_cube_after() {
        assert_eq!(falloff(0.0), 1.0);
        assert_eq!(falloff(1.0), 1.0);
        assert_eq!(falloff(2.0), 0.125);
        assert_eq!(falloff(4.0), 0.015625);
        // An inverse SQUARE would give 0.25 and 0.0625 here. It does not.
        assert_ne!(falloff(2.0), 0.25);
        assert_ne!(falloff(4.0), 0.0625);
    }

    #[test]
    fn both_sides_of_the_falloff_threshold() {
        let just_under = 1.0_f32 - f32::EPSILON;
        let just_over = 1.0_f32 + f32::EPSILON;
        assert_eq!(falloff(just_under), 1.0);
        assert_eq!(falloff(1.0), 1.0);
        assert!(falloff(just_over) < 1.0);
    }

    #[test]
    fn the_radius_includes_its_own_edge() {
        assert!(reaches(5.0, 5.0));
        assert!(reaches(4.999, 5.0));
        assert!(!reaches(5.001, 5.0));
    }

    #[test]
    fn equal_strength_holds_and_one_point_more_damage_breaks() {
        // falloff of 1.0 keeps the arithmetic on the comparison itself.
        assert!(!breaks(70, 70.0, 1.0));
        assert!(breaks(70, 70.001, 1.0));
        assert!(!breaks(70, 69.999, 1.0));
    }

    #[test]
    fn only_kinds_one_five_and_six_are_delivered() {
        assert!(delivers_kind(1));
        assert!(delivers_kind(5));
        assert!(delivers_kind(6));
        for kind in [0, 2, 3, 4, 7, 8, -1] {
            assert!(!delivers_kind(kind), "kind {kind} must be inert");
        }
    }

    #[test]
    fn an_undelivered_kind_cannot_break_a_body_however_big_it_is() {
        let blast = Blast {
            point: [0.0, 0.0, 0.0],
            radius: 100.0,
            damage: [(2, 1.0e6), (0, 1.0e6), (7, 1.0e6)],
        };
        assert!(!blast.breaks_body([0.0; 3], [1.0; 3], 1));
    }

    #[test]
    fn distance_kills_the_blast_long_before_the_radius_does() {
        let blast = Blast {
            point: [0.0, 0.0, 0.0],
            radius: 20.0,
            damage: [(1, 100.0), (0, 0.0), (0, 0.0)],
        };
        let body = |x: f32| ([x, 0.0, 0.0], [x, 0.0, 0.0]);
        // Distance 4 leaves 100/64 = 1.5625, which beats a strength of 1 but not of 2.
        let (low, high) = body(4.0);
        assert!(blast.breaks_body(low, high, 1));
        assert!(!blast.breaks_body(low, high, 2));
        // At 10, still well inside the radius, only 0.1 of the hundred is left: it no longer
        // beats even a strength of 1.
        let (low, high) = body(10.0);
        assert!(!blast.breaks_body(low, high, 1));
    }

    #[test]
    fn the_chain_depth_is_three() {
        assert_eq!(MAX_CHAIN_DEPTH, 3);
    }

    #[test]
    fn a_body_keeps_the_whole_blast_inside_a_third_of_the_radius() {
        // Radius 9 puts the plateau at 3.
        assert_eq!(body_falloff(0.0, 9.0), 1.0);
        assert_eq!(body_falloff(2.999, 9.0), 1.0);
        // At the plateau edge itself the decay branch takes over, and its first value is still
        // exactly 1.0 -- the two branches meet without a step.
        assert_eq!(body_falloff(3.0, 9.0), 1.0);
        assert!(body_falloff(3.001, 9.0) < 1.0);
    }

    #[test]
    fn a_body_decays_from_the_plateau_edge_not_from_the_blast() {
        // Radius 9, plateau 3: one metre past the plateau leaves 1/2^3.
        assert_eq!(body_falloff(4.0, 9.0), 0.125);
        // Same absolute distance, wider blast: radius 12 puts the plateau at 4, so the body is
        // still untouched where the narrower blast had already cut it to an eighth.
        assert_eq!(body_falloff(4.0, 12.0), 1.0);
    }

    #[test]
    fn bodies_and_objects_do_not_share_a_falloff() {
        // Two metres out from a radius-9 blast: an object keeps an eighth, a body keeps all.
        assert_eq!(falloff(2.0), 0.125);
        assert_eq!(body_falloff(2.0, 9.0), 1.0);
        assert_ne!(falloff(2.0), body_falloff(2.0, 9.0));
        // And far out the body keeps MORE, because its cube counts from the plateau.
        assert!(body_falloff(10.0, 9.0) > falloff(10.0));
    }

    #[test]
    fn the_plateau_constant_is_the_rounded_third_the_original_carries() {
        // The exact word the original multiplies by, read from 0x682108.
        assert_eq!(BODY_PLATEAU_SHARE.to_bits(), 0x3eaa_aaab);
        // f32 cannot hold a third, and this word rounds UP: the plateau is a hair WIDER than a
        // third of the radius. That is why the port carries the constant instead of dividing at
        // wider precision -- `1.0 / 3.0` in f64 would put the plateau edge slightly nearer.
        assert!(f64::from(BODY_PLATEAU_SHARE) > 1.0 / 3.0);
    }
}
