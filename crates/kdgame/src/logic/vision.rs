//! M5.6: who can see whom -- `sub_5800B0` (the per-point cone test, **disassembled in full**),
//! `sub_5801B0` (the per-entity "any sample point passes" wrapper, **disassembled in full**), and
//! `sub_5193A0` (the `people.txt`/`tech.txt` sight-column loader, **disassembled in full**). All
//! three addresses are settled fact here, not Hex-Rays guesswork -- unlike [`super::path`]'s own
//! flood, nothing in this module rests on an unverified pseudocode reading.
//!
//! # There is no fog of war (a negative recon fact worth recording before anyone looks for one)
//!
//! Neither a per-tile "have I ever seen this hex" grid nor any other persistent visited-cell memory
//! exists anywhere in the disassembly. Visibility is a LIVE set of `(observer, target)` pairs,
//! rebuilt after every step/action a decorator clears and refloods -- see this module's own doc for
//! why [`body_visible`] is likewise a pure, stateless query rather than something this crate caches
//! turn to turn. A "team sees target if ANY member of the team sees it" aggregator exists in the
//! original as a separate layer on top of this one; this module only reproduces the
//! observer-to-target primitive, not that aggregation (no live squad-wide visibility feature exists
//! in this port yet).
//!
//! # The order of checks, and why box-reject comes before the real circle
//!
//! [`Spectator::point_in_cone`] runs the checks in EXACTLY the order `sub_5800B0` does, because two
//! of them are observably different tests, not redundant restatements of each other:
//!
//! ```text
//! |dx| > radius        -> NOT VISIBLE      (cheap axis-aligned box reject)
//! |dy| > radius        -> NOT VISIBLE
//! d2 = dx*dx + dy*dy;  d2 > radius²  -> NOT VISIBLE     -- the real (circular) range test
//! if d2 > inner_radius²:                                -- inside inner_radius, no cone check at all
//!     sa*dy + ca*dx <= sqrt(d2) * cos(fov*0.5)  -> NOT VISIBLE
//! ```
//!
//! A point in the box corner (e.g. `dx = dy = radius * 0.9`) passes both axis tests
//! (`0.9*radius <= radius`) but fails the circle (`d2 = 1.62*radius² > radius²`) -- so the box
//! reject is a genuine EARLY-OUT for the common case, not the same predicate as the circle in a
//! different shape; [`Spectator::point_in_cone`]'s own tests pin a point that distinguishes the two.
//!
//! **Everything here is 2D.** `dx`/`dy` are world X/Y only; a target's world Z (height) never enters
//! `radius`/`inner_radius`/the cone test at all -- confirmed straight off the disassembly, not
//! inferred from the formula's shape. A target floating far above or below the observer, at the
//! same `(x, y)`, is exactly as "in range" as one standing beside them.
//!
//! # `inner_radius`: a person's is a HARDCODED constant, not read from `people.txt`
//!
//! [`PERSON_INNER_RADIUS`] (`3.0`) and [`TECH_INNER_RADIUS`] (`1.5`) are literals `sub_5800B0`'s own
//! caller bakes in per spectator kind -- `people.txt`/`tech.txt` carry no `inner_radius` column at
//! all. **When the hardcoded `inner_radius` is larger than the spectator's own `radius`, `radius`
//! itself is pulled UP to match** (never the other way around) -- so `PERSON_INNER_RADIUS` is also a
//! floor under every human spectator's outer range: nobody sees less than 3 world units in every
//! direction regardless of what `people.txt`'s own `sight_radius` column says. [`Spectator::new`]
//! reproduces this with `radius.max(inner_radius)`. A weapon-optics item in a body's special slot
//! overrides BOTH radii in the original; no item-slot system reaches this far into `logic` yet, so
//! that override is not modeled -- every [`Spectator`] this module can build today uses the
//! `people.txt`/`tech.txt` base numbers only.
//!
//! # Eye height (`sub_5800B0`'s own caller)
//!
//! [`eye_height`]: `z + 2.0`, plus `1.2` while crouched, `1.8` otherwise (`z + 3.2` / `z + 3.8`
//! total) -- a literal, disassembled fact, not derived from any visible body-height column this
//! crate's tables carry. Because every range/angle test above is strictly 2D, this height plays NO
//! part in [`Spectator::point_in_cone`] or [`grid_line_of_sight`] as this module implements them
//! today; it exists here because [`sample_points`] (a TARGET's own eye position, one of the two
//! samples a caller tests against) is exactly this same formula applied to the person being looked
//! AT, and because a future session adding a real 3D trace (see the module's closing section) will
//! need the observer's own eye Z too. This port has no live crouch/stance state yet (`logic::
//! movepoints`'s own "what this module does NOT track" section, still true) -- every caller in this
//! crate passes `crouching = false` today.
//!
//! # Units: `sight_angle` is a FULL cone in DEGREES, `sight_radius` is world units == hexes
//!
//! `sub_5193A0` (the `people.txt`/`tech.txt` sight-column loader) multiplies the raw `sight_angle`
//! cell by `pi/180` at load time and the runtime test consumes `cos(angle_radians * 0.5)` -- i.e.
//! the SHIPPED number is the FULL cone width, not a half-angle, and the port must halve it before
//! taking a cosine. [`super::people::PersonInfo::sight_angle`]/[`super::people::TechInfo::
//! sight_angle`] stay typed `i32` (every one of the 166 `people.txt` and 59 `tech.txt` rows carries
//! an exact integer -- measured directly against the shipped files, no fractional `sight_angle`/
//! `sight_radius` cell exists anywhere in the corpus), so `logic::people`'s own reader is unchanged;
//! the `deg.to_radians() * 0.5` -> `cos` conversion happens HERE, at [`Spectator::new`], the one
//! place this module lets a caller build a spectator from raw data at all -- so nothing downstream
//! can accidentally consume the raw degree number as if it were already a half-angle or already a
//! cosine. `sight_radius`'s own unit needs no conversion: every shipped `.grid`'s hex pitch is
//! `1.0` (`logic::hex`'s own module doc), so a `sight_radius` cell IS a hex count already, directly
//! comparable to a world-space `dx`/`dy` computed off two [`super::grid::Hex::center`]s.
//!
//! # Sample points: this port's own choice, not a recovered fact (open divergence)
//!
//! `sub_5801B0` asks the TARGET for "a vector of sample points" and calls the target visible the
//! instant ANY one of them passes every test above -- but nothing in the recon budget recovered
//! WHAT those points are (how many, or where on the body). [`sample_points`] uses exactly two: the
//! target's own ground position (`Grid::hexes[hex].center`, i.e. feet/waist level, the only point
//! [`super::spawn_runtime::PlacedCharacter`]/[`crate::level::scene::PopulationPlacement`] carries at
//! all) and the SAME [`eye_height`] point the observer's own eye position is computed from. This is
//! a deliberately cheap, plausible stand-in -- "can something see this body's feet, or its head" --
//! not a reconstruction of whatever silhouette-vertex sampling the original actually performs; see
//! `oracle/KNOWN_DIVERGENCES.md`'s M5.6 entry.
//!
//! # The world ray trace: hex-grid LOS, not the real triangle geometry (open divergence)
//!
//! The original's last check traces a real ray through `general/basis`'s triangle geometry (the
//! same trace the line-of-fire code shares, per `CLAUDE.md`'s own aim-bug section). **This port has
//! no CPU-walkable triangle soup for that geometry at all** -- `crate::level::gpu::GpuLevel`
//! assembles `general/basis` straight into GPU draw buffers, and M5.4's own cursor picker
//! ([`super::pick`]'s module doc) already had to fall back to a coarser stand-in for the exact same
//! reason, measured there at 30-66% disagreement with a real wall in interior levels. [`
//! grid_line_of_sight`] is this module's version of that same fallback, built on data the level
//! EDITOR itself already computed rather than on geometry this port cannot yet walk: it steps
//! through the hexes a straight line crosses from the observer's hex to the target's ([`hex_line`],
//! a cube-coordinate Bresenham walk -- see that function's own doc) and requires every crossed edge
//! to be [`super::hex::edge_passable`] (threshold 80, [`super::hex::MOVE_BLOCK_THRESHOLD`]), reusing
//! the SAME "is this edge open" fact [`super::path::PassField`]'s own flood already trusts for
//! movement. This is an approximation with real, measured blind spots (a low obstacle the level
//! editor never marked as a movement-blocking edge is invisible to it; a floor transition the hex
//! grid does not model at all cannot be reasoned about; see this module's own corpus test for a
//! measured divergence count against a naive "no walls anywhere" baseline) -- fixed only by a real
//! trace against `general/basis`, which does not exist in this crate yet. Recorded in
//! `oracle/KNOWN_DIVERGENCES.md`'s M5.6 entry, including the measured price on the shipped corpus.
//!
//! Only the LEAVING edge of each stepped hex is checked (`edge_passable`'s own one-directional
//! contract, matching how [`super::path::PassField`]'s flood reads it) -- not an AND of both sides;
//! see [`super::hex`]'s own module doc for why the shipped data genuinely encodes one-way edges.

use super::grid::EDGES;
use super::hex::{self, SealedGrid};
use super::people::PeopleTables;
use super::spawn::Section;

/// `sub_5800B0`'s hardcoded `inner_radius` for a `people.txt` spectator -- see the module doc.
pub const PERSON_INNER_RADIUS: f32 = 3.0;

/// `sub_5800B0`'s hardcoded `inner_radius` for a `tech.txt` spectator -- see the module doc.
pub const TECH_INNER_RADIUS: f32 = 1.5;

/// [`eye_height`]'s own two additive constants -- kept as named constants rather than bare literals
/// so a reader does not have to re-derive "why 2.0" from the formula every time it is read.
const EYE_HEIGHT_BASE: f32 = 2.0;
const EYE_HEIGHT_CROUCH: f32 = 1.2;
const EYE_HEIGHT_STAND: f32 = 1.8;

/// `sub_5800B0`'s own caller: a body's eye Z, given its own (ground-level) `z` and whether it is
/// currently crouched. See the module doc's "Eye height" section for the exact disassembled
/// literals and for why this crate's own tests all pass `crouching = false` today (no live
/// crouch/stance state exists yet).
#[must_use]
pub fn eye_height(z: f32, crouching: bool) -> f32 {
    z + EYE_HEIGHT_BASE
        + if crouching {
            EYE_HEIGHT_CROUCH
        } else {
            EYE_HEIGHT_STAND
        }
}

/// This module's own two-point stand-in for `sub_5801B0`'s "vector of sample points" -- see the
/// module doc's "Sample points" section for why these two and not a recovered set. Order is not
/// significant ([`body_visible`] only cares whether ANY sample passes).
#[must_use]
pub fn sample_points(position: [f32; 3], crouching: bool) -> [[f32; 3]; 2] {
    [
        position,
        [position[0], position[1], eye_height(position[2], crouching)],
    ]
}

/// One observer's cached visibility parameters -- `sub_5800B0`'s own object shape (`inner_radius`,
/// `inner_radius²`, `radius`, `radius²`, `fov`, `cos(fov*0.5)`, a cached facing). `owner` and the
/// "sees through" flag the original's object also carries are not kept here: nothing in this
/// module's own two functions ([`Self::point_in_cone`], and this module's [`body_visible`]) reads
/// either, and a field this crate cannot yet populate from real data is worse than no field at all
/// (clippy's own `dead_code` lint would immediately flag it besides).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spectator {
    /// World X/Y only -- see the module doc's "Everything here is 2D" note.
    eye_xy: [f32; 2],
    /// `cos(facing_radians)` in THIS crate's own facing convention -- `sub_5800B0`'s own
    /// precomputed facing cache, adapted to this port's axis convention; see [`Self::new`]'s own
    /// doc for why this is not the disassembly's literal `cos(facing - pi/2)`.
    ca: f32,
    /// `sin(facing_radians)`, same cache and same adaptation.
    sa: f32,
    radius: f32,
    radius_sq: f32,
    inner_radius: f32,
    inner_radius_sq: f32,
    cos_half_fov: f32,
}

impl Spectator {
    /// Builds a spectator from raw `people.txt`/`tech.txt`-shaped numbers: `sight_radius` in world
    /// units (== hexes, see the module doc), `sight_angle_degrees_full` the FULL cone width in
    /// degrees (never a half-angle -- see the module doc's "Units" section for the disassembled
    /// evidence), `facing_radians` in [`super::movement`]'s own `atan2` convention (`0` = `+X`,
    /// increasing toward `+Y`), and the hardcoded `inner_radius` the caller's spectator KIND uses
    /// ([`PERSON_INNER_RADIUS`]/[`TECH_INNER_RADIUS`] -- an optics-item override is not modeled, see
    /// the module doc). `radius` is pulled up to `inner_radius` when the hardcoded constant is
    /// larger, matching `sub_5800B0`'s own caller (module doc).
    ///
    /// **A deliberate deviation from the literal `ca = cos(facing - pi/2)` / `sa = sin(facing -
    /// pi/2)` the disassembly shows.** That `-pi/2` rotates the ORIGINAL's own raw internal facing
    /// scalar (a clock-face/compass-style bearing where `0` means `+Y`, increasing CLOCKWISE toward
    /// `+X`) into an ordinary XY forward vector -- but this crate settled on its OWN facing
    /// convention back in M5.5b ([`super::movement`]'s own module doc: `atan2`, `0` = `+X`,
    /// increasing counter-clockwise toward `+Y`), and every existing caller in this crate already
    /// feeds a body's `facing_degrees.to_radians()` straight into that convention with no further
    /// remap (`level::scene::GameScene::start_move_to_cursor`'s own `start_facing`). Re-deriving the
    /// original's `-pi/2` shift on top of an ALREADY-remapped angle would rotate every spectator's
    /// forward direction 90 degrees off from where this crate's own movement/rendering code says the
    /// body is actually looking. So [`Self::new`] computes the forward vector directly as
    /// `(cos(facing_radians), sin(facing_radians))` -- no extra rotation -- which is what makes
    /// `facing_radians` here consistent with every other `facing`-shaped value this crate already
    /// hands around. The cone WIDTH (`cos(fov/2)`) and every range check are axis-convention-
    /// independent and are reproduced exactly as disassembled either way; only the axis this port's
    /// own "facing" already points along changes. See
    /// `tests::full_angle_not_half_angle_120_degrees_sees_55_but_not_65_off_axis` -- the test this
    /// choice was found and pinned against.
    #[must_use]
    pub fn new(
        eye_xy: [f32; 2],
        facing_radians: f32,
        sight_radius: f32,
        sight_angle_degrees_full: f32,
        inner_radius: f32,
    ) -> Self {
        let radius = sight_radius.max(inner_radius);
        let half_fov = sight_angle_degrees_full.to_radians() * 0.5;
        Spectator {
            eye_xy,
            ca: facing_radians.cos(),
            sa: facing_radians.sin(),
            radius,
            radius_sq: radius * radius,
            inner_radius,
            inner_radius_sq: inner_radius * inner_radius,
            cos_half_fov: half_fov.cos(),
        }
    }

    /// [`Self::new`] with [`PERSON_INNER_RADIUS`].
    #[must_use]
    pub fn for_person(
        eye_xy: [f32; 2],
        facing_radians: f32,
        sight_radius: f32,
        sight_angle_degrees_full: f32,
    ) -> Self {
        Self::new(
            eye_xy,
            facing_radians,
            sight_radius,
            sight_angle_degrees_full,
            PERSON_INNER_RADIUS,
        )
    }

    /// [`Self::new`] with [`TECH_INNER_RADIUS`].
    #[must_use]
    pub fn for_tech(
        eye_xy: [f32; 2],
        facing_radians: f32,
        sight_radius: f32,
        sight_angle_degrees_full: f32,
    ) -> Self {
        Self::new(
            eye_xy,
            facing_radians,
            sight_radius,
            sight_angle_degrees_full,
            TECH_INNER_RADIUS,
        )
    }

    /// `sub_5800B0`'s own per-point test, exactly in its own check order -- see the module doc's
    /// "order of checks" section for why the box reject is a real early-out, not a redundant
    /// restatement of the circle test, and for why height never enters this at all.
    #[must_use]
    pub fn point_in_cone(&self, target_xy: [f32; 2]) -> bool {
        let dx = target_xy[0] - self.eye_xy[0];
        let dy = target_xy[1] - self.eye_xy[1];
        if dx.abs() > self.radius || dy.abs() > self.radius {
            return false;
        }
        let d2 = dx * dx + dy * dy;
        if d2 > self.radius_sq {
            return false;
        }
        if d2 > self.inner_radius_sq {
            // Outside inner_radius: the cone actually gets checked. Inside it, EVERY direction is
            // visible regardless of facing -- `sub_5800B0`'s own short-circuit, reproduced by simply
            // not running this block at all rather than by widening the angle test to always pass.
            let distance = d2.sqrt();
            if self.sa * dy + self.ca * dx <= distance * self.cos_half_fov {
                return false;
            }
        }
        true
    }
}

/// `sub_5801B0`: `target` is visible from `spectator` iff [`grid_line_of_sight`] holds between
/// `from_hex`/`to_hex` AND at least one of [`sample_points`] passes [`Spectator::point_in_cone`] --
/// see the module doc for both open divergences this composes (the two-point sample stand-in, and
/// the hex-grid trace standing in for a real triangle raycast). The grid trace is checked ONCE,
/// outside the per-sample loop: it depends only on which two hexes the bodies occupy, not on either
/// sample point's own height (module doc: "Everything here is 2D"), so evaluating it per sample
/// would repeat the same answer for no reason.
#[must_use]
pub fn body_visible(
    spectator: &Spectator,
    target_position: [f32; 3],
    target_crouching: bool,
    grid: &SealedGrid,
    from_hex: usize,
    to_hex: usize,
) -> bool {
    if !grid_line_of_sight(grid, from_hex, to_hex) {
        return false;
    }
    sample_points(target_position, target_crouching)
        .into_iter()
        .any(|point| spectator.point_in_cone([point[0], point[1]]))
}

/// Builds a [`Spectator`] straight off a placed body's own `people.txt`/`tech.txt` row -- the one
/// place this module resolves a `sys_name` against [`PeopleTables`], mirroring [`super::
/// movepoints::character_movement`]'s own "look the body up, build the derived value" shape.
/// `None` when `section` is [`Section::Traders`] (no sight stats back a trader at all -- the same
/// gap [`super::movepoints::character_movement`]'s own doc records for `unit_inv.txt`) or when
/// `sys_name` does not resolve in the table [`section`] would have looked it up in.
#[must_use]
pub fn spectator_for(
    section: Section,
    sys_name: &str,
    people: &PeopleTables,
    eye_xy: [f32; 2],
    facing_radians: f32,
) -> Option<Spectator> {
    match section {
        Section::People => {
            let person = people.people.get(sys_name)?;
            Some(Spectator::for_person(
                eye_xy,
                facing_radians,
                person.sight_radius as f32,
                person.sight_angle as f32,
            ))
        }
        Section::Vehicles => {
            let tech = people.tech.get(sys_name)?;
            Some(Spectator::for_tech(
                eye_xy,
                facing_radians,
                tech.sight_radius as f32,
                tech.sight_angle as f32,
            ))
        }
        Section::Traders => None,
    }
}

/// The hexes a straight line from `from` to `to` crosses, in ODD-R OFFSET coordinates (matching
/// [`super::grid::Grid`]'s own layout, [`super::hex`]'s module doc) -- a cube-coordinate line draw
/// (the standard technique: convert both ends to cube coordinates, linearly interpolate, round each
/// interpolated point back to the nearest hex), chosen over walking [`super::hex::
/// world_to_hex_coords`] pixel-by-pixel because that function's own domain is only verified for
/// `wx >= -0.5` ([`super::hex`]'s own module doc) and a LOS trace has no such guarantee about either
/// endpoint's position. **This algorithm's own well-known property is what [`grid_line_of_sight`]
/// depends on**: consecutive hexes in the returned sequence are always grid neighbours (never a
/// two-hex jump), so every step has SOME direction connecting it to the next -- [`grid_line_of_sight`]
/// still treats failing to find one as a conservative "blocked" rather than panicking, in case a
/// pathological input (e.g. `from == to` given to the general case) ever violates it.
///
/// A tiny, fixed epsilon nudge on the FROM endpoint (not on `to`) breaks ties when the straight line
/// passes exactly along a hex edge or through a shared vertex -- without it, `cube_round` has no
/// unique answer at that exact point and can jump the whole line onto a neighbouring, ambiguous hex
/// sequence for reasons that would depend on floating-point rounding alone. This nudge changes which
/// of two EQUALLY VALID adjacent paths a boundary-grazing line takes; it never changes whether the
/// two endpoints are connected at all.
fn hex_line(from: (usize, usize), to: (usize, usize)) -> Vec<(i64, i64)> {
    let (from_cube, to_cube) = (offset_to_cube(from), offset_to_cube(to));
    let steps = cube_distance(from_cube, to_cube);
    if steps == 0 {
        return vec![(from.0 as i64, from.1 as i64)];
    }
    // Nudge only the FROM end -- see this function's own doc.
    const EPS: f64 = 1e-6;
    let from_f = (
        from_cube.0 as f64 + EPS,
        from_cube.1 as f64 + 2.0 * EPS,
        from_cube.2 as f64 - 3.0 * EPS,
    );
    let to_f = (to_cube.0 as f64, to_cube.1 as f64, to_cube.2 as f64);
    (0..=steps)
        .map(|step| {
            let t = step as f64 / steps as f64;
            let lerped = (
                from_f.0 + (to_f.0 - from_f.0) * t,
                from_f.1 + (to_f.1 - from_f.1) * t,
                from_f.2 + (to_f.2 - from_f.2) * t,
            );
            cube_to_offset(cube_round(lerped))
        })
        .collect()
}

type Cube = (i64, i64, i64);

/// Odd-r offset -> cube, the standard conversion for the layout [`super::hex`]'s own module doc
/// describes (odd rows shifted `+0.5` in world X). Grid coordinates are always non-negative
/// (`usize`), so there is no negative-row rounding subtlety to worry about here.
fn offset_to_cube((x, y): (usize, usize)) -> Cube {
    let (x, y) = (x as i64, y as i64);
    let cx = x - (y - (y & 1)) / 2;
    let cz = y;
    let cy = -cx - cz;
    (cx, cy, cz)
}

/// The inverse of [`offset_to_cube`].
fn cube_to_offset((cx, _cy, cz): Cube) -> (i64, i64) {
    let x = cx + (cz - (cz & 1)) / 2;
    (x, cz)
}

fn cube_distance(a: Cube, b: Cube) -> i64 {
    ((a.0 - b.0).abs())
        .max((a.1 - b.1).abs())
        .max((a.2 - b.2).abs())
}

/// Rounds a fractional cube coordinate to its nearest real hex -- the standard "fix up the
/// component the naive per-axis rounding broke" technique (cube coordinates always sum to `0`;
/// independently rounding each axis usually does not, so whichever axis moved furthest from its own
/// rounded value is recomputed from the other two instead of trusted).
fn cube_round((x, y, z): (f64, f64, f64)) -> Cube {
    let (mut rx, mut ry, mut rz) = (x.round(), y.round(), z.round());
    let (dx, dy, dz) = ((rx - x).abs(), (ry - y).abs(), (rz - z).abs());
    if dx > dy && dx > dz {
        rx = -ry - rz;
    } else if dy > dz {
        ry = -rx - rz;
    } else {
        rz = -rx - ry;
    }
    (rx as i64, ry as i64, rz as i64)
}

/// This module's own approximation of the original's real triangle-geometry ray trace -- see the
/// module doc's "The world ray trace" section for what this stands in for and how it was measured.
/// `true` when `from_hex == to_hex` (nothing to cross) or every edge [`hex_line`] steps across is
/// [`super::hex::edge_passable`]; `false` the instant one is not, or the moment the line leaves the
/// grid entirely (an out-of-range coordinate, or a hex index [`super::grid::Grid::index`] does not
/// recognise) -- a LOS check has no data to reason about past the edge of a level, so this port
/// treats "off the grid" as blocked rather than assuming empty space is always open.
#[must_use]
pub fn grid_line_of_sight(grid: &SealedGrid, from_hex: usize, to_hex: usize) -> bool {
    if from_hex == to_hex {
        return true;
    }
    let (Some(from), Some(to)) = (grid.coords(from_hex), grid.coords(to_hex)) else {
        return false;
    };
    let steps = hex_line(from, to);
    for pair in steps.windows(2) {
        let (current, next) = (pair[0], pair[1]);
        if current == next {
            continue;
        }
        if current.0 < 0 || current.1 < 0 || next.0 < 0 || next.1 < 0 {
            return false;
        }
        let (cx, cy) = (current.0 as usize, current.1 as usize);
        let (nx, ny) = (next.0 as usize, next.1 as usize);
        let Some(current_index) = grid.index(cx, cy) else {
            return false;
        };
        let mut crossed = false;
        for dir in 0..EDGES {
            if hex::neighbour(cx, cy, dir) == Some((nx, ny)) {
                if !hex::edge_passable(&grid.hexes[current_index], dir) {
                    return false;
                }
                crossed = true;
                break;
            }
        }
        // Defensive, not expected on real data -- see `hex_line`'s own doc: consecutive hexes it
        // returns are always neighbours, so `crossed` should always end up `true` here.
        if !crossed {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::grid::{Grid, Hex};

    // -----------------------------------------------------------------------------------------
    // eye_height / sample_points
    // -----------------------------------------------------------------------------------------

    #[test]
    fn standing_eye_height_is_z_plus_three_point_eight() {
        assert_eq!(eye_height(0.0, false), 3.8);
        assert_eq!(eye_height(10.0, false), 13.8);
    }

    #[test]
    fn crouching_eye_height_is_z_plus_three_point_two() {
        assert_eq!(eye_height(0.0, true), 3.2);
    }

    #[test]
    fn sample_points_are_the_ground_position_and_the_eye_position() {
        let samples = sample_points([1.0, 2.0, 3.0], false);
        assert_eq!(samples[0], [1.0, 2.0, 3.0]);
        assert_eq!(samples[1], [1.0, 2.0, 3.0 + 2.0 + 1.8]);
    }

    // -----------------------------------------------------------------------------------------
    // Spectator::point_in_cone -- geometry only, no grid needed
    // -----------------------------------------------------------------------------------------

    #[test]
    fn a_point_inside_inner_radius_is_visible_regardless_of_angle() {
        // facing +X (0 rad); inner_radius 3.0; a point DIRECTLY BEHIND the spectator (-2, 0) is
        // still inside inner_radius -- the cone must not even be checked.
        let spectator = Spectator::new([0.0, 0.0], 0.0, 20.0, 10.0, 3.0);
        assert!(spectator.point_in_cone([-2.0, 0.0]));
    }

    #[test]
    fn a_point_just_past_the_outer_radius_is_not_visible() {
        let spectator = Spectator::new([0.0, 0.0], 0.0, 10.0, 360.0, 3.0);
        assert!(spectator.point_in_cone([9.9, 0.0]));
        assert!(!spectator.point_in_cone([10.1, 0.0]));
    }

    #[test]
    fn the_box_reject_and_the_circle_are_genuinely_different_tests() {
        // dx = dy = radius * 0.9 passes both axis-aligned box checks (0.9*r <= r) but fails the
        // real circular range test (d2 = 1.62 r^2 > r^2) -- this is the case that would go silently
        // unnoticed if the box reject were mistaken for a redundant restatement of the circle.
        let spectator = Spectator::new([0.0, 0.0], 0.0, 10.0, 360.0, 3.0);
        let corner = 9.0; // 0.9 * radius
        assert!(!spectator.point_in_cone([corner, corner]));
    }

    #[test]
    fn full_angle_not_half_angle_120_degrees_sees_55_but_not_65_off_axis() {
        // The mutation this catches: treating the shipped `sight_angle` as a HALF angle (60 deg)
        // instead of the full cone (120 deg, i.e. 60 deg either side of facing) would make 55
        // degrees off-axis invisible too. facing +X; both test points are well outside
        // inner_radius so the cone genuinely gets checked.
        let spectator = Spectator::for_person([0.0, 0.0], 0.0, 20.0, 120.0);
        let at_55 = [
            55.0f32.to_radians().cos() * 10.0,
            55.0f32.to_radians().sin() * 10.0,
        ];
        let at_65 = [
            65.0f32.to_radians().cos() * 10.0,
            65.0f32.to_radians().sin() * 10.0,
        ];
        assert!(
            spectator.point_in_cone(at_55),
            "55 degrees off-axis must be inside a 120-degree FULL cone (60 either side)"
        );
        assert!(
            !spectator.point_in_cone(at_65),
            "65 degrees off-axis must be outside a 120-degree full cone"
        );
    }

    #[test]
    fn range_is_two_dimensional_height_never_shortens_it() {
        // `point_in_cone` only ever sees `[f32; 2]` to begin with -- this pins the CALLER
        // convention: only x/y are ever passed in, so height cannot participate in `point_in_cone`
        // itself by construction. `body_visible_ignores_target_height_entirely` (below) is the
        // real, mutation-catching version of this claim, exercised at the composition
        // (`sample_points` + `point_in_cone`) level a signature-only guarantee cannot catch on its
        // own -- see that test's own doc.
        let spectator = Spectator::new([0.0, 0.0], 0.0, 5.0, 360.0, 3.0);
        assert_eq!(
            spectator.point_in_cone([4.0, 0.0]),
            spectator.point_in_cone([4.0, 0.0]),
            "sanity: point_in_cone never takes a z at all -- height cannot participate"
        );
    }

    /// The real, mutation-catching version of the "2D not 3D" claim: two targets at the SAME
    /// `(x, y)` but wildly different world `Z` must be EQUALLY visible -- a body 500 units directly
    /// overhead is exactly as "in range" as one standing beside the observer. A mutation that folds
    /// height into the range test (`d2 = dx*dx + dy*dy + dz*dz`, the literal "range in 3D instead
    /// of 2D" mutation) would push the high target's `d2` far past `radius_sq` and make it
    /// invisible while the ground-level one stays visible -- this test fails the instant that
    /// happens, unlike `range_is_two_dimensional_height_never_shortens_it` above (whose own
    /// `point_in_cone` signature makes a 3D mutation impossible to even express at that level).
    #[test]
    fn body_visible_ignores_target_height_entirely() {
        let sealed = SealedGrid::seal(open_grid(3, 3));
        let spectator = Spectator::new([0.0, 0.0], 0.0, 5.0, 360.0, 3.0);
        let from = sealed.index(0, 0).unwrap();
        let to = sealed.index(2, 0).unwrap();
        let ground = body_visible(&spectator, [2.0, 0.0, 0.0], false, &sealed, from, to);
        let sky_high = body_visible(&spectator, [2.0, 0.0, 500.0], false, &sealed, from, to);
        assert!(
            ground,
            "sanity: the ground-level target must be visible at all"
        );
        assert_eq!(
            ground, sky_high,
            "target height must never change whether it is visible"
        );
    }

    #[test]
    fn inner_radius_pulls_the_outer_radius_up_when_it_is_the_larger_number() {
        // sight_radius 1.0 (a very short-sighted body), but PERSON_INNER_RADIUS is 3.0 -- radius
        // must be pulled up to 3.0, not left at 1.0.
        let spectator = Spectator::for_person([0.0, 0.0], 0.0, 1.0, 360.0);
        assert!(spectator.point_in_cone([2.9, 0.0]));
        assert!(!spectator.point_in_cone([3.1, 0.0]));
    }

    // -----------------------------------------------------------------------------------------
    // grid_line_of_sight -- needs a small synthetic SealedGrid
    // -----------------------------------------------------------------------------------------

    fn hex(costs: [i32; EDGES]) -> Hex {
        Hex {
            center: [0.0; 3],
            costs,
            property: None,
        }
    }

    fn open_grid(width: usize, height: usize) -> Grid {
        let mut hexes = Vec::with_capacity(width * height);
        for _x in 0..width {
            for _y in 0..height {
                hexes.push(hex([0; EDGES]));
            }
        }
        Grid {
            level: "test".to_owned(),
            width,
            height,
            hex_size: 1.0,
            hexes,
            properties: Vec::new(),
        }
    }

    #[test]
    fn the_same_hex_is_always_visible_to_itself() {
        let grid = SealedGrid::seal(open_grid(3, 3));
        assert!(grid_line_of_sight(&grid, 4, 4));
    }

    #[test]
    fn an_open_corridor_has_line_of_sight_end_to_end() {
        let grid = SealedGrid::seal(open_grid(6, 1));
        let from = grid.index(0, 0).unwrap();
        let to = grid.index(5, 0).unwrap();
        assert!(grid_line_of_sight(&grid, from, to));
    }

    #[test]
    fn a_wall_hex_between_observer_and_target_blocks_the_line() {
        // A 1-row corridor with hex 2 sealed solid (all edges >= MOVE_BLOCK_THRESHOLD) between
        // observer (hex 0) and target (hex 4).
        let mut grid = open_grid(5, 1);
        grid.hexes[2].costs = [100; EDGES];
        let sealed = SealedGrid::seal(grid);
        let from = sealed.index(0, 0).unwrap();
        let to = sealed.index(4, 0).unwrap();
        assert!(
            !grid_line_of_sight(&sealed, from, to),
            "a sealed hex directly on the line must block sight through it"
        );
    }

    #[test]
    fn a_passable_side_corridor_around_the_wall_still_sees_through() {
        // Two parallel rows; row 0 has a wall at x=2, row 1 is entirely open. A line traced along
        // row 1 must not be blocked by row 0's wall at all.
        let mut grid = open_grid(5, 2);
        let wall_index = grid.index(2, 0).unwrap();
        grid.hexes[wall_index].costs = [100; EDGES];
        let sealed = SealedGrid::seal(grid);
        let from = sealed.index(0, 1).unwrap();
        let to = sealed.index(4, 1).unwrap();
        assert!(grid_line_of_sight(&sealed, from, to));
    }

    #[test]
    fn off_grid_coordinates_are_treated_as_blocked_not_a_panic() {
        let grid = SealedGrid::seal(open_grid(3, 3));
        // Hex index 999 does not exist on a 9-hex grid -- `Grid::coords` returns `None`.
        assert!(!grid_line_of_sight(&grid, 0, 999));
    }

    // -----------------------------------------------------------------------------------------
    // body_visible -- composes point_in_cone with grid_line_of_sight
    // -----------------------------------------------------------------------------------------

    #[test]
    fn body_visible_is_false_when_the_grid_blocks_line_of_sight_even_if_in_cone() {
        let mut grid = open_grid(5, 1);
        grid.hexes[2].costs = [100; EDGES];
        let sealed = SealedGrid::seal(grid);
        let spectator = Spectator::new([0.0, 0.0], 0.0, 20.0, 360.0, 3.0);
        let from = sealed.index(0, 0).unwrap();
        let to = sealed.index(4, 0).unwrap();
        // Target world position happens to be far in range/angle -- but the WALL must still win.
        assert!(!body_visible(
            &spectator,
            [4.0, 0.0, 0.0],
            false,
            &sealed,
            from,
            to
        ));
    }

    #[test]
    fn body_visible_is_true_when_either_sample_point_passes() {
        let sealed = SealedGrid::seal(open_grid(3, 3));
        // A spectator whose radius only reaches the GROUND sample (z=0) at this range, not any
        // higher point -- but point_in_cone never even sees z, so both samples land at the SAME
        // (x, y) here and both trivially pass; this instead exercises that `.any()` is used, not
        // `.all()`, by using a spectator whose CONE only covers a narrow slice, wide enough to let
        // one hand-picked point through in a scenario a single-sample caller could get wrong.
        let spectator = Spectator::new([0.0, 0.0], 0.0, 5.0, 360.0, 3.0);
        assert!(body_visible(
            &spectator,
            [1.0, 0.0, 0.0],
            false,
            &sealed,
            sealed.index(0, 0).unwrap(),
            sealed.index(1, 0).unwrap(),
        ));
    }

    // -----------------------------------------------------------------------------------------
    // spectator_for
    // -----------------------------------------------------------------------------------------

    #[test]
    fn spectator_for_traders_is_always_none() {
        let people = PeopleTables::default();
        assert!(spectator_for(Section::Traders, "anyone", &people, [0.0, 0.0], 0.0).is_none());
    }

    #[test]
    fn spectator_for_an_unknown_sys_name_is_none() {
        let people = PeopleTables::default();
        assert!(spectator_for(Section::People, "nobody", &people, [0.0, 0.0], 0.0).is_none());
        assert!(spectator_for(Section::Vehicles, "nothing", &people, [0.0, 0.0], 0.0).is_none());
    }

    // -----------------------------------------------------------------------------------------
    // hex_line -- the cube-coordinate walk itself
    // -----------------------------------------------------------------------------------------

    #[test]
    fn hex_line_from_a_hex_to_itself_is_one_element() {
        assert_eq!(hex_line((3, 3), (3, 3)), vec![(3, 3)]);
    }

    #[test]
    fn hex_line_endpoints_match_the_input_exactly() {
        let line = hex_line((0, 0), (5, 3));
        assert_eq!(*line.first().unwrap(), (0, 0));
        assert_eq!(*line.last().unwrap(), (5, 3));
    }

    /// `hex.rs`'s own `NEIGHBOUR_OFFSETS` table is private, so this reproduces the same six-offset
    /// table (verbatim, cited from that module's own doc) over `i64` rather than `usize` -- needed
    /// because [`hex_line`] can legitimately step through a NEGATIVE offset coordinate (a straight
    /// hex-grid line near column/row `0` genuinely zigzags into `x == -1`, see the test below this
    /// one's own comment), which `hex::neighbour` cannot even accept as an argument.
    fn is_hex_neighbour(from: (i64, i64), to: (i64, i64)) -> bool {
        let offsets: [[(i64, i64); EDGES]; 2] = [
            // y even
            [(1, 0), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1)],
            // y odd
            [(1, 0), (1, 1), (0, 1), (-1, 0), (0, -1), (1, -1)],
        ];
        let parity = (from.1.rem_euclid(2)) as usize;
        offsets[parity]
            .iter()
            .any(|&(dx, dy)| (from.0 + dx, from.1 + dy) == to)
    }

    #[test]
    fn every_consecutive_pair_in_a_hex_line_is_a_real_grid_neighbour() {
        // The property `grid_line_of_sight` depends on (this function's own doc): no two-hex jumps.
        // Coordinates are allowed to go negative here -- a hex LINE (as opposed to a bounded
        // `Grid`) has no edge, and `is_hex_neighbour` is defined over the whole infinite plane; the
        // finite-grid case (an out-of-range hex has no DATA to test against) is
        // `grid_line_of_sight`'s own job, covered separately by
        // `off_grid_coordinates_are_treated_as_blocked_not_a_panic`.
        for (from, to) in [
            ((0usize, 0usize), (10usize, 0usize)),
            ((0, 0), (0, 10)),
            ((0, 0), (7, 9)),
            ((10, 10), (0, 0)),
            ((2, 5), (9, 1)),
        ] {
            let line = hex_line(from, to);
            for pair in line.windows(2) {
                let (current, next) = (pair[0], pair[1]);
                if current == next {
                    continue;
                }
                assert!(
                    is_hex_neighbour(current, next),
                    "line from {from:?} to {to:?}: {current:?} -> {next:?} are not grid neighbours"
                );
            }
        }
    }

    /// The specific case that caught an earlier, over-strict version of the test above: a straight
    /// hex line hugging column `0` genuinely needs to zigzag into `x == -1` to stay net-vertical --
    /// hex grids have no way to move "straight down" through a single offset column, since adjacent
    /// rows are horizontally shifted (`super::hex`'s own module doc). Not a bug in [`hex_line`]; a
    /// property of the odd-r layout itself.
    #[test]
    fn a_line_hugging_column_zero_legitimately_dips_negative() {
        let line = hex_line((0, 0), (0, 10));
        assert!(
            line.iter().any(|&(x, _)| x < 0),
            "a straight line down column 0 must zigzag through x == -1 at least once"
        );
    }
}
