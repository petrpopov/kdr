//! M6.6: throwing a grenade -- how far a body can throw it, how wide the throw scatters, and how
//! likely it is to land where it was aimed.
//!
//! Three functions in the original, each one line of arithmetic over `Scripts/pol/unit_inv.txt`
//! constants that [`UnitInv`] already carries:
//!
//! | original     | this module                | what it answers                    |
//! |--------------|----------------------------|------------------------------------|
//! | `sub_5273C0` | [`scatter_radius`]         | how far off the aim point it lands |
//! | `sub_527310` | [`throw_accuracy_percent`] | the hit chance, `0..=100`          |
//! | `sub_527CC0` | [`max_throw_distance`]     | the longest throw this body has    |
//!
//! # The scatter radius, and the one comment in this file that turned out honest
//!
//! ```text
//! r = (GTF1 - (dexterity - GTF3) * GTF2) * distance / GTF4
//! r = clamp(r, 0, 1e10)
//! ```
//!
//! That is the shipped comment's own formula, term for term (`r = (GTF1 − GTF2·(ловкость −
//! GTF3))·дист/GTF4`), and this time the comment is RIGHT -- disassembled at
//! `0x5273C0..0x527432`, where `GTF1..4` are the globals `0x703F28`, `0x703F2C`, `0x703F30`,
//! `0x703F34` the `unit_inv.txt` loader writes. Shipped values: `7 / 0.07 / 10 / 10`. At the
//! shipped numbers a dexterity ABOVE `110` would make the bracket negative -- the clamp's lower
//! arm -- and no shipped body comes near that, so the clamp is dead in practice and modelled only
//! because the original has it.
//!
//! # The accuracy comment is NOT honest, and this is the second lie in this file
//!
//! The shipped comment says `точность броска гранаты равна GAF / dist`. `sub_527310` divides `GAF`
//! by the **scatter radius**, not by the distance:
//!
//! ```text
//! accuracy = clamp(trunc(ceil(GAF / r)), 0, 100)      // r is scatter_radius, not distance
//! ```
//!
//! Both are proportional to `1/distance`, so the comment is right in SHAPE, which is exactly why it
//! is easy to believe -- but it drops the dexterity term and the `GTF4` scaling entirely. At the
//! shipped constants the real accuracy is `GAF * GTF4 / ((GTF1 - (dex - GTF3) * GTF2) * dist)`,
//! i.e. `900 / ((7 - 0.07*(dex - 10)) * dist)`, so a dexterous thrower is MORE accurate at the same
//! range -- something the comment's formula cannot express at all.
//! [`the_accuracy_comment_disagrees_with_the_code`] computes both and fails if they ever agree.
//!
//! This is the same trap `super::accuracy`'s module doc documents for the shooting formula: two of
//! the formulas written into `unit_inv.txt` by the original developers do not match the code that
//! reads them. Treat every remaining comment in that file as a lead, not as a fact.
//!
//! ## Rounding, and the divide-by-zero the original walks into
//!
//! `ceil` is a real `ceil` (an IAT call to the CRT at `0x6812B8`, on a `double`), so accuracy
//! rounds UP; the `int` conversion afterwards is `cvttss2si`, truncation toward zero, which on an
//! already-integral value changes nothing. The clamp is `test eax,eax / jns` for the floor and
//! `cmp eax,100 / cmovg` for the ceiling.
//!
//! A scatter radius of exactly zero -- which the clamp's lower arm produces from any non-positive
//! bracket, and which `distance == 0` produces directly -- makes `GAF / r` infinite. `cvttss2si` of
//! an infinity is the x86 "integer indefinite" value `0x80000000`, which is NEGATIVE, so the floor
//! clamp catches it and the answer is **`0`, not `100`**. A perfectly-placed throw scores zero.
//! That is the original's arithmetic, not a hole in this port ([`a_zero_radius_scores_zero`]), and
//! it is reachable in play by aiming at the hex you are standing on.
//!
//! # The maximum throw
//!
//! ```text
//! max_distance = strength / GDF          // GDF = grenade_distance_factor = 3.3
//! ```
//!
//! Unclamped, and matching its comment. Strength here is the original's `sub_516760`, which is
//! `pool[+11] + pool[+21]` -- a base plus a modifier -- while the dexterity the scatter reads
//! (`sub_581860`) is the bare `pool[+13]` with no modifier at all. This module takes both as plain
//! numbers, the way [`super::accuracy`] takes the shooter's stats, so which pool word feeds them is
//! the caller's problem and not a fact this module can get wrong.
//!
//! # Where the grenade actually LANDS -- recovered 2026-08-08, and it is not a hit roll
//!
//! The port used to say the landing direction was unrecovered and to model the throw as a
//! pass/fail roll against [`throw_accuracy_percent`]. Both halves were wrong, and the corpus says
//! so in two independent places:
//!
//! * `sub_5BC750` (the `ThrowActivity` state machine, slot `0xD` -- the frame the hand opens) reads
//!   the thrower's live position, measures to the aim point, calls `sub_5273C0`
//!   ([`scatter_radius`]) and then `sub_5BC640(landing, aim, r * (1.0f - p))`, where `p` is the
//!   activity's `+0x24`. Disassembled at `0x5BC872`: `movss xmm0, [0x68210c]` (the same `1.0f`
//!   `explosion` reads) / `subss xmm0, [edi+0x24]` / `mulss xmm1, xmm0`.
//! * `p` is set when the activity is built: `sub_5B6E20` (the AI's attack command) and `sub_567EE0`
//!   (the player's) both compute `sub_527310(thrower, distance) * 0.01f` -- disassembled at
//!   `0x5B7114`, `mulss xmm0, [0x6822EC]`, the very constant [`super::attack::hit_probability`]
//!   already carries -- and hand it to `sub_5AE600`, which stores it at `ThrowActivity + 0x24`
//!   (`sub_5BC4A0`).
//!
//! ⇒ **there is no throw hit roll at all.** Accuracy does not decide pass/fail; it SHRINKS the
//! scatter circle. A 100% throw lands exactly on the aim point because the radius is multiplied by
//! zero, and a 0% throw gets the full [`scatter_radius`].
//!
//! [`scatter_landing`] is `sub_5BC640` itself, disassembled at `0x5BC640..0x5BC747`:
//!
//! ```text
//! offset = SCATTER_BASE * radius        ; [0x708B88] = (1, 0, 0)
//! offset *= rand()                      ; sub_510BE0, draw 1 -- how far out inside the circle
//! angle   = rand() * 6.2831855f         ; sub_510BE0, draw 2, constant [0x684A04]
//! q       = (cos angle, SCATTER_AXIS * sin angle)   ; sub_4B0950, axis [0x708B94] = (0, 0, 1)
//! landing = aim + rotate(q, offset)     ; sub_4B07C0, the ordinary quaternion rotation matrix
//! ```
//!
//! **TWO draws per throw, magnitude first**, which is the part a port cannot guess and the part
//! that keeps the generator in step. Two consequences of the arithmetic are the original's own and
//! reproduced deliberately: the distribution is uniform in RADIUS and therefore denser near the aim
//! point than a uniform-in-area scatter would be ([`the_scatter_is_uniform_in_radius_not_in_area`]),
//! and because `sub_4B0950` is handed the angle as if it were a HALF-angle the actual turn is
//! `2 * angle`, i.e. the circle is swept twice -- harmless, since the draw is uniform either way,
//! and kept because the port reproduces the arithmetic rather than its intent.
//!
//! The landing point keeps the aim point's own `z`: the axis is `+Z` and the base vector lies in
//! the XY plane, so the offset never has a vertical component.
//!
//! # What this module does NOT do
//!
//! No trajectory. `grenade_max_bounce` ([`UnitInv::grenade_max_bounce`], shipped `1`) is consumed by
//! `sub_40DA40`, the parabola-and-bounce builder behind `TracerParabolaModel` -- a geometry routine
//! about where the projectile visibly travels, not about the outcome. Only the LANDING POINT is
//! here; nothing models the arc it takes to get there, nor the bounce that may move it further.
//!
//! No damage. `grenades.txt` carries `basic_dmg`/`additional_dmg` and their types (note the
//! abbreviated column names -- they are not `basic_damage`), which go through the ordinary
//! [`super::damage`] pipeline. The blast RADIUS is no longer unresolved either: it is the `range`
//! column, and [`super::explosion::Blast::from_grenade`] carries the proof.

use super::unit_inv::UnitInv;

/// The upper arm of the clamp both `sub_5273C0` and `sub_527310` apply to the scatter radius --
/// `1e10`, read from VA `0x683360` and also present as the immediate `0x501502F9` the early-out
/// returns.
pub const RADIUS_CEILING: f32 = 1.0e10;

/// The accuracy clamp's upper arm: `cmp eax, 100 / cmovg`.
pub const ACCURACY_MAX: i32 = 100;

/// `sub_5273C0`: how far from the aim point a thrown grenade may land.
///
/// `dexterity` is the thrower's stat as an integer (the original converts it with `cvtdq2ps` before
/// the arithmetic, so it enters the formula exactly); `distance` is to the aim point, in world
/// units. Clamped into `0..=`[`RADIUS_CEILING`] -- see the module doc for why the lower arm is
/// unreachable at the shipped constants.
#[must_use]
pub fn scatter_radius(inv: &UnitInv, dexterity: i32, distance: f32) -> f32 {
    let radius = (inv.grenade_throw_factor1
        - (dexterity as f32 - inv.grenade_throw_factor3) * inv.grenade_throw_factor2)
        * distance
        / inv.grenade_throw_factor4;
    if radius < 0.0 {
        return 0.0;
    }
    if radius > RADIUS_CEILING {
        return RADIUS_CEILING;
    }
    radius
}

/// `sub_527310`: the chance a throw lands where it was aimed, as a whole percentage in
/// `0..=`[`ACCURACY_MAX`].
///
/// `GAF` divided by the SCATTER RADIUS, not by the distance -- the shipped comment is wrong, see the
/// module doc. Rounds UP, then clamps. A zero radius answers `0`, which is the original's own
/// arithmetic and deliberately reproduced.
#[must_use]
pub fn throw_accuracy_percent(inv: &UnitInv, dexterity: i32, distance: f32) -> i32 {
    let radius = scatter_radius(inv, dexterity, distance);
    let raw = (inv.grenade_accuracy_factor / radius).ceil();
    // `cvttss2si` of a non-finite value is `0x80000000`, i.e. `i32::MIN` -- negative, so the floor
    // clamp below turns it into zero. Rust's own `as` cast saturates instead, which would answer
    // `i32::MAX` for the same input and clamp to 100: the opposite outcome. The explicit non-finite
    // branch is what keeps this on the original's side of that difference.
    let truncated = if raw.is_finite() {
        raw as i32
    } else {
        i32::MIN
    };
    truncated.clamp(0, ACCURACY_MAX)
}

/// `sub_527CC0`: the longest distance this body can throw at all, `strength / GDF`. Unclamped.
#[must_use]
pub fn max_throw_distance(inv: &UnitInv, strength: i32) -> f32 {
    strength as f32 / inv.grenade_distance_factor
}

/// The offset direction `sub_5BC640` scales by the radius before rotating it -- read from VA
/// `0x708B88..0x708B93`, three consecutive words `1.0, 0.0, 0.0`.
///
/// It is a plain `+X` unit vector, so the scatter offset starts out lying along `+X` with the
/// radius as its length and the rotation below does all the direction-choosing.
pub const SCATTER_BASE: [f32; 3] = [1.0, 0.0, 0.0];

/// The axis `sub_5BC640` rotates the offset about -- VA `0x708B94..0x708B9F`, `0.0, 0.0, 1.0`.
/// Vertical, so a scattered grenade lands at the aim point's own height.
pub const SCATTER_AXIS: [f32; 3] = [0.0, 0.0, 1.0];

/// `[0x684A04]` = `0x40C90FDB`, the single-precision `2*pi` `sub_5BC640` multiplies its second draw
/// by. Read with `tools/pe_disasm.py` at `0x5BC6D6` (`mulss xmm0, dword ptr [0x684a04]`) and the
/// word itself out of `.rdata`.
pub const SCATTER_FULL_TURN: f32 = 6.283_185_5;

/// `sub_5BC750` at `0x5BC872`: what the scatter radius is actually multiplied by before the landing
/// point is drawn -- the raw [`scatter_radius`] shrunk by the throw's accuracy.
///
/// `accuracy_probability` is [`throw_accuracy_percent`] scaled by `0.01f`
/// ([`super::attack::hit_probability`] is the same `mulss` by `[0x6822EC]`), so it is in `0..=1` and
/// this is in `0..=`[`scatter_radius`]. A certain throw scatters by nothing at all.
///
/// The `1.0f` is `[0x68210c]`, the SAME word [`super::explosion::FALLOFF_UNIT`] names -- the
/// original reads one constant for both roles.
#[must_use]
pub fn effective_scatter_radius(
    inv: &UnitInv,
    dexterity: i32,
    distance: f32,
    accuracy_probability: f32,
) -> f32 {
    scatter_radius(inv, dexterity, distance) * (1.0 - accuracy_probability)
}

/// `sub_4B0950` + `sub_4B07C0`: rotate `v` by the quaternion `(w, x, y, z)`.
///
/// Written out in the original's own term order (`sub_4B07C0`, `0x4B07C0..0x4B0948`) rather than
/// via glam, because this feeds a landing point that a future golden table will diff bit for bit and
/// f32 addition is not associative. `q` is `[w, x, y, z]`, which is the layout `sub_4B0950` writes:
/// `this[0] = cos(angle)`, `this[1..3] = axis * sin(angle)`.
fn rotate_by_quaternion(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let (w, x, y, z) = (q[0], q[1], q[2], q[3]);
    let x2 = x * 2.0;
    let y2 = y * 2.0;
    let z2 = z * 2.0;
    let xx = x * x2;
    let yy = y * y2;
    let zz = z * z2;
    let xy = x * y2;
    let xz = x * z2;
    let yz = y * z2;
    let wx = w * x2;
    let wy = w * y2;
    let wz = w * z2;
    [
        (v[1] * (xy - wz) + v[0] * (1.0 - (zz + yy))) + v[2] * (xz + wy),
        (v[1] * (1.0 - (zz + xx)) + v[0] * (xy + wz)) + v[2] * (yz - wx),
        (v[0] * (xz - wy) + v[1] * (yz + wx)) + v[2] * (1.0 - (yy + xx)),
    ]
}

/// `sub_5BC640`: where the grenade actually lands, given the aim point and the effective scatter
/// radius.
///
/// **Draws TWICE**, magnitude first and angle second -- see the module doc for the disassembly and
/// for why the sweep is `2 * angle`. `radius == 0.0` (a certain throw) still spends both draws: the
/// original has no short circuit here, unlike [`super::attack::hits`], and skipping them would put
/// the generator two steps ahead of the original's from that throw on.
#[must_use]
pub fn scatter_landing(aim: [f32; 3], radius: f32, rng: &mut super::rng::Lehmer) -> [f32; 3] {
    let scaled = [
        SCATTER_BASE[0] * radius,
        SCATTER_BASE[1] * radius,
        SCATTER_BASE[2] * radius,
    ];
    // Draw 1: how far out inside the circle. Uniform in RADIUS, not in area.
    let magnitude = rng.next_f32();
    let offset = [
        scaled[0] * magnitude,
        scaled[1] * magnitude,
        scaled[2] * magnitude,
    ];
    // Draw 2: the direction.
    let angle = rng.next_f32() * SCATTER_FULL_TURN;
    let (sin, cos) = (angle.sin(), angle.cos());
    let quaternion = [
        cos,
        SCATTER_AXIS[0] * sin,
        SCATTER_AXIS[1] * sin,
        SCATTER_AXIS[2] * sin,
    ];
    let rotated = rotate_by_quaternion(quaternion, offset);
    [
        aim[0] + rotated[0],
        aim[1] + rotated[1],
        aim[2] + rotated[2],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped constants, spelled out the way [`super::super::accuracy`]'s own tests spell them
    /// -- the file itself is checked by the real-data gate in `tests/logic_movepoints.rs`, so these
    /// unit tests stay independent of the game directory.
    fn shipped() -> UnitInv {
        UnitInv {
            hex_cost_factor1: 10.0,
            hex_cost_factor2: 1.2,
            hex_cost_factor3: 100.0,
            hex_cost_run_factor: 1.31,
            hex_cost_crouch_factor: 2.0,
            turn_angle_for_1mp: 90.0,
            mps_for_pose_change: 7,
            max_weight_factor: 2.5,
            mps_for_turn_strength_factor: 1.5,
            mps_for_turn_weight_factor: 1.1,
            movepoints_for_use: 3,
            movepoints_for_shipment: 0,
            movepoints_for_landing: 0,
            accuracy_common_factor: 1.0,
            accuracy_unit_factor: 1.2,
            accuracy_ammo_factor: 1.0,
            accuracy_distance_factor: 1.0,
            accuracy_distance_power: 1.1,
            accuracy_weapon_value: 1.01,
            accuracy_weapon_factor: 100.0,
            accuracy_sit_factor: 0.25,
            snapshot_accuracy_factor: 2.0,
            autoshot_accuracy_factor: 2.5,
            accuracy_fall_factor: 1.0,
            accuracy_min_scatter: 0.3,
            accuracy_max_scatter: 0.6,
            grenade_max_bounce: 1,
            grenade_throw_factor1: 7.0,
            grenade_throw_factor2: 0.07,
            grenade_throw_factor3: 10.0,
            grenade_throw_factor4: 10.0,
            grenade_accuracy_factor: 90.0,
            grenade_distance_factor: 3.3,
            explosion_damage_base: 70.0,
            damage_fall_off_factor: 10.0,
        }
    }

    /// The radius, computed by hand off the shipped constants at a dexterity in the middle of the
    /// human range: `(7 - (30 - 10) * 0.07) * 6 / 10 = 3.36`.
    #[test]
    fn the_scatter_radius_matches_the_hand_computed_value() {
        let inv = shipped();
        let radius = scatter_radius(&inv, 30, 6.0);
        assert!((radius - 3.36).abs() < 1e-5, "expected 3.36, got {radius}");
    }

    /// The radius grows in proportion to the distance and shrinks as dexterity rises -- both terms
    /// pinned separately, so a mutation that drops either one is caught.
    #[test]
    fn the_radius_grows_with_distance_and_falls_with_dexterity() {
        let inv = shipped();
        let near = scatter_radius(&inv, 30, 3.0);
        let far = scatter_radius(&inv, 30, 6.0);
        assert!((far - near * 2.0).abs() < 1e-5, "{far} vs {near}");

        let clumsy = scatter_radius(&inv, 10, 6.0);
        let deft = scatter_radius(&inv, 60, 6.0);
        assert!(deft < clumsy, "{deft} should beat {clumsy}");
    }

    /// The lower clamp: a bracket that goes negative answers zero rather than a negative radius.
    /// Unreachable at the shipped constants (it needs dexterity past 110), so it is exercised on a
    /// deliberately doctored copy.
    #[test]
    fn a_negative_bracket_clamps_to_zero() {
        let inv = shipped();
        assert_eq!(scatter_radius(&inv, 200, 6.0), 0.0);
        // ...and stays zero rather than turning back positive further out.
        assert_eq!(scatter_radius(&inv, 200, 100.0), 0.0);
    }

    /// The upper clamp, at a distance no level is anywhere near.
    #[test]
    fn an_enormous_distance_clamps_to_the_ceiling() {
        let inv = shipped();
        assert_eq!(scatter_radius(&inv, 30, 1e12), RADIUS_CEILING);
    }

    /// Zero distance is zero radius -- the aim point is where you stand.
    #[test]
    fn zero_distance_is_zero_radius() {
        let inv = shipped();
        assert_eq!(scatter_radius(&inv, 30, 0.0), 0.0);
    }

    /// Accuracy off the hand-computed radius: `ceil(90 / 3.36) = ceil(26.79) = 27`.
    #[test]
    fn accuracy_is_the_factor_over_the_radius_rounded_up() {
        let inv = shipped();
        assert_eq!(throw_accuracy_percent(&inv, 30, 6.0), 27);
    }

    /// Rounding is UP, not to nearest and not truncating: at a radius that divides `90` into a value
    /// just past an integer the answer is the next integer up.
    #[test]
    fn accuracy_rounds_up_rather_than_truncating() {
        let inv = shipped();
        // (7 - (30-10)*0.07) * 5 / 10 = 2.8; 90 / 2.8 = 32.142..., which truncates to 32.
        let radius = scatter_radius(&inv, 30, 5.0);
        assert!((radius - 2.8).abs() < 1e-5, "{radius}");
        assert_eq!(throw_accuracy_percent(&inv, 30, 5.0), 33);
    }

    /// The upper clamp: a close throw would score far past 100 and is cut to 100.
    #[test]
    fn a_close_throw_clamps_at_a_hundred() {
        let inv = shipped();
        assert_eq!(throw_accuracy_percent(&inv, 30, 0.5), ACCURACY_MAX);
    }

    /// A zero radius divides by zero and the original's `cvttss2si` turns the infinity NEGATIVE, so
    /// the floor clamp answers zero. Reproduced deliberately -- see the module doc.
    #[test]
    fn a_zero_radius_scores_zero() {
        let inv = shipped();
        assert_eq!(scatter_radius(&inv, 30, 0.0), 0.0);
        assert_eq!(throw_accuracy_percent(&inv, 30, 0.0), 0);
        // The same hole from the other side: a clamped-to-zero bracket.
        assert_eq!(throw_accuracy_percent(&inv, 200, 6.0), 0);
    }

    /// Accuracy falls off with range and rises with dexterity.
    #[test]
    fn accuracy_falls_with_range_and_rises_with_dexterity() {
        let inv = shipped();
        assert!(throw_accuracy_percent(&inv, 30, 8.0) < throw_accuracy_percent(&inv, 30, 4.0));
        assert!(throw_accuracy_percent(&inv, 60, 8.0) > throw_accuracy_percent(&inv, 10, 8.0));
    }

    /// The shipped comment's formula (`GAF / distance`) and the code's (`GAF / radius`) must NOT
    /// agree -- if a future edit ever makes them agree, the module doc's central claim is wrong and
    /// this test says so. See [`super::accuracy`]'s equivalent guard for the shooting formula.
    #[test]
    fn the_accuracy_comment_disagrees_with_the_code() {
        let inv = shipped();
        for dexterity in [10, 30, 60] {
            for distance in [2.0f32, 4.0, 6.0, 8.0] {
                let from_the_comment = (inv.grenade_accuracy_factor / distance).ceil() as i32;
                let from_the_code = throw_accuracy_percent(&inv, dexterity, distance);
                assert_ne!(
                    from_the_comment.clamp(0, ACCURACY_MAX),
                    from_the_code,
                    "dexterity {dexterity}, distance {distance}"
                );
            }
        }
    }

    /// The maximum throw, hand-computed: `30 / 3.3 = 9.09...`.
    #[test]
    fn the_max_throw_is_strength_over_the_distance_factor() {
        let inv = shipped();
        let reach = max_throw_distance(&inv, 30);
        assert!((reach - 30.0 / 3.3).abs() < 1e-5, "{reach}");
        assert!(max_throw_distance(&inv, 60) > reach);
        assert_eq!(max_throw_distance(&inv, 0), 0.0);
    }

    /// Every shipped grenade's own `range` column sits inside what an ordinary body can throw, so
    /// the two numbers are at least consistent -- a sanity check on the reading of `GDF`, not a
    /// claim about what `range` means (see the module doc).
    #[test]
    fn a_typical_body_can_out_throw_every_shipped_grenade_range() {
        let inv = shipped();
        let reach = max_throw_distance(&inv, 30);
        for range in [4.0f32, 5.0, 6.0, 7.0] {
            assert!(range <= reach, "range {range} beyond reach {reach}");
        }
    }

    /// The three data words `sub_5BC640` reads, spelled out as the bit patterns the PE carries.
    /// A future edit that "tidies" the base vector into the axis (or vice versa) would turn the
    /// scatter into a vertical one, and nothing else in the port would notice.
    #[test]
    fn the_scatter_constants_are_the_words_the_binary_carries() {
        assert_eq!(SCATTER_BASE, [1.0, 0.0, 0.0]);
        assert_eq!(SCATTER_AXIS, [0.0, 0.0, 1.0]);
        assert_eq!(SCATTER_FULL_TURN.to_bits(), 0x40c9_0fdb);
        // ...and the two vectors are NOT the same, which is the whole reason the offset turns at
        // all: rotating a vector about itself is the identity.
        assert_ne!(SCATTER_BASE, SCATTER_AXIS);
    }

    /// `1 - p` at both ends and in the middle. `p` comes from `throw_accuracy_percent * 0.01f`, so
    /// `0..=1` is its whole range.
    #[test]
    fn the_effective_radius_is_the_raw_one_shrunk_by_the_accuracy() {
        let inv = shipped();
        let raw = scatter_radius(&inv, 30, 6.0);
        assert!((raw - 3.36).abs() < 1e-5, "{raw}");
        assert_eq!(effective_scatter_radius(&inv, 30, 6.0, 0.0), raw);
        assert_eq!(effective_scatter_radius(&inv, 30, 6.0, 1.0), 0.0);
        let half = effective_scatter_radius(&inv, 30, 6.0, 0.5);
        assert!((half - raw * 0.5).abs() < 1e-6, "{half} vs {raw}");
        // The accuracy SHRINKS, it does not grow: a better throw is never scattered further.
        assert!(effective_scatter_radius(&inv, 30, 6.0, 0.9) < half);
    }

    /// The landing point, computed from an INDEPENDENT source: the two draws taken off a separate
    /// generator, and the closed form of the rotation (`2 * angle` about `+Z`, see the module doc)
    /// rather than the quaternion this module actually runs.
    #[test]
    fn the_landing_matches_the_closed_form_of_the_rotation() {
        let aim = [10.0_f32, -4.0, 2.5];
        let radius = 3.0_f32;

        // ⭐ 2026-08-21: `with_states`, а не `new` — вещественным потоком зерно не управляет,
        // `new` всегда ставит его в 1 (`crate::logic::rng`'s module doc). Здесь нужен именно
        // известный ВЕЩЕСТВЕННЫЙ поток: обе величины разброса тянутся из него.
        let mut sampler = super::super::rng::Lehmer::with_states(1, 1234);
        let magnitude = sampler.next_f32();
        let angle = sampler.next_f32() * SCATTER_FULL_TURN;
        // sub_4B0950 is handed `angle` where a half-angle belongs, so the turn is twice that.
        let turn = 2.0 * angle;
        let expected = [
            aim[0] + radius * magnitude * turn.cos(),
            aim[1] + radius * magnitude * turn.sin(),
            aim[2],
        ];

        let mut rng = super::super::rng::Lehmer::with_states(1, 1234);
        let landing = scatter_landing(aim, radius, &mut rng);
        for axis in 0..3 {
            assert!(
                (landing[axis] - expected[axis]).abs() < 1e-4,
                "axis {axis}: expected {}, got {}",
                expected[axis],
                landing[axis]
            );
        }

        // Rejected hypothesis: the turn is `angle`, not `2 * angle`. At this seed the two differ
        // by more than the tolerance above, so an implementation that halved it would fail here.
        let single = [
            aim[0] + radius * magnitude * angle.cos(),
            aim[1] + radius * magnitude * angle.sin(),
        ];
        assert!(
            (landing[0] - single[0]).abs() > 1e-3 || (landing[1] - single[1]).abs() > 1e-3,
            "a single-angle turn must not reproduce the landing"
        );
    }

    /// The draw ORDER: magnitude first, angle second. Swapping them still produces a point inside
    /// the circle, so nothing but this test would catch it -- and it would put every later roll in
    /// the game on a different value.
    #[test]
    fn the_first_draw_is_the_magnitude_and_the_second_is_the_angle() {
        let aim = [0.0_f32, 0.0, 0.0];
        let radius = 4.0_f32;

        let mut sampler = super::super::rng::Lehmer::new(777);
        let first = sampler.next_f32();
        let second = sampler.next_f32();
        // The two draws must actually differ, or the test could not tell the orders apart.
        assert!((first - second).abs() > 1e-3, "{first} vs {second}");

        let mut rng = super::super::rng::Lehmer::new(777);
        let landing = scatter_landing(aim, radius, &mut rng);
        let miss = (landing[0] * landing[0] + landing[1] * landing[1]).sqrt();

        assert!(
            (miss - radius * first).abs() < 1e-4,
            "the magnitude must come from the FIRST draw: expected {}, got {miss}",
            radius * first
        );
        assert!(
            (miss - radius * second).abs() > 1e-3,
            "the magnitude must NOT come from the second draw"
        );
    }

    /// A zero radius lands on the aim point exactly -- and still spends both draws, because
    /// `sub_5BC640` has no short circuit. A port that skipped them would run two steps ahead of the
    /// original's generator from the first certain throw on.
    #[test]
    fn a_zero_radius_lands_on_aim_and_still_spends_both_draws() {
        let aim = [1.5_f32, -2.5, 3.5];
        let mut rng = super::super::rng::Lehmer::new(42);
        assert_eq!(scatter_landing(aim, 0.0, &mut rng), aim);

        let mut reference = super::super::rng::Lehmer::new(42);
        let _ = reference.next_f32();
        let _ = reference.next_f32();
        assert_eq!(rng.next_f32().to_bits(), reference.next_f32().to_bits());
    }

    /// The distribution is uniform in RADIUS, which is what `offset * rand()` gives -- so the mean
    /// miss is `r/2`. A uniform-in-AREA scatter (the one a `sqrt(rand())` would give, and the one a
    /// well-meaning rewrite reaches for) has a mean of `2r/3`, and this fails against that.
    #[test]
    fn the_scatter_is_uniform_in_radius_not_in_area() {
        let aim = [0.0_f32, 0.0, 0.0];
        let radius = 10.0_f32;
        let mut rng = super::super::rng::Lehmer::new(2024);
        let samples = 20_000;
        let mut total = 0.0_f64;
        for _ in 0..samples {
            let landing = scatter_landing(aim, radius, &mut rng);
            total += f64::from((landing[0] * landing[0] + landing[1] * landing[1]).sqrt());
        }
        let mean = total / f64::from(samples);
        assert!(
            (mean - 5.0).abs() < 0.15,
            "uniform-in-radius mean should be ~5.0, got {mean}"
        );
        assert!(
            (mean - 20.0 / 3.0).abs() > 1.0,
            "must NOT be the uniform-in-area mean 6.667, got {mean}"
        );
    }
}
