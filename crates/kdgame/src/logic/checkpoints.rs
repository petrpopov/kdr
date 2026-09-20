//! M9: where a CIVILIAN walks -- `CheckPoints` and its two shipped subclasses.
//!
//! A civilian node does not patrol the way an enemy does. `CivilianNode` is built by the civilian
//! factory (`sub_5526E0`, recon note on that address) with a `CheckPoints` object that answers "the
//! next place to stand", and which subclass it gets is decided by the `ai.txt` `type` cell:
//!
//! | `ai.txt` cell | object | built by |
//! |---|---|---|
//! | `setednpc(<name>)` | `SimpleCheckPoints` | `sub_522150` |
//! | `randomNPC(<n>)` | `CircleCheckPoints` | `sub_5221F0` |
//! | `bus(<name>)` | `SimpleBusRoute` | `sub_5220D0` |
//!
//! ⚠️ **This corrects a long-standing note in this project.** The recon note on `0x5A13D0` said
//! `SimpleCheckPoints`/`CircleCheckPoints` were built "out of a `bus(<name>)` argument". They are
//! not: `bus` builds `SimpleBusRoute`, a third class entirely. `CircleCheckPoints` IS
//! `randomNPC(<n>)`, and the argument that the shipped `h_house` rows spell `randomNPC(4)` is that
//! `n`.
//!
//! Only the circle is modelled here. `setednpc` names a route authored elsewhere in the data and no
//! shipped `h_house` row uses it; `bus` is a vehicle route. Both are left out rather than guessed
//! at.

use serde::{Deserialize, Serialize};

use super::rng::Lehmer;

/// M12 (P1-12): what `CheckPoints` slot 3 (`vtable +12`) fills in -- **FOUR fields, not two**.
///
/// PROVED BY DISASSEMBLER, from the stack layout of the one caller that reads all of them,
/// `sub_598A00` (`CivilianNode` state `5`):
///
/// ```asm
/// 0x00598a25  mov  byte ptr [ebp - 0xc], 0     ; the wait flag, zeroed BEFORE the call
/// 0x00598a2f  call dword ptr [edx + 0xc]       ; CheckPoints slot 3, handed [ebp-0x18]
/// ...          [ebp-0x18] = x, [ebp-0x14] = y, [ebp-0x10] = facing, [ebp-0xc] = wait
/// 0x00598a69  cmp  byte ptr [ebp - 0xc], 0     ; ...and read back afterwards
/// ```
///
/// ⚠️ **`wait` is what decides whether a civilian pauses on arrival at all**, and
/// [`CirclePoints`] never sets it: `sub_522F60`, the circle's own slot 3, is three dword stores
/// into `[ebp-0x18]`, `[ebp-0x14]` and `[ebp-0x10]` and never reaches `[ebp-0xc]`. So the pause
/// code of `CivilianNode` states `5` and `2` is live and correct, and on the 144 shipped
/// `randomNPC(<n>)` placements it can never fire. It is the ROUTE (`setednpc`, `bus`) that arms
/// it, not the node.
///
/// This corrects the project's own earlier reading, which had the pause counter armed "behind an
/// impossible condition" -- right about the shipped behaviour, wrong about the cause, and so wrong
/// about any map that ships an authored route.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CheckPoint {
    /// `[ebp-0x18]` / `[ebp-0x14]` -- the cell to stand on, as the hex INDEX the rest of this port
    /// speaks rather than the engine's `(x, y)` pair. The conversion belongs to whoever owns the
    /// grid; the node only ever passes this along.
    pub cell: usize,
    /// `[ebp-0x10]` -- the heading to end up facing, handed straight to `sub_5AE170`.
    pub facing_radians: f32,
    /// `[ebp-0xc]` -- "pause when you get here". Always `false` for [`CirclePoints`]; see the type
    /// doc.
    pub wait: bool,
}

/// `CircleCheckPoints` -- the object behind `randomNPC(<n>)`.
///
/// Thirty-two bytes in the original (`sub_5221F0` allocates `0x20`): `+4` the facing, `+8/+12` the
/// current point, `+16/+20` the base cell, `+24` an unread scalar, `+28` the `n` from the token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CirclePoints {
    /// `+16/+20` -- the cell the body was created on. Every point is drawn relative to THIS, not to
    /// wherever the body has since walked, which is what keeps a civilian near its own house.
    pub base: (usize, usize),
    /// `+28` -- the token's argument. `randomNPC(4)` gives `4`.
    pub spread: i32,
}

/// What one draw produced: a cell and a facing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CirclePoint {
    pub cell: (usize, usize),
    /// `+4` -- a fresh uniform angle in `[0, 2pi]`. The engine draws a facing along with the point;
    /// a civilian does not walk somewhere and keep staring the way it came.
    pub facing_radians: f32,
}

impl CirclePoint {
    /// The drawn point as the four fields `CheckPoints` slot 3 hands out -- see [`CheckPoint`].
    /// `cell` is [`Self::cell`] already resolved against the grid by whoever owns it.
    ///
    /// `wait` is `false` and that is the disassembler's answer, not a placeholder: `sub_522F60`
    /// (the circle's slot 3) writes three dwords and never touches the flag byte its caller
    /// zeroed.
    #[must_use]
    pub fn as_check_point(self, cell: usize) -> CheckPoint {
        CheckPoint {
            cell,
            facing_radians: self.facing_radians,
            wait: false,
        }
    }
}

/// `2 * pi` as the original spells it -- the literal `6.2831855f` in `sub_523EF0`, which is the
/// `f32` nearest `2pi` (so writing `std::f32::consts::TAU` would be the same bits; the literal is
/// kept to match the listing being reproduced).
pub const TWO_PI: f32 = 6.283_185_5;

impl CirclePoints {
    #[must_use]
    pub fn new(base: (usize, usize), spread: i32) -> Self {
        Self { base, spread }
    }

    /// Draw the next point -- `sub_523EF0` (`CircleCheckPoints` vtable `0x690AFC` slot 5), whose
    /// whole body is:
    ///
    /// ```text
    /// while (1) {
    ///     dx = sub_510C20(n + 1);                  // integer draw over [0, n]
    ///     dy = sub_510C20(n + 1);
    ///     if (sub_510BE0() > 0.5) dx = -dx;        // a REAL draw decides each sign
    ///     x = base_x + dx;
    ///     if (sub_510BE0() > 0.5) dy = -dy;
    ///     y = base_y + dy;
    ///     if (0 <= x < width && 0 <= y < height) break;
    /// }
    /// facing = sub_510BE0() * 6.2831855;
    /// ```
    ///
    /// Three things in there are easy to lose and are reproduced literally:
    ///
    /// * the integer draw is over `n + 1`, so the offset reaches `n` INCLUSIVE and `0` is a legal
    ///   draw -- a civilian is allowed to pick the cell it already stands on;
    /// * both integer draws happen BEFORE either sign draw, so the RNG order is `int, int, real,
    ///   real` and then one more `real` for the facing. Interleaving them would still produce
    ///   plausible points while desynchronising the stream from the original's;
    /// * the loop tests **only the map bounds**, never passability. An unwalkable point is not
    ///   rejected here -- it is rejected later, by the route coming back empty.
    ///
    /// `width`/`height` are the grid's, and a body whose base sits outside them would loop forever
    /// in the original; this returns `None` instead of hanging, which cannot happen on real data
    /// (the base is a cell the body was placed on) but must not be a hang if it ever does.
    #[must_use]
    pub fn draw(&self, width: usize, height: usize, rng: &mut Lehmer) -> Option<CirclePoint> {
        if width == 0 || height == 0 {
            return None;
        }
        // The original's `while (1)` cannot fail on real data. This port bounds it so that a base
        // further than `spread` outside the map -- unreachable through the loader, but not through
        // a test or a future caller -- reports failure instead of spinning forever.
        const MAX_ATTEMPTS: u32 = 1024;

        let span = u32::try_from(self.spread.max(0)).unwrap_or(0) + 1;
        for _ in 0..MAX_ATTEMPTS {
            let dx = i64::from(rng.next_below(span));
            let dy = i64::from(rng.next_below(span));
            let dx = if rng.next_f32() > 0.5 { -dx } else { dx };
            let x = self.base.0 as i64 + dx;
            let dy = if rng.next_f32() > 0.5 { -dy } else { dy };
            let y = self.base.1 as i64 + dy;

            if x >= 0 && x < width as i64 && y >= 0 && y < height as i64 {
                return Some(CirclePoint {
                    #[expect(
                        clippy::cast_sign_loss,
                        reason = "both are bounds-checked non-negative just above"
                    )]
                    cell: (x as usize, y as usize),
                    facing_radians: rng.next_f32() * TWO_PI,
                });
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rng() -> Lehmer {
        Lehmer::new(1)
    }

    /// Every drawn cell is inside the square of `+-spread` around the base -- the whole point of
    /// `randomNPC(<n>)`, and the reason a civilian in the original stays by its own house instead
    /// of crossing the map.
    #[test]
    fn every_point_lands_inside_the_square_of_plus_minus_spread() {
        let points = CirclePoints::new((30, 30), 4);
        let mut rng = rng();
        for _ in 0..500 {
            let drawn = points.draw(57, 77, &mut rng).expect("a point");
            let dx = drawn.cell.0.abs_diff(30);
            let dy = drawn.cell.1.abs_diff(30);
            assert!(dx <= 4, "x offset {dx} escaped the square");
            assert!(dy <= 4, "y offset {dy} escaped the square");
        }
    }

    /// The integer draw is over `n + 1`, so the offset REACHES `n`. A draw over `n` would cap the
    /// square one cell short in each direction and no bounds test would notice.
    #[test]
    fn the_offset_reaches_spread_inclusive_and_can_also_be_zero() {
        let points = CirclePoints::new((30, 30), 4);
        let mut rng = rng();
        let mut saw_full_reach = false;
        let mut saw_zero = false;
        for _ in 0..2000 {
            let drawn = points.draw(57, 77, &mut rng).expect("a point");
            let dx = drawn.cell.0.abs_diff(30);
            if dx == 4 {
                saw_full_reach = true;
            }
            if drawn.cell == (30, 30) {
                saw_zero = true;
            }
        }
        assert!(saw_full_reach, "the offset never reached `spread` itself");
        assert!(
            saw_zero,
            "the body was never allowed to stay on its own cell"
        );
    }

    /// `spread` of zero is the degenerate case the data does not ship but the parser accepts: the
    /// body can only ever draw its own cell.
    #[test]
    fn a_spread_of_zero_pins_the_body_to_its_base() {
        let points = CirclePoints::new((10, 10), 0);
        let mut rng = rng();
        for _ in 0..50 {
            assert_eq!(
                points.draw(57, 77, &mut rng).expect("a point").cell,
                (10, 10)
            );
        }
    }

    /// A base at the very corner still draws: the offsets that would leave the map are rejected and
    /// re-rolled, which is what the original's `while (1)` does.
    #[test]
    fn a_base_in_the_corner_only_ever_draws_cells_on_the_map() {
        let points = CirclePoints::new((0, 0), 4);
        let mut rng = rng();
        for _ in 0..300 {
            let drawn = points.draw(57, 77, &mut rng).expect("a point");
            assert!(drawn.cell.0 < 57 && drawn.cell.1 < 77);
        }
    }

    /// The facing is a fresh uniform angle over the whole circle, not a leftover of the walk.
    #[test]
    fn the_facing_is_drawn_over_the_whole_circle() {
        let points = CirclePoints::new((30, 30), 4);
        let mut rng = rng();
        let mut lowest = f32::MAX;
        let mut highest = f32::MIN;
        for _ in 0..500 {
            let facing = points
                .draw(57, 77, &mut rng)
                .expect("a point")
                .facing_radians;
            assert!((0.0..=TWO_PI).contains(&facing), "{facing} left [0, 2pi]");
            lowest = lowest.min(facing);
            highest = highest.max(facing);
        }
        // Both ends of the circle are actually reached, so this cannot be a constant or a
        // quarter-turn that happens to stay in range.
        assert!(lowest < 0.5, "never drew a small angle: {lowest}");
        assert!(
            highest > TWO_PI - 0.5,
            "never drew a large angle: {highest}"
        );
    }

    /// The RNG order is `int, int, real, real` and then the facing -- five draws per successful
    /// attempt. Pinned against a hand-run of the same generator, so a refactor that interleaves the
    /// signs with the integer draws (which produces equally plausible points) fails here.
    #[test]
    fn one_successful_draw_consumes_exactly_five_values_in_the_engines_order() {
        let points = CirclePoints::new((30, 30), 4);

        let mut rng = rng();
        let drawn = points.draw(57, 77, &mut rng).expect("a point");

        let mut hand = Lehmer::new(1);
        let dx = i64::from(hand.next_below(5));
        let dy = i64::from(hand.next_below(5));
        let dx = if hand.next_f32() > 0.5 { -dx } else { dx };
        let dy = if hand.next_f32() > 0.5 { -dy } else { dy };
        let facing = hand.next_f32() * TWO_PI;

        assert_eq!(
            drawn.cell,
            ((30 + dx) as usize, (30 + dy) as usize),
            "the two integer draws must both come before either sign draw"
        );
        assert_eq!(drawn.facing_radians, facing);
    }

    /// A base far off the map cannot hang the game -- the original's unbounded `while (1)` would.
    #[test]
    fn an_unreachable_base_reports_failure_instead_of_spinning() {
        let points = CirclePoints::new((10_000, 10_000), 1);
        assert!(points.draw(57, 77, &mut rng()).is_none());
        // A zero-sized grid is the other way in.
        assert!(CirclePoints::new((0, 0), 4)
            .draw(0, 0, &mut rng())
            .is_none());
    }
}
